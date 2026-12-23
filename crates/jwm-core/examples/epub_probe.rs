//! Quick inspection helper:
//! `cargo run -p jwm-core --example epub_probe -- /path/to/nwt.epub`

use std::path::Path;

use jwm_core::bible::{open_epub, read_section};

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: epub_probe <file.epub>");
    let book = open_epub(Path::new(&path)).expect("no se pudo abrir el EPUB");
    println!(
        "title={:?} toc={} spine={} navigation={}",
        book.title,
        book.toc.len(),
        book.spine.len(),
        book.has_navigation
    );
    if std::env::args().any(|arg| arg == "--all") {
        let mut chapters = 0usize;
        let mut verses = 0usize;
        let mut bad = Vec::new();
        let mut errors = Vec::new();
        for entry in &book.toc {
            if entry.title.parse::<u32>().is_err() || !entry.display.contains(" · ") {
                continue;
            }
            match read_section(&book, &entry.href) {
                Ok(section) => {
                    chapters += 1;
                    verses += section.verses.len();
                    let numbers: Vec<u32> = section.verses.iter().map(|v| v.number).collect();
                    let gaps = numbers
                        .windows(2)
                        .any(|pair| pair[1] != pair[0].saturating_add(1));
                    if numbers.first() != Some(&1) || gaps {
                        bad.push(format!(
                            "{} first={:?} count={}",
                            entry.display,
                            numbers.first(),
                            numbers.len()
                        ));
                    }
                }
                Err(err) => errors.push(format!("{} -> {err}", entry.display)),
            }
        }
        println!(
            "\n=== TODOS: chapters={chapters} verses={verses} bad={} errors={} ===",
            bad.len(),
            errors.len()
        );
        for line in bad.iter().take(20) {
            println!("BAD  {line}");
        }
        for line in errors.iter().take(20) {
            println!("ERR  {line}");
        }
        return;
    }

    println!("--- primeros 20 del índice ---");
    for (i, entry) in book.toc.iter().take(20).enumerate() {
        println!(
            "{i:>4}  L{}  {:<45} -> {}",
            entry.level, entry.display, entry.href
        );
    }

    let needle = std::env::args().nth(2);
    let target = needle
        .as_deref()
        .and_then(|needle| {
            book.toc
                .iter()
                .find(|e| e.display == needle)
                .or_else(|| book.toc.iter().find(|e| e.display.contains(needle)))
        })
        .or_else(|| {
            book.toc
                .iter()
                .find(|e| e.display.starts_with("Génesis") && e.display.ends_with("· 1"))
        })
        .or_else(|| book.toc.iter().find(|e| e.display.contains("Génesis")))
        .or_else(|| book.toc.first());
    if let Some(entry) = target {
        println!("\n--- leyendo {:?} -> {} ---", entry.display, entry.href);
        match read_section(&book, &entry.href) {
            Ok(section) => {
                println!(
                    "title={:?} verses={} paragraphs={}",
                    section.title,
                    section.verses.len(),
                    section.paragraphs.len()
                );
                for verse in section.verses.iter().take(3) {
                    println!("{:>3}: {}", verse.number, verse.text);
                }
                if let Some(last) = section.verses.last() {
                    println!("{:>3}: {}", last.number, last.text);
                }
                if let Some(verse) = section.verses.iter().find(|v| v.number == 16) {
                    println!(" 16: {}", verse.text);
                }
            }
            Err(err) => println!("ERROR: {err}"),
        }
    }
}
