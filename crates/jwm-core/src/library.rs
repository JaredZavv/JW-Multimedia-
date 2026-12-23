//! Media library scanning and text decoding.
//!
//! The original presents seven groups: Videos, Canciones, Imagenes, Audios,
//! Documentos, Multimedia and Varios. Folders are configured in `ConfigData`
//! and the tree is reloaded with "Recargar Lista".

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Video,
    Song,
    Image,
    Audio,
    Document,
    Other,
}

impl MediaKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Videos",
            Self::Song => "Canciones",
            Self::Image => "Imagenes",
            Self::Audio => "Audios",
            Self::Document => "Documentos",
            Self::Other => "Varios",
        }
    }

    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "mp4" | "mkv" | "avi" | "mov" | "webm" | "m4v" | "wmv" | "flv" | "mpg" | "mpeg"
            | "m2ts" | "mts" | "ts" | "3gp" | "3g2" | "ogv" | "vob" | "divx" | "asf" | "f4v"
            | "rm" | "rmvb" => Self::Video,
            "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "oga" | "opus" | "wma" | "m4b"
            | "aiff" | "aif" | "alac" | "wv" | "ape" | "amr" => Self::Audio,
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "svg" | "avif"
            | "jfif" | "ico" => Self::Image,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "epub" | "txt" => {
                Self::Document
            }
            "jwlc" | "jwmml" | "jwlt" => Self::Other,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub path: String,
    pub name: String,
    pub stem: String,
    pub extension: String,
    pub kind: MediaKind,
    pub size: u64,
    pub modified_ms: u64,
    /// Group inferred from the folder (e.g. `Canciones`, `Multimedia`).
    pub group: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub items: Vec<MediaItem>,
    /// Group name -> item count.
    pub groups: BTreeMap<String, usize>,
    pub warnings: Vec<String>,
}

/// Decode a text file honouring UTF-8/UTF-16 BOMs. Falls back to lossy UTF-8.
#[allow(clippy::chunks_exact_to_as_chunks)]
pub fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        String::from_utf8_lossy(body).into_owned()
    }
}

/// Resolve a configured folder against a base directory.
pub fn resolve(base: &Path, folder: &str) -> Option<PathBuf> {
    if folder.trim().is_empty() {
        return None;
    }
    let p = PathBuf::from(folder.trim());
    Some(if p.is_absolute() { p } else { base.join(p) })
}

struct Root {
    path: PathBuf,
    group: String,
}

fn roots(cfg: &Config, base: &Path) -> Vec<Root> {
    fn add(out: &mut Vec<Root>, base: &Path, folder: &str, group: &str) {
        if let Some(path) = resolve(base, folder) {
            if path.is_dir() {
                out.push(Root {
                    path,
                    group: group.to_string(),
                });
            }
        }
    }
    let mut out = Vec::new();
    add(&mut out, base, &cfg.carpeta_multimedia, "Multimedia");
    add(&mut out, base, &cfg.carpeta_musica, "Musica");
    // The meeting folders usually live inside the downloads/songs folder. Add
    // them before the parent so their files get their own groups; the scan
    // deduplicates paths.
    let midweek = crate::meeting::midweek_dir(cfg, base);
    if midweek.is_dir() {
        out.push(Root {
            path: midweek,
            group: "Entre semana".to_string(),
        });
    }
    let weekend = crate::meeting::weekend_dir(cfg, base);
    if weekend.is_dir() {
        out.push(Root {
            path: weekend,
            group: "Fin de semana".to_string(),
        });
    }
    add(&mut out, base, &cfg.carpeta_canciones, "Canciones");
    add(
        &mut out,
        base,
        &cfg.carpeta_jw_library_videos,
        "Videos JW Library",
    );
    add(
        &mut out,
        base,
        &cfg.carpeta_jw_library_audios,
        "Audios JW Library",
    );
    out
}

/// Scan every configured folder recursively.
pub fn scan(cfg: &Config, base: &Path, max_depth: usize) -> Library {
    let mut lib = Library::default();
    let mut seen_paths: HashSet<String> = HashSet::new();
    for root in roots(cfg, base) {
        if !root.path.exists() {
            lib.warnings
                .push(format!("No existe la carpeta: {}", root.path.display()));
            continue;
        }
        for entry in WalkDir::new(&root.path)
            .max_depth(max_depth)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if file_name.starts_with('.') {
                continue;
            }
            // A file may live inside two configured roots (the meeting folder
            // is normally inside the songs/downloads folder): keep the first
            // group, which is the most specific one.
            if !seen_paths.insert(path.to_string_lossy().into_owned()) {
                continue;
            }
            let extension = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if extension.is_empty() {
                continue;
            }
            let kind = MediaKind::from_extension(&extension);
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(file_name)
                .to_string();
            lib.items.push(MediaItem {
                path: path.to_string_lossy().into_owned(),
                name: file_name.to_string(),
                stem,
                extension,
                kind,
                size: meta.len(),
                modified_ms,
                group: root.group.clone(),
            });
        }
    }
    lib.items.sort_by(|a, b| {
        a.group
            .cmp(&b.group)
            .then_with(|| a.stem.to_lowercase().cmp(&b.stem.to_lowercase()))
    });
    for item in &lib.items {
        *lib.groups.entry(item.group.clone()).or_default() += 1;
    }
    lib
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn decodes_bom_variants() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFHola"), "Hola");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'H', 0, b'i', 0]), "Hi");
    }

    #[test]
    fn recognises_extra_media_extensions() {
        assert_eq!(MediaKind::from_extension("m2ts"), MediaKind::Video);
        assert_eq!(MediaKind::from_extension("mkv"), MediaKind::Video);
        assert_eq!(MediaKind::from_extension("webm"), MediaKind::Video);
        assert_eq!(MediaKind::from_extension("avif"), MediaKind::Image);
        assert_eq!(MediaKind::from_extension("webp"), MediaKind::Image);
        assert_eq!(MediaKind::from_extension("opus"), MediaKind::Audio);
    }

    #[test]
    fn scans_configured_folders() {
        let dir = tempfile::tempdir().unwrap();
        let songs = dir.path().join("Canciones");
        fs::create_dir_all(&songs).unwrap();
        fs::write(songs.join("001 - Tema.mp3"), b"x").unwrap();
        fs::write(songs.join("notas.txt"), b"x").unwrap();

        let cfg = Config {
            carpeta_canciones: "Canciones".into(),
            ..Config::default()
        };
        let lib = scan(&cfg, dir.path(), 8);
        assert_eq!(lib.items.len(), 2);
        assert_eq!(lib.groups.get("Canciones"), Some(&2));
        assert_eq!(
            lib.items
                .iter()
                .find(|i| i.extension == "mp3")
                .unwrap()
                .kind,
            MediaKind::Audio
        );
    }

    #[test]
    fn meeting_folder_inside_songs_is_not_duplicated() {
        let dir = tempfile::tempdir().unwrap();
        let songs = dir.path().join("JW Multimedia");
        let reunion = songs
            .join("Reunión")
            .join("Entre semana")
            .join("202611")
            .join("Videos");
        fs::create_dir_all(&reunion).unwrap();
        fs::write(songs.join("song.mp3"), b"x").unwrap();
        fs::write(reunion.join("video.mp4"), b"x").unwrap();

        let cfg = Config {
            carpeta_canciones: "JW Multimedia".into(),
            ..Config::default()
        };
        let lib = scan(&cfg, dir.path(), 8);
        assert_eq!(lib.items.len(), 2);
        assert_eq!(
            lib.items.iter().filter(|i| i.extension == "mp4").count(),
            1
        );
        assert_eq!(
            lib.items
                .iter()
                .find(|i| i.extension == "mp4")
                .unwrap()
                .group,
            "Entre semana"
        );
    }
}
