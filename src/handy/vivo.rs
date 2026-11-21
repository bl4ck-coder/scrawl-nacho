//! Transcribir mientras se graba, con el modelo de Handy, del mismo buffer de micrófono de Scrawl.
//!
//! Igual que Handy en vivo (`managers/transcription/live.rs:186-195`): un `Stream` de
//! transcribe.cpp con `StreamOptions::default()`, alimentado de a 512 muestras a 16 kHz. Le llega
//! TODO el audio (sin `speech_islands`). El texto que va armando (`committed + tentative`) se muestra
//! en el overlay. Al cortar, se le pasa lo que falta del WAV final, se cierra el stream y las
//! palabras con sus tiempos pasan por el mismo arreglo de texto que Handy (`texto.rs`).
//!
//! Respaldos: si la GPU no da (Vulkan no carga o falla a mitad), se repite en CPU; si falta el
//! modelo de Handy o algo sale mal, `terminar` devuelve error y Scrawl transcribe como siempre.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use transcribe_cpp::{Backend, Model, ModelOptions, RunOptions, StreamOptions, TimestampKind};

use super::overlay::{Overlay, Pantalla};
use super::texto;
use super::{Ajustes, CORRIMIENTO_MS};
use crate::model::{TranscriptData, TranscriptSegment, WordTiming};

/// Lo que alimenta Handy en vivo: cuadros de 512 muestras (32 ms).
pub const CUADRO: usize = 512;
const MUESTRAS_POR_MS: usize = 16;
/// Cuánto espera `terminar` la cola del stream antes de abandonarlo (y transcribir como siempre).
/// En GPU son décimas; si hubo que repetir todo en CPU (~6 s por segundo de audio medido en la
/// GTX 1050 Ti de Nacho) hace falta más: 45 s fijos + 8 s por segundo de audio.
fn espera_final(muestras: usize) -> Duration {
    Duration::from_secs(45 + 8 * (muestras / 16_000) as u64)
}

fn log(msg: impl AsRef<str>) {
    crate::capture::scrawl_log(format!("Handy: {}", msg.as_ref()));
}

/// Como lo guarda el WAV (`audio::pcm16`), así lo que oye el modelo en vivo es el mismo audio
/// del archivo.
fn cuantizar(x: f32) -> f32 {
    f32::from(crate::audio::pcm16(x)) / 32_768.0
}

pub struct Vivo {
    final_tx: Option<Sender<Vec<f32>>>,
    resultado: Receiver<Result<TranscriptData>>,
    hilo: Option<JoinHandle<()>>,
    overlay: Option<Overlay>,
    cancelar: Arc<AtomicBool>,
}

impl Vivo {
    /// Arranca sin bloquear: lee los ajustes de Handy (rápido) y deja el modelo cargándose en su
    /// hilo. `punto` = un punto del monitor que se graba (píxeles globales), para el overlay.
    pub fn arrancar(samples: Arc<Mutex<Vec<f32>>>, punto: Option<(i32, i32)>) -> Result<Self> {
        if std::env::var_os("SCRAWL_HANDY_OFF").is_some() {
            bail!("apagado con SCRAWL_HANDY_OFF");
        }
        let ajustes = super::leer_ajustes()?;
        let ruta = super::ruta_modelo(&ajustes.selected_model)?;
        let pantalla = Arc::new(Mutex::new(Pantalla::default()));
        let overlay = match Overlay::abrir(Arc::clone(&pantalla), Arc::clone(&samples), punto) {
            Ok(o) => Some(o),
            Err(e) => {
                log(format!("no pude abrir el overlay ({e:#}); sigo sin él"));
                None
            }
        };
        let (final_tx, final_rx) = channel();
        let (res_tx, resultado) = channel();
        let cancelar = Arc::new(AtomicBool::new(false));
        let corte = Arc::clone(&cancelar);
        let hilo = std::thread::Builder::new()
            .name("scrawl-handy".into())
            .spawn(move || {
                let r = trabajar(&ajustes, &ruta, &samples, &pantalla, &final_rx, &corte);
                if let Err(e) = &r {
                    log(format!("falló: {e:#}"));
                }
                let _ = res_tx.send(r);
            })
            .context("no pude lanzar el hilo de Handy")?;
        Ok(Self {
            final_tx: Some(final_tx),
            resultado,
            hilo: Some(hilo),
            overlay,
            cancelar,
        })
    }

    /// Esconde el overlay (al cortar la grabación).
    pub fn esconder(&mut self) {
        self.overlay.take();
    }

    /// Le da el audio final (todas las muestras, como quedaron en el WAV) y espera la
    /// transcripción.
    pub fn terminar(mut self, muestras: Vec<f32>) -> Result<TranscriptData> {
        self.esconder();
        let tx = self.final_tx.take().ok_or_else(|| anyhow!("ya terminado"))?;
        let espera = espera_final(muestras.len());
        tx.send(muestras)
            .map_err(|_| anyhow!("el hilo de Handy ya no está"))?;
        let r = self
            .resultado
            .recv_timeout(espera)
            .map_err(|_| anyhow!("no terminó en {} s", espera.as_secs()))?;
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
        r
    }
}

impl Drop for Vivo {
    fn drop(&mut self) {
        self.cancelar.store(true, Ordering::Release);
        self.overlay.take();
        // Sin `terminar` (grabación cancelada): el hilo ve el canal cerrado y se va solo.
        self.final_tx.take();
    }
}

/// Comparte el `Vivo` entre copias de una grabación; el primer `take` se lo queda.
#[derive(Clone, Default)]
pub struct Slot(Arc<Mutex<Option<Vivo>>>);

impl std::fmt::Debug for Slot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("handy::Slot")
    }
}

impl Slot {
    pub fn new(v: Option<Vivo>) -> Self {
        Self(Arc::new(Mutex::new(v)))
    }
    pub fn take(&self) -> Option<Vivo> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}

struct Cargado {
    model: Model,
    backend: &'static str,
    idioma: Option<String>,
}

fn cargar(ruta: &std::path::Path, ajustes: &Ajustes, forzar_cpu: bool) -> Result<Cargado> {
    crate::win::speech::init_backends()?;
    let mut errores = Vec::new();
    let intentos: &[(Backend, &str)] = if forzar_cpu || std::env::var_os("SCRAWL_HANDY_CPU").is_some() {
        &[(Backend::Cpu, "cpu")]
    } else {
        &[(Backend::Vulkan, "vulkan"), (Backend::Cpu, "cpu")]
    };
    for (b, nombre) in intentos {
        let t = Instant::now();
        let opts = ModelOptions {
            backend: *b,
            ..Default::default()
        };
        match Model::load_with(ruta, &opts) {
            Ok(model) => {
                let caps = model.capabilities()?;
                let idioma = super::plan_idioma(ajustes, &caps.languages, caps.supports_language_detect);
                log(format!(
                    "modelo {} cargado en {nombre} en {} ms; idioma {:?} (pedido {:?})",
                    ruta.display(),
                    t.elapsed().as_millis(),
                    idioma,
                    ajustes.selected_language
                ));
                if !errores.is_empty() {
                    log(format!("la GPU no dio ({}); va en CPU, más lento", errores.join(" | ")));
                }
                return Ok(Cargado { model, backend: nombre, idioma });
            }
            Err(e) => errores.push(format!("{nombre}: {e:#}")),
        }
    }
    bail!("no pude cargar el modelo: {}", errores.join(" | "))
}

fn opciones(c: &Cargado) -> RunOptions {
    RunOptions {
        timestamps: TimestampKind::Token,
        language: c.idioma.clone(),
        ..Default::default()
    }
}

/// Lo que devuelve el stream al cerrarse.
struct Crudo {
    tokens: Vec<(String, i64, i64)>,
    texto_modelo: String,
    idioma: Option<String>,
}

fn trabajar(
    ajustes: &Ajustes,
    ruta: &std::path::Path,
    samples: &Arc<Mutex<Vec<f32>>>,
    pantalla: &Arc<Mutex<Pantalla>>,
    final_rx: &Receiver<Vec<f32>>,
    cancelar: &AtomicBool,
) -> Result<TranscriptData> {
    let carga = Instant::now();
    let cargado = cargar(ruta, ajustes, false);
    let (crudo, backend, muestras_finales) = match cargado {
        Ok(c) => match en_vivo(carga, &c, samples, pantalla, final_rx, cancelar) {
            Ok((crudo, muestras)) => (crudo, c.backend, muestras),
            Err(Falla::Cancelado) => bail!("grabación cancelada"),
            Err(Falla::Error(e, muestras)) => {
                if c.backend == "cpu" {
                    return Err(e);
                }
                log(format!("falló en GPU ({e:#}); repito todo en CPU"));
                drop(c);
                let muestras = match muestras {
                    Some(m) => m,
                    None => final_rx.recv().map_err(|_| anyhow!("grabación cancelada"))?,
                };
                let cpu = cargar(ruta, ajustes, true)?;
                (de_una(&cpu, &muestras)?, "cpu", muestras)
            }
        },
        Err(e) => return Err(e),
    };
    log(format!(
        "listo ({backend}, {} ms desde que arrancó la grabación)",
        carga.elapsed().as_millis()
    ));
    Ok(armar(ajustes, crudo, muestras_finales.len()))
}

enum Falla {
    Cancelado,
    /// El error y, si ya llegaron, las muestras finales.
    Error(anyhow::Error, Option<Vec<f32>>),
}

fn en_vivo(
    inicio: Instant,
    c: &Cargado,
    samples: &Arc<Mutex<Vec<f32>>>,
    pantalla: &Arc<Mutex<Pantalla>>,
    final_rx: &Receiver<Vec<f32>>,
    cancelar: &AtomicBool,
) -> std::result::Result<(Crudo, Vec<f32>), Falla> {
    let err = |e: anyhow::Error| Falla::Error(e, None);
    let mut session = c.model.session().map_err(|e| err(e.into()))?;
    let run = opciones(c);
    let mut stream = session
        .stream(&run, &StreamOptions::default())
        .map_err(|e| err(e.into()))?;
    pantalla.lock().unwrap_or_else(std::sync::PoisonError::into_inner).listo = true;
    let mut fed = 0_usize;
    let mut buf = Vec::with_capacity(CUADRO * 64);
    let mut ultimo = String::new();
    // SCRAWL_HANDY_TRAZA=1: anota cada cambio del texto en vivo (para medir la demora).
    let traza = std::env::var_os("SCRAWL_HANDY_TRAZA").is_some();
    loop {
        if cancelar.load(Ordering::Acquire) {
            return Err(Falla::Cancelado);
        }
        match final_rx.try_recv() {
            Ok(muestras) => {
                // Lo que falta, del WAV final (incluye el último cuadro incompleto).
                let r: Result<()> = (|| {
                    for chunk in muestras[fed.min(muestras.len())..].chunks(CUADRO) {
                        stream.feed(chunk)?;
                    }
                    stream.finalize()?;
                    Ok(())
                })();
                if let Err(e) = r {
                    return Err(Falla::Error(e, Some(muestras)));
                }
                let snap = stream.snapshot();
                let texto_modelo = stream.text().full;
                let crudo = Crudo {
                    tokens: snap.tokens.into_iter().map(|t| (t.text, t.t0_ms, t.t1_ms)).collect(),
                    texto_modelo,
                    idioma: snap.language,
                };
                return Ok((crudo, muestras));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return Err(Falla::Cancelado),
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        buf.clear();
        {
            let s = samples.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if s.len() >= fed + CUADRO {
                // De a ~1 s por vuelta como mucho: si quedó atrasado (al cargar el modelo), el
                // texto se va actualizando mientras se pone al día en vez de aparecer de golpe.
                let hasta = fed + ((s.len() - fed) / CUADRO).min(32) * CUADRO;
                buf.extend(s[fed..hasta].iter().copied().map(cuantizar));
            }
        }
        if buf.is_empty() {
            std::thread::sleep(Duration::from_millis(15));
            continue;
        }
        for chunk in buf.chunks(CUADRO) {
            if let Err(e) = stream.feed(chunk) {
                return Err(err(e.into()));
            }
            fed += CUADRO;
        }
        let t = stream.text().display();
        if t != ultimo {
            let mut p = pantalla.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            p.texto = t.trim().to_string();
            p.oido_ms = (fed / MUESTRAS_POR_MS) as u64;
            if traza {
                log(format!(
                    "vivo t={} ms oído={} ms: {}",
                    inicio.elapsed().as_millis(),
                    p.oido_ms,
                    p.texto
                ));
            }
            ultimo = t;
        }
    }
}

/// Respaldo en CPU: el mismo stream de a 512, de una vez sobre todo el audio.
fn de_una(c: &Cargado, muestras: &[f32]) -> Result<Crudo> {
    let mut session = c.model.session()?;
    let run = opciones(c);
    let mut stream = session.stream(&run, &StreamOptions::default())?;
    for chunk in muestras.chunks(CUADRO) {
        stream.feed(chunk)?;
    }
    stream.finalize()?;
    let snap = stream.snapshot();
    Ok(Crudo {
        texto_modelo: stream.text().full,
        tokens: snap.tokens.into_iter().map(|t| (t.text, t.t0_ms, t.t1_ms)).collect(),
        idioma: snap.language,
    })
}

/// Palabras -> arreglo de Handy -> calibración -> transcript del bundle.
fn armar(ajustes: &Ajustes, crudo: Crudo, n_muestras: usize) -> TranscriptData {
    let dur_ms = (n_muestras / MUESTRAS_POR_MS) as i64;
    let crudas = texto::palabras_de_tokens(crudo.tokens.iter().map(|(t, a, b)| (t.as_str(), *a, *b)));
    let unidas = crudas.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    if norm(&unidas) != norm(&crudo.texto_modelo) {
        log(format!(
            "aviso: las palabras armadas no coinciden con el texto del modelo ({} vs {} car.)",
            unidas.len(),
            crudo.texto_modelo.len()
        ));
    }
    let salida = ajustes_idioma_salida(ajustes, crudo.idioma.as_deref());
    let a = texto::Ajustes {
        custom_words: &ajustes.custom_words,
        threshold: ajustes.word_correction_threshold,
        filler_enabled: ajustes.filler_word_removal_enabled,
        custom_fillers: ajustes.custom_filler_words.as_deref(),
    };
    let (words, text, cambios) = texto::post_procesar(crudas, &a, salida.as_deref());
    for c in &cambios {
        log(format!("palabra propia: «{}» -> «{}» ({:.3})", c.antes, c.despues, c.puntaje));
    }
    let words: Vec<WordTiming> = words
        .iter()
        .map(|w| {
            let t0 = (w.t0 + CORRIMIENTO_MS).clamp(0, dur_ms);
            let t1 = (w.t1 + CORRIMIENTO_MS).clamp(0, dur_ms).max(t0 + 40);
            WordTiming {
                t0: t0 as u64,
                t1: t1 as u64,
                text: w.text.clone(),
            }
        })
        .collect();
    let stem = super::ruta_modelo(&ajustes.selected_model)
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| ajustes.selected_model.clone());
    let mut t = TranscriptData {
        source: format!("handy:{stem}"),
        model: Some(ajustes.selected_model.clone()),
        text: text.clone(),
        segments: frases(&words),
        words,
        estimated: false,
        missing: None,
    };
    if t.words.is_empty() && !text.is_empty() {
        let (segments, words) = crate::hex::spread_words(&text, 0, dur_ms as u64);
        t.segments = segments;
        t.words = words;
        t.estimated = true;
    }
    t
}

/// El idioma de salida para las muletillas (`OutputLanguageEvidence` de Handy): el que se le pidió
/// al modelo, o el que detectó.
fn ajustes_idioma_salida(ajustes: &Ajustes, detectado: Option<&str>) -> Option<String> {
    if ajustes.selected_language != "auto" {
        // Con Nemotron «es» -> «es-US»; para las muletillas solo importa la base.
        return Some(ajustes.selected_language.clone());
    }
    detectado.map(String::from)
}

/// Frases para `segments`: corte en pausa de 800 ms, en 12 palabras o en . ? ! (como voz-local).
fn frases(words: &[WordTiming]) -> Vec<TranscriptSegment> {
    let mut out = Vec::new();
    let mut grupo: Vec<&WordTiming> = Vec::new();
    let cerrar = |g: &mut Vec<&WordTiming>, out: &mut Vec<TranscriptSegment>| {
        if let (Some(a), Some(b)) = (g.first(), g.last()) {
            out.push(TranscriptSegment {
                t0: a.t0,
                t1: b.t1,
                text: g.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
            });
        }
        g.clear();
    };
    for w in words {
        if let Some(last) = grupo.last()
            && (w.t0.saturating_sub(last.t1) > 800 || grupo.len() >= 12)
        {
            cerrar(&mut grupo, &mut out);
        }
        grupo.push(w);
        if w.text.ends_with(['.', '?', '!']) {
            cerrar(&mut grupo, &mut out);
        }
    }
    cerrar(&mut grupo, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una grabación de Handy entera por el stream de a 512 (como en vivo), contra lo que guardó
    /// Handy en history.db y contra los tiempos de voz-local. `SCRAWL_HANDY_WAV=<wav>`.
    #[test]
    #[ignore]
    fn wav_de_handy() {
        let wav = std::env::var("SCRAWL_HANDY_WAV").unwrap();
        let bytes = std::fs::read(&wav).unwrap();
        let muestras = crate::audio::decode_wav_16k(&bytes).unwrap();
        let ajustes = crate::handy::leer_ajustes().unwrap();
        let ruta = crate::handy::ruta_modelo(&ajustes.selected_model).unwrap();
        let c = cargar(&ruta, &ajustes, false).unwrap();
        let t = Instant::now();
        let crudo = de_una(&c, &muestras).unwrap();
        eprintln!("stream: {} ms para {} s", t.elapsed().as_millis(), muestras.len() / 16000);
        let tr = armar(&ajustes, crudo, muestras.len());
        println!("{}", serde_json::to_string(&tr).unwrap());
    }
}
