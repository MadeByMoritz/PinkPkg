// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! PinkPkg: package management for PinkStarOS.
//!
//! PinkPkg speaks apt. Debian packages go to apt unchanged; the packages of
//! the PinkStarOS projects come from the newest GitHub release of each
//! project, checked against SHA-256 sums, and are installed through apt as
//! well, so dpkg stays the one record of what is installed.

/// A message in German or English, chosen once from the locale.
macro_rules! tr {
    ($de:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if crate::ui::de() { format!($de $(, $a)*) } else { format!($en $(, $a)*) }
    };
}

/// Return early with a translated error.
macro_rules! bail {
    ($($t:tt)*) => { return Err(crate::error::Error(tr!($($t)*))) };
}

mod catalog;
mod cli;
mod deb;
mod error;
mod fetch;
mod github;
mod index;
mod install;
mod paths;
mod source;
mod system;
mod ui;
mod version;

use std::process::ExitCode;

fn main() -> ExitCode {
    // `pinkpkg catalog | head`: end quietly when the reader is gone, as
    // other Unix programs do, instead of panicking on the broken pipe.
    // SAFETY: setting a signal disposition before any thread is started.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let mut args = Vec::new();
    for a in std::env::args_os().skip(1) {
        match a.into_string() {
            Ok(s) => args.push(s),
            Err(a) => {
                ui::error(&tr!(
                    "Argument ist kein gültiges UTF-8: {:?}",
                    "Argument is not valid UTF-8: {:?}",
                    a
                ));
                return ExitCode::from(100);
            }
        }
    }
    match cli::run(args) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            if !e.0.is_empty() {
                ui::error(&e.0);
            }
            ExitCode::from(100)
        }
    }
}
