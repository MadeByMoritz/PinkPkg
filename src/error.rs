// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! One error type: a message that is already translated and ready to show.

use std::fmt;
use std::path::Path;

#[derive(Debug)]
pub struct Error(pub String);

impl Error {
    /// The message is on the screen already; only the exit code is left.
    pub fn shown() -> Error {
        Error(String::new())
    }
}

/// An operating system error in the user's language, with what to do for
/// the common ones.
pub fn io_text(e: &std::io::Error) -> String {
    use std::io::ErrorKind as K;
    match e.kind() {
        K::PermissionDenied if !crate::system::euid_root() => tr!(
            "keine Berechtigung (mit sudo starten)",
            "permission denied (run it with sudo)"
        ),
        K::PermissionDenied => tr!("keine Berechtigung", "permission denied"),
        K::NotFound => tr!("nicht vorhanden", "does not exist"),
        K::AlreadyExists => tr!("gibt es schon", "exists already"),
        K::StorageFull => tr!(
            "kein Platz mehr auf dem Datenträger",
            "no space left on the device"
        ),
        K::ReadOnlyFilesystem => tr!(
            "Dateisystem ist schreibgeschützt",
            "the file system is read-only"
        ),
        K::IsADirectory => tr!("ist ein Ordner", "is a folder"),
        K::NotADirectory => tr!("ist kein Ordner", "is not a folder"),
        K::InvalidData => tr!("ungültiger Inhalt", "invalid content"),
        K::Interrupted => tr!("abgebrochen", "interrupted"),
        _ => match e.raw_os_error() {
            Some(code) => format!("{} ({code})", strip_os(e)),
            None => e.to_string(),
        },
    }
}

/// `No such file (os error 2)` → `No such file`.
fn strip_os(e: &std::io::Error) -> String {
    let s = e.to_string();
    match s.find(" (os error") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Attach the path an I/O error happened on.
pub trait Ctx<T> {
    fn at(self, path: &Path) -> Result<T>;
}

impl<T> Ctx<T> for std::io::Result<T> {
    fn at(self, path: &Path) -> Result<T> {
        self.map_err(|e| Error(format!("{}: {}", path.display(), io_text(&e))))
    }
}
