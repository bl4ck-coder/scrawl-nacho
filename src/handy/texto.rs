//! Lo que Handy le hace al texto, palabra por palabra y con tiempos.
//!
//! Port de `src-tauri/src/audio_toolkit/text.rs` y `managers/transcription.rs:1688-1748` de
//! cjpais/Handy @ 4807c21a7bb9a3bf2d52578a9b541e165b6bc8b9 (Handy 0.10.1, MIT; ver
//! `third_party/handy/`). Es el mismo port que `voz-local/handy_port.py`, que ya se midió contra
//! Handy (224/225 palabras iguales). Diferencia con Handy: Handy trabaja sobre un string; acá se
//! trabaja sobre palabras con t0/t1 y el texto final se arma uniéndolas. Las pruebas (abajo)
//! comparan contra el `text.rs` original de Handy, copiado tal cual en `third_party/handy/text.rs`.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palabra {
    pub text: String,
    pub t0: i64,
    pub t1: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cambio {
    pub antes: String,
    pub despues: String,
    pub puntaje: f64,
}

// ---------------- palabras propias (text.rs:10-266) ----------------

fn build_match_key(w: &str) -> String {
    // text.rs:18
    w.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_supported_fuzzy_key(k: &str) -> bool {
    // text.rs:58
    !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric())
}

fn supports_soundex(k: &str) -> bool {
    // text.rs:62
    !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic())
}

/// strsim 0.11 `levenshtein`, por caracteres.
fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            cur[j + 1] = (prev[j + 1] + 1)
                .min(cur[j] + 1)
                .min(prev[j] + usize::from(x != *y));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// natural 0.5.0 `phonetics::soundex` (sin pasar a minúsculas, igual que el crate).
fn soundex_code(word: &str) -> [char; 4] {
    let dig = |c: char| match c {
        'b' | 'f' | 'p' | 'v' => '1',
        'c' | 'g' | 'j' | 'k' | 'q' | 's' | 'x' | 'z' => '2',
        'd' | 't' => '3',
        'l' => '4',
        'm' | 'n' => '5',
        'r' => '6',
        'h' | 'w' => '9',
        _ => '0',
    };
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return ['0'; 4];
    };
    let enc: Vec<char> = std::iter::once(first).chain(chars.map(dig)).collect();
    let no_hw: Vec<char> = enc.into_iter().filter(|c| *c != '9').collect();
    let mut ded: Vec<char> = Vec::new();
    for (i, c) in no_hw.iter().enumerate() {
        if i == 0 || *c != no_hw[i - 1] {
            ded.push(*c);
        }
    }
    let out: Vec<char> = ded.into_iter().filter(|c| *c != '0').collect();
    let mut code = ['0'; 4];
    for (i, c) in out.into_iter().take(4).enumerate() {
        code[i] = c;
    }
    code
}

fn soundex(a: &str, b: &str) -> bool {
    soundex_code(a) == soundex_code(b)
}

fn custom_keys(custom_words: &[String]) -> Vec<(usize, String)> {
    // text.rs:30
    let mut keys = Vec::new();
    for (i, w) in custom_words.iter().enumerate() {
        let k = build_match_key(w);
        if is_supported_fuzzy_key(&k) {
            keys.push((i, k.clone()));
        }
        if w.contains('&') {
            let k2 = build_match_key(&w.replace('&', " and "));
            if is_supported_fuzzy_key(&k2) && k2 != k {
                keys.push((i, k2));
            }
        }
    }
    keys
}

fn find_best_match<'a>(
    candidate: &str,
    custom_words: &'a [String],
    keys: &[(usize, String)],
    threshold: f64,
) -> Option<(&'a str, f64)> {
    // text.rs:79
    if !is_supported_fuzzy_key(candidate) || candidate.chars().count() > 50 {
        return None;
    }
    let mut best: Option<(&str, f64)> = None;
    let cl = candidate.chars().count();
    for (idx, key) in keys {
        let kl = key.chars().count();
        let max_len = cl.max(kl);
        if (cl as f64 - kl as f64).abs() > (max_len as f64 * 0.25).max(2.0) {
            continue;
        }
        let mut score = if max_len == 0 {
            1.0
        } else {
            levenshtein(candidate, key) as f64 / max_len as f64
        };
        if supports_soundex(candidate) && supports_soundex(key) && soundex(candidate, key) {
            score *= 0.3;
        }
        if score < threshold && best.is_none_or(|(_, b)| score < b) {
            best = Some((custom_words[*idx].as_str(), score));
        }
    }
    best
}

/// text.rs:238. Devuelve (prefijo, sufijo) de puntuación.
fn extract_punctuation(word: &str) -> (&str, &str) {
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    let i = chars
        .iter()
        .find(|(_, c)| c.is_alphanumeric())
        .map(|(b, _)| *b)
        .unwrap_or(word.len());
    let j = chars
        .iter()
        .rev()
        .find(|(_, c)| c.is_alphanumeric())
        .map(|(b, c)| b + c.len_utf8())
        .unwrap_or(0);
    let suffix = if j < word.len() { &word[j..] } else { "" };
    (&word[..i], suffix)
}

fn preserve_case_pattern(original: &str, replacement: &str) -> String {
    // text.rs:223
    if original.chars().all(char::is_uppercase) {
        return replacement.to_uppercase();
    }
    if original.chars().next().is_some_and(char::is_uppercase) {
        let mut c = replacement.chars();
        return match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => String::new(),
        };
    }
    replacement.to_string()
}

/// text.rs:151. Une n-gramas (hasta 3): la palabra nueva toma el t0 de la primera y el t1 de la
/// última (así «a Surge» -> «AIZURG» empieza donde empezó «a»).
pub fn apply_custom_words(
    words: &[Palabra],
    custom_words: &[String],
    threshold: f64,
) -> (Vec<Palabra>, Vec<Cambio>) {
    if custom_words.is_empty() {
        return (words.to_vec(), Vec::new());
    }
    let keys = custom_keys(custom_words);
    let mut out = Vec::new();
    let mut cambios = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut best: Option<(usize, &str, f64)> = None;
        for n in [3_usize, 2, 1] {
            // text.rs:174
            if i + n > words.len() {
                continue;
            }
            let ng = &words[i..i + n];
            if ng[..n - 1]
                .iter()
                .any(|w| !extract_punctuation(&w.text).1.is_empty())
            {
                continue; // text.rs:182
            }
            let cand: String = ng.iter().map(|w| build_match_key(&w.text)).collect();
            if let Some((rep, score)) = find_best_match(&cand, custom_words, &keys, threshold)
                && best.is_none_or(|(_, _, b)| score < b)
            {
                best = Some((n, rep, score));
            }
        }
        if let Some((n, rep, score)) = best {
            let ng = &words[i..i + n];
            let (pre, _) = extract_punctuation(&ng[0].text);
            let (_, suf) = extract_punctuation(&ng[n - 1].text);
            let nueva = Palabra {
                text: format!("{pre}{}{suf}", preserve_case_pattern(&ng[0].text, rep)),
                t0: ng[0].t0,
                t1: ng[n - 1].t1,
            };
            cambios.push(Cambio {
                antes: ng.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
                despues: nueva.text.clone(),
                puntaje: score,
            });
            out.push(nueva);
            i += n;
        } else {
            out.push(words[i].clone());
            i += 1;
        }
    }
    (out, cambios)
}

// ---------------- muletillas y limpieza (text.rs:308-480) ----------------

const UNIVERSAL_FILLER_WORDS: &[&str] = &[
    "uh", "uhm", "umm", "uhh", "uhhh", "ehh", "ehm", "ahm", "hmm", "hm", "mmm", "хм", "ммм",
];

fn base_language(lang: &str) -> &str {
    lang.split(['-', '_']).next().unwrap_or(lang)
}

fn gated_filler_words(lang: &str) -> &'static [&'static str] {
    match base_language(lang) {
        "en" => &["um", "ah", "eh"],
        "de" => &["äh", "ähm"],
        "fr" => &["euh"],
        _ => &[],
    }
}

pub fn lista_muletillas(
    enabled: bool,
    custom: Option<&[String]>,
    idioma_salida: Option<&str>,
) -> Vec<String> {
    if !enabled {
        return Vec::new();
    }
    if let Some(custom) = custom {
        return custom.to_vec();
    }
    let mut v: Vec<String> = UNIVERSAL_FILLER_WORDS.iter().map(|s| s.to_string()).collect();
    if let Some(lang) = idioma_salida {
        v.extend(gated_filler_words(lang).iter().map(|s| s.to_string()));
    }
    v
}

fn filler_re(w: &str) -> Regex {
    // text.rs:443/452
    Regex::new(&format!(r"(?i)\b{}\b[,.]?", regex::escape(w))).expect("regex de muletilla")
}

fn opens_sentence(kept: &str) -> bool {
    // text.rs:369
    kept.trim_end()
        .chars()
        .last()
        .is_none_or(|c| matches!(c, '.' | '!' | '?' | '…'))
}

fn upper_first_alnum(s: &str) -> Option<String> {
    let (k, c) = s.char_indices().find(|(_, c)| c.is_alphanumeric())?;
    Some(format!(
        "{}{}{}",
        &s[..k],
        c.to_uppercase().collect::<String>(),
        &s[k + c.len_utf8()..]
    ))
}

/// Por palabra: el regex de Handy sobre cada palabra; si queda vacía se borra y su mayúscula de
/// inicio de oración pasa a la siguiente (text.rs:391-408).
pub fn remove_filler_words(mut words: Vec<Palabra>, fillers: &[String]) -> Vec<Palabra> {
    for w in fillers {
        let pat = filler_re(w);
        let mut out: Vec<Palabra> = Vec::new();
        let mut owed = false;
        for x in &words {
            let t = &x.text;
            let mut nuevo = String::new();
            let mut resume = 0;
            let mut k2 = false;
            for m in pat.find_iter(t) {
                nuevo.push_str(&t[resume..m.start()]);
                let joined = out.iter().map(|o| o.text.as_str()).collect::<Vec<_>>().join(" ");
                k2 |= m.as_str().chars().next().is_some_and(char::is_uppercase)
                    && opens_sentence(&format!("{joined} {nuevo}"));
                resume = m.end();
            }
            nuevo.push_str(&t[resume..]);
            if owed && let Some(up) = upper_first_alnum(&nuevo) {
                nuevo = up;
                owed = false;
            }
            owed |= k2;
            if !nuevo.trim().is_empty() {
                out.push(Palabra {
                    text: nuevo.trim().to_string(),
                    ..x.clone()
                });
            }
        }
        words = out;
    }
    words
}

/// text.rs:330: 3 o más repeticiones seguidas -> una (t0 de la primera, t1 de la última).
pub fn collapse_stutters(words: &[Palabra]) -> Vec<Palabra> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let w = &words[i].text;
        let lw = w.to_lowercase();
        if !w.is_empty() && lw.chars().all(char::is_alphabetic) {
            let mut n = 1;
            while i + n < words.len() && words[i + n].text.to_lowercase() == lw {
                n += 1;
            }
            if n >= 3 {
                out.push(Palabra {
                    t1: words[i + n - 1].t1,
                    ..words[i].clone()
                });
                i += n;
                continue;
            }
        }
        out.push(words[i].clone());
        i += 1;
    }
    out
}

static SOLO_ESPACIOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

pub struct Ajustes<'a> {
    pub custom_words: &'a [String],
    pub threshold: f64,
    pub filler_enabled: bool,
    pub custom_fillers: Option<&'a [String]>,
}

/// transcription.rs:1688-1748, mismo orden: palabras propias -> muletillas -> tartamudeos ->
/// normalizar. Si no queda ninguna letra ni número, nada (transcription.rs:1742).
pub fn post_procesar(
    words: Vec<Palabra>,
    a: &Ajustes,
    idioma_salida: Option<&str>,
) -> (Vec<Palabra>, String, Vec<Cambio>) {
    let (words, cambios) = if a.custom_words.is_empty() {
        (words, Vec::new())
    } else {
        apply_custom_words(&words, a.custom_words, a.threshold)
    };
    let fillers = lista_muletillas(a.filler_enabled, a.custom_fillers, idioma_salida);
    let words = remove_filler_words(words, &fillers);
    let words: Vec<Palabra> = collapse_stutters(&words)
        .into_iter()
        .filter(|w| !w.text.trim().is_empty())
        .collect();
    let texto = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    let texto = SOLO_ESPACIOS.replace_all(texto.trim(), " ").into_owned();
    if !texto.chars().any(char::is_alphanumeric) {
        return (Vec::new(), String::new(), cambios);
    }
    (words, texto, cambios)
}

/// Palabras desde los tokens (como `Word` de transcribe.cpp; voz.py `palabras_de_tokens`): un token
/// que empieza con espacio abre palabra; la puntuación suelta queda pegada a la anterior.
pub fn palabras_de_tokens<'a>(tokens: impl IntoIterator<Item = (&'a str, i64, i64)>) -> Vec<Palabra> {
    let mut words: Vec<Palabra> = Vec::new();
    let mut abrir = true;
    for (text, t0, t1) in tokens {
        let mut txt = text;
        if let Some(rest) = txt.strip_prefix(' ') {
            abrir = true;
            txt = rest;
        }
        if txt.is_empty() {
            continue;
        }
        if abrir || words.is_empty() {
            if let Some(last) = words.last_mut()
                && !txt.chars().any(char::is_alphanumeric)
            {
                last.text.push_str(txt);
                last.t1 = t1;
                continue;
            }
            words.push(Palabra {
                text: txt.to_string(),
                t0,
                t1,
            });
            abrir = false;
        } else if let Some(last) = words.last_mut() {
            last.text.push_str(txt);
            last.t1 = t1;
        }
    }
    words
}

#[cfg(test)]
#[path = "../../third_party/handy/text.rs"]
#[allow(dead_code, clippy::all)]
mod handy_original;

#[cfg(test)]
mod tests {
    use super::*;

    fn w(texto: &str) -> Vec<Palabra> {
        texto
            .split_whitespace()
            .enumerate()
            .map(|(i, t)| Palabra {
                text: t.into(),
                t0: i as i64 * 100,
                t1: i as i64 * 100 + 80,
            })
            .collect()
    }
    fn txt(ws: &[Palabra]) -> String {
        ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
    }
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// Los mismos casos que `voz-local/probar_port.py` (sacados de los tests de text.rs de Handy y
    /// de grabaciones reales de Nacho), más la comparación contra el text.rs original.
    #[test]
    fn palabras_propias_como_handy() {
        assert_eq!(txt(&apply_custom_words(&w("hello world"), &s(&["Hello", "World"]), 0.5).0), "Hello World");
        assert_eq!(txt(&apply_custom_words(&w("helo wrold"), &s(&["hello", "world"]), 0.5).0), "hello world");
        assert_eq!(preserve_case_pattern("HELLO", "world"), "WORLD");
        assert_eq!(preserve_case_pattern("Hello", "world"), "World");
        assert_eq!(extract_punctuation("!hello?"), ("!", "?"));
        assert_eq!(extract_punctuation("...hello..."), ("...", "..."));
        let (r, _) = apply_custom_words(&w("il cui nome è Charge B, che permette"), &s(&["ChargeBee"]), 0.5);
        assert!(txt(&r).contains("ChargeBee,") && !txt(&r).contains("Charge B"));
        assert_eq!((r[4].t0, r[4].t1), (400, 580));
        assert!(txt(&apply_custom_words(&w("use Chat G P T for this"), &s(&["ChatGPT"]), 0.5).0).contains("ChatGPT"));
        assert_eq!(txt(&apply_custom_words(&w("Open AI GPT model"), &s(&["OpenAI", "GPT"]), 0.5).0), "OpenAI GPT model");
        assert!(txt(&apply_custom_words(&w("CHARGE B is great"), &s(&["ChargeBee"]), 0.5).0).contains("CHARGEBEE"));
        assert_eq!(txt(&apply_custom_words(&w("using Mac Book Pro"), &s(&["MacBook Pro"]), 0.5).0), "using MacBook Pro");
        let ws = vec![
            Palabra { text: "relacionado".into(), t0: 11200, t1: 11760 },
            Palabra { text: "a".into(), t0: 12320, t1: 12400 },
            Palabra { text: "Surge".into(), t0: 12800, t1: 13280 },
        ];
        let (r, _) = apply_custom_words(&ws, &s(&["AIZURG"]), 0.18);
        assert_eq!(txt(&r), "relacionado AIZURG");
        assert_eq!((r[1].t0, r[1].t1), (12320, 13280));
        assert_eq!(txt(&apply_custom_words(&w("logo para Asurge."), &s(&["AIZURG"]), 0.18).0), "logo para AIZURG.");
    }

    #[test]
    fn muletillas_y_tartamudeos() {
        let f = lista_muletillas(true, None, Some("es-US"));
        assert_eq!(txt(&remove_filler_words(w("Hmm, bueno la idea es esta"), &f)), "Bueno la idea es esta");
        assert_eq!(txt(&remove_filler_words(w("y uh entonces mmm listo."), &f)), "y entonces listo.");
        let c = collapse_stutters(&w("la la la casa"));
        assert_eq!(txt(&c), "la casa");
        assert_eq!((c[0].t0, c[0].t1), (0, 280));
        assert_eq!(txt(&collapse_stutters(&w("muy muy bien"))), "muy muy bien");
        let a = Ajustes { custom_words: &[], threshold: 0.18, filler_enabled: true, custom_fillers: None };
        assert_eq!(post_procesar(w("hmm. uh."), &a, Some("es-US")).1, "");
    }

    /// El texto que arma este port por palabra tiene que ser idéntico al que da el text.rs de Handy
    /// sobre el string entero, con los ajustes reales de Nacho (13 palabras propias, umbral 0,18).
    #[test]
    fn identico_al_text_rs_original() {
        let propias = s(&["Claude", "Kimi", "Push", "Deploy", "Commit", "Merge", "Supabase", "Vercel", "Pull", "Grok", "Grok Bot", "Jev", "AIZURG"]);
        let casos = [
            "el logo de a Surge en la página de Portcuer",
            "hacé el comit y después el push, hmm, no sé",
            "uh, la la la idea es usar super base con Cloud.",
            "Hmm. Bueno, entonces grok bot hace la la la cosa",
            "mándale eso a quimi y a bercel mmm después",
            "el deploi tiene un merch, eh, nuevo",
            "jeff dijo que pul anda bien. umm sí",
            "esto no tiene nada raro",
        ];
        for caso in casos {
            let a = Ajustes { custom_words: &propias, threshold: 0.18, filler_enabled: true, custom_fillers: None };
            let (_, nuestro, _) = post_procesar(w(caso), &a, Some("es-US"));
            let h = handy_original::apply_custom_words(caso, &propias, 0.18);
            let lang = handy_original::OutputLanguageEvidence::UserSelected("es-US".into());
            let h = handy_original::remove_filler_words(&h, &lang, &None, true);
            let h = handy_original::normalize_transcription_output(&h);
            assert_eq!(nuestro, h.trim(), "caso: {caso}");
        }
    }

    #[test]
    fn tokens_a_palabras() {
        let t = [(" Hola", 0, 80), (",", 80, 100), (" qué", 200, 280), (" tal", 300, 360), ("es", 360, 400), ("?", 400, 420)];
        let p = palabras_de_tokens(t.iter().map(|(a, b, c)| (*a, *b, *c)));
        assert_eq!(txt(&p), "Hola, qué tales?");
        assert_eq!((p[2].t0, p[2].t1), (300, 420));
    }
}
