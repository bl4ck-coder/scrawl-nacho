//! El cartel de arriba con el texto en vivo, copiado del overlay «live» de Handy
//! (`src/overlay/RecordingOverlay.{tsx,css}` y `src-tauri/src/overlay.rs` @ 4807c21).
//!
//! Ventana Win32 propia en capas (`UpdateLayeredWindow`, píxeles premultiplicados), dibujada a
//! mano con ab_glyph a ~30 cuadros por segundo en su propio hilo:
//! - arriba y centrada en el monitor que se graba, debajo de la píldora de Scrawl (Handy: 4 px);
//! - ventana de 400×120 (OVERLAY_STREAM_*), tarjeta de 392 px abierta, radio 16, borde de 1 px;
//! - fila de control de 40 px: punto rosa que late, 9 barras de nivel, reloj; debajo el texto en
//!   itálica de 15 px, interlineado 1,35, hasta 64 px de alto, con lo viejo desvaneciéndose arriba;
//! - colores del tema de Handy (claro u oscuro según Windows, como `theme: system`);
//! - siempre encima, no toma el foco, deja pasar los clics (WS_EX_TRANSPARENT) y queda FUERA de
//!   cualquier captura (`SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`).
//! - Diferencia: sin la ✕ de cancelar, porque la ventana deja pasar los clics (se cancela desde
//!   Scrawl, como siempre).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use anyhow::{Context, Result, anyhow};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    GetMonitorInfoW, HBITMAP, HGDIOBJ, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
    ReleaseDC, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, SetWindowDisplayAffinity,
    ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

/// Lo que muestra el cartel; lo escribe el hilo de transcripción.
#[derive(Clone, Debug, Default)]
pub struct Pantalla {
    /// `committed + tentative` del stream (StreamText::display), como Handy.
    pub texto: String,
    /// Hasta qué ms de audio llegó el modelo.
    pub oido_ms: u64,
    /// El modelo ya está cargado y escuchando.
    pub listo: bool,
}

pub struct Overlay {
    parar: Arc<AtomicBool>,
    hilo: Option<JoinHandle<()>>,
}

impl Overlay {
    /// `punto`: un punto del monitor que se graba (píxeles globales); sin punto, el principal.
    pub fn abrir(
        pantalla: Arc<Mutex<Pantalla>>,
        samples: Arc<Mutex<Vec<f32>>>,
        punto: Option<(i32, i32)>,
    ) -> Result<Self> {
        if std::env::var_os("SCRAWL_HANDY_NO_OVERLAY").is_some() {
            return Err(anyhow!("apagado con SCRAWL_HANDY_NO_OVERLAY"));
        }
        let fuentes = Fuentes::cargar()?;
        let parar = Arc::new(AtomicBool::new(false));
        let p = Arc::clone(&parar);
        let (listo_tx, listo_rx) = std::sync::mpsc::channel();
        let hilo = std::thread::Builder::new()
            .name("scrawl-handy-overlay".into())
            .spawn(move || {
                let r = correr(&pantalla, &samples, punto, &p, fuentes, &listo_tx);
                if let Err(e) = r {
                    let _ = listo_tx.send(Err(format!("{e:#}")));
                }
            })?;
        match listo_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(Self { parar, hilo: Some(hilo) }),
            Ok(Err(e)) => Err(anyhow!(e)),
            Err(_) => Err(anyhow!("el overlay no abrió en 3 s")),
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Release);
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
    }
}

struct Fuentes {
    italica: FontVec,
    normal: FontVec,
}

impl Fuentes {
    fn cargar() -> Result<Self> {
        let dir = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "C:\\Windows".into())
            .join("Fonts");
        let leer = |nombres: &[&str]| -> Result<FontVec> {
            for n in nombres {
                if let Ok(b) = std::fs::read(dir.join(n))
                    && let Ok(f) = FontVec::try_from_vec(b)
                {
                    return Ok(f);
                }
            }
            Err(anyhow!("no encuentro ninguna de {nombres:?}"))
        };
        Ok(Self {
            italica: leer(&["segoeuii.ttf", "ariali.ttf", "segoeui.ttf", "arial.ttf"])?,
            normal: leer(&["segoeui.ttf", "arial.ttf"])?,
        })
    }
}

/// Colores de `theme.css` de Handy.
#[derive(Clone, Copy)]
struct Tema {
    fondo: [f32; 3],
    texto: [f32; 3],
    acento: [f32; 3],
}

fn hex(c: u32) -> [f32; 3] {
    [
        ((c >> 16) & 255) as f32 / 255.0,
        ((c >> 8) & 255) as f32 / 255.0,
        (c & 255) as f32 / 255.0,
    ]
}

fn tema() -> Tema {
    let oscuro = !windows_claro();
    if oscuro {
        Tema { fondo: hex(0x2c2b29), texto: hex(0xfbfbfb), acento: hex(0xf28cbb) }
    } else {
        Tema { fondo: hex(0xfbfbfb), texto: hex(0x0f0f0f), acento: hex(0xfaa2ca) }
    }
}

fn windows_claro() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let mut v: u32 = 1;
    let mut n = 4_u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut v).cast()),
            Some(&mut n),
        )
    };
    r.is_err() || v != 0
}

const MID_GRAY: [f32; 3] = [0.502, 0.502, 0.502];

// Medidas de RecordingOverlay.css, en px CSS.
const VENTANA_W: f32 = 400.0;
const VENTANA_H: f32 = 120.0;
const TARJETA_W: f32 = 392.0;
const FILA_H: f32 = 40.0;
const TEXTO_MAX_H: f32 = 64.0;
const TEXTO_PAD_X: f32 = 14.0;
const TEXTO_PAD_ABAJO: f32 = 12.0;
const LETRA: f32 = 15.0;
const INTERLINEA: f32 = 1.35;
const RADIO_ABIERTA: f32 = 16.0;
const RADIO_CERRADA: f32 = 24.0;
/// Handy lo pone a 4 px del borde, pero ahí está la píldora de grabación de Scrawl (medida: de 35
/// a 77 px en 1920×1080 al 100 %), así que va justo debajo.
const BORDE_ARRIBA: f32 = 84.0;
const BARRAS: usize = 9;
const CARGA_LENTA: Duration = Duration::from_millis(2000);

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn correr(
    pantalla: &Mutex<Pantalla>,
    samples: &Mutex<Vec<f32>>,
    punto: Option<(i32, i32)>,
    parar: &AtomicBool,
    fuentes: Fuentes,
    listo: &std::sync::mpsc::Sender<std::result::Result<(), String>>,
) -> Result<()> {
    // Monitor y escala.
    let pt = punto.map(|(x, y)| POINT { x, y }).unwrap_or_default();
    let mon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(mon, &mut info) }.ok().context("GetMonitorInfoW")?;
    let (mut dx, mut dy) = (96_u32, 96_u32);
    let _ = unsafe { GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
    let s = dx as f32 / 96.0;
    let r = info.rcMonitor;
    let (ww, wh) = ((VENTANA_W * s).round() as i32, (VENTANA_H * s).round() as i32);
    let x = r.left + ((r.right - r.left) - ww) / 2;
    let y = r.top + (BORDE_ARRIBA * s).round() as i32;

    let hinst = unsafe { GetModuleHandleW(None) }?;
    let clase = w!("ScrawlNachoHandyLive");
    let wc = WNDCLASSW {
        style: CS_HREDRAW,
        lpfnWndProc: Some(wndproc),
        hInstance: hinst.into(),
        lpszClassName: clase,
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc) }; // 0 si ya estaba registrada: está bien.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            clase,
            w!("Scrawl · texto en vivo"),
            WS_POPUP,
            x,
            y,
            ww,
            wh,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    }
    .context("CreateWindowExW")?;
    // Fuera de las capturas (video, cuadros y capturas de pantalla de otros programas).
    let excluida = std::env::var_os("SCRAWL_SHOW_OWN_WINDOWS").is_some()
        || unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) }.is_ok();
    crate::capture::scrawl_log(format!(
        "Handy: overlay en vivo {ww}×{wh} en ({x},{y}), escala {s}, excluido de la captura: {excluida}"
    ));
    let mut lienzo = Lienzo::nuevo(ww, wh)?;
    let tema = tema();
    let inicio = Instant::now();
    let mut alto_texto = 0.0_f32; // animado
    let mut abierta = 0.0_f32; // 0 = píldora, 1 = panel (animado)
    let mut visible = 0.0_f32; // fundido de entrada / salida
    let mut niveles = [0.0_f32; BARRAS];
    let mut primero = true;
    let mut saliendo: Option<Instant> = None;
    loop {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if parar.load(Ordering::Acquire) && saliendo.is_none() {
            saliendo = Some(Instant::now());
        }
        if let Some(t) = saliendo
            && t.elapsed() > Duration::from_millis(240)
        {
            break;
        }
        let p = pantalla
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        niveles_de(samples, &mut niveles);
        let cargando = !p.listo && inicio.elapsed() > CARGA_LENTA && p.texto.is_empty();
        let hay_texto = !p.texto.is_empty() || cargando;
        // Transiciones de 460/440 ms con la curva de Handy, aproximadas con un filtro.
        let k = 1.0 - (-0.033 / 0.12_f32).exp();
        abierta += ((hay_texto as u8 as f32) - abierta) * k;
        let objetivo_v = if saliendo.is_some() { 0.0 } else { 1.0 };
        visible += (objetivo_v - visible) * (1.0 - (-0.033 / 0.08_f32).exp());
        lienzo.limpiar();
        let lineas = dibujar(
            &mut lienzo,
            s,
            tema,
            &fuentes,
            &p,
            cargando,
            &niveles,
            inicio.elapsed(),
            abierta,
            &mut alto_texto,
            visible,
        );
        let _ = lineas;
        lienzo.mostrar(hwnd, x, y)?;
        if primero {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            primero = false;
            let _ = listo.send(Ok(()));
        }
        std::thread::sleep(Duration::from_millis(33));
    }
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}

/// 9 barras de nivel: RMS de los últimos ~290 ms en 9 tramos, suavizado como Handy (0,7/0,3).
fn niveles_de(samples: &Mutex<Vec<f32>>, niveles: &mut [f32; BARRAS]) {
    const TRAMO: usize = 512;
    let s = samples.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let n = s.len();
    for (i, nivel) in niveles.iter_mut().enumerate() {
        let fin = n.saturating_sub((BARRAS - 1 - i) * TRAMO);
        let ini = fin.saturating_sub(TRAMO);
        let rms = if fin > ini {
            (s[ini..fin].iter().map(|x| x * x).sum::<f32>() / (fin - ini) as f32).sqrt()
        } else {
            0.0
        };
        // −60 dBFS..−10 dBFS -> 0..1 (una vincha a −50 dB todavía se mueve).
        let db = 20.0 * rms.max(1e-6).log10();
        let objetivo = ((db + 60.0) / 50.0).clamp(0.0, 1.0);
        *nivel = *nivel * 0.7 + objetivo * 0.3;
    }
}

#[allow(clippy::too_many_arguments)]
fn dibujar(
    l: &mut Lienzo,
    s: f32,
    t: Tema,
    f: &Fuentes,
    p: &Pantalla,
    cargando: bool,
    niveles: &[f32; BARRAS],
    pasado: Duration,
    abierta: f32,
    alto_texto: &mut f32,
    visible: f32,
) -> usize {
    let ancho_pildora = 184.0;
    let tw = (ancho_pildora + (TARJETA_W - ancho_pildora) * abierta) * s;
    let radio = (RADIO_CERRADA + (RADIO_ABIERTA - RADIO_CERRADA) * abierta) * s;
    let x0 = (l.w as f32 - tw) / 2.0;
    let y0 = 0.0;
    // Texto: armar líneas con el ancho del panel abierto.
    let ancho_texto = (TARJETA_W - 2.0 * TEXTO_PAD_X) * s;
    let px = LETRA * s;
    let escala = PxScale::from(px);
    let fi = f.italica.as_scaled(escala);
    let (texto, color_texto) = if cargando {
        ("Cargando modelo...".to_string(), mezclar(t.texto, t.fondo, 0.6))
    } else {
        (p.texto.clone(), t.texto)
    };
    let lineas = envolver(&texto, &fi, ancho_texto);
    let alto_linea = px * INTERLINEA;
    let total = lineas.len() as f32 * alto_linea;
    let objetivo = if texto.is_empty() { 0.0 } else { total.min(TEXTO_MAX_H * s) + TEXTO_PAD_ABAJO * s };
    *alto_texto += (objetivo - *alto_texto) * (1.0 - (-0.033 / 0.12_f32).exp());
    let fila = FILA_H * s;
    let th = fila + *alto_texto * abierta;
    let a = visible;
    // Tarjeta: fondo al 98 %, borde mid-gray al 20 %.
    l.rect_redondeado(x0, y0, tw, th, radio, mezclar(t.fondo, MID_GRAY, 0.0), 0.98 * a);
    l.borde_redondeado(x0, y0, tw, th, radio, s, MID_GRAY, 0.2 * a);
    // Fila de control (arriba, column-reverse): punto, barras, reloj.
    let cy = y0 + fila / 2.0;
    let latido = (pasado.as_secs_f32() % 1.9) / 1.9;
    if latido < 0.7 {
        let k = latido / 0.7;
        l.circulo(x0 + 15.0 * s + 3.5 * s, cy, 3.5 * s + 7.0 * s * k, t.acento, 0.2 * (1.0 - k) * a);
    }
    l.circulo(x0 + 15.0 * s + 3.5 * s, cy, 3.5 * s, t.acento, a);
    let ancho_barras = (BARRAS as f32 * 4.0 + (BARRAS as f32 - 1.0) * 3.0) * s;
    let bx = x0 + (tw - ancho_barras) / 2.0;
    for (i, n) in niveles.iter().enumerate() {
        let h = (3.0 + 15.0 * n) * s;
        l.rect_redondeado(bx + i as f32 * 7.0 * s, cy - h / 2.0, 4.0 * s, h, 2.0 * s, t.acento, a);
    }
    if abierta > 0.05 {
        let reloj = format!("{}:{:02}", pasado.as_secs() / 60, pasado.as_secs() % 60);
        let fr = f.normal.as_scaled(PxScale::from(12.0 * s));
        let wr = ancho(&reloj, &fr);
        let base = cy + (fr.ascent() + fr.descent()) / 2.0;
        l.texto(&reloj, &fr, x0 + tw - 15.0 * s - wr, base, MID_GRAY, abierta * a, f32::MIN, f32::MAX);
    }
    // Texto: lo más nuevo abajo; lo viejo se desvanece hacia arriba (18 px) si no entra.
    if abierta > 0.02 && !texto.is_empty() {
        let tope = y0 + fila;
        let fondo_txt = y0 + th - TEXTO_PAD_ABAJO * s;
        let rebalsa = total > TEXTO_MAX_H * s;
        let mut base = if rebalsa { fondo_txt - total } else { tope } + fi.ascent() + (alto_linea - px) / 2.0;
        let x = x0 + TEXTO_PAD_X * s;
        let mut fin_x = x;
        let mut fin_base = base;
        for linea in &lineas {
            let fade = if rebalsa { 18.0 * s } else { 0.0 };
            l.texto_fade(linea, &fi, x, base, color_texto, abierta * a, tope, fondo_txt + 2.0 * s, fade);
            fin_x = x + ancho(linea, &fi);
            fin_base = base;
            base += alto_linea;
        }
        // Cursor que titila (scaret), rosa.
        if !cargando && (pasado.as_millis() % 1050) < 525 {
            let h = px * 1.02;
            l.rect_redondeado(fin_x + s, fin_base - fi.ascent() + 3.0 * s, 2.0 * s, h, s, t.acento, abierta * a);
        }
    }
    lineas.len()
}

fn mezclar(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

fn ancho<F: Font, S: ScaleFont<F>>(t: &str, f: &S) -> f32 {
    let mut w = 0.0;
    let mut prev = None;
    for c in t.chars() {
        let g = f.glyph_id(c);
        if let Some(p) = prev {
            w += f.kern(p, g);
        }
        w += f.h_advance(g);
        prev = Some(g);
    }
    w
}

fn envolver<F: Font, S: ScaleFont<F>>(t: &str, f: &S, max: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut linea = String::new();
    for palabra in t.split_whitespace() {
        let prueba = if linea.is_empty() { palabra.to_string() } else { format!("{linea} {palabra}") };
        if ancho(&prueba, f) > max && !linea.is_empty() {
            out.push(std::mem::take(&mut linea));
            linea = palabra.to_string();
        } else {
            linea = prueba;
        }
    }
    if !linea.is_empty() {
        out.push(linea);
    }
    out
}

/// Píxeles BGRA premultiplicados en una sección DIB, para UpdateLayeredWindow.
struct Lienzo {
    w: i32,
    h: i32,
    dc: windows::Win32::Graphics::Gdi::HDC,
    bmp: HBITMAP,
    viejo: HGDIOBJ,
    px: *mut u8,
}

impl Lienzo {
    fn nuevo(w: i32, h: i32) -> Result<Self> {
        let pantalla = unsafe { GetDC(None) };
        let dc = unsafe { CreateCompatibleDC(Some(pantalla)) };
        unsafe { ReleaseDC(None, pantalla) };
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = unsafe { CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) }?;
        let viejo = unsafe { SelectObject(dc, bmp.into()) };
        Ok(Self { w, h, dc, bmp, viejo, px: bits.cast() })
    }

    fn buf(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.px, (self.w * self.h * 4) as usize) }
    }

    fn limpiar(&mut self) {
        self.buf().fill(0);
    }

    /// Mezcla "over" de un color con cobertura `a` (0..1) en (x, y).
    fn pintar(&mut self, x: i32, y: i32, c: [f32; 3], a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let i = ((y * self.w + x) * 4) as usize;
        let w = self.w;
        let _ = w;
        let b = self.buf();
        let inv = 1.0 - a;
        for (k, ch) in [2_usize, 1, 0].into_iter().enumerate() {
            let v = c[ch] * a * 255.0 + b[i + k] as f32 * inv;
            b[i + k] = v.round().clamp(0.0, 255.0) as u8;
        }
        b[i + 3] = (a * 255.0 + b[i + 3] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    }

    /// Distancia con signo a un rectángulo redondeado (negativa adentro).
    fn sdf(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
        let r = r.min(w / 2.0).min(h / 2.0);
        let qx = (px - (x + w / 2.0)).abs() - (w / 2.0 - r);
        let qy = (py - (y + h / 2.0)).abs() - (h / 2.0 - r);
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    }

    #[allow(clippy::too_many_arguments)]
    fn rect_redondeado(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: [f32; 3], a: f32) {
        for py in (y.floor() as i32 - 1)..=((y + h).ceil() as i32 + 1) {
            for px in (x.floor() as i32 - 1)..=((x + w).ceil() as i32 + 1) {
                let d = Self::sdf(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
                self.pintar(px, py, c, a * (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn borde_redondeado(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, grosor: f32, c: [f32; 3], a: f32) {
        for py in (y.floor() as i32 - 1)..=((y + h).ceil() as i32 + 1) {
            for px in (x.floor() as i32 - 1)..=((x + w).ceil() as i32 + 1) {
                let d = Self::sdf(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r);
                let cob = (0.5 - d).clamp(0.0, 1.0) - (0.5 - (d + grosor)).clamp(0.0, 1.0);
                self.pintar(px, py, c, a * cob);
            }
        }
    }

    fn circulo(&mut self, cx: f32, cy: f32, r: f32, c: [f32; 3], a: f32) {
        self.rect_redondeado(cx - r, cy - r, 2.0 * r, 2.0 * r, r, c, a);
    }

    #[allow(clippy::too_many_arguments)]
    fn texto<F: Font, S: ScaleFont<F>>(
        &mut self,
        t: &str,
        f: &S,
        x: f32,
        base: f32,
        c: [f32; 3],
        a: f32,
        tope: f32,
        piso: f32,
    ) {
        self.texto_fade(t, f, x, base, c, a, tope, piso, 0.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn texto_fade<F: Font, S: ScaleFont<F>>(
        &mut self,
        t: &str,
        f: &S,
        x: f32,
        base: f32,
        c: [f32; 3],
        a: f32,
        tope: f32,
        piso: f32,
        fade: f32,
    ) {
        let mut cx = x;
        let mut prev = None;
        for ch in t.chars() {
            let id = f.glyph_id(ch);
            if let Some(p) = prev {
                cx += f.kern(p, id);
            }
            let g = id.with_scale_and_position(f.scale(), ab_glyph::point(cx, base));
            cx += f.h_advance(id);
            prev = Some(id);
            if let Some(o) = f.outline_glyph(g) {
                let bb = o.px_bounds();
                let mut pts = Vec::new();
                o.draw(|gx, gy, cob| pts.push((gx, gy, cob)));
                for (gx, gy, cob) in pts {
                    let px = bb.min.x as i32 + gx as i32;
                    let py = bb.min.y as i32 + gy as i32;
                    let fy = py as f32 + 0.5;
                    if fy < tope || fy > piso {
                        continue;
                    }
                    let m = if fade > 0.0 { ((fy - tope) / fade).clamp(0.0, 1.0) } else { 1.0 };
                    self.pintar(px, py, c, a * cob * m);
                }
            }
        }
    }

    fn mostrar(&mut self, hwnd: HWND, x: i32, y: i32) -> Result<()> {
        let pos = POINT { x, y };
        let tam = SIZE { cx: self.w, cy: self.h };
        let origen = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pos),
                Some(&tam),
                Some(self.dc),
                Some(&origen),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
        .context("UpdateLayeredWindow")
    }
}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.viejo);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[allow(dead_code)]
fn _rect(_: RECT) {}
