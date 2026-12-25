//! Weekly meeting media helpers.
//!
//! The meeting workbook (`mwb`) EPUB contains one XHTML page per week, with
//! the date label, the songs, the part images and the video references for
//! that week. These helpers extract and separate those weeks so the app can
//! show only the current meeting.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use chrono::{Datelike, Duration, Months, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::config::Config;
use crate::scriptures::{self, ScriptureRef};

/// A video/media reference found in the workbook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoRef {
    pub publication: String,
    pub issue: Option<String>,
    pub track: i32,
}

/// One media item in the order it appears in the activity guide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideMedia {
    Image(String),
    Song(i32),
    Video(VideoRef),
}

/// One timer part extracted from a meeting week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerPart {
    pub name: String,
    pub seconds: i32,
    pub consejo: bool,
}

/// A citation from the Congregation Bible Study section that points to a
/// publication (for example `wcg` pages 102-103 or `lff` lesson 33).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudyPublicationRef {
    pub publication: String,
    /// Page range as printed in the workbook, or `0` when the citation only
    /// gives a lesson/chapter number or a descriptive title.
    pub first_page: i32,
    pub last_page: i32,
    /// Lesson or chapter number (for example `lff lec. 33` -> `Some(33)`).
    pub number: Option<i32>,
    pub title: String,
}

/// One image extracted from a cited study publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationImage {
    pub name: String,
    pub title: String,
}

/// One meeting week extracted from the workbook.
#[derive(Debug, Clone)]
pub struct WeekMedia {
    pub index: usize,
    /// Raw date label as printed in the workbook (e.g. "7-13 DE DICIEMBRE").
    pub label: String,
    /// XHTML page name.
    pub page: String,
    pub images: Vec<String>,
    pub songs: Vec<i32>,
    pub videos: Vec<VideoRef>,
    /// Images, videos and songs in the exact order they appear in the guide.
    pub guide_items: Vec<GuideMedia>,
    /// Citations to the study publication used in the Congregation Bible Study.
    pub study_refs: Vec<StudyPublicationRef>,
    pub parts: Vec<TimerPart>,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

/// One weekend study article from the study edition of *La Atalaya*.
#[derive(Debug, Clone)]
pub struct StudyWeek {
    pub index: usize,
    /// Friendly date range label (e.g. "7-13 de diciembre de 2026").
    pub label: String,
    /// Article title.
    pub title: String,
    pub page: String,
    pub images: Vec<String>,
    pub songs: Vec<i32>,
    pub parts: Vec<TimerPart>,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

/// Current meeting workbook issue: published every two months using the odd
/// month (`202611` for November–December 2026).
pub fn current_mwb_issue() -> String {
    let now = chrono::Local::now();
    let mut month = now.month();
    if month % 2 == 0 {
        month -= 1;
    }
    format!("{}{:02}", now.year(), month)
}

/// Resolve the folder that stores the meeting media. Defaults to
/// `<downloads>/JW Multimedia/Reunión`.
pub fn meeting_dir(cfg: &Config, base: &Path) -> PathBuf {
    if !cfg.carpeta_reunion.trim().is_empty() {
        if let Some(path) = crate::library::resolve(base, &cfg.carpeta_reunion) {
            return path;
        }
    }
    let downloads = if !cfg.carpeta_descargas.trim().is_empty() {
        crate::library::resolve(base, &cfg.carpeta_descargas).unwrap_or_else(|| base.to_path_buf())
    } else {
        [base.join("Descargas"), base.join("Downloads")]
            .into_iter()
            .find(|path| path.is_dir())
            .unwrap_or_else(|| base.to_path_buf())
            .join("JW Multimedia")
    };
    downloads.join("Reunión")
}

/// Folder for the midweek meeting (the `mwb` workbook).
pub fn midweek_dir(cfg: &Config, base: &Path) -> PathBuf {
    meeting_dir(cfg, base).join("Entre semana")
}

/// Folder for the weekend meeting (the `w` study edition).
pub fn weekend_dir(cfg: &Config, base: &Path) -> PathBuf {
    meeting_dir(cfg, base).join("Fin de semana")
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MeetingCleanup {
    pub removed_dirs: usize,
    pub removed_files: u64,
    pub removed_bytes: u64,
}

fn week_folder_date(name: &str) -> Option<NaiveDate> {
    if name.len() != 10 {
        return None;
    }
    NaiveDate::parse_from_str(name, "%Y-%m-%d").ok()
}

fn is_song_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("sjjm") || lower.starts_with("sjj_") || lower.starts_with("osg")
}

fn remove_old_entry(path: &Path, report: &mut MeetingCleanup) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return;
    };
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    if metadata.is_dir() {
        // Never remove a songs folder, even if it lives inside a week.
        if name.eq_ignore_ascii_case("canciones") {
            return;
        }
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                remove_old_entry(&entry.path(), report);
            }
        }
        if fs::remove_dir(path).is_ok() {
            report.removed_dirs += 1;
        }
        return;
    }
    if is_song_file_name(&name) {
        return;
    }
    let bytes = metadata.len();
    if fs::remove_file(path).is_ok() {
        report.removed_files += 1;
        report.removed_bytes += bytes;
    }
}

fn cleanup_week_root(root: &Path, today: NaiveDate, report: &mut MeetingCleanup) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if let Some(week_start) = week_folder_date(&name) {
            let expires = week_start
                .checked_add_months(Months::new(1))
                .unwrap_or_else(|| week_start + Duration::days(30));
            if today > expires {
                remove_old_entry(&path, report);
            }
            continue;
        }
        // Issue folders (202611, 202610...) contain week folders.
        if name.len() == 6 && name.chars().all(|character| character.is_ascii_digit()) {
            cleanup_week_root(&path, today, report);
            // Remove the issue folder when it has no remaining weeks.
            if fs::remove_dir(&path).is_ok() {
                report.removed_dirs += 1;
            }
        }
    }
}

/// Delete meeting week folders older than one calendar month. Songs (the
/// songbook files and any `Canciones` folder) are always preserved.
pub fn cleanup_old_meetings_on(cfg: &Config, base: &Path, today: NaiveDate) -> MeetingCleanup {
    let mut report = MeetingCleanup::default();
    for root in [midweek_dir(cfg, base), weekend_dir(cfg, base)] {
        cleanup_week_root(&root, today, &mut report);
    }
    report
}

/// Same cleanup using today's date (or `JWM_MEETING_DATE` for tests).
pub fn cleanup_old_meetings(cfg: &Config, base: &Path) -> MeetingCleanup {
    cleanup_old_meetings_on(cfg, base, reference_date())
}

/// Parse `lank=pub-..._VIDEO` references from workbook XHTML.
fn video_refs_with_positions(text: &str) -> Vec<(usize, VideoRef)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut offset = 0;
    while let Some(found) = text[offset..].find("pub-") {
        let start = offset + found;
        let mut window_end = (start + 96).min(text.len());
        while window_end < text.len() && !text.is_char_boundary(window_end) {
            window_end += 1;
        }
        let Some(rel_end) = text[start..window_end].find("_VIDEO") else {
            offset = start + 4;
            continue;
        };
        let end = start + rel_end;
        let token = &text[start..end];
        if !token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            offset = start + 4;
            continue;
        }
        offset = end + "_VIDEO".len();
        let Some(rest) = token.strip_prefix("pub-") else {
            continue;
        };
        let parts: Vec<&str> = rest.split('_').filter(|p| !p.is_empty()).collect();
        if parts.len() < 2 {
            continue;
        }
        let Ok(track) = parts[parts.len() - 1].parse::<i32>() else {
            continue;
        };
        let issue = if parts.len() >= 3
            && parts[1].len() == 6
            && parts[1].chars().all(|c| c.is_ascii_digit())
        {
            Some(parts[1].to_string())
        } else {
            None
        };
        let key = format!("{}|{:?}|{}", parts[0], issue, track);
        if seen.insert(key) {
            out.push((
                start,
                VideoRef {
                    publication: parts[0].to_string(),
                    issue,
                    track,
                },
            ));
        }
    }
    out
}

pub fn parse_video_refs(text: &str) -> Vec<VideoRef> {
    video_refs_with_positions(text)
        .into_iter()
        .map(|(_, reference)| reference)
        .collect()
}

/// Parse every XHTML entry of the workbook and return the unique video refs.
pub fn video_refs_from_epub(epub: &[u8]) -> Result<Vec<VideoRef>, String> {
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    let mut refs = Vec::new();
    let mut seen = HashSet::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        if !name.to_ascii_lowercase().ends_with(".xhtml") {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_err() {
            continue;
        }
        for reference in parse_video_refs(&text) {
            let key = format!(
                "{}|{:?}|{}",
                reference.publication, reference.issue, reference.track
            );
            if seen.insert(key) {
                refs.push(reference);
            }
        }
    }
    Ok(refs)
}

/* --------------------------------------------------------------- weeks */

#[derive(Debug, Clone, Copy)]
struct MonthName {
    name: &'static str,
    number: u32,
}

const MONTHS: &[MonthName] = &[
    MonthName { name: "enero", number: 1 },
    MonthName { name: "febrero", number: 2 },
    MonthName { name: "marzo", number: 3 },
    MonthName { name: "abril", number: 4 },
    MonthName { name: "mayo", number: 5 },
    MonthName { name: "junio", number: 6 },
    MonthName { name: "julio", number: 7 },
    MonthName { name: "agosto", number: 8 },
    MonthName { name: "septiembre", number: 9 },
    MonthName { name: "setiembre", number: 9 },
    MonthName { name: "octubre", number: 10 },
    MonthName { name: "noviembre", number: 11 },
    MonthName { name: "diciembre", number: 12 },
    MonthName { name: "january", number: 1 },
    MonthName { name: "february", number: 2 },
    MonthName { name: "march", number: 3 },
    MonthName { name: "april", number: 4 },
    MonthName { name: "may", number: 5 },
    MonthName { name: "june", number: 6 },
    MonthName { name: "july", number: 7 },
    MonthName { name: "august", number: 8 },
    MonthName { name: "september", number: 9 },
    MonthName { name: "october", number: 10 },
    MonthName { name: "november", number: 11 },
    MonthName { name: "december", number: 12 },
];

fn first_month(text: &str) -> Option<(usize, u32)> {
    let lower = text.to_lowercase();
    let mut best: Option<(usize, u32)> = None;
    for month in MONTHS {
        if let Some(position) = lower.find(month.name) {
            if best.map_or(true, |(current, _)| position < current) {
                best = Some((position, month.number));
            }
        }
    }
    best
}

fn number_spans(text: &str) -> Vec<(usize, usize, i32)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            if let Ok(value) = text[start..index].parse::<i32>() {
                out.push((start, index - start, value));
            }
        } else {
            index += 1;
        }
    }
    out
}

/// Parse the first week start date from a label such as:
/// `7-13 DE DICIEMBRE`, `30 DE NOVIEMBRE A 6 DE DICIEMBRE`,
/// `28 DE DICIEMBRE DE 2026 A 3 DE ENERO DE 2027`.
fn parse_first_date(label: &str, issue_year: i32, issue_month: u32) -> Option<NaiveDate> {
    let lower = label.to_lowercase();
    let (month_position, month) = first_month(&lower)?;
    let before = &lower[..month_position];
    let numbers = number_spans(before);
    let day = if numbers.is_empty() {
        // Month-first label (English): "DECEMBER 7-13".
        let after_month: String = lower[month_position..]
            .chars()
            .skip_while(|c| c.is_alphabetic())
            .collect();
        number_spans(&after_month).first()?.2
    } else {
        let (first_position, first_length, first_value) = numbers[0];
        let after_first = &before[first_position + first_length..];
        let after_trimmed = after_first.trim_start();
        let starts_range = after_trimmed.starts_with('-')
            || after_trimmed.starts_with('–')
            || after_trimmed.starts_with('—');
        if starts_range {
            first_value
        } else {
            numbers.last()?.2
        }
    };
    if !(1..=31).contains(&day) {
        return None;
    }
    let day = day as u32;

    let explicit_year = number_spans(label)
        .into_iter()
        .find(|(_, length, value)| *length == 4 && *value >= 1900 && *value <= 2200)
        .map(|(_, _, value)| value);

    if let Some(year) = explicit_year {
        if let Some(date) = NaiveDate::from_ymd_opt(year, month, day) {
            return Some(date);
        }
    }

    let issue_first = NaiveDate::from_ymd_opt(issue_year, issue_month, 1)?;
    let mut best: Option<(i64, NaiveDate)> = None;
    for year in [issue_year - 1, issue_year, issue_year + 1] {
        if let Some(date) = NaiveDate::from_ymd_opt(year, month, day) {
            let distance = (date - issue_first).num_days().abs();
            if best.map_or(true, |(best_distance, _)| distance < best_distance) {
                best = Some((distance, date));
            }
        }
    }
    best.map(|(_, date)| date)
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for character in text.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    out
}

fn unescape_html(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn first_h1(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let start = lower.find("<h1")?;
    let open_end = lower[start..].find('>')? + start + 1;
    let close = lower[open_end..].find("</h1>")? + open_end;
    let raw = strip_tags(&text[open_end..close]);
    let clean = unescape_html(&raw).trim().to_string();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn image_sources_with_positions(text: &str) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut offset = 0;
    while let Some(found) = text[offset..].find("<img") {
        let start = offset + found;
        let Some(rel_end) = text[start + 4..].find('>') else {
            break;
        };
        let end = start + 4 + rel_end;
        let tag = &text[start + 4..end];
        offset = end + 1;
        let lower = tag.to_lowercase();
        let Some(position) = lower.find("src=") else {
            continue;
        };
        let rest = tag[position + 4..].trim_start();
        let value = if let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let body = &rest[1..];
            let end = body.find(quote).unwrap_or(body.len());
            &body[..end]
        } else {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(rest.len());
            &rest[..end]
        };
        let Some(name) = value.rsplit('/').next() else {
            continue;
        };
        if !name.is_empty() && !out.iter().any(|(_, entry)| entry == name) {
            out.push((start, name.to_string()));
        }
    }
    out
}

fn image_sources(text: &str) -> Vec<String> {
    image_sources_with_positions(text)
        .into_iter()
        .map(|(_, name)| name)
        .collect()
}

fn find_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    if from >= haystack.len() {
        return None;
    }
    let lower = haystack[from..].to_ascii_lowercase();
    lower
        .find(&needle.to_ascii_lowercase())
        .map(|position| position + from)
}

fn html_plain(html: &str) -> String {
    unescape_html(&strip_tags(html))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clean_title_text(raw: &str) -> String {
    let cleaned = html_plain(raw);
    let cleaned = cleaned.trim().trim_matches('*').trim();
    if cleaned.chars().count() <= 160 {
        return cleaned.to_string();
    }
    let mut short: String = cleaned.chars().take(157).collect();
    short.push('…');
    short
}

fn heading_sections(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut offset = 0;
    loop {
        let Some(open_start) = find_ci(text, "<h3", offset) else {
            break;
        };
        let Some(open_end_rel) = text[open_start..].find('>') else {
            break;
        };
        let open_end = open_start + open_end_rel + 1;
        let Some(close_start) = find_ci(text, "</h3>", open_end) else {
            break;
        };
        let close_end = close_start + 5;
        let plain = html_plain(&text[open_end..close_start]);
        out.push((open_start, close_end, plain));
        offset = close_end;
    }
    out
}

/// HTML of the "Estudio bíblico de la congregación" section of a week page.
fn study_section_html(text: &str) -> Option<&str> {
    let headings = heading_sections(text);
    let chosen = headings
        .iter()
        .position(|(_, _, plain)| {
            let lower = plain.to_lowercase();
            lower.contains("estudio bíblico de la congregación")
                || lower.contains("estudio biblico de la congregacion")
                || lower.contains("congregation bible study")
        })
        .or_else(|| {
            headings.iter().position(|(_, _, plain)| {
                let trimmed = plain.trim_start();
                trimmed.starts_with("8.") || trimmed.starts_with("8 ")
            })
        });
    if let Some(chosen) = chosen {
        let (_, close_end, _) = headings[chosen];
        let next_start = headings
            .get(chosen + 1)
            .map(|(start, _, _)| *start)
            .unwrap_or(text.len());
        return text.get(close_end..next_start);
    }
    // Older workbooks do not use an <h3> for the section, but the bold label
    // is still unique in the week page. Take the block up to the closing
    // comments heading or a short window.
    let lower = text.to_lowercase();
    let marker = [
        "estudio bíblico de la congregación",
        "estudio biblico de la congregacion",
        "congregation bible study",
    ]
    .iter()
    .find_map(|needle| lower.find(needle))?;
    let mut end = (marker + 2500).min(text.len());
    let tail = &lower[marker..];
    for needle in [
        "palabras de conclusión",
        "palabras de conclusion",
        "concluding comments",
    ] {
        if let Some(relative) = tail.find(needle) {
            if marker + relative > marker {
                end = end.min(marker + relative);
            }
        }
    }
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    text.get(marker..end)
}

/// Citation ids (the number part of `pcitationN`) referenced in a fragment.
fn citation_marker_ids(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = Vec::new();
    let mut offset = 0;
    while let Some(relative) = lower[offset..].find("pcitation") {
        let position = offset + relative;
        let mut cursor = position + "pcitation".len();
        if lower[cursor..].starts_with("source") {
            cursor += "source".len();
        }
        let start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor > start {
            let id = html[start..cursor].to_string();
            if !out.contains(&id) {
                out.push(id);
            }
        }
        offset = cursor.max(position + 1);
    }
    out
}

/// Text inside the bold `***...***` citation marker of an extracted page.
fn extracted_citation_text(extracted: &str, id: &str) -> Option<String> {
    let needle = format!("id=\"pcitation{id}\"");
    let lower = extracted.to_ascii_lowercase();
    let position = lower.find(&needle.to_ascii_lowercase())?;
    let after = &extracted[position + needle.len()..];
    let strong_start = find_ci(after, "<strong", 0)?;
    let open_end_rel = after[strong_start..].find('>')?;
    let content_start = strong_start + open_end_rel + 1;
    let close_rel = find_ci(after, "</strong>", content_start)?;
    let text = html_plain(&after[content_start..close_rel]);
    let clean = text.trim().trim_matches('*').trim().to_string();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn page_keyword_prefix(token: &str) -> Option<usize> {
    let lower = token.to_lowercase();
    let candidates = [
        "páginas", "paginas", "página", "pagina", "págs.", "pags.", "pág.", "pag.",
        "págs", "pags", "pág", "pag", "pages", "page", "pp.", "p.", "pp", "p",
    ];
    for keyword in candidates {
        if let Some(rest) = lower.strip_prefix(keyword) {
            let acceptable = rest.is_empty()
                || rest
                    .chars()
                    .next()
                    .is_some_and(|character| character.is_ascii_digit());
            if acceptable {
                return Some(keyword.len());
            }
        }
    }
    None
}

fn parse_leading_page_range(text: &str) -> Option<(i32, i32, usize)> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    let first_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == first_start {
        return None;
    }
    let first: i32 = text[first_start..index].parse().ok()?;
    let mut end = index;
    let mut last = first;
    let mut cursor = index;
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if cursor < bytes.len() {
        if let Some(dash) = text[cursor..].chars().next() {
            if matches!(dash, '-' | '–' | '—') {
                let mut next = cursor + dash.len_utf8();
                while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                    next += 1;
                }
                let second_start = next;
                while next < bytes.len() && bytes[next].is_ascii_digit() {
                    next += 1;
                }
                if next > second_start {
                    if let Ok(second) = text[second_start..next].parse::<i32>() {
                        last = second;
                        end = next;
                    }
                }
            }
        }
    }
    if first <= 0 || last < first {
        return None;
    }
    Some((first, last, end))
}

fn number_keyword_prefix(token: &str) -> Option<usize> {
    let lower = token.to_lowercase();
    let candidates = [
        "lección", "leccion", "lesson", "capítulo", "capitulo", "chapter", "libro",
        "book", "lec.", "lec", "cap.", "cap", "ch.", "ch",
    ];
    for keyword in candidates {
        if let Some(rest) = lower.strip_prefix(keyword) {
            let after = rest.trim_start_matches(['.', ':', '-', ' ']);
            let acceptable = after.is_empty()
                || after
                    .chars()
                    .next()
                    .is_some_and(|character| character.is_ascii_digit());
            if acceptable {
                return Some(keyword.len());
            }
        }
    }
    None
}

fn parse_reference_number(tokens: &[&str], keyword_index: usize, prefix_len: usize) -> Option<i32> {
    let token_tail = tokens[keyword_index][prefix_len..].trim_start_matches(['.', ':', '-', ' ']);
    let digits = if !token_tail.is_empty() {
        let end = token_tail
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(token_tail.len());
        &token_tail[..end]
    } else {
        let next = tokens.get(keyword_index + 1)?;
        let end = next
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(next.len());
        &next[..end]
    };
    if digits.is_empty() {
        return None;
    }
    let value = digits.parse::<i32>().ok()?;
    if value > 0 {
        Some(value)
    } else {
        None
    }
}

/// Parse an extracted citation marker such as
/// `wcg págs. 102-103 De los días de los reyes...`, `lff lec. 33` or
/// `bt pág. 166 ...`.
fn parse_study_marker(marker: &str) -> Option<StudyPublicationRef> {
    let clean = marker.trim().trim_matches('*').trim();
    let mut split = clean.splitn(2, char::is_whitespace);
    let publication_raw = split.next()?.trim();
    if publication_raw.is_empty()
        || !publication_raw
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        return None;
    }
    let publication = publication_raw.to_ascii_lowercase();
    if matches!(
        publication.as_str(),
        "sjj" | "sjjm" | "syy" | "mwb" | "mwbv" | "w" | "wp"
    ) {
        return None;
    }
    let rest = split.next().unwrap_or("").trim();
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    for (index, token) in tokens.iter().enumerate() {
        let Some(prefix_len) = page_keyword_prefix(token) else {
            continue;
        };
        let token_tail = &token[prefix_len..];
        let tail = if !token_tail.trim().is_empty() {
            let mut value = token_tail.to_string();
            if index + 1 < tokens.len() {
                value.push(' ');
                value.push_str(&tokens[index + 1..].join(" "));
            }
            value
        } else {
            tokens[index + 1..].join(" ")
        };
        let Some((first, last, consumed)) = parse_leading_page_range(&tail) else {
            continue;
        };
        let title = tail[consumed..]
            .trim()
            .trim_start_matches(['.', ',', ':', ';'])
            .trim()
            .to_string();
        return Some(StudyPublicationRef {
            publication,
            first_page: first,
            last_page: last,
            number: None,
            title,
        });
    }
    for (index, token) in tokens.iter().enumerate() {
        let Some(prefix_len) = number_keyword_prefix(token) else {
            continue;
        };
        let Some(number) = parse_reference_number(&tokens, index, prefix_len) else {
            continue;
        };
        let token_tail = token[prefix_len..].trim_start_matches(['.', ':', '-', ' ']);
        let consumed_in_token = !token_tail.is_empty();
        let title_tokens = if consumed_in_token {
            &tokens[index + 1..]
        } else {
            tokens.get(index + 2..).unwrap_or(&[])
        };
        let title = clean_title_text(&title_tokens.join(" "));
        return Some(StudyPublicationRef {
            publication,
            first_page: 0,
            last_page: 0,
            number: Some(number),
            title,
        });
    }
    let title = clean_title_text(rest);
    if title.is_empty() {
        return None;
    }
    Some(StudyPublicationRef {
        publication,
        first_page: 0,
        last_page: 0,
        number: None,
        title,
    })
}

fn citation_link_text(section_html: &str, id: &str) -> Option<String> {
    let lower = section_html.to_ascii_lowercase();
    let needle = format!("#pcitation{id}");
    let mut offset = 0;
    while let Some(relative) = lower[offset..].find("<a") {
        let open = offset + relative;
        let after_name = open + "<a".len();
        if lower
            .as_bytes()
            .get(after_name)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'>')
        {
            offset = after_name;
            continue;
        }
        let Some(tag_end_relative) = section_html[after_name..].find('>') else {
            break;
        };
        let tag_end = after_name + tag_end_relative;
        let tag = &section_html[after_name..tag_end];
        let href = attr_value(tag, "href").unwrap_or_default();
        let href_lower = href.to_ascii_lowercase();
        let matches_id = href_lower.find(&needle).is_some_and(|position| {
            href_lower
                .as_bytes()
                .get(position + needle.len())
                .map_or(true, |byte| !byte.is_ascii_digit())
        });
        let text_start = tag_end + 1;
        let close = find_ci(section_html, "</a>", text_start)?;
        if matches_id {
            let text = html_plain(&section_html[text_start..close]);
            if !text.is_empty() {
                return Some(text);
            }
        }
        offset = close + "</a>".len();
    }
    None
}

fn has_study_scope_keyword(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "párr",
        "parrafo",
        "párrafo",
        "paragraph",
        "pars.",
        "recuadro",
        "sidebar",
        "box ",
        "boxes",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Citations from the Congregation Bible Study section that reference a study
/// publication. The workbook can change publication, so this is read from each
/// week's own citations instead of hardcoding a code. The extracted marker gives
/// the publication/pages, while the visible link text adds details such as the
/// paragraphs and boxes that belong to that specific week.
pub fn study_publication_refs(
    week_html: &str,
    extracted_html: Option<&str>,
) -> Vec<StudyPublicationRef> {
    let Some(section) = study_section_html(week_html) else {
        return Vec::new();
    };
    let Some(extracted) = extracted_html else {
        return Vec::new();
    };
    let mut groups: Vec<(StudyPublicationRef, Vec<String>)> = Vec::new();
    for id in citation_marker_ids(section) {
        let Some(marker) = extracted_citation_text(extracted, &id) else {
            continue;
        };
        let Some(reference) = parse_study_marker(&marker) else {
            continue;
        };
        let visible = citation_link_text(section, &id).unwrap_or_default();
        if let Some((_, fragments)) = groups
            .iter_mut()
            .find(|(existing, _)| *existing == reference)
        {
            if !visible.is_empty() && !fragments.contains(&visible) {
                fragments.push(visible);
            }
        } else {
            let fragments = if visible.is_empty() {
                Vec::new()
            } else {
                vec![visible]
            };
            groups.push((reference, fragments));
        }
    }
    let mut references = Vec::new();
    for (mut reference, fragments) in groups {
        let combined = fragments.join(" ");
        if !combined.is_empty() && has_study_scope_keyword(&combined) {
            if reference.title.is_empty() {
                reference.title = clean_title_text(&combined);
            } else if !reference.title.to_lowercase().contains(&combined.to_lowercase()) {
                reference.title = clean_title_text(&format!("{} {}", reference.title, combined));
            }
        }
        if !references.contains(&reference) {
            references.push(reference);
        }
    }
    references
}

/// Extract the song numbers mentioned in the week page, in order.
fn song_numbers_with_positions(text: &str) -> Vec<(usize, i32)> {
    let lower = text.to_lowercase();
    let needles = ["canción", "cancion", "song"];
    let mut out: Vec<(usize, i32)> = Vec::new();
    let mut offset = 0;
    while offset < lower.len() {
        let next = needles
            .iter()
            .filter_map(|needle| {
                lower[offset..]
                    .find(needle)
                    .map(|position| (offset + position, needle.len()))
            })
            .min_by_key(|(position, _)| *position);
        let Some((position, length)) = next else {
            break;
        };
        let start = position + length;
        let tail = &lower[start..];
        let digits: String = tail
            .chars()
            .skip_while(|c| c.is_whitespace())
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(number) = digits.parse::<i32>() {
            if number > 0 && !out.iter().any(|(_, seen)| *seen == number) {
                out.push((position, number));
            }
        }
        offset = start;
    }
    out
}

fn song_numbers(text: &str) -> Vec<i32> {
    song_numbers_with_positions(text)
        .into_iter()
        .map(|(_, number)| number)
        .collect()
}

/// Merge images, songs and videos in the order they are printed in the week
/// page, so the library preview matches the activity guide.
fn guide_items_for_week(text: &str, extracted: Option<&str>) -> Vec<GuideMedia> {
    let mut events: Vec<(usize, GuideMedia)> = Vec::new();
    for (position, name) in image_sources_with_positions(text) {
        events.push((position, GuideMedia::Image(name)));
    }
    for (position, number) in song_numbers_with_positions(text) {
        events.push((position, GuideMedia::Song(number)));
    }
    let mut seen_videos: HashSet<String> = HashSet::new();
    for (position, reference) in video_refs_with_positions(text) {
        let key = format!(
            "{}|{:?}|{}",
            reference.publication, reference.issue, reference.track
        );
        if seen_videos.insert(key) {
            events.push((position, GuideMedia::Video(reference)));
        }
    }
    if let Some(extra) = extracted {
        let base = text.len() + 1;
        for (position, reference) in video_refs_with_positions(extra) {
            let key = format!(
                "{}|{:?}|{}",
                reference.publication, reference.issue, reference.track
            );
            if seen_videos.insert(key) {
                events.push((base + position, GuideMedia::Video(reference)));
            }
        }
    }
    events.sort_by_key(|(position, _)| *position);
    events.into_iter().map(|(_, media)| media).collect()
}

fn last_numbered_part(window: &str) -> Option<usize> {
    let bytes = window.as_bytes();
    let mut result = None;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            if index + 1 < bytes.len() && bytes[index] == b'.' && bytes[index + 1] == b' ' {
                result = Some(start);
                index += 2;
            }
        } else {
            index += 1;
        }
    }
    result
}

/// Extract meeting parts and durations from a workbook week page.
fn extract_parts(text: &str) -> Vec<TimerPart> {
    let plain = unescape_html(&strip_tags(text));
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = plain.to_lowercase();
    let mut parts = Vec::new();
    let mut search = 0;
    while let Some(open_rel) = lower[search..].find('(') {
        let open = search + open_rel;
        let after = &plain[open + 1..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            search = open + 1;
            continue;
        }
        let rest = after[digits.len()..].trim_start();
        let rest_lower = rest.to_lowercase();
        if !(rest_lower.starts_with("min.")
            || rest_lower.starts_with("mins.")
            || rest_lower.starts_with("minuto")
            || rest_lower.starts_with("minutos"))
        {
            search = open + 1;
            continue;
        }
        let minutes: i32 = digits.parse().unwrap_or(0);
        if minutes <= 0 {
            search = open + 1;
            continue;
        }

        let mut window_start = open.saturating_sub(180);
        while window_start > 0 && !plain.is_char_boundary(window_start) {
            window_start -= 1;
        }
        let window = &plain[window_start..open];
        let window_lower = window.to_lowercase();
        let last_num = last_numbered_part(&window_lower);
        let intro = window_lower
            .rfind("palabras de introducción")
            .or_else(|| window_lower.rfind("palabras de introduccion"));
        let conclusion = window_lower
            .rfind("palabras de conclusión")
            .or_else(|| window_lower.rfind("palabras de conclusion"));
        let special = [
            (intro, "Palabras de introducción"),
            (conclusion, "Palabras de conclusión"),
        ]
        .into_iter()
        .filter_map(|(position, name)| position.map(|pos| (pos, name)))
        .max_by_key(|(position, _)| *position);

        let mut title: Option<String> = None;
        if let Some((position, name)) = special {
            if last_num.map_or(true, |number_position| position > number_position) {
                title = Some(name.to_string());
            }
        }
        if title.is_none() {
            if let Some(number_position) = last_num {
                let segment = &window[number_position..];
                let title_text = segment
                    .split_once(". ")
                    .map(|(_, text)| text)
                    .unwrap_or(segment)
                    .trim();
                if !title_text.is_empty() {
                    title = Some(title_text.to_string());
                }
            }
        }
        if title.is_none() {
            let segment = window.trim();
            if let Some(position) = segment.rfind(". ") {
                let text = segment[position + 2..].trim();
                if !text.is_empty() {
                    title = Some(text.to_string());
                }
            } else if !segment.is_empty() {
                title = Some(segment.to_string());
            }
        }

        if let Some(title) = title {
            let name = title.split_whitespace().collect::<Vec<_>>().join(" ");
            if !name.is_empty()
                && !parts
                    .iter()
                    .any(|part: &TimerPart| part.name == name && part.seconds == minutes * 60)
            {
                parts.push(TimerPart {
                    name,
                    seconds: minutes * 60,
                    consejo: false,
                });
            }
        }
        search = open + 1;
    }
    parts
}

/// Split the workbook into its weekly pages.
pub fn weeks_from_epub(epub: &[u8], issue: &str) -> Result<Vec<WeekMedia>, String> {
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    let mut pages: HashMap<String, String> = HashMap::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        if !name.to_ascii_lowercase().ends_with(".xhtml") {
            continue;
        }
        let stem = name
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".xhtml")
            .to_string();
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok() {
            pages.insert(stem, text);
        }
    }

    let issue_year: i32 = issue
        .get(0..4)
        .and_then(|part| part.parse().ok())
        .unwrap_or_else(|| chrono::Local::now().year());
    let issue_month: u32 = issue
        .get(4..6)
        .and_then(|part| part.parse().ok())
        .unwrap_or(1);

    let mut stems: Vec<String> = pages
        .keys()
        .filter(|stem| stem.len() == 9 && stem.chars().all(|c| c.is_ascii_digit()))
        .filter(|stem| {
            pages
                .get(*stem)
                .and_then(|text| first_h1(text))
                .and_then(|label| parse_first_date(&label, issue_year, issue_month))
                .is_some()
        })
        .cloned()
        .collect();
    stems.sort();
    if stems.is_empty() {
        return Err("El cuaderno no contiene páginas semanales".into());
    }

    let first_label = first_h1(&pages[&stems[0]]).unwrap_or_default();
    let first_start = parse_first_date(&first_label, issue_year, issue_month).ok_or_else(|| {
        format!(
            "No se pudo interpretar la fecha de la primera semana: {first_label}"
        )
    })?;

    let mut weeks = Vec::new();
    for (index, stem) in stems.iter().enumerate() {
        let text = pages.get(stem).cloned().unwrap_or_default();
        let label = first_h1(&text).unwrap_or_else(|| stem.clone());
        // Keep the workbook order: it is the order used in the meeting.
        let mut images = image_sources(&text);
        images.dedup();
        let songs = song_numbers(&text);
        let extracted = pages.get(&format!("{stem}-extracted")).map(String::as_str);
        let mut videos = parse_video_refs(&text);
        if let Some(extra) = extracted {
            for reference in parse_video_refs(extra) {
                if !videos.contains(&reference) {
                    videos.push(reference);
                }
            }
        }
        let guide_items = guide_items_for_week(&text, extracted);
        let study_refs = study_publication_refs(&text, extracted);
        let start = first_start + Duration::days(index as i64 * 7);
        let end = start + Duration::days(6);
        weeks.push(WeekMedia {
            index,
            label,
            page: stem.clone(),
            images,
            songs,
            videos,
            guide_items,
            study_refs,
            parts: extract_parts(&text),
            start,
            end,
        });
    }
    Ok(weeks)
}

/// The week that contains the given date (or the nearest one).
pub fn week_for_date<'a>(weeks: &'a [WeekMedia], date: NaiveDate) -> Option<&'a WeekMedia> {
    if let Some(week) = weeks
        .iter()
        .find(|week| date >= week.start && date <= week.end)
    {
        return Some(week);
    }
    weeks
        .iter()
        .rev()
        .find(|week| week.start <= date)
        .or_else(|| weeks.first())
}

/// The week that contains today. `JWM_MEETING_DATE=YYYY-MM-DD` can override the
/// date for testing (e.g. to preview next week's meeting).
pub fn current_week(weeks: &[WeekMedia]) -> Option<&WeekMedia> {
    week_for_date(weeks, reference_date())
}

fn reference_date() -> NaiveDate {
    std::env::var("JWM_MEETING_DATE")
        .ok()
        .and_then(|value| NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok())
        .unwrap_or_else(|| chrono::Local::now().date_naive())
}

/// The Saturday/Sunday of the current (or upcoming) weekend.
pub fn weekend_target_from(today: NaiveDate) -> NaiveDate {
    match today.weekday() {
        Weekday::Sat | Weekday::Sun => today,
        _ => {
            let days = (5 - today.weekday().num_days_from_monday() as i64).rem_euclid(7);
            today + Duration::days(days)
        }
    }
}

pub fn weekend_target_date() -> NaiveDate {
    weekend_target_from(reference_date())
}

/* ------------------------------------------------------- weekend study */

fn month_name_es(month: u32) -> &'static str {
    match month {
        1 => "enero",
        2 => "febrero",
        3 => "marzo",
        4 => "abril",
        5 => "mayo",
        6 => "junio",
        7 => "julio",
        8 => "agosto",
        9 => "septiembre",
        10 => "octubre",
        11 => "noviembre",
        _ => "diciembre",
    }
}

fn date_range_label(start: NaiveDate, end: NaiveDate) -> String {
    if start.year() == end.year() && start.month() == end.month() {
        format!(
            "{}-{} de {} de {}",
            start.day(),
            end.day(),
            month_name_es(start.month()),
            start.year()
        )
    } else if start.year() == end.year() {
        format!(
            "{} de {} - {} de {} de {}",
            start.day(),
            month_name_es(start.month()),
            end.day(),
            month_name_es(end.month()),
            start.year()
        )
    } else {
        format!(
            "{} de {} de {} - {} de {} de {}",
            start.day(),
            month_name_es(start.month()),
            start.year(),
            end.day(),
            month_name_es(end.month()),
            end.year()
        )
    }
}

/// Find the article date near the first month name.
fn study_date(text: &str, issue_year: i32, issue_month: u32) -> Option<NaiveDate> {
    // Strip markup first: attributes like `data-before-text="6"` would confuse
    // the day parser.
    let plain = unescape_html(&strip_tags(text));
    let lower = plain.to_lowercase();
    let (position, _) = first_month(&lower)?;
    let start = position.saturating_sub(32);
    let end = (position + 24).min(lower.len());
    if let Some(span) = lower.get(start..end) {
        if let Some(date) = parse_first_date(span, issue_year, issue_month) {
            return Some(date);
        }
    }
    let end = (position + 32).min(lower.len());
    lower
        .get(position..end)
        .and_then(|span| parse_first_date(span, issue_year, issue_month))
}

/// Split the study edition of *La Atalaya* into its weekly study articles.
pub fn study_weeks_from_epub(epub: &[u8], issue: &str) -> Result<Vec<StudyWeek>, String> {
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    let mut pages: HashMap<String, String> = HashMap::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        if !name.to_ascii_lowercase().ends_with(".xhtml") {
            continue;
        }
        let stem = name
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".xhtml")
            .to_string();
        if stem.contains("-extracted") {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok() {
            pages.insert(stem, text);
        }
    }

    let issue_year: i32 = issue
        .get(0..4)
        .and_then(|part| part.parse().ok())
        .unwrap_or_else(|| chrono::Local::now().year());
    let issue_month: u32 = issue
        .get(4..6)
        .and_then(|part| part.parse().ok())
        .unwrap_or(1);

    let mut weeks = Vec::new();
    for (stem, text) in pages {
        let Some(start) = study_date(&text, issue_year, issue_month) else {
            continue;
        };
        let songs = song_numbers(&text);
        if songs.is_empty() {
            continue;
        }
        let mut images = image_sources(&text);
        images.dedup();
        let title = first_h1(&text).unwrap_or_else(|| stem.clone());
        let parts = vec![
            TimerPart {
                name: "Palabras de introducción".into(),
                seconds: 60,
                consejo: false,
            },
            TimerPart {
                name: "Discurso público".into(),
                seconds: 1800,
                consejo: false,
            },
            TimerPart {
                name: format!("Estudio de La Atalaya: {title}"),
                seconds: 3600,
                consejo: false,
            },
            TimerPart {
                name: "Palabras de conclusión".into(),
                seconds: 180,
                consejo: false,
            },
        ];
        let end = start + Duration::days(6);
        weeks.push(StudyWeek {
            index: 0,
            label: date_range_label(start, end),
            title,
            page: stem,
            images,
            songs,
            parts,
            start,
            end,
        });
    }
    weeks.sort_by_key(|week| week.start);
    for (index, week) in weeks.iter_mut().enumerate() {
        week.index = index;
    }
    if weeks.is_empty() {
        return Err("El estudio de La Atalaya no contiene artículos semanales".into());
    }
    Ok(weeks)
}

/// Study article for the given weekend date.
pub fn study_week_for_date<'a>(
    weeks: &'a [StudyWeek],
    date: NaiveDate,
) -> Option<&'a StudyWeek> {
    if let Some(week) = weeks
        .iter()
        .find(|week| date >= week.start && date <= week.end)
    {
        return Some(week);
    }
    weeks
        .iter()
        .rev()
        .find(|week| week.start <= date)
        .or_else(|| weeks.first())
}

/// Study article for the current (or upcoming) weekend.
pub fn current_study_week(weeks: &[StudyWeek]) -> Option<&StudyWeek> {
    study_week_for_date(weeks, weekend_target_date())
}

/* -------------------------------------------------------------- files */

/// Find an already downloaded media file by publication/language/track so the
/// weekly sync reuses it instead of downloading another quality.
pub fn find_existing_media(
    root: &Path,
    publication: &str,
    language: &str,
    issue: Option<&str>,
    track: i32,
) -> Option<PathBuf> {
    if !root.is_dir() {
        return None;
    }
    let mut needles = vec![
        format!("{}_{}_{:03}", publication, language, track).to_ascii_lowercase(),
        format!("{}_{}_{:02}", publication, language, track).to_ascii_lowercase(),
        format!("{}_{}_{}", publication, language, track).to_ascii_lowercase(),
    ];
    if let Some(issue) = issue {
        if !issue.is_empty() {
            needles.push(
                format!("{}_{}_{}_{:02}", publication, language, issue, track)
                    .to_ascii_lowercase(),
            );
            needles.push(
                format!("{}_{}_{}_{:03}", publication, language, issue, track)
                    .to_ascii_lowercase(),
            );
        }
    }
    for entry in WalkDir::new(root)
        .max_depth(6)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let matches = needles.iter().any(|needle| {
            name.find(needle).is_some_and(|position| {
                let after = name[position + needle.len()..].chars().next();
                !matches!(after, Some(c) if c.is_ascii_digit())
            })
        });
        if matches {
            return Some(entry.path().to_path_buf());
        }
    }
    None
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut offset = 0;
    while let Some(relative) = lower[offset..].find(name) {
        let position = offset + relative;
        let before_ok = position == 0 || bytes[position - 1].is_ascii_whitespace();
        let after = position + name.len();
        if before_ok && bytes.get(after) == Some(&b'=') {
            let mut index = after + 1;
            while index < tag.len() && tag.as_bytes()[index].is_ascii_whitespace() {
                index += 1;
            }
            match tag.as_bytes().get(index).copied() {
                Some(quote @ (b'"' | b'\'')) => {
                    let start = index + 1;
                    if let Some(end_rel) = tag[start..].find(quote as char) {
                        return Some(unescape_html(&tag[start..start + end_rel]));
                    }
                    return None;
                }
                _ => {
                    let start = index;
                    let mut end = start;
                    while end < tag.len()
                        && !tag.as_bytes()[end].is_ascii_whitespace()
                        && tag.as_bytes()[end] != b'>'
                    {
                        end += 1;
                    }
                    if end > start {
                        return Some(unescape_html(&tag[start..end]));
                    }
                }
            }
        }
        offset = position + name.len();
        if offset >= lower.len() {
            break;
        }
    }
    None
}

fn img_tags(text: &str) -> Vec<(usize, usize, String)> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut offset = 0;
    while let Some(relative) = lower[offset..].find("<img") {
        let start = offset + relative;
        let after = start + 4;
        let next = lower.as_bytes().get(after).copied().unwrap_or(b'>');
        if !(next.is_ascii_whitespace() || next == b'>' || next == b'/') {
            offset = after;
            continue;
        }
        let Some(end_rel) = text[after..].find('>') else {
            break;
        };
        let end = after + end_rel + 1;
        out.push((start, end, text[after..end - 1].to_string()));
        offset = end;
    }
    out
}

fn is_inside_header(text: &str, tag_start: usize) -> bool {
    let before = text[..tag_start].to_ascii_lowercase();
    let open = before.rfind("<header");
    let close = before.rfind("</header>");
    open.is_some_and(|position| close.map_or(true, |closing| position > closing))
}

fn surrounding_figure(text: &str, tag_start: usize) -> Option<(usize, usize)> {
    let before = text[..tag_start].to_ascii_lowercase();
    let figure_open = before.rfind("<figure")?;
    if before
        .rfind("</figure>")
        .is_some_and(|position| position > figure_open)
    {
        return None;
    }
    let after = text[tag_start..].to_ascii_lowercase();
    let figure_close = after.find("</figure>")?;
    Some((
        figure_open,
        tag_start + figure_close + "</figure>".len(),
    ))
}

fn figure_caption(text: &str, tag_start: usize) -> String {
    let Some((start, end)) = surrounding_figure(text, tag_start) else {
        return String::new();
    };
    let figure = &text[start..end];
    let Some(cap_start) = find_ci(figure, "<figcaption", 0) else {
        return String::new();
    };
    let Some(open_end_rel) = figure[cap_start..].find('>') else {
        return String::new();
    };
    let inner_start = cap_start + open_end_rel + 1;
    let Some(cap_end) = find_ci(figure, "</figcaption>", inner_start) else {
        return String::new();
    };
    html_plain(&figure[inner_start..cap_end])
}

fn numeric_attribute_values(text: &str, marker: &str) -> Vec<i32> {
    let lower = text.to_ascii_lowercase();
    let needle = marker.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut offset = 0;
    while let Some(relative) = lower[offset..].find(&needle) {
        let position = offset + relative;
        let start = position + needle.len();
        let mut end = start;
        while end < text.len() && text.as_bytes()[end].is_ascii_digit() {
            end += 1;
        }
        if end > start {
            if let Ok(value) = text[start..end].parse::<i32>() {
                if !out.contains(&value) {
                    out.push(value);
                }
            }
        }
        offset = offset + relative + 1;
    }
    out
}

fn document_pages(text: &str) -> Vec<i32> {
    let mut pages = numeric_attribute_values(text, "data-no=\"");
    for value in numeric_attribute_values(text, "id=\"page") {
        if !pages.contains(&value) {
            pages.push(value);
        }
    }
    pages
}

fn document_heading(text: &str) -> String {
    if let Some(h1) = first_h1(text) {
        let cleaned = clean_title_text(&h1);
        if !cleaned.is_empty() {
            return cleaned;
        }
    }
    if let Some(title_start) = find_ci(text, "<title", 0) {
        if let Some(open_end_rel) = text[title_start..].find('>') {
            let inner_start = title_start + open_end_rel + 1;
            if let Some(end) = find_ci(text, "</title>", inner_start) {
                return clean_title_text(&text[inner_start..end]);
            }
        }
    }
    String::new()
}

fn document_title(text: &str) -> String {
    if let Some(title_start) = find_ci(text, "<title", 0) {
        if let Some(open_end_rel) = text[title_start..].find('>') {
            let inner_start = title_start + open_end_rel + 1;
            if let Some(end) = find_ci(text, "</title>", inner_start) {
                return clean_title_text(&text[inner_start..end]);
            }
        }
    }
    String::new()
}

fn normalize_label(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn label_starts_with_number(label: &str, number: i32) -> bool {
    let trimmed = label.trim_start();
    let mut digits = String::new();
    for character in trimmed.chars() {
        if character.is_ascii_digit() {
            digits.push(character);
        } else if digits.is_empty() && character.is_whitespace() {
            continue;
        } else {
            break;
        }
    }
    digits.parse::<i32>().ok() == Some(number)
}

#[derive(Debug, Clone)]
struct PublicationDocument {
    pages: Vec<i32>,
    heading: String,
    title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum BoxSelector {
    Code(String),
    Title(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct StudyScope {
    paragraph_ranges: Vec<(i32, i32)>,
    boxes: Vec<BoxSelector>,
}

impl StudyScope {
    fn is_empty(&self) -> bool {
        self.paragraph_ranges.is_empty() && self.boxes.is_empty()
    }
}

fn has_word_boundary_before(text: &str, position: usize) -> bool {
    text[..position]
        .chars()
        .next_back()
        .map_or(true, |character| !character.is_alphabetic())
}

fn has_word_boundary_after(text: &str, position: usize) -> bool {
    text[position..]
        .chars()
        .next()
        .map_or(true, |character| !character.is_alphabetic())
}

fn parse_paragraph_ranges_from_tail(tail: &str) -> Vec<(i32, i32)> {
    let mut ranges = Vec::new();
    let mut tokens = tail.split_whitespace().peekable();
    while let Some(raw_token) = tokens.next() {
        let token = raw_token.trim_matches(|character: char| {
            matches!(character, ',' | ';' | ':' | '.' | '(' | ')')
        });
        if token.is_empty() {
            continue;
        }
        let lower = token.to_lowercase();
        if matches!(lower.as_str(), "y" | "and" | "e") {
            let next_starts_number = tokens
                .peek()
                .is_some_and(|next| next.chars().next().is_some_and(|character| character.is_ascii_digit()));
            if next_starts_number {
                continue;
            }
            break;
        }
        let mut numbers = token.split(['-', '–', '—']);
        let Some(first_text) = numbers.next() else {
            break;
        };
        let Ok(first) = first_text.parse::<i32>() else {
            break;
        };
        if first <= 0 {
            break;
        }
        let second = numbers
            .next()
            .and_then(|value| value.parse::<i32>().ok())
            .filter(|value| *value >= first)
            .unwrap_or(first);
        ranges.push((first, second));
    }
    ranges
}

fn parse_paragraph_ranges(title: &str) -> Vec<(i32, i32)> {
    let lower = title.to_lowercase();
    let keywords = [
        "párrafos",
        "párrafo",
        "párrs.",
        "párrs",
        "párr.",
        "párr",
        "paragraphs",
        "paragraph",
        "pars.",
        "pars",
        "par.",
    ];
    let mut ranges = Vec::new();
    for keyword in keywords {
        let mut offset = 0;
        while let Some(relative) = lower[offset..].find(keyword) {
            let position = offset + relative;
            let end = position + keyword.len();
            if !has_word_boundary_before(&lower, position)
                || !has_word_boundary_after(&lower, end)
            {
                offset = end;
                continue;
            }
            let tail = title[end..].trim_start_matches(|character: char| {
                character.is_whitespace() || matches!(character, '.' | ':' | ',')
            });
            let parsed = parse_paragraph_ranges_from_tail(tail);
            if !parsed.is_empty() {
                for range in parsed {
                    if !ranges.contains(&range) {
                        ranges.push(range);
                    }
                }
                break;
            }
            offset = end;
        }
    }
    ranges
}

fn parse_box_selectors(title: &str) -> Vec<BoxSelector> {
    let lower = title.to_lowercase();
    let keywords = [
        "recuadros",
        "recuadro",
        "sidebars",
        "sidebar",
        "boxes",
        "box",
    ];
    let mut selectors = Vec::new();
    for keyword in keywords {
        let mut offset = 0;
        while let Some(relative) = lower[offset..].find(keyword) {
            let position = offset + relative;
            let end = position + keyword.len();
            if !has_word_boundary_before(&lower, position)
                || !has_word_boundary_after(&lower, end)
            {
                offset = end;
                continue;
            }
            let mut rest = title[end..].trim_start_matches(|character: char| {
                character.is_whitespace() || matches!(character, '.' | ':' | ',')
            });
            loop {
                rest = rest.trim_start_matches(|character: char| {
                    character.is_whitespace() || matches!(character, ',' | ';' | '.' | ':')
                });
                if rest.is_empty() {
                    break;
                }
                let first = rest.chars().next().unwrap();
                if matches!(first, '“' | '”' | '"' | '«' | '»' | '‘' | '’' | '\'') {
                    let closers: &[char] = match first {
                        '“' => &['”', '"'],
                        '«' => &['»'],
                        '‘' => &['’', '\''],
                        '\'' => &['\'', '’'],
                        '"' => &['"', '”'],
                        _ => &['”', '"'],
                    };
                    let after_open = &rest[first.len_utf8()..];
                    let close = after_open
                        .char_indices()
                        .find(|(_, character)| closers.contains(character))
                        .map(|(index, _)| index);
                    let Some(close) = close else {
                        break;
                    };
                    let content = &after_open[..close];
                    let normalized = normalize_label(content);
                    if !normalized.is_empty() {
                        let selector = BoxSelector::Title(normalized);
                        if !selectors.contains(&selector) {
                            selectors.push(selector);
                        }
                    }
                    let closing_len = after_open[close..]
                        .chars()
                        .next()
                        .map_or(0, |character| character.len_utf8());
                    rest = &after_open[close + closing_len..];
                } else if first.is_ascii_alphanumeric() {
                    let token_end = rest
                        .find(|character: char| {
                            character.is_whitespace()
                                || matches!(character, ',' | ';' | '.' | ':' | '“' | '”')
                        })
                        .unwrap_or(rest.len());
                    let raw_token = &rest[..token_end];
                    let token = raw_token.trim_matches(|character: char| {
                        matches!(character, ',' | ';' | '.' | ':' | '(' | ')')
                    });
                    let lower_token = token.to_lowercase();
                    if matches!(lower_token.as_str(), "y" | "and" | "e") {
                        rest = &rest[token_end..];
                        let next = rest.trim_start();
                        if next
                            .chars()
                            .next()
                            .is_some_and(|character| {
                                character.is_ascii_digit()
                                    || matches!(
                                        character,
                                        '“' | '”' | '"' | '«' | '‘' | '\''
                                    )
                            })
                        {
                            continue;
                        }
                        break;
                    }
                    let looks_like_code = token.chars().any(|character| character.is_ascii_digit())
                        && token.chars().any(|character| character.is_ascii_alphabetic());
                    if !looks_like_code {
                        break;
                    }
                    let selector = BoxSelector::Code(normalize_label(token));
                    if !selectors.contains(&selector) {
                        selectors.push(selector);
                    }
                    rest = &rest[token_end..];
                } else {
                    break;
                }

                let next = rest.trim_start();
                if let Some(after_separator) = next.strip_prefix(',') {
                    rest = after_separator;
                    continue;
                }
                if let Some(after_separator) = next.strip_prefix(';') {
                    rest = after_separator;
                    continue;
                }
                if next.chars().next().is_some_and(|character| character.is_ascii_digit()) {
                    rest = next;
                    continue;
                }
                let lower_next = next.to_lowercase();
                if lower_next.starts_with("y ")
                    || lower_next.starts_with("and ")
                    || lower_next.starts_with("e ")
                {
                    let skip = next
                        .char_indices()
                        .nth(1)
                        .map_or(next.len(), |(index, _)| index);
                    rest = &next[skip..];
                    let candidate = rest.trim_start();
                    if candidate.chars().next().is_some_and(|character| {
                        character.is_ascii_digit()
                            || matches!(
                                character,
                                '“' | '”' | '"' | '«' | '‘' | '\''
                            )
                    }) {
                        continue;
                    }
                }
                break;
            }
            offset = end;
        }
    }
    selectors
}

fn study_scope(reference: &StudyPublicationRef) -> StudyScope {
    StudyScope {
        paragraph_ranges: parse_paragraph_ranges(&reference.title),
        boxes: parse_box_selectors(&reference.title),
    }
}

#[derive(Debug, Clone)]
struct BoxRegion {
    start: usize,
    end: usize,
    code: Option<String>,
    title: String,
}

fn div_element_end(lower: &str, start: usize) -> usize {
    let mut depth = 0usize;
    let mut cursor = start;
    while cursor < lower.len() {
        let next_open = lower[cursor..]
            .find("<div")
            .map(|relative| cursor + relative)
            .filter(|position| {
                lower.as_bytes().get(position + 4).is_some_and(|byte| {
                    byte.is_ascii_whitespace() || *byte == b'>' || *byte == b'/'
                })
            });
        let next_close = lower[cursor..]
            .find("</div")
            .map(|relative| cursor + relative);
        match (next_open, next_close) {
            (Some(open), Some(close)) if close < open => {
                depth = depth.saturating_sub(1);
                cursor = close + "</div".len();
                if depth == 0 {
                    return lower[cursor..]
                        .find('>')
                        .map_or(cursor, |relative| cursor + relative + 1);
                }
            }
            (Some(open), _) => {
                depth += 1;
                cursor = open + "<div".len();
            }
            (None, Some(close)) => {
                depth = depth.saturating_sub(1);
                cursor = close + "</div".len();
                if depth == 0 {
                    return lower[cursor..]
                        .find('>')
                        .map_or(cursor, |relative| cursor + relative + 1);
                }
            }
            (None, None) => break,
        }
    }
    lower.len()
}

fn box_regions(text: &str) -> Vec<BoxRegion> {
    let lower = text.to_ascii_lowercase();
    let mut regions = Vec::new();
    let mut offset = 0;
    while let Some(relative) = lower[offset..].find("boxsupplement") {
        let class_position = offset + relative;
        let Some(div_start) = lower[..class_position].rfind("<div") else {
            offset = class_position + "boxsupplement".len();
            continue;
        };
        let end = div_element_end(&lower, div_start);
        if end > div_start {
            let region_lower = &lower[div_start..end];
            if let Some(title_relative) = region_lower.find("boxttl") {
                let title_class = div_start + title_relative;
                let title_div_start = lower[..title_class].rfind("<div").unwrap_or(div_start);
                let title_end = div_element_end(&lower, title_div_start).min(end);
                let plain = html_plain(&text[title_div_start..title_end]);
                let mut parts = plain.splitn(2, char::is_whitespace);
                let first = parts.next().unwrap_or("");
                let remaining = parts.next().unwrap_or("");
                let looks_like_code = first.chars().any(|character| character.is_ascii_digit())
                    && first.chars().any(|character| character.is_ascii_alphabetic());
                let (code, title) = if looks_like_code {
                    (Some(normalize_label(first)), normalize_label(remaining))
                } else {
                    (None, normalize_label(&plain))
                };
                regions.push(BoxRegion {
                    start: div_start,
                    end,
                    code,
                    title,
                });
            }
        }
        offset = end.max(class_position + "boxsupplement".len());
    }
    regions
}

fn paragraph_markers(text: &str) -> Vec<(usize, i32)> {
    let lower = text.to_ascii_lowercase();
    let mut markers = Vec::new();
    let mut offset = 0;
    while let Some(relative) = lower[offset..].find("data-pnum") {
        let position = offset + relative;
        let after = &text[position + "data-pnum".len()..];
        let after = after.trim_start();
        let Some(rest) = after.strip_prefix('=') else {
            offset = position + "data-pnum".len();
            continue;
        };
        let rest = rest.trim_start();
        let Some(quote) = rest.chars().next().filter(|character| *character == '"' || *character == '\'')
        else {
            offset = position + "data-pnum".len();
            continue;
        };
        let body = &rest[quote.len_utf8()..];
        let end = body.find(quote).unwrap_or(body.len());
        if let Ok(number) = body[..end].trim().parse::<i32>() {
            markers.push((position, number));
        }
        offset = position + "data-pnum".len();
    }
    markers
}

fn box_matches(box_region: &BoxRegion, selector: &BoxSelector) -> bool {
    match selector {
        BoxSelector::Code(code) => box_region
            .code
            .as_deref()
            .is_some_and(|candidate| candidate == code),
        BoxSelector::Title(title) => {
            box_region.title == *title
                || normalize_label(&box_region.title) == normalize_label(title)
        }
    }
}

fn scope_matches_image(
    scope: &StudyScope,
    position: usize,
    regions: &[BoxRegion],
    markers: &[(usize, i32)],
) -> bool {
    if scope.is_empty() {
        return true;
    }
    let containing_box = regions
        .iter()
        .find(|region| region.start <= position && position < region.end);
    let first_marker = markers.first();
    let min_paragraph = markers.iter().map(|(_, number)| *number).min();
    let has_paragraphs = !markers.is_empty();
    let has_boxes = !regions.is_empty();

    if first_marker.is_some_and(|(first_position, _)| position < *first_position) {
        // Front matter (chapter title/overview/table) belongs to the first
        // study week, which covers the opening paragraphs.
        if scope.paragraph_ranges.is_empty() {
            return false;
        }
        if !has_paragraphs {
            return true;
        }
        let opening = min_paragraph.unwrap_or(1);
        return scope
            .paragraph_ranges
            .iter()
            .any(|(first, _)| *first <= opening);
    }

    if let Some(box_region) = containing_box {
        if scope.boxes.is_empty() {
            return false;
        }
        if !has_boxes {
            return true;
        }
        return scope
            .boxes
            .iter()
            .any(|selector| box_matches(box_region, selector));
    }

    if scope.paragraph_ranges.is_empty() {
        return false;
    }
    if !has_paragraphs {
        return true;
    }
    let paragraph = markers
        .iter()
        .rev()
        .find(|(marker_position, _)| *marker_position <= position)
        .map(|(_, number)| *number);
    paragraph.is_some_and(|number| {
        scope
            .paragraph_ranges
            .iter()
            .any(|(first, last)| number >= *first && number <= *last)
    })
}

impl PublicationDocument {
    fn matches(&self, reference: &StudyPublicationRef) -> bool {
        if reference.first_page > 0
            && reference.last_page >= reference.first_page
            && self.pages.iter().any(|page| {
                *page >= reference.first_page && *page <= reference.last_page
            })
        {
            return true;
        }
        if let Some(number) = reference.number {
            if label_starts_with_number(&self.title, number)
                || label_starts_with_number(&self.heading, number)
            {
                return true;
            }
        }
        let wanted = normalize_label(&reference.title);
        if wanted.chars().count() >= 3 {
            for label in [&self.title, &self.heading] {
                let normalized = normalize_label(label);
                if normalized.is_empty() {
                    continue;
                }
                if normalized == wanted {
                    return true;
                }
                // Publication chapter titles often start with the chapter
                // number ("22 Necesitó valor...") while the citation omits it.
                let without_number: String = label
                    .trim_start()
                    .trim_start_matches(|character: char| character.is_ascii_digit())
                    .trim_start_matches(['.', ')', ':', '-', ' '])
                    .to_string();
                if !without_number.is_empty() && normalize_label(&without_number) == wanted {
                    return true;
                }
            }
        }
        false
    }
}

/// Extract the images used on the cited pages of a study publication EPUB and
/// write them into `dest`. Titles come from the image alt text or figure
/// caption when available, so the library cards are readable.
pub fn extract_publication_images(
    epub: &[u8],
    dest: &Path,
    citations: &[StudyPublicationRef],
) -> Result<Vec<PublicationImage>, String> {
    if citations.is_empty() {
        return Ok(Vec::new());
    }
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    let mut docs: Vec<(String, String)> = Vec::new();
    let mut image_paths: HashMap<String, String> = HashMap::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        let lower = name.to_ascii_lowercase();
        let extension = lower.rsplit('.').next().unwrap_or("");
        if lower.ends_with(".xhtml") || lower.ends_with(".html") {
            if lower.contains("-extracted")
                || lower.ends_with("toc.xhtml")
                || lower.ends_with("pagenav.xhtml")
                || lower.ends_with("cover.xhtml")
            {
                continue;
            }
            let mut text = String::new();
            if file.read_to_string(&mut text).is_ok() {
                docs.push((name, text));
            }
        } else if matches!(extension, "jpg" | "jpeg" | "png" | "webp" | "gif" | "svg") {
            if let Some(file_name) = name.rsplit('/').next() {
                image_paths.insert(file_name.to_string(), name);
            }
        }
    }

    let documents: Vec<PublicationDocument> = docs
        .iter()
        .map(|(_, text)| PublicationDocument {
            pages: document_pages(text),
            heading: document_heading(text),
            title: document_title(text),
        })
        .collect();

    let mut selected = vec![false; docs.len()];
    let mut selected_order: Vec<usize> = Vec::new();
    let mut selections: Vec<(bool, Vec<StudyScope>)> = vec![(false, Vec::new()); docs.len()];
    for citation in citations {
        let scope = study_scope(citation);
        for (index, document) in documents.iter().enumerate() {
            if document.matches(citation) {
                if !selected[index] {
                    selected[index] = true;
                    selected_order.push(index);
                }
                if scope.is_empty() {
                    selections[index].0 = true;
                } else if !selections[index].1.contains(&scope) {
                    selections[index].1.push(scope.clone());
                }
            }
        }
    }

    let mut images: Vec<PublicationImage> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for index in selected_order {
        let (_, text) = &docs[index];
        let all_images = selections[index].0;
        let scopes = &selections[index].1;
        let regions = if all_images { Vec::new() } else { box_regions(text) };
        let markers = if all_images { Vec::new() } else { paragraph_markers(text) };
        let heading = if !documents[index].heading.is_empty() {
            documents[index].heading.clone()
        } else {
            documents[index].title.clone()
        };
        let mut ordinal = 0usize;
        for (tag_start, _tag_end, tag) in img_tags(text) {
            if !all_images
                && !scopes
                    .iter()
                    .any(|scope| scope_matches_image(scope, tag_start, &regions, &markers))
            {
                continue;
            }
            let Some(src) = attr_value(&tag, "src") else {
                continue;
            };
            let src = src.trim();
            let file_name = src
                .rsplit('/')
                .next()
                .unwrap_or("")
                .split('?')
                .next()
                .unwrap_or("")
                .to_string();
            if file_name.is_empty() {
                continue;
            }
            let extension = file_name
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(extension.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif") {
                continue;
            }
            let alt = attr_value(&tag, "alt").unwrap_or_default().trim().to_string();
            let class = attr_value(&tag, "class").unwrap_or_default();
            // The thin decorative strip repeated in each chapter header has
            // no alt text and is not a teaching image.
            if alt.is_empty()
                && is_inside_header(text, tag_start)
                && class.to_ascii_lowercase().contains("suppresszoom")
            {
                continue;
            }
            ordinal += 1;
            if !seen.insert(file_name.clone()) {
                continue;
            }
            let caption = figure_caption(text, tag_start);
            let title = if !alt.is_empty() {
                clean_title_text(&alt)
            } else if !caption.is_empty() {
                clean_title_text(&caption)
            } else if !heading.is_empty() {
                format!("{heading} (imagen {ordinal})")
            } else {
                clean_title_text(&file_name)
            };
            images.push(PublicationImage {
                name: file_name,
                title,
            });
        }
    }

    fs::create_dir_all(dest).map_err(|e| format!("No se pudo crear {dest:?}: {e}"))?;
    let mut written = Vec::new();
    for image in images {
        let Some(entry_path) = image_paths.get(&image.name).cloned() else {
            continue;
        };
        let mut file = archive
            .by_name(&entry_path)
            .map_err(|e| format!("No se pudo leer la imagen {entry_path}: {e}"))?;
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            continue;
        }
        let target = dest.join(&image.name);
        if fs::write(&target, bytes).is_err() {
            continue;
        }
        written.push(image);
    }
    Ok(written)
}

/// Extract the workbook images into `dest` and return their file names.
pub fn extract_images(epub: &[u8], dest: &Path) -> Result<Vec<String>, String> {
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    fs::create_dir_all(dest).map_err(|e| format!("No se pudo crear {dest:?}: {e}"))?;
    let mut names = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        if !name.starts_with("OEBPS/images/") {
            continue;
        }
        let Some(file_name) = name.rsplit('/').next() else {
            continue;
        };
        let extension = file_name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif") {
            continue;
        }
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            continue;
        }
        let target = dest.join(file_name);
        if fs::write(&target, bytes).is_ok() {
            names.push(file_name.to_string());
        }
    }
    names.sort();
    Ok(names)
}

/// Build the high-resolution (`xl`) CDN URL for an image extracted from a
/// publication EPUB. The EPUB stores low-quality previews named like
/// `202026408_univ_cnt_1.jpg`; jw.org serves the full-quality version at
/// `https://cms-imgp.jw-cdn.org/img/p/<pub>/<language>/art/<name>_xl.<ext>`.
pub fn xl_image_url(name: &str) -> Option<String> {
    let file_name = name.trim();
    if file_name.is_empty() || file_name.contains('/') || file_name.contains('\\') {
        return None;
    }
    let (stem, extension) = file_name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    if !matches!(extension.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif") {
        return None;
    }
    let mut parts = stem.splitn(3, '_');
    let publication = parts.next().unwrap_or_default();
    let language = parts.next().unwrap_or_default();
    let rest = parts.next().unwrap_or_default();
    let valid_part = |value: &str| {
        !value.is_empty()
            && value
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-')
    };
    if !valid_part(publication) || !valid_part(language) || rest.is_empty() {
        return None;
    }
    Some(format!(
        "https://cms-imgp.jw-cdn.org/img/p/{publication}/{language}/art/{stem}_xl.{extension}"
    ))
}

/// Extract only the requested image files (used for the current week).
/// Read every XHTML document of an EPUB as `(entry_name, text)`.
pub fn read_epub_xhtml(epub: &[u8]) -> Result<Vec<(String, String)>, String> {
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    let mut docs = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        if !name.to_ascii_lowercase().ends_with(".xhtml") {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok() {
            docs.push((name, text));
        }
    }
    Ok(docs)
}

/// Extract the Bible references from one page of a workbook/study EPUB.
pub fn extract_page_scriptures(epub: &[u8], page: &str) -> Result<Vec<ScriptureRef>, String> {
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    let wanted = page.trim().trim_end_matches(".xhtml");
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        let file_name = name.rsplit('/').next().unwrap_or("");
        let stem = file_name.trim_end_matches(".xhtml");
        if !stem.eq_ignore_ascii_case(wanted) {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok() {
            return Ok(scriptures::extract_bible_references(&text));
        }
    }
    Err(format!("No se encontró la página {page} en el EPUB"))
}

/// Extract the Bible references cited by the selected publication documents
/// (for example the `wcg` pages used in the Congregation Bible Study).
pub fn extract_publication_scriptures(
    epub: &[u8],
    citations: &[StudyPublicationRef],
) -> Result<Vec<ScriptureRef>, String> {
    if citations.is_empty() {
        return Ok(Vec::new());
    }
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    let mut docs: Vec<(String, String)> = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".xhtml") || lower.ends_with(".html")) {
            continue;
        }
        if lower.contains("-extracted")
            || lower.ends_with("toc.xhtml")
            || lower.ends_with("pagenav.xhtml")
            || lower.ends_with("cover.xhtml")
        {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_ok() {
            docs.push((name, text));
        }
    }
    let documents: Vec<PublicationDocument> = docs
        .iter()
        .map(|(_, text)| PublicationDocument {
            pages: document_pages(text),
            heading: document_heading(text),
            title: document_title(text),
        })
        .collect();
    let mut selected = vec![false; docs.len()];
    let mut selected_order: Vec<usize> = Vec::new();
    for citation in citations {
        for (index, document) in documents.iter().enumerate() {
            if document.matches(citation) && !selected[index] {
                selected[index] = true;
                selected_order.push(index);
            }
        }
    }
    let mut combined = String::new();
    for index in selected_order {
        combined.push_str(&docs[index].1);
        combined.push('\n');
    }
    Ok(scriptures::extract_bible_references(&combined))
}

pub fn extract_images_named(
    epub: &[u8],
    dest: &Path,
    wanted: &[String],
) -> Result<Vec<String>, String> {
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let wanted_order: Vec<&str> = wanted.iter().map(|name| name.as_str()).collect();
    let wanted: HashSet<&str> = wanted_order.iter().copied().collect();
    let reader = Cursor::new(epub);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("EPUB no válido: {e}"))?;
    fs::create_dir_all(dest).map_err(|e| format!("No se pudo crear {dest:?}: {e}"))?;
    let mut written = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| format!("No se pudo leer el EPUB: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("EPUB no válido: {e}"))?
            .to_string();
        let Some(file_name) = name.rsplit('/').next() else {
            continue;
        };
        if !wanted.contains(file_name) {
            continue;
        }
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            continue;
        }
        let target = dest.join(file_name);
        if fs::write(&target, bytes).is_ok() {
            written.push(file_name.to_string());
        }
    }
    written.sort_by_key(|name| {
        wanted_order
            .iter()
            .position(|wanted_name| *wanted_name == name.as_str())
            .unwrap_or(usize::MAX)
    });
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_xl_cdn_urls_for_epub_images() {
        assert_eq!(
            xl_image_url("202026408_univ_cnt_1.jpg").as_deref(),
            Some(
                "https://cms-imgp.jw-cdn.org/img/p/202026408/univ/art/202026408_univ_cnt_1_xl.jpg"
            )
        );
        assert_eq!(
            xl_image_url("1102025964_S_cnt_1.jpg").as_deref(),
            Some(
                "https://cms-imgp.jw-cdn.org/img/p/1102025964/S/art/1102025964_S_cnt_1_xl.jpg"
            )
        );
        assert_eq!(
            xl_image_url("2026601_univ_cnt_1.jpg").as_deref(),
            Some(
                "https://cms-imgp.jw-cdn.org/img/p/2026601/univ/art/2026601_univ_cnt_1_xl.jpg"
            )
        );
        assert!(xl_image_url("cover.jpg").is_none());
        assert!(xl_image_url("../secret_univ_cnt_1.jpg").is_none());
        assert!(xl_image_url("202026408_univ_cnt_1.svg").is_none());
    }

    #[test]
    fn parses_meeting_video_links() {
        let text = r#"
            <a href="https://www.jw.org/finder?lank=pub-mwbv_202611_1_VIDEO&amp;wtlocale=S">v</a>
            <a href="https://www.jw.org/finder?lank=pub-osg_16_VIDEO&amp;wtlocale=S">c</a>
            <a href="https://www.jw.org/finder?lank=pub-jwb_201903_3_VIDEO&amp;wtlocale=S">v</a>
            <a href="https://www.jw.org/finder?lank=pub-lffv_201_VIDEO&amp;wtlocale=S">v</a>
        "#;
        let refs = parse_video_refs(text);
        assert_eq!(refs.len(), 4);
        assert_eq!(refs[0].publication, "mwbv");
        assert_eq!(refs[0].issue.as_deref(), Some("202611"));
        assert_eq!(refs[0].track, 1);
        assert_eq!(refs[1].publication, "osg");
        assert_eq!(refs[1].issue, None);
        assert_eq!(refs[1].track, 16);
        assert_eq!(refs[2].publication, "jwb");
        assert_eq!(refs[2].issue.as_deref(), Some("201903"));
        assert_eq!(refs[3].publication, "lffv");
        assert_eq!(refs[3].track, 201);
    }

    #[test]
    fn ignores_non_video_links() {
        let text = r#"<a href="https://www.jw.org/finder?lank=pub-mwb_202611_1&amp;wtlocale=S">x</a>"#;
        assert!(parse_video_refs(text).is_empty());
    }

    #[test]
    fn parses_spanish_week_dates() {
        let cases = [
            ("7-13 DE DICIEMBRE", 12, 7),
            ("30 DE NOVIEMBRE A 6 DE DICIEMBRE", 11, 30),
            ("28 DE DICIEMBRE DE 2026 A 3 DE ENERO DE 2027", 12, 28),
            ("2-8 DE NOVIEMBRE", 11, 2),
        ];
        for (label, month, day) in cases {
            let date = parse_first_date(label, 2026, 11).unwrap();
            assert_eq!(date.month(), month, "{label}");
            assert_eq!(date.day(), day, "{label}");
        }
    }

    #[test]
    fn parses_week_song_numbers() {
        let text = "Canción 71 y oración | Canción 161 | Canción 7 y oración";
        assert_eq!(song_numbers(text), vec![71, 161, 7]);
    }

    #[test]
    fn parses_study_date_window() {
        let label = "emostrar agradecimiento 7-13 de diciembre de 2026 canció";
        let date = parse_first_date(label, 2026, 10).unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2026, 12, 7).unwrap());
    }

    #[test]
    fn weekend_target_is_saturday_or_sunday() {
        let friday = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(
            weekend_target_from(friday),
            NaiveDate::from_ymd_opt(2026, 12, 12).unwrap()
        );
        let sunday = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        assert_eq!(weekend_target_from(sunday), sunday);
        let monday = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(
            weekend_target_from(monday),
            NaiveDate::from_ymd_opt(2026, 12, 19).unwrap()
        );
    }

    #[test]
    fn parses_congregation_bible_study_publication_refs() {
        let week = r##"
            <h3><strong>7. Seamos mejores maestros</strong></h3>
            <p><em>lmd</em> lec. 1</p>
            <h3><strong>8. Estudio bíblico de la congregación</strong></h3>
            <p>(30 mins.) <span id="pcitationsource10"></span><a href="week-extracted.xhtml#pcitation10"><em>lff</em> introducción a la sección 2</a>, <span id="pcitationsource11"></span><a href="week-extracted.xhtml#pcitation11">línea de tiempo</a> y <span id="pcitationsource12"></span><a href="week-extracted.xhtml#pcitation12">cap. 22</a>.</p>
            <h3><strong>Palabras de conclusión</strong></h3>
            <p><span id="pcitationsource13"></span><a href="week-extracted.xhtml#pcitation13">sjj canción 154</a></p>
        "##;
        let extracted = r##"
            <p><span id="pcitation10"></span><strong>***lff págs. 12-13 Introducción a la sección 2***</strong></p>
            <p><span id="pcitation11"></span><strong>***lff págs. 14-15 Línea de tiempo***</strong></p>
            <p><span id="pcitation12"></span><strong>***lff págs. 16-19 Capítulo 22***</strong></p>
        "##;
        let refs = study_publication_refs(week, Some(extracted));
        assert_eq!(
            refs,
            vec![
                StudyPublicationRef {
                    publication: "lff".into(),
                    first_page: 12,
                    last_page: 13,
                    number: None,
                    title: "Introducción a la sección 2".into(),
                },
                StudyPublicationRef {
                    publication: "lff".into(),
                    first_page: 14,
                    last_page: 15,
                    number: None,
                    title: "Línea de tiempo".into(),
                },
                StudyPublicationRef {
                    publication: "lff".into(),
                    first_page: 16,
                    last_page: 19,
                    number: None,
                    title: "Capítulo 22".into(),
                },
            ]
        );
    }

    #[test]
    fn parses_english_study_publication_refs() {
        let week = r##"
            <h3><strong>8. Congregation Bible Study</strong></h3>
            <p><span id="pcitationsource4"></span><a href="week-extracted.xhtml#pcitation4">chapter 22</a></p>
            <h3><strong>Concluding Comments</strong></h3>
        "##;
        let extracted = r##"
            <p><span id="pcitation4"></span><strong>***wcg pp. 106-109 He Needed Courage to Be Loyal***</strong></p>
        "##;
        let refs = study_publication_refs(week, Some(extracted));
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].publication, "wcg");
        assert_eq!((refs[0].first_page, refs[0].last_page), (106, 109));
        assert_eq!(refs[0].title, "He Needed Courage to Be Loyal");
    }

    #[test]
    fn parses_lesson_and_section_review_references() {
        let week = r##"
            <h3><strong>8. Estudio bíblico de la congregación</strong></h3>
            <p><span id="pcitationsource9"></span><a href="week-extracted.xhtml#pcitation9"><em>lff</em> lección 33</a> y <span id="pcitationsource10"></span><a href="week-extracted.xhtml#pcitation10"><em>lff</em> sección 2 repaso</a></p>
            <h3><strong>Palabras de conclusión</strong></h3>
        "##;
        let extracted = r##"
            <p><span id="pcitation9"></span><strong>***lff lec. 33***</strong></p>
            <p><span id="pcitation10"></span><strong>***lff Repaso | Sección 2***</strong></p>
        "##;
        let refs = study_publication_refs(week, Some(extracted));
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].publication, "lff");
        assert_eq!(refs[0].number, Some(33));
        assert_eq!(refs[0].first_page, 0);
        assert_eq!(refs[1].publication, "lff");
        assert_eq!(refs[1].number, None);
        assert_eq!(refs[1].title, "Repaso | Sección 2");
    }

    #[test]
    fn parses_book_number_study_citations() {
        let reference = parse_study_marker("gwt libro 26 párrs. 1-6 y recuadro 26-A")
            .expect("study reference");
        assert_eq!(reference.publication, "gwt");
        assert_eq!(reference.number, Some(26));
        let document = PublicationDocument {
            pages: vec![],
            heading: "Ezequiel".into(),
            title: "26 Ezequiel".into(),
        };
        assert!(document.matches(&reference));
    }

    #[test]
    fn reads_real_2027_study_publication_images_when_provided() {
        let Ok(workbook_path) = std::env::var("MWB_2027_EPUB_TEST") else {
            return;
        };
        let Ok(publication_path) = std::env::var("GWT_EPUB_TEST") else {
            return;
        };
        let workbook = std::fs::read(workbook_path).expect("read 2027 workbook");
        let weeks = weeks_from_epub(&workbook, "202701").expect("parse 2027 workbook");
        let publication = std::fs::read(publication_path).expect("read gwt epub");
        let expected = [
            (
                5,
                vec![
                    "1102026526_univ_cnt_2.jpg",
                    "1102026526_S_cnt_3.jpg",
                ],
            ),
            (
                12,
                vec![
                    "1102026526_univ_cnt_4.jpg",
                    "1102026526_S_cnt_5.jpg",
                ],
            ),
            (19, vec!["1102026526_S_cnt_6.jpg"]),
            (26, vec![]),
        ];
        for (day, expected_names) in expected {
            let week = week_for_date(&weeks, NaiveDate::from_ymd_opt(2027, 1, day).unwrap())
                .expect("January week");
            assert_eq!(week.study_refs.len(), 1, "week {day}: {:?}", week.study_refs);
            assert_eq!(week.study_refs[0].publication, "gwt");
            assert_eq!(week.study_refs[0].number, Some(26));
            let destination = tempfile::tempdir().expect("tempdir");
            let images =
                extract_publication_images(&publication, destination.path(), &week.study_refs)
                    .expect("extract gwt images");
            let names: Vec<String> = images.iter().map(|image| image.name.clone()).collect();
            assert_eq!(names, expected_names, "week {day}");
            assert!(images
                .iter()
                .all(|image| image.name.starts_with("1102026526_")));
        }
    }

    #[test]
    fn matches_publication_documents_by_pages_number_and_title() {
        let lesson = PublicationDocument {
            pages: vec![137, 138, 139, 140],
            heading: "Lo que logrará el Reino de Dios".into(),
            title: "33 Lo que logrará el Reino de Dios".into(),
        };
        let review = PublicationDocument {
            pages: vec![141],
            heading: "Repaso | Sección 2".into(),
            title: "Repaso | Sección 2".into(),
        };
        let page_ref = StudyPublicationRef {
            publication: "bt".into(),
            first_page: 138,
            last_page: 139,
            number: None,
            title: "Estoy limpio de la sangre de todo hombre".into(),
        };
        assert!(lesson.matches(&page_ref));
        let lesson_ref = StudyPublicationRef {
            publication: "lff".into(),
            first_page: 0,
            last_page: 0,
            number: Some(33),
            title: String::new(),
        };
        assert!(lesson.matches(&lesson_ref));
        assert!(!review.matches(&lesson_ref));
        let review_ref = StudyPublicationRef {
            publication: "lff".into(),
            first_page: 0,
            last_page: 0,
            number: None,
            title: "Repaso | Sección 2".into(),
        };
        assert!(review.matches(&review_ref));
        let section_intro = PublicationDocument {
            pages: vec![54],
            heading: "Sección 2".into(),
            title: "Sección 2".into(),
        };
        assert!(!section_intro.matches(&review_ref));
        let numbered_title = StudyPublicationRef {
            publication: "wcg".into(),
            first_page: 0,
            last_page: 0,
            number: None,
            title: "Necesitó valor para ser leal".into(),
        };
        let chapter = PublicationDocument {
            pages: vec![106],
            heading: "Necesitó valor para ser leal".into(),
            title: "22 Necesitó valor para ser leal".into(),
        };
        assert!(chapter.matches(&numbered_title));
    }

    #[test]
    fn reads_real_lesson_publication_images_when_provided() {
        let Ok(workbook_path) = std::env::var("MWB_2023_EPUB_TEST") else {
            return;
        };
        let Ok(publication_path) = std::env::var("LFF_EPUB_TEST") else {
            return;
        };
        let workbook = std::fs::read(workbook_path).expect("read 2023 workbook");
        let weeks = weeks_from_epub(&workbook, "202301").expect("parse 2023 weeks");
        let week = week_for_date(
            &weeks,
            NaiveDate::from_ymd_opt(2023, 1, 3).unwrap(),
        )
        .expect("week 33");
        assert_eq!(week.study_refs.len(), 1);
        assert_eq!(week.study_refs[0].publication, "lff");
        assert_eq!(week.study_refs[0].number, Some(33));
        let publication = std::fs::read(publication_path).expect("read lff epub");
        let destination = tempfile::tempdir().expect("tempdir");
        let images =
            extract_publication_images(&publication, destination.path(), &week.study_refs)
                .expect("extract lesson images");
        assert!(!images.is_empty(), "lesson images");
        assert!(images
            .iter()
            .all(|image| image.name.starts_with("1102021233_")));
    }

    #[test]
    fn reads_real_study_publication_images_when_provided() {
        let Ok(workbook_path) = std::env::var("MWB_EPUB_TEST") else {
            return;
        };
        let Ok(publication_path) = std::env::var("WCG_EPUB_TEST") else {
            return;
        };
        let workbook = std::fs::read(workbook_path).expect("read workbook");
        let weeks = weeks_from_epub(&workbook, "202611").expect("parse weeks");
        let current = week_for_date(
            &weeks,
            NaiveDate::from_ymd_opt(2026, 12, 23).unwrap(),
        )
        .expect("current week");
        assert_eq!(current.study_refs.len(), 3);
        assert!(current
            .study_refs
            .iter()
            .all(|reference| reference.publication == "wcg"));
        let pages: Vec<(i32, i32)> = current
            .study_refs
            .iter()
            .map(|reference| (reference.first_page, reference.last_page))
            .collect();
        assert_eq!(pages, vec![(102, 103), (104, 105), (106, 109)]);

        let publication = std::fs::read(publication_path).expect("read wcg epub");
        let destination = tempfile::tempdir().expect("tempdir");
        let images =
            extract_publication_images(&publication, destination.path(), &current.study_refs)
                .expect("extract publication images");
        assert!(images.len() >= 10, "images: {}", images.len());
        assert!(images
            .iter()
            .any(|image| image.name == "1102025964_S_cnt_1.jpg"
                && image.title.to_lowercase().contains("línea de tiempo")));
        assert!(images
            .iter()
            .any(|image| image.name == "1102025922_univ_cnt_1.jpg"
                && image.title.to_lowercase().contains("saúl")));
        // Decorative header strips without alt text are not lesson images.
        assert!(!images
            .iter()
            .any(|image| image.name == "1102025963_univ_cnt_1.jpg"));
        for image in &images {
            assert!(destination.path().join(&image.name).is_file());
            assert!(!image.title.trim().is_empty());
        }
    }

    #[test]
    fn reads_real_study_edition_when_provided() {
        let Ok(path) = std::env::var("W_EPUB_TEST") else {
            return;
        };
        let bytes = std::fs::read(path).expect("read study edition");
        let weeks = study_weeks_from_epub(&bytes, "202610").expect("parse study weeks");
        for week in &weeks {
            println!(
                "{} {} songs {:?} images {:?}",
                week.start, week.label, week.songs, week.images
            );
        }
        assert!(weeks.len() >= 4, "weeks: {}", weeks.len());
        let target = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let week = study_week_for_date(&weeks, target).expect("weekend article");
        assert_eq!(
            week.start,
            NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
        );
        assert_eq!(week.songs, vec![46, 139]);
        assert!(week
            .images
            .iter()
            .any(|name| name == "2026601_univ_cnt_1.jpg"));
    }

    #[test]
    fn reads_real_workbook_when_provided() {
        let Ok(path) = std::env::var("MWB_EPUB_TEST") else {
            return;
        };
        let bytes = std::fs::read(path).expect("read test workbook");
        let weeks = weeks_from_epub(&bytes, "202611").expect("parse weeks");
        assert_eq!(weeks.len(), 9);
        let test_date = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        let current = week_for_date(&weeks, test_date).expect("current week");
        assert_eq!(current.label, "7-13 DE DICIEMBRE");
        assert_eq!(current.songs, vec![71, 161, 7]);
        assert!(current
            .images
            .iter()
            .any(|name| name == "202026406_univ_cnt_1.jpg"));
        assert!(current.videos.is_empty());
        assert!(current
            .parts
            .iter()
            .any(|part| part.name.contains("Palabras de introducción") && part.seconds == 60));
        assert!(current
            .parts
            .iter()
            .any(|part| part.name.contains("Necesidades de la congregación") && part.seconds == 900));
        assert!(current
            .parts
            .iter()
            .any(|part| part.name.contains("Estudio bíblico") && part.seconds == 1800));
        assert!(current
            .parts
            .iter()
            .any(|part| part.name.contains("Palabras de conclusión") && part.seconds == 180));

        let guide_week = week_for_date(
            &weeks,
            NaiveDate::from_ymd_opt(2026, 12, 22).unwrap(),
        )
        .expect("guide week");
        let sequence: Vec<String> = guide_week
            .guide_items
            .iter()
            .map(|media| match media {
                GuideMedia::Image(name) => format!("image:{name}"),
                GuideMedia::Song(number) => format!("song:{number}"),
                GuideMedia::Video(reference) => {
                    format!("video:{}:{}", reference.publication, reference.track)
                }
            })
            .collect();
        assert_eq!(
            sequence,
            vec![
                "song:128".to_string(),
                "image:202026408_univ_cnt_1.jpg".to_string(),
                "song:139".to_string(),
                "image:202026408_univ_cnt_2.jpg".to_string(),
                "video:osg:16".to_string(),
                "song:154".to_string(),
            ]
        );
        assert_eq!(
            guide_week.images,
            vec![
                "202026408_univ_cnt_1.jpg".to_string(),
                "202026408_univ_cnt_2.jpg".to_string(),
            ]
        );

        let refs = video_refs_from_epub(&bytes).expect("parse workbook");
        assert!(refs.iter().any(|reference| reference.publication == "mwbv"));
        assert!(refs.iter().any(|reference| reference.publication == "osg"));
    }
    #[test]
    fn removes_meeting_weeks_older_than_one_month_but_keeps_songs() {
        let base = tempfile::tempdir().expect("tempdir");
        let mut cfg = Config::default();
        cfg.carpeta_descargas = "Descargas/JW Multimedia".into();
        let meeting_root = base.path().join("Descargas/JW Multimedia/Reunión");
        let midweek = meeting_root.join("Entre semana");
        let old_week = midweek.join("202609/2026-09-07");
        let recent_week = midweek.join("202611/2026-12-07");
        let empty_old_issue = midweek.join("202608");
        let weekend_old = meeting_root.join("Fin de semana/202610/2026-10-05");
        for dir in [
            old_week.join("Imagenes"),
            old_week.join("Videos"),
            old_week.join("Canciones"),
            empty_old_issue.join("2026-08-03/Imagenes"),
            recent_week.join("Imagenes"),
            weekend_old.join("Imagenes"),
            midweek.join("Canciones"),
        ] {
            fs::create_dir_all(&dir).unwrap();
        }
        fs::write(old_week.join("Imagenes/old.jpg"), b"old").unwrap();
        fs::write(old_week.join("Videos/old.mp4"), b"video").unwrap();
        fs::write(old_week.join("Canciones/sjj_01.mp3"), b"song").unwrap();
        fs::write(old_week.join("sjjm_S_128.mp4"), b"song").unwrap();
        fs::write(old_week.join("osg_S_016.mp4"), b"song").unwrap();
        fs::write(recent_week.join("Imagenes/current.jpg"), b"current").unwrap();
        fs::write(weekend_old.join("Imagenes/old.jpg"), b"old").unwrap();
        fs::write(midweek.join("Canciones/sjjm_S_128.mp4"), b"song").unwrap();

        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let report = cleanup_old_meetings_on(&cfg, base.path(), today);
        assert!(report.removed_files >= 3, "removed: {report:?}");
        assert!(!old_week.join("Imagenes/old.jpg").exists());
        assert!(!old_week.join("Videos/old.mp4").exists());
        assert!(old_week.join("Canciones/sjj_01.mp3").is_file());
        assert!(old_week.join("sjjm_S_128.mp4").is_file());
        assert!(old_week.join("osg_S_016.mp4").is_file());
        assert!(recent_week.join("Imagenes/current.jpg").is_file());
        assert!(midweek.join("Canciones/sjjm_S_128.mp4").is_file());
        assert!(!weekend_old.join("Imagenes/old.jpg").exists());
        assert!(!midweek.join("202608").exists());
        // Exactly one month later is not removed yet; the day after is.
        let boundary = NaiveDate::from_ymd_opt(2027, 1, 7).unwrap();
        let report = cleanup_old_meetings_on(&cfg, base.path(), boundary);
        assert_eq!(report, MeetingCleanup::default());
        assert!(recent_week.join("Imagenes/current.jpg").is_file());
        let after = NaiveDate::from_ymd_opt(2027, 1, 8).unwrap();
        cleanup_old_meetings_on(&cfg, base.path(), after);
        assert!(!recent_week.join("Imagenes/current.jpg").exists());
        assert!(midweek.join("Canciones/sjjm_S_128.mp4").is_file());
    }
    #[test]
    fn extracts_real_workbook_scriptures_when_provided() {
        let Ok(path) = std::env::var("MWB_EPUB_TEST") else {
            return;
        };
        let bytes = std::fs::read(path).expect("read workbook");
        let weeks = weeks_from_epub(&bytes, "202611").expect("parse weeks");
        let week = week_for_date(&weeks, NaiveDate::from_ymd_opt(2026, 12, 22).unwrap())
            .expect("current week");
        let refs = extract_page_scriptures(&bytes, &week.page).expect("page scriptures");
        assert!(refs.len() >= 8, "references: {refs:?}");
        assert!(refs
            .iter()
            .any(|r| r.book == "Ezequiel" && r.chapter == 7 && r.start_verse == Some(3)));
        assert!(refs
            .iter()
            .any(|r| r.book == "Ezequiel" && r.chapter == 7 && r.start_verse == Some(10)));
        assert!(refs
            .iter()
            .any(|r| r.book == "Proverbios" && r.chapter == 27 && r.start_verse == Some(11)));
    }

    #[test]
    fn extracts_real_publication_scriptures_when_provided() {
        let Ok(path) = std::env::var("WCG_EPUB_TEST") else {
            return;
        };
        let bytes = std::fs::read(path).expect("read publication");
        let citations = vec![
            StudyPublicationRef {
                publication: "wcg".into(),
                first_page: 102,
                last_page: 103,
                number: None,
                title: String::new(),
            },
            StudyPublicationRef {
                publication: "wcg".into(),
                first_page: 104,
                last_page: 105,
                number: None,
                title: String::new(),
            },
            StudyPublicationRef {
                publication: "wcg".into(),
                first_page: 106,
                last_page: 109,
                number: None,
                title: String::new(),
            },
        ];
        let refs = extract_publication_scriptures(&bytes, &citations).expect("scriptures");
        assert!(refs.len() >= 8, "references: {refs:?}");
        assert!(refs.iter().any(|r| {
            r.book == "1 Samuel" && r.chapter == 13 && r.start_verse == Some(2)
        }));
        assert!(refs.iter().any(|r| {
            r.book == "1 Samuel" && r.chapter == 14 && r.start_verse == Some(1) && r.end_verse == Some(15)
        }));
        assert!(refs.iter().any(|r| {
            r.book == "2 Samuel" && r.chapter == 1 && r.start_verse == Some(17) && r.end_verse == Some(27)
        }));
    }

    #[test]
    fn extracts_real_watchtower_scriptures_when_provided() {
        let Ok(path) = std::env::var("W_EPUB_TEST") else {
            return;
        };
        let bytes = std::fs::read(path).expect("read watchtower");
        let weeks = study_weeks_from_epub(&bytes, "202610").expect("parse study weeks");
        let week = study_week_for_date(&weeks, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap())
            .expect("study week");
        let refs = extract_page_scriptures(&bytes, &week.page).expect("page scriptures");
        assert!(refs.len() >= 10, "references: {refs:?}");
        assert!(refs.iter().any(|r| {
            r.book == "Eclesiastés" && r.chapter == 4 && r.start_verse == Some(12)
        }));
        assert!(refs.iter().any(|r| {
            r.book == "Daniel" && r.chapter == 1 && r.start_verse == Some(3) && r.end_verse == Some(6)
        }));
        assert!(refs.iter().any(|r| {
            r.book == "Hebreos" && r.chapter == 13 && r.start_verse == Some(5)
        }));
    }
}
