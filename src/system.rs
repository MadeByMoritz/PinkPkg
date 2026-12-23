// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! dpkg, apt and the operating system. Programs are started with argument
//! lists, never through a shell built from user input.

use crate::error::{Ctx, Error, Result};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub fn euid_root() -> bool {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

/// Root, or a test run below PINKPKG_TEST_ROOT. PINKPKG_TEST_AS_USER makes
/// a test run behave like a normal user (it can only take rights away).
pub fn may_change_system() -> bool {
    if crate::paths::test_root().is_some() && std::env::var_os("PINKPKG_TEST_AS_USER").is_some() {
        return false;
    }
    euid_root() || crate::paths::test_root().is_some()
}

pub fn require_root(cmdline: &str) -> Result<()> {
    if may_change_system() {
        return Ok(());
    }
    crate::ui::error(&tr!(
        "Dafür braucht PinkPkg Root-Rechte.",
        "PinkPkg needs root for this."
    ));
    crate::ui::note(&tr!(
        "Starte es mit sudo: sudo pinkpkg {}",
        "Run it with sudo: sudo pinkpkg {}",
        cmdline
    ));
    Err(Error::shown())
}

pub fn host_arch() -> &'static str {
    static A: OnceLock<String> = OnceLock::new();
    A.get_or_init(|| {
        let out = Command::new("dpkg").arg("--print-architecture").output();
        match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
            _ => match std::env::consts::ARCH {
                "x86_64" => "amd64",
                "aarch64" => "arm64",
                "arm" => "armhf",
                "x86" => "i386",
                other => other,
            }
            .to_string(),
        }
    })
}

/// Installed packages and their versions, from the dpkg database. Test
/// runs can name them in a file instead (`package version` per line).
pub fn installed() -> Result<HashMap<String, String>> {
    if crate::paths::test_root().is_some()
        && let Ok(f) = std::env::var("PINKPKG_TEST_INSTALLED")
    {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        return Ok(text
            .lines()
            .filter_map(|l| l.split_once(' '))
            .map(|(p, v)| (p.to_string(), v.trim().to_string()))
            .collect());
    }
    let out = Command::new("dpkg-query")
        .args(["-W", "-f", "${Package}\t${Version}\t${db:Status-Status}\n"])
        .stderr(Stdio::null())
        .output()
        .map_err(|e| start_error("dpkg-query", &e))?;
    let mut map = HashMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut f = line.split('\t');
        if let (Some(p), Some(v), Some(s)) = (f.next(), f.next(), f.next())
            && s == "installed"
        {
            map.insert(p.to_string(), v.to_string());
        }
    }
    Ok(map)
}

/// The control fields of a .deb file.
pub fn deb_control(path: &Path) -> Result<std::collections::BTreeMap<String, String>> {
    let out = Command::new("dpkg-deb")
        .arg("-f")
        .arg(path)
        .output()
        .map_err(|e| start_error("dpkg-deb", &e))?;
    if !out.status.success() {
        bail!(
            "{} ist kein lesbares Debian-Paket: {}",
            "{} is not a readable Debian package: {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(crate::deb::parse_control(&String::from_utf8_lossy(
        &out.stdout,
    )))
}

/// Whether apt has never fetched the lists of Debian: its folder is there
/// but holds no list of packages. That is so right after the installation
/// from the medium, and apt then finds no package of Debian at all.
pub fn debian_lists_missing() -> bool {
    let Ok(entries) = std::fs::read_dir(&crate::paths::get().apt_lists) else {
        return false;
    };
    !entries
        .flatten()
        .any(|e| e.file_name().to_string_lossy().contains("_Packages"))
}

pub fn apt_program() -> String {
    std::env::var("PINKPKG_TEST_APT")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "apt".into())
}

/// apt, speaking the language set in Orbit if there is one; with no Orbit
/// setting apt follows the locale as usual.
pub fn apt() -> Command {
    let mut cmd = Command::new(apt_program());
    if let Some(l) = crate::ui::orbit_lang() {
        for (k, v) in messages_env(l) {
            cmd.env(k, v);
        }
    }
    cmd
}

/// Environment for apt's messages in `lang` ("de" or "en"). LC_ALL, not
/// just LANGUAGE or LC_MESSAGES: gettext ignores LANGUAGE in the C locale,
/// and glibc drops the whole locale when one category names a locale that
/// is not installed. C.UTF-8 always exists.
fn messages_env(lang: &str) -> [(&'static str, &'static str); 2] {
    if lang == "de" {
        [("LC_ALL", "de_DE.UTF-8"), ("LANGUAGE", "de")]
    } else {
        [("LC_ALL", "C.UTF-8"), ("LANGUAGE", "en")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apt_language() {
        assert!(messages_env("de").contains(&("LC_ALL", "de_DE.UTF-8")));
        assert!(messages_env("en").contains(&("LC_ALL", "C.UTF-8")));
    }
}

/// A program that could not be started.
fn start_error(prog: &str, e: &std::io::Error) -> Error {
    Error(tr!(
        "{} lässt sich nicht starten: {}",
        "Cannot start {}: {}",
        prog,
        crate::error::io_text(e)
    ))
}

/// Run and wait; the exit code, 100 if killed.
pub fn run(mut cmd: Command) -> Result<u8> {
    let prog = cmd.get_program().to_string_lossy().into_owned();
    let st = cmd.status().map_err(|e| start_error(&prog, &e))?;
    Ok(st.code().map(|c| c.clamp(0, 255) as u8).unwrap_or(100))
}

/// Replace this process (for commands that are apt's alone).
pub fn exec(mut cmd: Command) -> Error {
    let prog = cmd.get_program().to_string_lossy().into_owned();
    let e = cmd.exec();
    start_error(&prog, &e)
}

/// Bytes free for an unprivileged user on the file system of `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c is a valid C string, s a valid out pointer.
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    Some(s.f_bavail as u64 * s.f_frsize as u64)
}

#[derive(Debug, Clone)]
pub struct User {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub home: PathBuf,
}

pub fn user(name: &str) -> Option<User> {
    let c = CString::new(name).ok()?;
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0u8; 16384];
    let mut result: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: all pointers are valid for the call; buf outlives the reads.
    let rc = unsafe {
        libc::getpwnam_r(
            c.as_ptr(),
            &mut pw,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() {
        return None;
    }
    // SAFETY: getpwnam_r filled pw with pointers into buf.
    let home = unsafe { CStr::from_ptr(pw.pw_dir) };
    Some(User {
        name: name.to_string(),
        uid: pw.pw_uid,
        gid: pw.pw_gid,
        home: PathBuf::from(std::ffi::OsStr::from_bytes(home.to_bytes())),
    })
}

pub fn chown(path: &Path, uid: u32, gid: u32) -> Result<()> {
    std::os::unix::fs::chown(path, Some(uid), Some(gid)).at(path)
}

/// Create a directory (and parents) with the given mode.
pub fn mkdir(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(mode)
        .create(path)
        .at(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).at(path)
}

/// An exclusive lock for the run, released when the process ends.
pub struct Lock(#[allow(dead_code)] std::fs::File);

pub fn lock() -> Result<Lock> {
    use std::os::unix::io::AsRawFd;
    let path = &crate::paths::get().lock;
    if let Some(dir) = path.parent() {
        mkdir(dir, 0o755)?;
    }
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .at(path)?;
    // SAFETY: the descriptor is open for the lifetime of f.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        bail!(
            "PinkPkg läuft schon (Sperre {}). Warte, bis es fertig ist.",
            "PinkPkg is already running (lock {}). Wait until it is done.",
            path.display()
        );
    }
    Ok(Lock(f))
}

/// Append a line to the history log; failures only warn.
pub fn history(line: &str) {
    use std::io::Write;
    let path = &crate::paths::get().history;
    let res = (|| -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let now = Command::new("date")
            .arg("--iso-8601=seconds")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        writeln!(f, "{now} {line}")
    })();
    if let Err(e) = res {
        crate::ui::warn(&format!(
            "{}: {}",
            path.display(),
            crate::error::io_text(&e)
        ));
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
