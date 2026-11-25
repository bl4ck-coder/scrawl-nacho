//! Scrawl de Nacho: Whisper adentro. Al cortar la grabación, el WAV pasa por faster-whisper
//! large-v3-turbo (español, el vocabulario del vigía, GPU 1050 Ti si hay lugar y si no CPU),
//! corriendo `whisper/transcribir.py` con el python del venv del vigía
//! (`%LOCALAPPDATA%\voz-scrawl\venv`). Así la captura sale con `source:
//! "whisper:large-v3-turbo"` y el vigía la saltea.
//!
//! Por qué un programa aparte y no whisper.cpp adentro: medido sobre el oro, whisper.cpp
//! (release oficial b5907, mismo modelo y vocabulario) dio 3,5 % de errores y faster-whisper
//! 0,9 % (INFORME.md). transcribe.cpp tampoco sirve: no carga ggufs de Whisper con tiempos por
//! palabra («unsupported timestamp granularity»).
//!
//! Si falla, no está o tarda más que el tope, devuelve `None` y Scrawl transcribe con su motor
//! propio (Parakeet con todo el audio): la captura nunca se pierde.
//!
//! Variables: `SCRAWL_WHISPER=0` lo apaga; `SCRAWL_WHISPER_PY` y `SCRAWL_WHISPER_SCRIPT` cambian
//! el python y el script; `SCRAWL_WHISPER_TOPE_S` cambia el tope.

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::model::TranscriptData;

pub const FUENTE: &str = "whisper:large-v3-turbo";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn prendido() -> bool {
    !std::env::var("SCRAWL_WHISPER").is_ok_and(|v| matches!(v.trim(), "0" | "no" | "false"))
}

fn python() -> PathBuf {
    std::env::var_os("SCRAWL_WHISPER_PY")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(r"voz-scrawl\venv\Scripts\python.exe")
        })
}

/// `whisper\transcribir.py` al lado del exe (instalado) o en el repo (al compilar y probar).
fn script() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SCRAWL_WHISPER_SCRIPT") {
        return Some(PathBuf::from(p));
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .take(4)
        .map(|dir| dir.join(r"whisper\transcribir.py"))
        .find(|p| p.is_file())
}

/// El tope: 45 s para cargar el modelo más 0,9 s por segundo de audio (CPU mide ~0,55 s por
/// segundo; GPU ~0,07), hasta 15 min.
pub fn tope(audio_ms: u64) -> Duration {
    if let Some(s) = std::env::var("SCRAWL_WHISPER_TOPE_S")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        return Duration::from_secs(s);
    }
    Duration::from_millis(45_000 + audio_ms * 9 / 10).min(Duration::from_secs(900))
}

/// Whisper sobre `wav`, o `None` (anotado en el log) para que Scrawl use su motor propio.
pub fn transcribir(wav: &Path, audio_ms: u64) -> Option<TranscriptData> {
    if !prendido() {
        return None;
    }
    let started = Instant::now();
    match correr(wav, tope(audio_ms)) {
        Ok((transcript, meta)) => {
            crate::capture::scrawl_log(format!(
                "Whisper: {} palabras, {} ms de audio en {} ms ({})",
                transcript.words.len(),
                audio_ms,
                started.elapsed().as_millis(),
                meta.trim()
            ));
            Some(transcript)
        }
        Err(error) => {
            crate::capture::scrawl_log(format!(
                "Whisper: no anduvo ({error:#}) en {} ms; transcribe el motor de Scrawl",
                started.elapsed().as_millis()
            ));
            None
        }
    }
}

fn correr(wav: &Path, tope: Duration) -> Result<(TranscriptData, String)> {
    let py = python();
    if !py.is_file() {
        bail!("no está {}", py.display());
    }
    let script = script().context("no encuentro whisper\\transcribir.py")?;
    let mut child = Command::new(&py)
        .arg(&script)
        .arg(wav)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .with_context(|| format!("no pude correr {}", py.display()))?;
    // Leer los dos caños en hilos: si se llenan, el programa se traba.
    let mut out = child.stdout.take().context("sin stdout")?;
    let mut err = child.stderr.take().context("sin stderr")?;
    let lee_out = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out.read_to_end(&mut v);
        v
    });
    let lee_err = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = err.read_to_end(&mut v);
        v
    });
    let fin = Instant::now() + tope;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= fin {
            let _ = child.kill();
            let _ = child.wait();
            bail!("pasó el tope de {} s", tope.as_secs());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stdout = lee_out.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&lee_err.join().unwrap_or_default()).into_owned();
    let ultima = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").to_owned();
    if !status.success() {
        bail!("salió con {status}: {}", ultima.chars().take(300).collect::<String>());
    }
    let transcript = leer(&stdout)?;
    Ok((transcript, ultima))
}

/// El JSON de `transcribir.py`: un `TranscriptData` con la fuente de Whisper.
pub fn leer(stdout: &[u8]) -> Result<TranscriptData> {
    let mut t: TranscriptData =
        serde_json::from_slice(stdout).context("la salida no es un transcript")?;
    if t.source != FUENTE {
        bail!("fuente inesperada «{}»", t.source);
    }
    t.estimated = false;
    t.missing = None;
    for w in &mut t.words {
        w.t1 = w.t1.max(w.t0);
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_la_salida_de_transcribir_py() {
        let s = br#"{"source": "whisper:large-v3-turbo", "model": "large-v3-turbo", "text": "Esta no me gusta.",
            "segments": [{"t0": 8820, "t1": 9900, "text": "Esta no me gusta."}],
            "words": [{"t0": 8820, "t1": 9100, "text": "Esta"}, {"t0": 9200, "t1": 9150, "text": "no"}]}"#;
        let t = leer(s).unwrap();
        assert_eq!(t.source, FUENTE);
        assert_eq!(t.words.len(), 2);
        assert_eq!(t.words[1].t1, 9200, "t1 nunca antes de t0");
        assert!(!t.estimated);
    }

    #[test]
    fn otra_fuente_o_basura_no_pasan() {
        assert!(leer(br#"{"source": "parakeet:x", "text": "", "segments": []}"#).is_err());
        assert!(leer(b"Traceback (most recent call last)").is_err());
    }

    #[test]
    fn el_tope_crece_con_el_audio_y_tiene_techo() {
        assert_eq!(tope(15_000), Duration::from_millis(58_500));
        assert_eq!(tope(180_000), Duration::from_millis(207_000));
        assert_eq!(tope(3_600_000), Duration::from_secs(900));
    }

    /// Con la PC de Nacho: corre Whisper de verdad. `SCRAWL_WHISPER_WAV=<wav>`.
    #[test]
    #[ignore]
    fn whisper_real() {
        let wav = std::env::var("SCRAWL_WHISPER_WAV").unwrap();
        let (t, meta) = correr(Path::new(&wav), Duration::from_secs(600)).unwrap();
        eprintln!("{meta}\n{}", t.text);
        assert!(!t.words.is_empty());
    }
}
