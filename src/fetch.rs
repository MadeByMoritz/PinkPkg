// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Downloads through apt's own acquire code (`apt-helper download-file`):
//! the same HTTPS stack, proxy settings and _apt sandbox as apt, and no TLS
//! library of PinkPkg's own.

use crate::error::{Ctx, Error, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub enum FetchError {
    NotFound,
    RateLimited,
    /// No network, the name does not resolve, or the host does not answer.
    Offline(String),
    /// apt-helper's own SHA-256 check failed.
    Mismatch,
    Other(String),
}

fn host_of(url: &str) -> String {
    url.split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("")
        .to_string()
}

impl FetchError {
    pub fn message(&self, url: &str) -> String {
        match self {
            FetchError::NotFound => tr!("{}: nicht gefunden (404)", "{}: not found (404)", url),
            FetchError::RateLimited => tr!(
                "GitHub lässt gerade keine weiteren Abfragen zu (60 pro Stunde ohne Anmeldung). Versuch es später noch einmal.",
                "GitHub allows no more requests right now (60 per hour without login). Try again later."
            ),
            FetchError::Other(m) => format!("{url}: {m}"),
            FetchError::Offline(host) => tr!(
                "Keine Verbindung zu {}. Ist das Netzwerk verbunden?",
                "No connection to {}. Is the network connected?",
                host
            ),
            FetchError::Mismatch => tr!(
                "{}: Prüfsumme stimmt nicht. Die Datei wurde unterwegs verändert oder ist beschädigt.",
                "{}: checksum mismatch. The file was changed on the way or is damaged.",
                url
            ),
        }
    }
}

static RATE_LIMITED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static OFFLINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a download in this run found no connection.
pub fn offline() -> bool {
    OFFLINE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether GitHub refused a request for too many requests in this run.
pub fn rate_limited() -> bool {
    RATE_LIMITED.load(std::sync::atomic::Ordering::Relaxed)
}

fn apt_helper() -> String {
    std::env::var("PINKPKG_TEST_APT_HELPER")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/lib/apt/apt-helper".into())
}

/// Only https, and plain http only for a test stand-in.
fn allowed_url(url: &str) -> bool {
    url.starts_with("https://")
        || (crate::paths::test_root().is_some() && url.starts_with("http://127.0.0.1"))
        || (crate::paths::test_root().is_some() && url.starts_with("http://10.0.2.2"))
}

/// Download `url` to `dest`. With `sha256`, apt-helper checks it as well.
pub fn download(
    url: &str,
    dest: &Path,
    sha256: Option<&str>,
) -> std::result::Result<(), FetchError> {
    if !allowed_url(url) {
        return Err(FetchError::Other(tr!(
            "Nur HTTPS ist erlaubt.",
            "Only HTTPS is allowed."
        )));
    }
    let _ = std::fs::remove_file(dest);
    let mut cmd = Command::new(apt_helper());
    cmd.args(["-o", "APT::Color=0", "download-file", url])
        .arg(dest)
        .env("LC_ALL", "C.UTF-8");
    if let Some(h) = sha256 {
        cmd.arg(format!("SHA256:{h}"));
    }
    let out = cmd.output().map_err(|e| {
        FetchError::Other(tr!(
            "{} lässt sich nicht starten: {}",
            "Cannot start {}: {}",
            apt_helper(),
            crate::error::io_text(&e)
        ))
    })?;
    if out.status.success() && dest.exists() {
        return Ok(());
    }
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if text.contains(" 404 ") || text.contains("404  Not Found") {
        return Err(FetchError::NotFound);
    }
    if text.contains(" 403 ") || text.contains(" 429 ") {
        RATE_LIMITED.store(true, std::sync::atomic::Ordering::Relaxed);
        return Err(FetchError::RateLimited);
    }
    if [
        "Could not resolve",
        "Temporary failure resolving",
        "Could not connect",
        "Connection timed out",
        "Network is unreachable",
        "No route to host",
        "Connection refused",
        "Connection failed",
    ]
    .iter()
    .any(|m| text.contains(m))
    {
        OFFLINE.store(true, std::sync::atomic::Ordering::Relaxed);
        return Err(FetchError::Offline(host_of(url)));
    }
    if text.contains("Hash Sum mismatch") || text.contains("Hashes of expected file") {
        return Err(FetchError::Mismatch);
    }
    let msg = text
        .lines()
        .filter(|l| l.starts_with("E:") || l.starts_with("Err"))
        .map(|l| l.trim_start_matches("E:").trim())
        .collect::<Vec<_>>()
        .join("; ");
    Err(FetchError::Other(if msg.is_empty() {
        text.trim().to_string()
    } else {
        msg
    }))
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path).at(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).at(path)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

/// A private folder for downloads that is removed again at the end.
///
/// As root it lives in /var/cache/pinkpkg/partial and belongs to _apt, so
/// apt-helper can drop its privileges for the download as apt does.
pub struct Scratch {
    pub path: PathBuf,
}

impl Scratch {
    pub fn new() -> Result<Scratch> {
        let base = if crate::system::euid_root() || crate::paths::test_root().is_some() {
            let p = crate::paths::get().partial.clone();
            crate::system::mkdir(&p, 0o755)?;
            remove_stale(&p);
            p
        } else {
            std::env::temp_dir()
        };
        let template = base.join("pinkpkg-XXXXXX");
        let mut bytes = template.as_os_str().as_encoded_bytes().to_vec();
        bytes.push(0);
        // SAFETY: bytes is a writable NUL-terminated template.
        let p = unsafe { libc::mkdtemp(bytes.as_mut_ptr().cast()) };
        if p.is_null() {
            return Err(Error(format!(
                "{}: {}",
                base.display(),
                crate::error::io_text(&std::io::Error::last_os_error())
            )));
        }
        bytes.pop();
        let path =
            PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes));
        if crate::system::euid_root()
            && let Some(u) = crate::system::user("_apt")
        {
            crate::system::chown(&path, u.uid, 0)?;
        }
        Ok(Scratch { path })
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Leftovers of runs that were stopped (Ctrl+C) before they cleaned up.
fn remove_stale(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() > 24 * 3600);
        if old && e.file_name().to_string_lossy().starts_with("pinkpkg-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Download a small text document (an API answer or a checksum list).
pub fn text(url: &str, sha256: Option<&str>) -> std::result::Result<String, FetchError> {
    let scratch = Scratch::new().map_err(|e| FetchError::Other(e.0))?;
    let f = scratch.file("doc");
    download(url, &f, sha256)?;
    let meta = std::fs::metadata(&f).map_err(|e| FetchError::Other(crate::error::io_text(&e)))?;
    if meta.len() > 8 << 20 {
        return Err(FetchError::Other(tr!(
            "Antwort zu groß",
            "Answer too large"
        )));
    }
    std::fs::read_to_string(&f).map_err(|e| FetchError::Other(crate::error::io_text(&e)))
}

/// Move a finished download into place, also across file systems.
pub fn move_into(from: &Path, to: &Path) -> Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let tmp = to.with_extension("partial");
    std::fs::copy(from, &tmp).at(&tmp)?;
    std::fs::rename(&tmp, to).at(to)?;
    let _ = std::fs::remove_file(from);
    Ok(())
}
