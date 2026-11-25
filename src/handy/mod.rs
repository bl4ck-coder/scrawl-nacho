//! El modelo de Handy adentro de Scrawl (versión de Nacho).
//!
//! - `ajustes`: lee `%APPDATA%\com.pais.handy\settings_store.json` en cada grabación (modelo,
//!   idioma, palabras propias, muletillas), como `voz-local/handy_port.py`.
//! - `texto`: lo que Handy le hace al texto (port de su `text.rs`, con tiempos por palabra).
//! - `vivo`: transcribe mientras se graba, del mismo buffer de micrófono que guarda Scrawl.
//! - `overlay`: el cartel de arriba con el texto en vivo, fuera de las capturas.

pub mod overlay;
pub mod texto;
pub mod vivo;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// Commit de Handy portado (cjpais/Handy, Handy 0.10.1).
#[allow(dead_code)]
pub const HANDY_COMMIT: &str = "4807c21a7bb9a3bf2d52578a9b541e165b6bc8b9";

/// Corrimiento de los tiempos del modelo (mediana medida en voz-local, `calibracion.json`):
/// el cuadro en que el RNN-T emite una palabra llega ~238 ms después de que empieza a sonar.
pub const CORRIMIENTO_MS: i64 = -238;

#[derive(Clone, Debug)]
pub struct Ajustes {
    pub selected_model: String,
    pub selected_language: String,
    pub spoken_languages: Vec<String>,
    pub custom_words: Vec<String>,
    pub word_correction_threshold: f64,
    pub filler_word_removal_enabled: bool,
    pub custom_filler_words: Option<Vec<String>>,
}

/// Handy está apagado por defecto (Nacho, 25/11: el texto final es de Whisper). `SCRAWL_HANDY=1`
/// lo prende: texto en vivo en el overlay y su transcripción como respaldo. Apagado, no se lee
/// su configuración ni se carga su modelo.
pub fn prendido() -> bool {
    std::env::var("SCRAWL_HANDY").is_ok_and(|v| matches!(v.trim(), "1" | "si" | "sí" | "true"))
}

pub fn settings_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SCRAWL_HANDY_SETTINGS") {
        return Some(PathBuf::from(p));
    }
    Some(dirs::config_dir()?.join("com.pais.handy").join("settings_store.json"))
}

/// settings.rs de Handy: los defaults de los campos que se usan.
pub fn leer_ajustes() -> Result<Ajustes> {
    let path = settings_path().context("sin carpeta de configuración")?;
    let raw = std::fs::read_to_string(&path)
        .with_context(|| format!("no pude leer {}", path.display()))?;
    let d: Value = serde_json::from_str(&raw)?;
    let s = d.get("settings").unwrap_or(&d);
    let strs = |k: &str| -> Option<Vec<String>> {
        s.get(k)?
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
    };
    let Some(model) = s.get("selected_model").and_then(Value::as_str) else {
        bail!("settings_store.json no tiene selected_model");
    };
    Ok(Ajustes {
        selected_model: model.to_string(),
        selected_language: s
            .get("selected_language")
            .and_then(Value::as_str)
            .unwrap_or("auto")
            .to_string(),
        spoken_languages: strs("spoken_languages").unwrap_or_default(),
        custom_words: strs("custom_words").unwrap_or_default(),
        word_correction_threshold: s
            .get("word_correction_threshold")
            .and_then(Value::as_f64)
            .unwrap_or(0.18),
        filler_word_removal_enabled: s
            .get("filler_word_removal_enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        custom_filler_words: strs("custom_filler_words"),
    })
}

/// `owner/repo/archivo.gguf` -> el archivo en la caché de Hugging Face que usa Handy.
pub fn ruta_modelo(selected_model: &str) -> Result<PathBuf> {
    if Path::new(selected_model).is_file() {
        return Ok(PathBuf::from(selected_model));
    }
    let partes: Vec<&str> = selected_model.split('/').collect();
    if partes.len() < 3 {
        bail!("selected_model raro: {selected_model}");
    }
    let repo = format!("models--{}--{}", partes[0], partes[1]);
    let archivo = partes[2..].join("/");
    let hub = match std::env::var_os("HF_HUB_CACHE") {
        Some(p) => PathBuf::from(p),
        None => dirs::home_dir()
            .context("sin carpeta de usuario")?
            .join(".cache/huggingface/hub"),
    };
    let snaps = hub.join(repo).join("snapshots");
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for e in std::fs::read_dir(&snaps)
        .with_context(|| format!("no está el modelo de Handy en {}", snaps.display()))?
        .flatten()
    {
        let p = e.path().join(&archivo);
        if let Ok(m) = std::fs::metadata(&p) {
            let t = m.modified().unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(b, _)| t > *b) {
                best = Some((t, p));
            }
        }
    }
    best.map(|(_, p)| p)
        .with_context(|| format!("no encuentro {archivo} en {}", snaps.display()))
}

// ---- idioma: managers/model.rs:77/83/289 y language_detection/policy.rs:150 ----

fn base_language(lang: &str) -> &str {
    lang.split(['-', '_']).next().unwrap_or(lang)
}

fn canonical(lang: &str) -> &str {
    match base_language(lang) {
        "no" => "nb",
        "tl" => "fil",
        "iw" => "he",
        "jw" => "jv",
        b => b,
    }
}

fn supported_code<'a>(lang: &str, supported: &'a [String]) -> Option<&'a str> {
    supported
        .iter()
        .find(|c| base_language(c) == base_language(lang))
        .or_else(|| supported.iter().find(|c| canonical(c) == canonical(lang)))
        .map(String::as_str)
}

/// Qué idioma se le pasa al modelo (`None` = que detecte solo). Igual que `plan_idioma` de
/// voz-local: «es» con Nemotron -> «es-US».
pub fn plan_idioma(a: &Ajustes, idiomas: &[String], detecta: bool) -> Option<String> {
    let intent = a.selected_language.as_str();
    if idiomas.is_empty() {
        return (intent != "auto").then(|| intent.to_string());
    }
    if intent != "auto"
        && let Some(c) = supported_code(intent, idiomas)
    {
        return Some(c.to_string());
    }
    if detecta {
        return None;
    }
    if let Some(c) = a.spoken_languages.iter().find_map(|p| supported_code(p, idiomas)) {
        return Some(c.to_string());
    }
    idiomas
        .iter()
        .find(|c| base_language(c) == "en")
        .or(idiomas.first())
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idioma_como_handy() {
        let a = Ajustes {
            selected_model: String::new(),
            selected_language: "es".into(),
            spoken_languages: vec!["es".into(), "en".into()],
            custom_words: vec![],
            word_correction_threshold: 0.18,
            filler_word_removal_enabled: true,
            custom_filler_words: None,
        };
        let idiomas: Vec<String> = ["en-US", "es-US", "fr-FR"].iter().map(|s| s.to_string()).collect();
        assert_eq!(plan_idioma(&a, &idiomas, true).as_deref(), Some("es-US"));
        let auto = Ajustes { selected_language: "auto".into(), ..a };
        assert_eq!(plan_idioma(&auto, &idiomas, true), None);
        assert_eq!(plan_idioma(&auto, &idiomas, false).as_deref(), Some("es-US"));
    }

    /// Con la PC de Nacho: lee su settings real y encuentra el modelo de Handy.
    #[test]
    #[ignore]
    fn ajustes_reales() {
        let a = leer_ajustes().unwrap();
        let p = ruta_modelo(&a.selected_model).unwrap();
        assert!(p.is_file());
        eprintln!("{a:?} -> {}", p.display());
    }
}
