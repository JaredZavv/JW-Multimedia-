//! EPUB Bible reader.
//!
//! The original `JWMultimedia.Biblia.*` classes read `nwt_*.epub` files and
//! projected a citation plus its verses. This module implements a generic
//! EPUB 2/3 reader:
//!
//! 1. `META-INF/container.xml` -> OPF package.
//! 2. OPF manifest + spine.
//! 3. Table of contents from the EPUB 3 navigation document, the EPUB 2 NCX,
//!    or (as a last resort) the spine order.
//! 4. XHTML text extraction with `<sup>`/`class="vl"` verse markers.
//!
//! The verse marker detection is based on the published layout of JW
//! publications (`nwt` chapters use superscript verse numbers); it also
//! tolerates plain paragraphs, in which case the whole section is returned
//! without verse splitting.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TocEntry {
    pub title: String,
    /// Parent labels joined with `·`, useful for search and display.
    pub display: String,
    /// Resolved archive path (without fragment).
    pub href: String,
    /// Optional fragment inside the document.
    pub anchor: String,
    pub level: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpubInfo {
    pub path: String,
    pub title: String,
    pub toc: Vec<TocEntry>,
    pub spine_len: usize,
    /// True when at least one TOC entry came from nav/ncx (not the fallback).
    pub has_navigation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BibleVerse {
    pub number: u32,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub href: String,
    pub title: String,
    pub paragraphs: Vec<String>,
    pub verses: Vec<BibleVerse>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct EpubBook {
    pub path: PathBuf,
    pub title: String,
    pub toc: Vec<TocEntry>,
    pub spine: Vec<String>,
    pub has_navigation: bool,
}

impl EpubBook {
    pub fn info(&self) -> EpubInfo {
        EpubInfo {
            path: self.path.to_string_lossy().into_owned(),
            title: self.title.clone(),
            toc: self.toc.clone(),
            spine_len: self.spine.len(),
            has_navigation: self.has_navigation,
        }
    }
}

#[derive(Debug, Clone)]
struct ManifestItem {
    id: String,
    href: String,
    media_type: String,
    properties: String,
}

#[derive(Default)]
struct Opf {
    title: String,
    manifest: Vec<ManifestItem>,
    spine: Vec<String>,
    spine_toc: Option<String>,
}

/// Open an EPUB and parse its package + table of contents.
pub fn open_epub(path: &Path) -> Result<EpubBook, String> {
    let file = File::open(path).map_err(|e| format!("No se pudo abrir {}: {e}", path.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("EPUB inválido: {e}"))?;

    let container = read_entry(&mut zip, "META-INF/container.xml")?;
    let opf_path = find_rootfile(&container)
        .ok_or_else(|| "El EPUB no declara un OPF en container.xml".to_string())?;
    let opf_text = read_entry(&mut zip, &opf_path)?;
    let opf = parse_opf(&opf_text)?;
    let opf_dir = dirname(&opf_path);

    let mut spine = Vec::new();
    let mut by_id: HashMap<&str, &ManifestItem> = HashMap::new();
    for item in &opf.manifest {
        by_id.insert(item.id.as_str(), item);
    }
    for idref in &opf.spine {
        if let Some(item) = by_id.get(idref.as_str()) {
            spine.push(resolve(&opf_dir, &item.href));
        }
    }
    if spine.is_empty() {
        // Some malformed EPUBs only have a manifest; keep XHTML order.
        spine = opf
            .manifest
            .iter()
            .filter(|i| i.media_type.contains("xhtml") || i.href.ends_with(".xhtml"))
            .map(|i| resolve(&opf_dir, &i.href))
            .collect();
    }

    let nav_item = opf
        .manifest
        .iter()
        .find(|i| i.properties.split_whitespace().any(|p| p == "nav"));
    let ncx_item = opf
        .spine_toc
        .as_ref()
        .and_then(|id| by_id.get(id.as_str()).copied())
        .or_else(|| {
            opf.manifest
                .iter()
                .find(|i| i.media_type.contains("dtbncx"))
        });

    let mut toc = Vec::new();
    let mut has_navigation = false;
    if let Some(item) = nav_item {
        let nav_path = resolve(&opf_dir, &item.href);
        if let Ok(nav_text) = read_entry(&mut zip, &nav_path) {
            toc = parse_nav(&nav_text, &dirname(&nav_path));
            has_navigation = !toc.is_empty();
        }
    }
    if toc.is_empty() {
        if let Some(item) = ncx_item {
            let ncx_path = resolve(&opf_dir, &item.href);
            if let Ok(ncx_text) = read_entry(&mut zip, &ncx_path) {
                toc = parse_ncx(&ncx_text, &dirname(&ncx_path));
                has_navigation = !toc.is_empty();
            }
        }
    }
    toc = expand_chapter_navigation(&mut zip, toc);
    if toc.is_empty() {
        toc = spine
            .iter()
            .map(|href| TocEntry {
                title: href
                    .rsplit('/')
                    .next()
                    .unwrap_or(href)
                    .trim_end_matches(".xhtml")
                    .replace('_', " "),
                display: String::new(),
                href: href.clone(),
                anchor: String::new(),
                level: 1,
            })
            .collect();
    }
    // Fill missing display labels.
    for entry in &mut toc {
        if entry.display.trim().is_empty() {
            entry.display = entry.title.clone();
        }
    }

    Ok(EpubBook {
        path: path.to_path_buf(),
        title: if opf.title.trim().is_empty() {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Biblia")
                .to_string()
        } else {
            opf.title
        },
        toc,
        spine,
        has_navigation,
    })
}

/// Read one document and extract paragraphs + verses.
pub fn read_section(book: &EpubBook, href: &str) -> Result<Section, String> {
    let file = File::open(&book.path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| e.to_string())?;
    let target = href.split('#').next().unwrap_or(href);
    let html = read_entry(&mut zip, target)?;
    let mut section = extract_section(&html, target);
    if section.title.trim().is_empty() {
        section.title = target
            .rsplit('/')
            .next()
            .unwrap_or(target)
            .trim_end_matches(".xhtml")
            .to_string();
    }
    Ok(section)
}

// ---------------------------------------------------------------- zip / xml

fn read_entry(zip: &mut ZipArchive<File>, name: &str) -> Result<String, String> {
    let name = name.trim_start_matches('/');
    // Resolve first so no immutable borrow of the archive overlaps `by_name`.
    let resolved = {
        let candidates: Vec<String> = zip
            .file_names()
            .filter_map(Result::ok)
            .map(|s| s.into_owned())
            .collect();
        candidates
            .iter()
            .find(|n| n.as_str() == name || n.ends_with(name) || n.eq_ignore_ascii_case(name))
            .cloned()
    };
    let resolved = resolved.ok_or_else(|| format!("No existe la entrada EPUB: {name}"))?;
    let mut file = zip
        .by_name(&resolved)
        .map_err(|e| format!("No se pudo leer {resolved}: {e}"))?;
    let mut text = String::new();
    file.read_to_string(&mut text)
        .map_err(|e| format!("Entrada EPUB no textual ({resolved}): {e}"))?;
    Ok(text)
}

fn find_rootfile(xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == "rootfile" {
                    if let Some(path) = attr(&e, "full-path") {
                        return Some(path);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
    }
}

fn parse_opf(xml: &str) -> Result<Opf, String> {
    let mut opf = Opf::default();
    let mut reader = Reader::from_str(xml);
    let mut in_title = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "title" => in_title = true,
                "item" => push_item(&mut opf, &e),
                "itemref" => {
                    if let Some(idref) = attr(&e, "idref") {
                        opf.spine.push(idref);
                    }
                }
                "spine" => opf.spine_toc = attr(&e, "toc"),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                "item" => push_item(&mut opf, &e),
                "itemref" => {
                    if let Some(idref) = attr(&e, "idref") {
                        opf.spine.push(idref);
                    }
                }
                "spine" => opf.spine_toc = attr(&e, "toc"),
                _ => {}
            },
            Ok(Event::Text(t)) => {
                if in_title {
                    opf.title.push_str(&text_of(t));
                }
            }
            Ok(Event::End(e)) => {
                if e.local_name().as_ref() == "title" {
                    in_title = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("OPF inválido: {e}")),
            _ => {}
        }
    }
    if opf.manifest.is_empty() {
        return Err("El OPF no contiene manifiesto".into());
    }
    Ok(opf)
}

fn push_item(opf: &mut Opf, e: &quick_xml::events::BytesStart<'_>) {
    let id = attr(e, "id").unwrap_or_default();
    let href = attr(e, "href").unwrap_or_default();
    if id.is_empty() || href.is_empty() {
        return;
    }
    opf.manifest.push(ManifestItem {
        id,
        href,
        media_type: attr(e, "media-type").unwrap_or_default(),
        properties: attr(e, "properties").unwrap_or_default(),
    });
}

fn parse_nav(xml: &str, base: &str) -> Vec<TocEntry> {
    let mut out = Vec::new();
    let mut reader = Reader::from_str(xml);
    let mut depth = 0usize;
    let mut groups: Vec<String> = Vec::new();
    let mut in_anchor = false;
    let mut anchor_href = String::new();
    let mut anchor_text = String::new();
    let mut in_span = false;
    let mut span_text = String::new();
    let mut span_depth = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "ol" => depth += 1,
                "a" => {
                    in_anchor = true;
                    anchor_href = attr(&e, "href").unwrap_or_default();
                    anchor_text.clear();
                }
                "span" if !in_anchor => {
                    in_span = true;
                    span_text.clear();
                    span_depth = depth;
                }
                _ => {}
            },
            Ok(Event::Text(t)) => {
                let text = text_of(t);
                if in_anchor {
                    anchor_text.push_str(&text);
                } else if in_span {
                    span_text.push_str(&text);
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                "ol" => {
                    depth = depth.saturating_sub(1);
                    groups.truncate(depth);
                }
                "a" => {
                    if in_anchor {
                        push_toc(&mut out, &groups, depth, &anchor_text, &anchor_href, base);
                        // A parent link (e.g. a Bible book) also labels its
                        // nested chapter entries.
                        let label = collapse(&anchor_text);
                        if !label.is_empty() {
                            if groups.len() <= depth {
                                groups.resize(depth + 1, String::new());
                            }
                            groups[depth] = label;
                            groups.truncate(depth + 1);
                        }
                    }
                    in_anchor = false;
                }
                "span" => {
                    if in_span {
                        let label = collapse(&span_text);
                        if !label.is_empty() {
                            if groups.len() <= span_depth {
                                groups.resize(span_depth + 1, String::new());
                            }
                            groups[span_depth] = label;
                            groups.truncate(span_depth + 1);
                        }
                    }
                    in_span = false;
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// Real JW EPUBs expose one `biblechapternavN.xhtml` page per Bible book; its
/// links point to the actual chapter documents. Expand those pages into
/// chapter entries so the index is usable without opening a second page.
fn expand_chapter_navigation(zip: &mut ZipArchive<File>, toc: Vec<TocEntry>) -> Vec<TocEntry> {
    use std::collections::HashSet;
    let mut out = Vec::with_capacity(toc.len() * 2);
    let mut seen = HashSet::new();
    for entry in toc {
        let book_title = entry.title.clone();
        let is_chapter_nav = entry
            .href
            .rsplit('/')
            .next()
            .map(|name| name.starts_with("biblechapternav"))
            .unwrap_or(false);
        let level = entry.level + 1;
        out.push(entry.clone());
        if !is_chapter_nav {
            continue;
        }
        let Ok(xml) = read_entry(zip, &entry.href) else {
            continue;
        };
        let base = dirname(&entry.href);
        for (title, href) in parse_chapter_links(&xml, &base) {
            if !seen.insert(href.clone()) {
                continue;
            }
            out.push(TocEntry {
                title: title.clone(),
                display: format!("{book_title} · {title}"),
                href,
                anchor: String::new(),
                level,
            });
        }
    }
    out
}

fn parse_chapter_links(xml: &str, base: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut reader = Reader::from_str(xml);
    let mut in_anchor = false;
    let mut href = String::new();
    let mut text = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == "a" {
                    in_anchor = true;
                    href = attr(&e, "href").unwrap_or_default();
                    text.clear();
                }
            }
            Ok(Event::Text(t)) => {
                if in_anchor {
                    text.push_str(&text_of(t));
                }
            }
            Ok(Event::End(e)) => {
                if e.local_name().as_ref() == "a" {
                    if in_anchor {
                        let title = collapse(&text);
                        if title.parse::<u32>().is_ok() && !href.trim().is_empty() {
                            let (path, _) = split_href(href.trim());
                            out.push((title, resolve(base, &path)));
                        }
                    }
                    in_anchor = false;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn push_toc(
    out: &mut Vec<TocEntry>,
    groups: &[String],
    depth: usize,
    title: &str,
    href: &str,
    base: &str,
) {
    let title = collapse(title);
    let href = href.trim();
    if title.is_empty() || href.is_empty() {
        return;
    }
    let (path, anchor) = split_href(href);
    let display = {
        let mut parts: Vec<&str> = groups
            .iter()
            .take(depth.min(groups.len()))
            .map(String::as_str)
            .filter(|g| !g.is_empty())
            .collect();
        parts.push(&title);
        parts.join(" · ")
    };
    out.push(TocEntry {
        title,
        display,
        href: resolve(base, &path),
        anchor,
        level: depth.max(1),
    });
}

fn parse_ncx(xml: &str, base: &str) -> Vec<TocEntry> {
    struct Pending {
        title: String,
        src: String,
    }
    let mut out = Vec::new();
    let mut stack: Vec<Pending> = Vec::new();
    let mut in_text = false;
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "navPoint" => stack.push(Pending {
                    title: String::new(),
                    src: String::new(),
                }),
                "text" => {
                    in_text = true;
                    if let Some(p) = stack.last_mut() {
                        p.title.clear();
                    }
                }
                "content" => {
                    if let Some(src) = attr(&e, "src") {
                        if let Some(p) = stack.last_mut() {
                            p.src = src;
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() == "content" {
                    if let Some(src) = attr(&e, "src") {
                        if let Some(p) = stack.last_mut() {
                            p.src = src;
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if in_text {
                    if let Some(p) = stack.last_mut() {
                        p.title.push_str(&text_of(t));
                    }
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                "text" => in_text = false,
                "navPoint" => {
                    if let Some(p) = stack.pop() {
                        let title = collapse(&p.title);
                        if !title.is_empty() && !p.src.is_empty() {
                            let (path, anchor) = split_href(p.src.trim());
                            let parents: Vec<&str> = stack
                                .iter()
                                .map(|s| s.title.as_str())
                                .filter(|s| !s.trim().is_empty())
                                .collect();
                            let mut parts = parents;
                            parts.push(&title);
                            let display = parts.join(" · ");
                            out.push(TocEntry {
                                title,
                                display,
                                href: resolve(base, &path),
                                anchor,
                                level: stack.len() + 1,
                            });
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn attr(e: &quick_xml::events::BytesStart<'_>, name: &str) -> Option<String> {
    for a in e.attributes().flatten() {
        if a.key.local_name().as_ref() == name {
            return a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned());
        }
    }
    None
}

fn text_of(t: quick_xml::events::BytesText<'_>) -> String {
    decode_entities(t.into_inner().as_ref())
}

// ------------------------------------------------------------------- paths

fn dirname(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(dir, _)| dir.to_string())
        .unwrap_or_default()
}

fn split_href(href: &str) -> (String, String) {
    match href.split_once('#') {
        Some((path, anchor)) => (percent_decode(path), anchor.to_string()),
        None => (percent_decode(href), String::new()),
    }
}

fn resolve(base: &str, href: &str) -> String {
    let href = percent_decode(href);
    if href.starts_with('/') {
        return href.trim_start_matches('/').to_string();
    }
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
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

// -------------------------------------------------------------- html -> text

#[derive(Default)]
struct Extracted {
    title: Option<String>,
    heading: Option<String>,
    paragraphs: Vec<String>,
    verses: Vec<BibleVerse>,
}

fn extract_section(html: &str, href: &str) -> Section {
    let ex = extract_html(html);
    let title = ex
        .title
        .filter(|t| !t.trim().is_empty())
        .or(ex.heading)
        .unwrap_or_default();
    let text = ex.paragraphs.join("\n\n");
    Section {
        href: href.to_string(),
        title,
        paragraphs: ex.paragraphs,
        verses: ex.verses,
        text,
    }
}

fn extract_html(html: &str) -> Extracted {
    let mut out = Extracted::default();
    let mut para = String::new();
    let mut verse_num: Option<u32> = None;
    let mut verse_text = String::new();
    let mut in_title = false;
    let mut title_buf = String::new();
    let mut heading_tag: Option<String> = None;
    let mut heading_buf = String::new();
    let mut in_marker = false;
    let mut marker_buf = String::new();
    let mut skip_until: Option<String> = None;
    let mut skip_depth = 0usize;
    let mut i = 0usize;
    let bytes = html.as_bytes();
    let len = bytes.len();

    while i < len {
        if bytes[i] == b'<' {
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                }
                break;
            }
            let Some(rel_end) = html[i..].find('>') else {
                break;
            };
            let end = i + rel_end;
            let raw = &html[i + 1..end];
            i = end + 1;
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            let closing = raw.starts_with('/');
            let raw = raw.trim_start_matches('/').trim();
            let self_closing = raw.ends_with('/');
            let raw = raw.trim_end_matches('/').trim();
            let name_end = raw
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(raw.len());
            let name = raw[..name_end].to_ascii_lowercase();
            let attrs = &raw[name_end..];

            if let Some(tag) = &skip_until {
                if closing && name == *tag {
                    skip_until = None;
                }
                continue;
            }

            if skip_depth > 0 {
                if closing {
                    skip_depth -= 1;
                } else if !self_closing && !is_void(&name) {
                    skip_depth += 1;
                }
                continue;
            }
            if !closing && should_skip_element(&name, attrs) {
                if !self_closing && !is_void(&name) {
                    skip_depth = 1;
                }
                continue;
            }

            if !closing {
                match name.as_str() {
                    "script" | "style" => {
                        if !self_closing {
                            skip_until = Some(name.clone());
                        }
                        continue;
                    }
                    "title" => in_title = true,
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush_para(&mut para, &mut out.paragraphs);
                        heading_tag = Some(name.clone());
                        heading_buf.clear();
                    }
                    "p" | "div" | "li" | "tr" | "blockquote" | "section" | "article" | "br" => {
                        flush_para(&mut para, &mut out.paragraphs);
                        verse_text.push(' ');
                    }
                    "sup" => {
                        in_marker = true;
                        marker_buf.clear();
                    }
                    "span" | "a" if is_verse_class(attrs) => {
                        in_marker = true;
                        marker_buf.clear();
                    }
                    "span" => {
                        if let Some(number) = verse_from_id(attrs) {
                            flush_verse(&mut verse_num, &mut verse_text, &mut out);
                            verse_num = Some(number);
                        }
                    }
                    _ => {}
                }
            } else {
                match name.as_str() {
                    "title" => {
                        in_title = false;
                        let t = collapse(&title_buf);
                        if !t.is_empty() {
                            out.title = Some(t);
                        }
                        title_buf.clear();
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        let t = collapse(&heading_buf);
                        if !t.is_empty() && out.heading.is_none() {
                            out.heading = Some(t);
                        }
                        heading_tag = None;
                        heading_buf.clear();
                        verse_text.push(' ');
                    }
                    "p" | "div" | "li" | "tr" | "blockquote" | "section" | "article" => {
                        flush_para(&mut para, &mut out.paragraphs);
                        verse_text.push(' ');
                    }
                    "sup" => finish_marker(
                        &mut in_marker,
                        &mut marker_buf,
                        &mut verse_num,
                        &mut verse_text,
                        &mut para,
                        &mut out,
                    ),
                    "span" | "a" if in_marker => finish_marker(
                        &mut in_marker,
                        &mut marker_buf,
                        &mut verse_num,
                        &mut verse_text,
                        &mut para,
                        &mut out,
                    ),
                    _ => {}
                }
            }
            continue;
        }

        let next = html[i..].find('<').map(|p| i + p).unwrap_or(len);
        let text = decode_entities(&html[i..next]);
        i = next;
        if text.is_empty() || skip_depth > 0 {
            continue;
        }
        if in_title {
            title_buf.push_str(&text);
        } else if heading_tag.is_some() {
            heading_buf.push_str(&text);
        } else if in_marker {
            marker_buf.push_str(&text);
        } else {
            para.push_str(&text);
            if verse_num.is_some() {
                verse_text.push_str(&text);
            }
        }
    }

    flush_para(&mut para, &mut out.paragraphs);
    finish_marker(
        &mut in_marker,
        &mut marker_buf,
        &mut verse_num,
        &mut verse_text,
        &mut para,
        &mut out,
    );
    flush_verse(&mut verse_num, &mut verse_text, &mut out);
    if out.title.is_none() {
        out.title = out.heading.clone();
    }
    out
}

fn is_verse_class(attrs: &str) -> bool {
    let lower = attrs.to_ascii_lowercase();
    lower.contains("class=")
        && (lower.contains("\"vl\"")
            || lower.contains("'vl'")
            || lower.contains("verse")
            || lower.contains("vers"))
}

/// JW publications use `<span id="chapter1_verse2"></span>` anchors even when
/// the visible verse number is rendered separately.
fn verse_from_id(attrs: &str) -> Option<u32> {
    let lower = attrs.to_ascii_lowercase();
    if !lower.contains("id=") {
        return None;
    }
    let pos = lower.find("_verse")?;
    let digits: String = lower[pos + 6..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn should_skip_element(name: &str, attrs: &str) -> bool {
    let lower = attrs.to_ascii_lowercase();
    if name == "a" && lower.contains("noteref") {
        return true;
    }
    lower.contains("w_navigation")
        || lower.contains("w_ch")
        || lower.contains("groupfootnote")
        || lower.contains("pagenum")
        || lower.contains("page_num")
        || lower.contains("epub:type=\"footnote")
        || lower.contains("epub:type='footnote")
        || (name == "aside" && lower.contains("footnote"))
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn flush_para(para: &mut String, out: &mut Vec<String>) {
    let text = collapse(para);
    if !text.is_empty() {
        out.push(text);
    }
    para.clear();
}

fn finish_marker(
    in_marker: &mut bool,
    marker_buf: &mut String,
    verse_num: &mut Option<u32>,
    verse_text: &mut String,
    para: &mut String,
    out: &mut Extracted,
) {
    if !*in_marker {
        return;
    }
    *in_marker = false;
    let raw = collapse(marker_buf);
    marker_buf.clear();
    if raw.is_empty() {
        return;
    }
    let digits: String = raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    if let Ok(number) = digits.parse::<u32>() {
        flush_verse(verse_num, verse_text, out);
        *verse_num = Some(number);
    } else {
        // Footnote / cross-reference marker: keep the text in the paragraph.
        para.push_str(&raw);
        para.push(' ');
        if verse_num.is_some() {
            verse_text.push_str(&raw);
            verse_text.push(' ');
        }
    }
}

fn flush_verse(verse_num: &mut Option<u32>, verse_text: &mut String, out: &mut Extracted) {
    if let Some(number) = verse_num.take() {
        let text = collapse(verse_text);
        if !text.is_empty() {
            out.verses.push(BibleVerse { number, text });
        }
    }
    verse_text.clear();
}

fn collapse(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        if let Some(end) = after.find(';').filter(|e| *e <= 32) {
            let ent = &after[1..end];
            if let Some(ch) = entity_char(ent) {
                out.push(ch);
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}

fn entity_char(ent: &str) -> Option<char> {
    match ent {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "hellip" => Some('…'),
        "laquo" => Some('«'),
        "raquo" => Some('»'),
        "lsquo" => Some('‘'),
        "rsquo" => Some('’'),
        "ldquo" => Some('“'),
        "rdquo" => Some('”'),
        _ => {
            let code = ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|dec| dec.parse().ok()))?;
            char::from_u32(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    fn build_epub(dir: &Path) -> PathBuf {
        let path = dir.join("nwt_test.epub");
        let file = File::create(&path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let files: &[(&str, &str)] = &[
            (
                "META-INF/container.xml",
                r#"<?xml version="1.0"?>
                <container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0">
                  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
                </container>"#,
            ),
            (
                "OEBPS/content.opf",
                r#"<?xml version="1.0"?>
                <package xmlns="http://www.idpf.org/2007/opf" version="3.0">
                  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Santa Biblia</dc:title></metadata>
                  <manifest>
                    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
                    <item id="c1" href="chap1.xhtml" media-type="application/xhtml+xml"/>
                    <item id="c2" href="chap2.xhtml" media-type="application/xhtml+xml"/>
                  </manifest>
                  <spine><itemref idref="c1"/><itemref idref="c2"/></spine>
                </package>"#,
            ),
            (
                "OEBPS/nav.xhtml",
                r#"<?xml version="1.0"?>
                <html xmlns="http://www.w3.org/1999/xhtml"><body>
                  <nav epub:type="toc"><ol>
                    <li><span>Biblia</span><ol>
                      <li><a href="chap1.xhtml">Juan</a><ol>
                        <li><a href="chap1.xhtml#c1">Capítulo 1</a></li>
                      </ol></li>
                      <li><a href="chap2.xhtml">Capítulo 2</a></li>
                    </ol></li>
                  </ol></nav>
                </body></html>"#,
            ),
            (
                "OEBPS/chap1.xhtml",
                r#"<?xml version="1.0"?>
                <html xmlns="http://www.w3.org/1999/xhtml"><head><title>Juan 1</title></head><body>
                  <h1>Juan</h1>
                  <p><sup>1</sup>En el principio era la Palabra, y la Palabra estaba con Dios.</p>
                  <p><sup>2</sup>Esta estaba en el principio con Dios. &amp; todo fue hecho por medio de ella.</p>
                </body></html>"#,
            ),
            (
                "OEBPS/chap2.xhtml",
                r#"<?xml version="1.0"?>
                <html xmlns="http://www.w3.org/1999/xhtml"><head><title>Juan 2</title></head><body>
                  <p><span class="vl">1</span>Al tercer día se celebró una boda en Caná.</p>
                  <p><span class="vl">2</span>También fueron invitados Jesús y sus discípulos.</p>
                </body></html>"#,
            ),
        ];
        for (name, body) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn opens_epub_and_navigation() {
        let dir = tempfile::tempdir().unwrap();
        let path = build_epub(dir.path());
        let book = open_epub(&path).unwrap();
        assert_eq!(book.title, "Santa Biblia");
        assert!(book.has_navigation);
        assert!(book.toc.iter().any(|e| e.display.contains("Biblia · Juan")));
        assert_eq!(book.spine.len(), 2);
    }

    #[test]
    fn extracts_verses_from_sup_and_vl() {
        let dir = tempfile::tempdir().unwrap();
        let path = build_epub(dir.path());
        let book = open_epub(&path).unwrap();

        let s1 = read_section(&book, "OEBPS/chap1.xhtml").unwrap();
        assert_eq!(s1.title, "Juan 1");
        assert_eq!(s1.verses.len(), 2);
        assert_eq!(s1.verses[0].number, 1);
        assert!(s1.verses[0].text.starts_with("En el principio"));
        assert!(s1.verses[1].text.contains("& todo fue hecho"));

        let s2 = read_section(&book, "OEBPS/chap2.xhtml").unwrap();
        assert_eq!(s2.verses.len(), 2);
        assert_eq!(s2.verses[1].number, 2);
        assert!(s2.verses[1].text.contains("invitados Jesús"));
    }

    #[test]
    fn resolves_relative_and_parent_paths() {
        assert_eq!(
            resolve("OEBPS/text", "chap1.xhtml"),
            "OEBPS/text/chap1.xhtml"
        );
        assert_eq!(resolve("OEBPS/text", "../nav.xhtml"), "OEBPS/nav.xhtml");
        assert_eq!(resolve("OEBPS", "/META-INF/x.xml"), "META-INF/x.xml");
    }

    #[test]
    fn skips_navigation_and_footnotes() {
        let html = r##"<p class="w_navigation w_biblebookname">Génesis 1</p>
        <p><span id="chapter1_verse1"></span><span class="w_ch"><strong>1</strong> </span>Texto uno.</p>
        <div class="groupFootnote"><p><a href="#f">^</a> Nota al pie</p></div>"##;
        let ex = extract_html(html);
        assert_eq!(ex.verses.len(), 1, "verses: {:?}", ex.verses);
        assert_eq!(ex.verses[0].text, "Texto uno.");
        assert!(!ex.verses[0].text.contains("Nota"));
    }

    #[test]
    fn verse_anchors_override_the_chapter_number() {
        let html = r##"<p><span id="chapter3_verse1"></span><span class="w_ch"><strong>3</strong> </span>Uno.
        <span id="chapter3_verse2"></span><strong><sup>2</sup></strong> Dos.</p>"##;
        let ex = extract_html(html);
        assert_eq!(ex.verses.len(), 2, "verses: {:?}", ex.verses);
        assert_eq!(ex.verses[0].number, 1);
        assert_eq!(ex.verses[0].text, "Uno.");
        assert_eq!(ex.verses[1].number, 2);
        assert_eq!(ex.verses[1].text, "Dos.");
    }

    #[test]
    fn skips_footnote_reference_links() {
        let html = r##"<p><span id="chapter1_verse1"></span>Texto<span id="footnotesource1"></span><a epub:type="noteref" href="#footnote1">*</a> final.</p>"##;
        let ex = extract_html(html);
        assert_eq!(ex.verses.len(), 1);
        assert_eq!(ex.verses[0].text, "Texto final.");
    }

    #[test]
    fn decodes_entities() {
        assert_eq!(
            decode_entities("a &amp; b &#49; &laquo;x&raquo;"),
            "a & b 1 «x»"
        );
    }

    #[test]
    fn prints_real_toc_when_provided() {
        let Ok(path) = std::env::var("NWT_EPUB_TEST") else {
            return;
        };
        let book = open_epub(Path::new(&path)).unwrap();
        for entry in book.toc.iter().take(80) {
            println!(
                "level {} title {:?} display {:?} href {}",
                entry.level, entry.title, entry.display, entry.href
            );
        }
    }
}
