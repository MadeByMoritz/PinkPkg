// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Where PinkPkg keeps its files, and the switches the tests use.
//!
//! `PINKPKG_TEST_ROOT` moves every path below a test folder and lets the
//! commands run without root; `PINKPKG_TEST_GITHUB_API`/`_WEB` point at a
//! local stand-in for GitHub; `PINKPKG_TEST_APT` replaces the apt program.
//! sudo drops these variables (env_reset), and whoever sets them for root
//! is root already.

use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Paths {
    /// Release lists, one JSON file per project (/var/lib/pinkpkg/lists).
    pub lists: PathBuf,
    /// Checked packages (/var/cache/pinkpkg/archives).
    pub archives: PathBuf,
    /// Downloads in progress (/var/cache/pinkpkg/partial, owned by _apt).
    pub partial: PathBuf,
    /// Source builds (/var/cache/pinkpkg/build).
    pub build: PathBuf,
    /// Lock file against two PinkPkg runs at once.
    pub lock: PathBuf,
    /// What came from where (/var/log/pinkpkg/history.log).
    pub history: PathBuf,
    /// More projects (/etc/pinkpkg/projects.d).
    pub projects_d: PathBuf,
    /// The package lists apt keeps of Debian (/var/lib/apt/lists).
    pub apt_lists: PathBuf,
}

pub fn test_root() -> Option<PathBuf> {
    std::env::var_os("PINKPKG_TEST_ROOT")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn get() -> &'static Paths {
    static P: OnceLock<Paths> = OnceLock::new();
    P.get_or_init(|| {
        let root = test_root().unwrap_or_else(|| PathBuf::from("/"));
        let p = |s: &str| root.join(s);
        Paths {
            lists: p("var/lib/pinkpkg/lists"),
            archives: p("var/cache/pinkpkg/archives"),
            partial: p("var/cache/pinkpkg/partial"),
            build: p("var/cache/pinkpkg/build"),
            lock: p("var/lib/pinkpkg/lock"),
            history: p("var/log/pinkpkg/history.log"),
            projects_d: p("etc/pinkpkg/projects.d"),
            apt_lists: p("var/lib/apt/lists"),
        }
    })
}

fn env_or(var: &str, default: &str) -> String {
    match std::env::var(var) {
        Ok(v) if !v.is_empty() => v.trim_end_matches('/').to_string(),
        _ => default.to_string(),
    }
}

pub fn github_api() -> String {
    env_or("PINKPKG_TEST_GITHUB_API", "https://api.github.com")
}

pub fn github_web() -> String {
    env_or("PINKPKG_TEST_GITHUB_WEB", "https://github.com")
}

/// `github.com/Owner/Repo`, for messages.
pub fn short_repo(owner: &str, repo: &str) -> String {
    let web = github_web();
    let host = web
        .split_once("://")
        .map(|(_, h)| h)
        .unwrap_or(web.as_str());
    format!("{host}/{owner}/{repo}")
}
