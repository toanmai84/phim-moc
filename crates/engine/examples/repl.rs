//! Gõ thử engine trong terminal.
//!
//! ```text
//! cargo run -p phimmoc-engine --example repl            # Telex
//! cargo run -p phimmoc-engine --example repl -- vni     # VNI
//! cargo run -p phimmoc-engine --example repl -- simple  # Simple Telex
//! ```
//! Gõ một dòng rồi Enter để xem kết quả. Dòng trống hoặc Ctrl+Z để thoát.

use std::io::{self, BufRead, Write};

use phimmoc_engine::{InputMethod, Options, convert};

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
        writeln!(stdout, "{}", convert(&line, &options))?;
        stdout.flush()?;
    }
    Ok(())
}
