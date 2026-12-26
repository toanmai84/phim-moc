//! Gõ thử engine trong terminal.
//!
//! ```text
//! cargo run -p phimmoc-engine --example repl            # Telex
//! cargo run -p phimmoc-engine --example repl -- vni     # VNI
//! cargo run -p phimmoc-engine --example repl -- simple  # Simple Telex
//! ```
//! Gõ một dòng rồi Enter để xem kết quả. Dòng trống hoặc Ctrl+Z để thoát. Trong dòng, `⌫` là phím
//! xoá lùi: xoá về từ đã gõ xong rồi gõ tiếp thì từ đó mở lại, như trong ô nhập thật.

use std::io::{self, BufRead, Write};

use phimmoc_engine::{Engine, InputMethod, Options, convert, glues_word};

fn main() -> io::Result<()> {
    let input_method = match std::env::args().nth(1).as_deref() {
        Some("vni") => InputMethod::Vni,
        Some("simple") => InputMethod::SimpleTelex,
        _ => InputMethod::Telex,
    };
    let options = Options {
        input_method,
        ..Options::default()
    };
    println!("Phím Mộc — {input_method:?}. Dòng trống để thoát.");
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        let shown = if line.contains('⌫') {
            with_backspace(&line, &options)
        } else {
            convert(&line, &options)
        };
        writeln!(stdout, "{shown}")?;
        stdout.flush()?;
    }
    Ok(())
}

fn with_backspace(line: &str, options: &Options) -> String {
    let mut engine = Engine::new(options.clone());
    // Chữ đã chốt, từ đang gõ, phím gốc của từ vừa chốt, và phím ngay trước có phải xoá lùi.
    let (mut doc, mut word, mut recent, mut back) =
        (String::new(), String::new(), String::new(), false);
    for key in line.chars() {
        if key == '⌫' {
            match engine.backspace() {
                Some(edit) => edit.apply_to(&mut word),
                None if word.is_empty() => back = doc.pop().is_some(),
                None => drop(word.pop()),
            }
            continue;
        }
        if engine.accepts_key(key) {
            if std::mem::take(&mut back) && word.is_empty() && !recent.is_empty() {
                let end = doc.trim_end_matches(glues_word).len();
                if engine.resume(&recent, &doc[end..]) {
                    word = doc.split_off(end);
                }
            }
            if word.is_empty() || back {
                engine.read_before(&doc, false, Some(&recent));
            }
            engine.push_key(key).apply_to(&mut word);
        } else {
            if !word.is_empty() {
                recent = engine.current_keys();
                word = engine.restored(Some(key)).unwrap_or(word);
                if let Some(earlier) = engine.end_word(key) {
                    if let Some(text) = earlier.replaces(&doc) {
                        for _ in 0..=earlier.shown.chars().count() {
                            doc.pop();
                        }
                        doc.push_str(&text);
                    }
                }
            }
            back = false;
            doc.push_str(&std::mem::take(&mut word));
            doc.push(key);
            engine.reset();
        }
    }
    doc + &word
}
