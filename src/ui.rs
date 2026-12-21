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

/// `de`, `de_DE.UTF-8`, `de_AT@euro` … → Some(true); another language →
/// Some(false); nothing usable (empty) → None.
fn locale_is_de(v: &str) -> Option<bool> {
    let v = v.trim().trim_matches('"').trim_matches('\'');
    if v.is_empty() {
        return None;
    }
    let first = v.split([':', '_', '-', '.', '@']).next().unwrap_or("");
    Some(first.eq_ignore_ascii_case("de"))
}

/// The language set in Orbit (Settings → Language and region), as Orbit
/// writes it to ~/.config/pinkstaros/desktop.toml: `[locale] language =
/// "de" | "en" | "system"`. Under sudo it is the setting of the user who
/// called sudo, not root's. None for "system" or when nothing is set.
pub fn orbit_lang() -> Option<&'static str> {
    static L: OnceLock<Option<&'static str>> = OnceLock::new();
    *L.get_or_init(|| {
        let text = orbit_config().and_then(|p| {
            let meta = std::fs::metadata(&p).ok()?;
            if !meta.is_file() || meta.len() > 256 * 1024 {
                return None;
            }
            std::fs::read_to_string(p).ok()
        })?;
        parse_orbit_lang(&text)
    })
}

fn orbit_config() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    let sudo_user = std::env::var("SUDO_USER")
        .ok()
        .filter(|u| !u.is_empty() && u != "root");
    let base = match sudo_user {
        Some(u) if crate::system::euid_root() => crate::system::user(&u)?.home.join(".config"),
        _ => match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            Some(x) => PathBuf::from(x),
            None => {
                PathBuf::from(std::env::var_os("HOME").filter(|v| !v.is_empty())?).join(".config")
            }
        },
    };
    Some(base.join("pinkstaros/desktop.toml"))
}

/// `language` in `[locale]` (older Orbit versions: `[appearance]`).
fn parse_orbit_lang(text: &str) -> Option<&'static str> {
    let mut section = String::new();
    let mut found = None;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if let Some(sec) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = sec.trim().to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim() != "language" || !(section == "locale" || section == "appearance") {
            continue;
        }
        let v = match v.trim().trim_matches('"').trim_matches('\'') {
            "de" => Some("de"),
            "en" => Some("en"),
            _ => None,
        };
        // [locale] wins over the old [appearance] key.
        if section == "locale" || found.is_none() {
            found = Some(v);
        }
    }
    found.flatten()
}

/// The system language from /etc/default/locale or /etc/locale.conf, for
/// runs without a locale in the environment (cron, systemd, sudo -i).
fn system_locale_is_de() -> Option<bool> {
    for file in ["/etc/default/locale", "/etc/locale.conf"] {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            let v = text.lines().rev().find_map(|l| {
                let l = l.trim();
                let l = l.strip_prefix("export ").unwrap_or(l).trim_start();
                l.strip_prefix(key)?.strip_prefix('=')
            });
            if let Some(de) = v.and_then(locale_is_de) {
                return Some(de);
            }
        }
    }
    None
}

/// German or English: the language set in Orbit, else the locale of the
/// environment, else the system's, else English.
pub fn de() -> bool {
    static DE: OnceLock<bool> = OnceLock::new();
    *DE.get_or_init(|| match orbit_lang() {
        Some(l) => l == "de",
        None => locale_is_de(&locale())
            .or_else(system_locale_is_de)
            .unwrap_or(false),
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
    fn orbit_language() {
        let t = |s: &str| parse_orbit_lang(s);
        assert_eq!(t("[locale]\nlanguage = \"en\"\n"), Some("en"));
        assert_eq!(
            t("[locale]\n# comment\nlanguage = \"de\" # mine\n"),
            Some("de")
        );
        assert_eq!(t("[locale]\nlanguage = \"system\"\n"), None);
        assert_eq!(t("[panel]\nlanguage = \"de\"\n"), None);
        assert_eq!(t("[appearance]\nlanguage = \"de\"\n"), Some("de"));
        assert_eq!(
            t("[appearance]\nlanguage = \"de\"\n[locale]\nlanguage = \"system\"\n"),
            None
        );
        assert_eq!(t(""), None);
    }

    #[test]
    fn locales() {
        assert_eq!(locale_is_de("de_DE.UTF-8"), Some(true));
        assert_eq!(locale_is_de("\"de_AT@euro\""), Some(true));
        assert_eq!(locale_is_de("en_US.UTF-8"), Some(false));
        assert_eq!(locale_is_de("C.UTF-8"), Some(false));
        assert_eq!(locale_is_de("denver"), Some(false));
        assert_eq!(locale_is_de(""), None);
    }

    #[test]
    fn sizes() {
        assert_eq!(size(512), "512 B");
        assert!(size(1_234_567).starts_with("1") && size(1_234_567).ends_with("2 MB"));
        assert!(size(2_500).ends_with("5 kB"));
    }
}
