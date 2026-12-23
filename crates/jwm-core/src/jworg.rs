//! jw.org media API client (pure data layer).
//!
//! The original application used
//! `https://b.jw-cdn.org/apis/pub-media/GETPUBMEDIALINKS` with
//! `pub`, `langwritten`, `fileformat`, `issue` and `output=json`. That endpoint
//! is public and returns download URLs hosted on `cfp2.jw-cdn.org`.
//!
//! This module only builds the request URL and turns the JSON response into a
//! flat list of downloadable files. Network I/O lives in the Tauri shell so the
//! domain crate stays dependency-free.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const API_URL: &str = "https://b.jw-cdn.org/apis/pub-media/GETPUBMEDIALINKS";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JwItem {
    pub title: String,
    pub format: String,
    pub url: String,
    #[serde(default)]
    pub thumbnail: Option<String>,
    pub size: u64,
    pub label: String,
    pub track: i32,
    pub duration: f64,
    pub mimetype: String,
    pub filename: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JwResult {
    pub title: String,
    pub publication: String,
    pub issue: String,
    pub language: String,
    pub language_name: String,
    pub formats: Vec<String>,
    pub items: Vec<JwItem>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiResponse {
    #[serde(default)]
    pub_name: Option<String>,
    #[serde(default, rename = "pub")]
    pub_symbol: Option<String>,
    #[serde(default)]
    issue: Option<String>,
    #[serde(default)]
    languages: HashMap<String, LanguageInfo>,
    #[serde(default)]
    files: HashMap<String, HashMap<String, Vec<ApiItem>>>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LanguageInfo {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiItem {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    file: Option<ApiFile>,
    #[serde(default)]
    track_image: Option<ApiTrackImage>,
    #[serde(default)]
    filesize: Option<u64>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    track: Option<i32>,
    #[serde(default)]
    mimetype: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    edition_descr: Option<String>,
    #[serde(default)]
    format_descr: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiFile {
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiTrackImage {
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiError {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    status: Option<i32>,
}

/// Build a `GETPUBMEDIALINKS` URL.
pub fn query_url(publication: &str, language: &str, formats: &[String], issue: &str) -> String {
    let formats = formats
        .iter()
        .map(|f| f.trim().to_ascii_uppercase())
        .filter(|f| !f.is_empty())
        .collect::<Vec<_>>()
        .join(",");
    let mut url = format!(
        "{API_URL}?pub={}&langwritten={}&fileformat={}&output=json",
        encode(publication.trim()),
        encode(language.trim()),
        encode(&formats)
    );
    if !issue.trim().is_empty() {
        url.push_str("&issue=");
        url.push_str(&encode(issue.trim()));
    }
    url
}

/// Parse a successful response (or a jw.org error array) into a flat result.
pub fn parse_response(text: &str) -> Result<JwResult, String> {
    let response: ApiResponse = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => {
            if let Some(message) = parse_error(text) {
                return Err(message);
            }
            return Err("jw.org devolvió una respuesta que no se pudo interpretar".into());
        }
    };

    let (language, files) = response
        .files
        .into_iter()
        .next()
        .ok_or_else(|| "jw.org no devolvió archivos para ese idioma/formato".to_string())?;
    let language_name = response
        .languages
        .get(&language)
        .and_then(|l| l.name.clone())
        .unwrap_or_default();

    let mut formats: Vec<String> = files.keys().cloned().collect();
    formats.sort_by_key(|f| format_rank(f));

    let mut items = Vec::new();
    for format in &formats {
        let Some(entries) = files.get(format) else {
            continue;
        };
        for entry in entries {
            let Some(url) = entry.file.as_ref().and_then(|f| f.url.clone()) else {
                continue;
            };
            if url.trim().is_empty() {
                continue;
            }
            let publication_title = response
                .pub_name
                .as_deref()
                .map(clean_text)
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| format.clone());
            let raw_title = entry.title.as_deref().map(clean_text).unwrap_or_default();
            let title = if raw_title.is_empty() || generic_edition(&raw_title) {
                let edition = entry
                    .edition_descr
                    .as_deref()
                    .or(entry.format_descr.as_deref())
                    .map(clean_text)
                    .filter(|t| !t.is_empty() && !generic_edition(t));
                match edition {
                    Some(edition) if !publication_title.contains(&edition) => {
                        format!("{publication_title} · {edition}")
                    }
                    _ => publication_title.clone(),
                }
            } else {
                raw_title
            };
            let mimetype = entry.mimetype.clone().unwrap_or_default();
            let thumbnail = entry
                .track_image
                .as_ref()
                .and_then(|image| image.url.clone())
                .map(|url| url.trim().to_string())
                .filter(|url| !url.is_empty());
            items.push(JwItem {
                title,
                format: format.clone(),
                filename: suggested_filename(
                    &url,
                    entry.title.as_deref().unwrap_or(""),
                    format,
                    &mimetype,
                ),
                url,
                thumbnail,
                size: entry.filesize.unwrap_or(0),
                label: entry.label.clone().unwrap_or_default(),
                track: entry.track.unwrap_or(0),
                duration: entry.duration.unwrap_or(0.0),
                mimetype,
            });
        }
    }

    if items.is_empty() {
        return Err("jw.org no devolvió archivos descargables".into());
    }

    let publication = response.pub_symbol.unwrap_or_default();
    Ok(JwResult {
        title: response
            .pub_name
            .map(|name| clean_text(&name))
            .unwrap_or_else(|| publication.clone()),
        publication,
        issue: response.issue.unwrap_or_default(),
        language,
        language_name,
        formats,
        items,
    })
}

pub fn parse_error(text: &str) -> Option<String> {
    let errors: Vec<ApiError> = serde_json::from_str(text).ok()?;
    let first = errors.first()?;
    let title = first.title.clone().unwrap_or_else(|| "error".into());
    Some(match first.status {
        Some(status) => format!("jw.org: {title} ({status})"),
        None => format!("jw.org: {title}"),
    })
}

/// Map an ISO language code (as used by `perfiles.txt`) to the JW language
/// code used by the API. The legacy `Idiomas/idiomas.jw` file stores the same
/// value in `Lp` (for example `lp-s` -> `S`).
pub fn iso_to_jw(code: &str) -> Option<&'static str> {
    let normalized = code.trim().to_ascii_lowercase();
    let primary = normalized.split('-').next().unwrap_or("");
    if let Some(special) = match normalized.as_str() {
        "zh-hans" => Some("CHS"),
        "zh-hant" => Some("CH"),
        _ => None,
    } {
        return Some(special);
    }
    Some(match primary {
        "af" => "AF",
        "am" => "AM",
        "ar" => "A",
        "bg" => "BL",
        "bn" => "BE",
        "ca" => "AN",
        "ceb" => "CV",
        "cs" => "B",
        "da" => "D",
        "de" => "X",
        "el" => "G",
        "en" => "E",
        "es" => "S",
        "et" => "ST",
        "fa" => "PR",
        "fi" => "FI",
        "fr" => "F",
        "gu" => "GU",
        "he" => "Q",
        "hi" => "HI",
        "hr" => "C",
        "hu" => "H",
        "id" => "IN",
        "ig" => "IB",
        "ilo" => "IL",
        "it" => "I",
        "ja" => "J",
        "kn" => "KA",
        "ko" => "KO",
        "ml" => "MY",
        "mr" => "MR",
        "my" => "BU",
        "ne" => "NP",
        "nl" => "O",
        "no" => "N",
        "pa" => "PJ",
        "pl" => "P",
        "pt" => "T",
        "ro" => "M",
        "ru" => "U",
        "si" => "SN",
        "sk" => "V",
        "sl" => "SV",
        "sr" => "SB",
        "sv" => "Z",
        "sw" => "SW",
        "ta" => "TL",
        "te" => "TU",
        "th" => "SI",
        "tl" => "TG",
        "tr" => "TK",
        "uk" => "K",
        "ur" => "UD",
        "vi" => "VT",
        "war" => "SA",
        "xh" => "XO",
        "yo" => "YR",
        "zh" => "CHS",
        "zu" => "ZU",
        _ => return None,
    })
}

pub fn suggested_filename(url: &str, title: &str, format: &str, mimetype: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    if let Some(segment) = path.rsplit('/').next() {
        let decoded = percent_decode(segment);
        if valid_filename(&decoded) {
            return sanitize_filename(&decoded, "archivo");
        }
    }
    let extension = extension_for(format, mimetype);
    let base = sanitize_filename(title, &format.to_ascii_lowercase());
    format!("{base}.{extension}")
}

fn valid_filename(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.trim().is_empty()
        && (2..=6).contains(&ext.len())
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
}

fn extension_for(format: &str, mimetype: &str) -> String {
    match mimetype {
        "application/epub+zip" => return "epub".into(),
        "audio/mpeg" => return "mp3".into(),
        "video/mp4" => return "mp4".into(),
        "application/pdf" => return "pdf".into(),
        "application/x-jwpub" | "application/jwpub" => return "jwpub".into(),
        "audio/mp4" => return "m4a".into(),
        _ => {}
    }
    let lower = format.trim().to_ascii_lowercase();
    if lower.is_empty() {
        "bin".into()
    } else {
        lower
    }
}

fn sanitize_filename(name: &str, fallback: &str) -> String {
    let mut cleaned = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }
    let cleaned = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches([' ', '.'])
        .to_string();
    let cleaned = if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    };
    cleaned.chars().take(180).collect()
}

fn generic_edition(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "" | "normal"
            | "estudio"
            | "study"
            | "public"
            | "público"
            | "public edition"
            | "edición de estudio"
            | "edicion de estudio"
    )
}

fn clean_text(value: &str) -> String {
    let decoded = value
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_rank(format: &str) -> u8 {
    match format.to_ascii_uppercase().as_str() {
        "EPUB" => 0,
        "JWPUB" => 1,
        "PDF" => 2,
        "MP3" => 3,
        "M4A" => 4,
        "MP4" => 5,
        "M4V" => 6,
        "AAC" => 7,
        _ => 9,
    }
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => {
                out.push(*byte as char)
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "pubName":"La Biblia. Traducción del Nuevo Mundo",
      "pub":"nwt","issue":"","fileformat":["EPUB","MP3"],
      "languages":{"S":{"name":"español","locale":"es"}},
      "files":{"S":{
        "EPUB":[{"title":"La Biblia","file":{"url":"https://cfp2.jw-cdn.org/a/1/nwt_S.epub"},"filesize":14945282,"mimetype":"application/epub+zip"}],
        "MP3":[{"title":"Génesis - Capítulo 1","file":{"url":"https://cfp2.jw-cdn.org/a/2/nwt_01_Ge_S_01.mp3"},"filesize":2666147,"track":1,"duration":328.0,"mimetype":"audio/mpeg"}]
      }}
    }"#;

    #[test]
    fn builds_api_url() {
        let url = query_url("nwt", "S", &["epub".into(), "MP3".into()], "");
        assert_eq!(
            url,
            "https://b.jw-cdn.org/apis/pub-media/GETPUBMEDIALINKS?pub=nwt&langwritten=S&fileformat=EPUB,MP3&output=json"
        );
        let url = query_url("w", "S", &["EPUB".into()], "202612");
        assert!(url.ends_with("&issue=202612"));
    }

    #[test]
    fn flattens_response_with_formats_and_filenames() {
        let result = parse_response(SAMPLE).unwrap();
        assert_eq!(result.language, "S");
        assert_eq!(result.language_name, "español");
        assert_eq!(result.formats, vec!["EPUB", "MP3"]);
        assert_eq!(result.items.len(), 2);
        assert_eq!(result.items[0].filename, "nwt_S.epub");
        assert_eq!(result.items[1].filename, "nwt_01_Ge_S_01.mp3");
        assert_eq!(result.items[1].track, 1);
        assert_eq!(result.items[1].size, 2666147);
    }

    #[test]
    fn reports_api_errors() {
        let error = parse_response(r#"[{"id":"x","title":"Not Found","status":404}]"#).unwrap_err();
        assert!(error.contains("Not Found"));
        assert!(error.contains("404"));
    }

    #[test]
    fn maps_languages_from_legacy_lp_codes() {
        assert_eq!(iso_to_jw("es"), Some("S"));
        assert_eq!(iso_to_jw("en"), Some("E"));
        assert_eq!(iso_to_jw("de"), Some("X"));
        assert_eq!(iso_to_jw("pt-BR"), Some("T"));
        assert_eq!(iso_to_jw("zh-hans"), Some("CHS"));
    }

    #[test]
    fn uses_publication_name_for_generic_editions() {
        let json = r#"{"pubName":"Guía de actividades&nbsp;para la reunión","pub":"mwb","issue":"202611","languages":{"S":{"name":"español"}},"files":{"S":{"EPUB":[{"title":"Normal","editionDescr":"Normal","file":{"url":"https://x/mwb_S_202611.epub"},"filesize":3422040,"mimetype":"application/epub+zip"}]}}}"#;
        let result = parse_response(json).unwrap();
        assert_eq!(result.title, "Guía de actividades para la reunión");
        assert_eq!(result.items[0].title, "Guía de actividades para la reunión");
        assert_eq!(result.items[0].filename, "mwb_S_202611.epub");
    }

    #[test]
    fn sanitizes_titles_and_percent_encoded_urls() {
        assert_eq!(
            suggested_filename("https://x/My%20File.mp3", "ignored", "MP3", ""),
            "My File.mp3"
        );
        assert_eq!(
            suggested_filename("https://x/file", "1. ¿Qué: es/esto?", "MP3", ""),
            "1. ¿Qué_ es_esto_.mp3"
        );
    }
}
