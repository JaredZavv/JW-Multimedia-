//! Bible citation extraction for meeting publications.
//!
//! JW Library EPUBs mark Bible references with `epub:type="noteref"` links.
//! A single reference can be split across several anchors (for example
//! `Eze 7:4,` + `10` or `Jer. 25:11;` + `29:10;`), so the anchors are joined
//! and parsed as one citation stream.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptureRef {
    /// Zero-based canonical Bible book order (0 = Genesis, 65 = Revelation).
    pub book_index: usize,
    pub book: String,
    pub chapter: i32,
    pub start_verse: Option<i32>,
    pub end_verse: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptureGroup {
    /// `activity`, `study` or `watchtower`.
    pub key: String,
    pub references: Vec<ScriptureRef>,
}

/// Canonical Spanish name + normalized aliases (Spanish and English).
const BOOKS: [(&str, &str); 66] = [
    ("Génesis", "genesis|gen|gn"),
    ("Éxodo", "exodo|ex|exo|exodus"),
    ("Levítico", "levitico|lev|le|leviticus"),
    ("Números", "numeros|num|nu|numbers"),
    ("Deuteronomio", "deuteronomio|deut|dt|de|deuteronomy"),
    ("Josué", "josue|jos|joshua|josh"),
    ("Jueces", "jueces|jue|judges|judg|jdg"),
    ("Rut", "rut|rt|ruth"),
    ("1 Samuel", "1 samuel|1 sam|1sa|1sm"),
    ("2 Samuel", "2 samuel|2 sam|2sa|2sm"),
    ("1 Reyes", "1 reyes|1 rey|1 re|1 kings|1 kgs|1ki"),
    ("2 Reyes", "2 reyes|2 rey|2 re|2 kings|2 kgs|2ki"),
    ("1 Crónicas", "1 cronicas|1 cro|1 cr|1 chronicles|1 chron|1ch"),
    ("2 Crónicas", "2 cronicas|2 cro|2 cr|2 chronicles|2 chron|2ch"),
    ("Esdras", "esdras|esd|esr|ezra"),
    ("Nehemías", "nehemias|neh|ne|nehemiah"),
    ("Ester", "ester|est|es|esther"),
    ("Job", "job"),
    ("Salmos", "salmos|salmo|sal|sl|psalms|psalm|ps"),
    ("Proverbios", "proverbios|prov|pro|pr|proverbs"),
    ("Eclesiastés", "eclesiastes|ecl|ecc|ec|ecclesiastes|eccl"),
    ("Cantar de los Cantares", "cantar de los cantares|cantar de los cantares|el cantar de los cantares|cantar|cant|song of solomon|song of songs|song"),
    ("Isaías", "isaias|isa|is|isaiah"),
    ("Jeremías", "jeremias|jer|jr|jeremiah"),
    ("Lamentaciones", "lamentaciones|lam|lm|lamentations"),
    ("Ezequiel", "ezequiel|eze|ez|ezekiel|ezek|ezk"),
    ("Daniel", "daniel|dan|dn"),
    ("Oseas", "oseas|os|hos|hosea"),
    ("Joel", "joel|joe|jl"),
    ("Amós", "amos|am|amo|amos"),
    ("Obadías", "obadias|abd|ob|obadiah|obad"),
    ("Jonás", "jonas|jon|jonah"),
    ("Miqueas", "miqueas|miq|mi|micah|mic"),
    ("Nahúm", "nahum|nah|na|nahum"),
    ("Habacuc", "habacuc|hab|ha|habakkuk"),
    ("Sofonías", "sofonias|sof|zephaniah|zeph"),
    ("Ageo", "ageo|age|ag|haggai|hag"),
    ("Zacarías", "zacarias|zac|za|zechariah|zech"),
    ("Malaquías", "malaquias|mal|ml|malachi"),
    ("Mateo", "mateo|mat|mt|matthew|matt"),
    ("Marcos", "marcos|mar|mc|mark|mk"),
    ("Lucas", "lucas|luc|lc|lu|luke|lk"),
    ("Juan", "juan|jn|john"),
    ("Hechos", "hechos de los apostoles|hechos|hech|hch|acts|act"),
    ("Romanos", "romanos|rom|ro|rm|romans"),
    ("1 Corintios", "1 corintios|1 cor|1co|1 corinthians|1 cor"),
    ("2 Corintios", "2 corintios|2 cor|2co|2 corinthians|2 cor"),
    ("Gálatas", "galatas|gal|ga|galatians"),
    ("Efesios", "efesios|efes|ef|ephesians|eph"),
    ("Filipenses", "filipenses|fil|flp|philippians|php|phil"),
    ("Colosenses", "colosenses|col|cl|colossians"),
    ("1 Tesalonicenses", "1 tesalonicenses|1 tes|1ts|1 thessalonians|1 thess|1 thes"),
    ("2 Tesalonicenses", "2 tesalonicenses|2 tes|2ts|2 thessalonians|2 thess|2 thes"),
    ("1 Timoteo", "1 timoteo|1 tim|1ti|1 timothy|1 tim"),
    ("2 Timoteo", "2 timoteo|2 tim|2ti|2 timothy|2 tim"),
    ("Tito", "tito|tit|titus"),
    ("Filemón", "filemon|filem|flm|philemon"),
    ("Hebreos", "hebreos|heb|he|hebrews"),
    ("Santiago", "santiago|sant|stg|james|jas"),
    ("1 Pedro", "1 pedro|1 ped|1pe|1 peter|1 pet"),
    ("2 Pedro", "2 pedro|2 ped|2pe|2 peter|2 pet"),
    ("1 Juan", "1 juan|1 jn|1jn|1 john"),
    ("2 Juan", "2 juan|2 jn|2jn|2 john"),
    ("3 Juan", "3 juan|3 jn|3jn|3 john"),
    ("Judas", "judas|jud|jd|jude"),
    ("Apocalipsis", "apocalipsis|apoc|ap|revelation|rev|apocalypse"),
];

fn fold_char(character: char) -> char {
    match character {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        '–' | '—' => '-',
        _ => character,
    }
}

fn normalize_text(raw: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for character in raw.to_lowercase().chars() {
        if character == '.' {
            continue;
        }
        if character.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
            continue;
        }
        let folded = fold_char(character);
        if folded.is_ascii_alphanumeric() || matches!(folded, ':' | ',' | ';' | '-' | '(' | ')' | '/') {
            out.push(folded);
            last_space = false;
        } else if !last_space && !out.is_empty() {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn stripped_tags(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for character in html.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&#xA0;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn collapse_spaces(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    if from >= haystack.len() {
        return None;
    }
    haystack[from..]
        .to_ascii_lowercase()
        .find(&needle.to_ascii_lowercase())
        .map(|position| position + from)
}

/// Collect the visible text of every `epub:type="noteref"` anchor.
pub fn extract_noteref_texts(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut offset = 0;
    while let Some(start) = find_ci(html, "<a", offset) {
        let after = start + 2;
        let Some(next_char) = html[after..].chars().next() else {
            break;
        };
        if !(next_char.is_whitespace() || next_char == '>') {
            offset = after;
            continue;
        }
        let Some(rel_end) = html[after..].find('>') else {
            break;
        };
        let open_end = after + rel_end;
        let tag = &html[start..=open_end];
        if !tag.to_ascii_lowercase().contains("noteref") {
            offset = open_end + 1;
            continue;
        }
        let Some(close_start) = find_ci(html, "</a>", open_end + 1) else {
            break;
        };
        let plain = collapse_spaces(&stripped_tags(&html[open_end + 1..close_start]));
        if !plain.is_empty() {
            out.push(plain);
        }
        offset = close_start + 4;
    }
    out
}

fn aliases_sorted() -> Vec<(String, usize)> {
    let mut aliases: Vec<(String, usize)> = Vec::new();
    let mut seen: HashSet<(String, usize)> = HashSet::new();
    for (index, (_, list)) in BOOKS.iter().enumerate() {
        for alias in list.split('|') {
            let normalized = normalize_text(alias);
            if normalized.is_empty() {
                continue;
            }
            if seen.insert((normalized.clone(), index)) {
                aliases.push((normalized, index));
            }
        }
    }
    aliases.sort_by_key(|(alias, _)| std::cmp::Reverse(alias.len()));
    aliases
}

fn boundary_before(text: &str, index: usize) -> bool {
    text[..index]
        .chars()
        .next_back()
        .map(|character| !character.is_alphanumeric())
        .unwrap_or(true)
}

fn boundary_after(text: &str, index: usize) -> bool {
    text[index..]
        .chars()
        .next()
        .map(|character| !character.is_alphabetic())
        .unwrap_or(true)
}

fn find_book_matches(text: &str, aliases: &[(String, usize)]) -> Vec<(usize, usize, usize)> {
    let mut matches = Vec::new();
    let mut index = 0usize;
    while index < text.len() {
        if boundary_before(text, index) {
            let rest = &text[index..];
            if let Some((alias, book_index)) = aliases
                .iter()
                .find(|(alias, _)| rest.starts_with(alias.as_str()))
            {
                let end = index + alias.len();
                if boundary_after(text, end) {
                    matches.push((index, *book_index, end - index));
                    index = end;
                    continue;
                }
            }
        }
        let Some(character) = text[index..].chars().next() else {
            break;
        };
        index += character.len_utf8();
    }
    matches
}

fn leading_int(value: &str) -> Option<(i32, &str)> {
    let digits: String = value
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    let number = digits.parse::<i32>().ok()?;
    Some((number, &value[digits.len()..]))
}

fn push_chapter_ref(out: &mut Vec<ScriptureRef>, book_index: usize, chapter: i32) {
    if chapter <= 0 {
        return;
    }
    out.push(ScriptureRef {
        book_index,
        book: BOOKS[book_index].0.to_string(),
        chapter,
        start_verse: None,
        end_verse: None,
    });
}

fn push_verse_ref(
    out: &mut Vec<ScriptureRef>,
    book_index: usize,
    chapter: i32,
    start: i32,
    end: i32,
) {
    if chapter <= 0 || start <= 0 {
        return;
    }
    let (start, end) = if end < start { (end, start) } else { (start, end) };
    out.push(ScriptureRef {
        book_index,
        book: BOOKS[book_index].0.to_string(),
        chapter,
        start_verse: Some(start),
        end_verse: Some(end),
    });
}

fn parse_verse_list(
    book_index: usize,
    chapter: i32,
    value: &str,
    out: &mut Vec<ScriptureRef>,
) {
    for part in value.split(',') {
        let token = part.trim().trim_matches(|character: char| {
            character == ';' || character == ',' || character == ' '
        });
        if token.is_empty() {
            continue;
        }
        if let Some((start_text, end_text)) = token.split_once('-') {
            let start = start_text.trim().parse::<i32>().ok();
            let end = end_text.trim().parse::<i32>().ok();
            if let (Some(start), Some(end)) = (start, end) {
                push_verse_ref(out, book_index, chapter, start, end);
            }
        } else if let Ok(number) = token.trim().parse::<i32>() {
            push_verse_ref(out, book_index, chapter, number, number);
        }
    }
}

fn parse_book_tail(book_index: usize, tail: &str, out: &mut Vec<ScriptureRef>) {
    for raw_group in tail.split(';') {
        let group = raw_group
            .trim()
            .trim_matches(|character: char| character == ',' || character == ' ');
        if group.is_empty() {
            continue;
        }
        let Some((chapter, rest)) = leading_int(group) else {
            continue;
        };
        let rest = rest.trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            parse_verse_list(book_index, chapter, after_colon, out);
        } else if rest.is_empty() {
            push_chapter_ref(out, book_index, chapter);
        } else if let Some(extra) = rest.strip_prefix(',') {
            push_chapter_ref(out, book_index, chapter);
            for part in extra.split(',') {
                if let Some((number, _)) = leading_int(part.trim()) {
                    push_chapter_ref(out, book_index, number);
                }
            }
        } else {
            push_chapter_ref(out, book_index, chapter);
        }
    }
}

/// Parse a concatenated citation stream (for example the text of all noteref
/// anchors in an article).
pub fn parse_scripture_text(raw: &str) -> Vec<ScriptureRef> {
    let normalized = normalize_text(raw);
    if normalized.is_empty() {
        return Vec::new();
    }
    let aliases = aliases_sorted();
    let matches = find_book_matches(&normalized, &aliases);
    let mut parsed = Vec::new();
    for (position, (start, book_index, alias_len)) in matches.iter().enumerate() {
        let tail_start = start + alias_len;
        let tail_end = matches
            .get(position + 1)
            .map(|(next_start, _, _)| *next_start)
            .unwrap_or(normalized.len());
        if tail_start < tail_end {
            parse_book_tail(*book_index, &normalized[tail_start..tail_end], &mut parsed);
        }
    }

    // Deduplicate identical references, preserving citation order.
    let mut seen: HashSet<(usize, i32, Option<i32>, Option<i32>)> = HashSet::new();
    parsed.retain(|reference| {
        seen.insert((
            reference.book_index,
            reference.chapter,
            reference.start_verse,
            reference.end_verse,
        ))
    });
    // If a chapter is cited both as a whole and by specific verses, keep only
    // the verse references (more useful for projecting).
    let verse_chapters: HashSet<(usize, i32)> = parsed
        .iter()
        .filter(|reference| reference.start_verse.is_some())
        .map(|reference| (reference.book_index, reference.chapter))
        .collect();
    parsed.retain(|reference| {
        reference.start_verse.is_some()
            || !verse_chapters.contains(&(reference.book_index, reference.chapter))
    });
    parsed
}

/// Extract all Bible references from a publication XHTML document.
pub fn extract_bible_references(html: &str) -> Vec<ScriptureRef> {
    let texts = extract_noteref_texts(html);
    parse_scripture_text(&texts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spanish_and_english_citations_with_continuations() {
        let html = r##"
            <h2><a epub:type="noteref" href="#c1">EZEQUIEL 7,</a> <a epub:type="noteref" href="#c2">8</a></h2>
            <p>(<a epub:type="noteref" href="#c3">Eze 7:4,</a><a epub:type="noteref" href="#c4">10</a>)</p>
            <p><a epub:type="noteref" href="#c5">Jer. 25:11;</a><a epub:type="noteref" href="#c6">29:10;</a>
            <a epub:type="noteref" href="#c7">Dan. 2:19, 47-49</a>; <a epub:type="noteref" href="#c8">1 Tesalonicenses 5:2, 11</a>.</p>
            <p><a epub:type="noteref" href="#c9">ECL. 4:12</a>; <a epub:type="noteref" href="#c10">Eclesiastés 4:9-12</a></p>
            <p><a epub:type="noteref" href="#c11">Luke 22:28; John 15:15</a></p>
        "##;
        let refs = extract_bible_references(html);
        let key = |r: &ScriptureRef| {
            (
                r.book_index,
                r.chapter,
                r.start_verse,
                r.end_verse,
            )
        };
        assert!(refs.iter().any(|r| key(r) == (25, 7, Some(4), Some(4))));
        assert!(refs.iter().any(|r| key(r) == (25, 7, Some(10), Some(10))));
        assert!(refs.iter().any(|r| key(r) == (23, 25, Some(11), Some(11))));
        assert!(refs.iter().any(|r| key(r) == (23, 29, Some(10), Some(10))));
        assert!(refs.iter().any(|r| key(r) == (26, 2, Some(19), Some(19))));
        assert!(refs.iter().any(|r| key(r) == (26, 2, Some(47), Some(49))));
        assert!(refs.iter().any(|r| key(r) == (51, 5, Some(2), Some(2))));
        assert!(refs.iter().any(|r| key(r) == (51, 5, Some(11), Some(11))));
        assert!(refs.iter().any(|r| key(r) == (20, 4, Some(12), Some(12))));
        assert!(refs.iter().any(|r| key(r) == (20, 4, Some(9), Some(12))));
        assert!(refs.iter().any(|r| key(r) == (41, 22, Some(28), Some(28))));
        assert!(refs.iter().any(|r| key(r) == (42, 15, Some(15), Some(15))));
        // Chapter-only header citations disappear when that chapter has verses.
        assert!(!refs
            .iter()
            .any(|r| r.book_index == 25 && r.chapter == 7 && r.start_verse.is_none()));
    }
}
