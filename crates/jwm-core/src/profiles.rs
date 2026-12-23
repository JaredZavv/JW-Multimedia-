//! Language profiles.
//!
//! `perfiles.txt` is a UTF-8 (BOM) file with one pipe-separated record per
//! line. The shipped sample is:
//!
//! ```text
//! 1|Español|español.txt|es|es
//! ```
//!
//! Fields are `(id, display name, language file, JW language code, app code)`.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: i32,
    pub nombre: String,
    pub archivo: String,
    pub jw_code: String,
    pub app_code: String,
}

impl Profile {
    fn parse_line(line: &str) -> Option<Self> {
        let mut parts = line.split('|');
        let id = parts.next()?.trim().parse().ok()?;
        let nombre = parts.next()?.trim();
        let archivo = parts.next()?.trim();
        let jw_code = parts.next().unwrap_or_default().trim();
        let app_code = parts.next().unwrap_or_default().trim();
        if nombre.is_empty() {
            return None;
        }
        Some(Self {
            id,
            nombre: nombre.to_string(),
            archivo: archivo.to_string(),
            jw_code: jw_code.to_string(),
            app_code: app_code.to_string(),
        })
    }
}

/// Parse the contents of `perfiles.txt`.
pub fn parse_profiles(text: &str) -> Vec<Profile> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(Profile::parse_line)
        .collect()
}

/// Load `perfiles.txt` from disk, returning an empty list when it is absent.
pub fn load_profiles(path: &Path) -> io::Result<Vec<Profile>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(path)?;
    let text = crate::library::decode_text(&bytes);
    Ok(parse_profiles(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shipped_profile() {
        let text = "\u{feff}1|Español|español.txt|es|es\n";
        let profiles = parse_profiles(text);
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].nombre, "Español");
        assert_eq!(profiles[0].jw_code, "es");
    }

    #[test]
    fn skips_broken_lines() {
        let text = "not a profile\n2|English|english.txt|en|en\n";
        assert_eq!(parse_profiles(text).len(), 1);
    }
}
