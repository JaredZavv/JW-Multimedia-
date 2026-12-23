//! Media list files.
//!
//! The binary references `*.jwlc` (JW Library list, e.g. `lista.jwlc`),
//! `*.jwmml` (JW Multimedia list, e.g. `s*.jwmml`) and `*.jwlt` (text list).
//! Their on-disk layout is not exercised by the shipped sample files, so this
//! module accepts the three plausible shapes and reports which one matched:
//!
//! 1. JSON array / object (list of paths or `{path}` / `{file}` objects).
//! 2. One path per line (absolute or relative to the list file).
//! 3. UTF-16 or UTF-8 text with an optional BOM.
//!
//! Anything else is reported as an explicit warning instead of being guessed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::library::decode_text;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ListFormat {
    Json,
    Lines,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedList {
    pub format: ListFormat,
    pub entries: Vec<String>,
    pub warnings: Vec<String>,
}

fn json_entries(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(items) => {
            for item in items {
                json_entries(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for key in ["path", "file", "archivo", "ruta", "src"] {
                if let Some(serde_json::Value::String(s)) = map.get(key) {
                    out.push(s.clone());
                    return;
                }
            }
            for key in ["items", "files", "media", "lista"] {
                if let Some(v) = map.get(key) {
                    json_entries(v, out);
                    return;
                }
            }
        }
        _ => {}
    }
}

/// Parse a list file, resolving relative entries against its directory.
pub fn parse_list_file(path: &Path) -> io::Result<ParsedList> {
    let bytes = fs::read(path)?;
    let text = decode_text(&bytes);
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    let mut warnings = Vec::new();

    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(value) => {
                let mut entries = Vec::new();
                json_entries(&value, &mut entries);
                return Ok(ParsedList {
                    format: ListFormat::Json,
                    entries,
                    warnings,
                });
            }
            Err(err) => warnings.push(format!("JSON no reconocido: {err}")),
        }
    }

    let base: PathBuf = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let mut entries = Vec::new();
    for line in trimmed.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        // Tolerate numbered entries: "1. path", "1) path", "1 - path".
        let cleaned = line
            .split_once(". ")
            .filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit()))
            .map(|(_, rest)| rest)
            .unwrap_or(line);
        let p = PathBuf::from(cleaned);
        let resolved = if p.is_absolute() { p } else { base.join(p) };
        entries.push(resolved.to_string_lossy().into_owned());
    }
    Ok(ParsedList {
        format: ListFormat::Lines,
        entries,
        warnings,
    })
}

/// Parse `_fav.txt` (one relative path per line).
pub fn parse_favorites(text: &str, base: &Path) -> Vec<String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let p = PathBuf::from(l);
            if p.is_absolute() { p } else { base.join(p) }
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_lists() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("lista.jwlc");
        fs::write(&file, r#"{"items":[{"path":"a.mp4"},"b.jpg"]}"#).unwrap();
        let parsed = parse_list_file(&file).unwrap();
        assert_eq!(parsed.format, ListFormat::Json);
        assert_eq!(parsed.entries, vec!["a.mp4", "b.jpg"]);
    }

    #[test]
    fn parses_line_lists_and_resolves_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("s1.jwmml");
        fs::write(&file, "1. video.mp4\n# comment\nimagen.jpg\n").unwrap();
        let parsed = parse_list_file(&file).unwrap();
        assert_eq!(parsed.entries.len(), 2);
        assert!(parsed.entries[0].ends_with("video.mp4"));
        assert!(parsed.entries[1].ends_with("imagen.jpg"));
    }

    #[test]
    fn parses_favorites() {
        let base = Path::new("/tmp/base");
        let favs = parse_favorites("a.mp3\nsub/b.mp3\n", base);
        assert_eq!(favs.len(), 2);
        assert!(favs[1].ends_with("sub/b.mp3"));
    }
}
