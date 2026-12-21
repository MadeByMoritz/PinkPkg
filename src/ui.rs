// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Terminal output in the Orbit look: graphite text, pink as a small accent.
//!
//! Colour only on a terminal and never with NO_COLOR or TERM=dumb. The star
//! falls back to `*` where the console font may not have it (TERM=linux or a
//! non-UTF-8 locale).

use std::io::{BufRead, IsTerminal, Write};
use std::sync::OnceLock;

/// Orbit Kit PINK (#FF3D81); 204 is the nearest colour of the 256 palette.
const PINK_24: &str = "\x1b[38;2;255;61;129m";
const PINK_256: &str = "\x1b[38;5;204m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RESET: &str = "\x1b[0m";

fn locale() -> String {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(var)
            && !v.is_empty()
        {
            return v;
        }
    }
    String::new()
}

/// German when the locale says so, English otherwise.
pub fn de() -> bool {
    static DE: OnceLock<bool> = OnceLock::new();
    *DE.get_or_init(|| {
        let l = locale();
        l.starts_with("de_") || l == "de" || l.starts_with("de.")
    })
}

fn term() -> String {
    std::env::var("TERM").unwrap_or_default()
}

fn colour_allowed() -> bool {
    std::env::var_os("NO_COLOR").is_none() && term() != "dumb"
}

fn colour_out() -> bool {
    static C: OnceLock<bool> = OnceLock::new();
    *C.get_or_init(|| colour_allowed() && std::io::stdout().is_terminal())
}

fn colour_err() -> bool {
    static C: OnceLock<bool> = OnceLock::new();
    *C.get_or_init(|| colour_allowed() && std::io::stderr().is_terminal())
}

fn pink_code() -> &'static str {
    let ct = std::env::var("COLORTERM").unwrap_or_default();
    if ct == "truecolor" || ct == "24bit" {
        PINK_24
    } else {
        PINK_256
    }
}

fn paint(on: bool, codes: &[&str], s: &str) -> String {
    if on {
        format!("{}{s}{RESET}", codes.concat())
    } else {
        s.to_string()
    }
}

pub fn pink(s: &str) -> String {
    paint(colour_out(), &[pink_code()], s)
}

pub fn pink_bold(s: &str) -> String {
    paint(colour_out(), &[BOLD, pink_code()], s)
}

pub fn bold(s: &str) -> String {
    paint(colour_out(), &[BOLD], s)
}

pub fn dim(s: &str) -> String {
    paint(colour_out(), &[DIM], s)
}

pub fn star() -> &'static str {
    let utf8 = {
        let l = locale().to_ascii_lowercase();
        l.contains("utf-8") || l.contains("utf8")
    };
    if utf8 && term() != "linux" {
        "✦"
    } else {
        "*"
    }
}

/// A section heading: pink star, bold text.
pub fn heading(text: &str) {
    println!("{} {}", pink_bold(star()), bold(text));
}

fn tagged(tag: &str, msg: &str) {
    let t = paint(colour_err(), &[BOLD, pink_code()], tag);
    let _ = std::io::stdout().flush();
    eprintln!("{t} {msg}");
}

/// Like apt: `E:` for errors, `W:` for warnings, `N:` for notes.
pub fn error(msg: &str) {
    tagged("E:", msg);
}

pub fn warn(msg: &str) {
    tagged("W:", msg);
}

pub fn note(msg: &str) {
    tagged("N:", msg);
}

/// Sizes the way apt writes them: kB and MB with one decimal, decimal comma
/// in German.
pub fn size(bytes: u64) -> String {
    let (v, unit) = if bytes >= 1_000_000_000 {
        (bytes as f64 / 1e9, "GB")
    } else if bytes >= 1_000_000 {
        (bytes as f64 / 1e6, "MB")
    } else if bytes >= 1000 {
        (bytes as f64 / 1e3, "kB")
    } else {
        return format!("{bytes} B");
    };
    let s = format!("{v:.1} {unit}");
    if de() { s.replace('.', ",") } else { s }
}

pub fn count(n: usize) -> String {
    if n == 1 {
        tr!("1 Paket", "1 package")
    } else {
        tr!("{} Pakete", "{} packages", n)
    }
}

/// Ask a yes/no question; Enter means yes, end of input means no.
pub fn confirm(question: &str) -> bool {
    let hint = tr!("[J/n]", "[Y/n]");
    print!("{question} {hint} ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => {
            println!();
            false
        }
        Ok(_) => {
            let a = line.trim().to_lowercase();
            a.is_empty() || a == "j" || a == "ja" || a == "y" || a == "yes"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(size(512), "512 B");
        assert!(size(1_234_567).starts_with("1") && size(1_234_567).ends_with("2 MB"));
        assert!(size(2_500).ends_with("5 kB"));
    }
}
