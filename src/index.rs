// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Release lists: what the newest release of each project offers, with the
//! SHA-256 of every package.
//!
//! A package is only usable with a checksum. GitHub records one for every
//! uploaded file (`digest`); a release can also carry SHA256SUMS or a
//! `<file>.sha256`. Where two sources exist they must agree.

use crate::catalog::Project;
use crate::error::{Ctx, Error, Result};
use crate::github::{self, Latest, Release};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// No checksum published for the file.
    NoSum,
    /// Two published checksums disagree.
    Mismatch,
}

impl Problem {
    fn code(&self) -> &'static str {
        match self {
            Problem::NoSum => "nosum",
            Problem::Mismatch => "mismatch",
        }
    }

    fn from_code(s: &str) -> Option<Problem> {
        match s {
            "nosum" => Some(Problem::NoSum),
            "mismatch" => Some(Problem::Mismatch),
            _ => None,
        }
    }

    pub fn message(&self, file: &str) -> String {
        match self {
            Problem::NoSum => tr!(
                "{}: der Release nennt keine Prüfsumme, PinkPkg installiert es deshalb nicht",
                "{}: the release names no checksum, so PinkPkg does not install it",
                file
            ),
            Problem::Mismatch => tr!(
                "{}: SHA256SUMS und GitHub nennen verschiedene Prüfsummen, PinkPkg installiert es deshalb nicht",
                "{}: SHA256SUMS and GitHub name different checksums, so PinkPkg does not install it",
                file
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Pkg {
    pub package: String,
    pub version: String,
    pub arch: String,
    pub file: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
    pub problem: Option<Problem>,
}

#[derive(Debug, Clone)]
pub struct List {
    pub project: String,
    pub owner: String,
    pub repo: String,
    /// None: the repository has no release yet.
    pub tag: Option<String>,
    pub release_url: String,
    pub fetched: u64,
    pub packages: Vec<Pkg>,
    /// Other files of the release (archives, ISO images, ...).
    pub other_files: Vec<String>,
}

impl List {
    /// Packages for this machine: its architecture or `all`.
    pub fn for_arch<'a>(&'a self, arch: &str) -> impl Iterator<Item = &'a Pkg> + 'a {
        let arch = arch.to_string();
        self.packages
            .iter()
            .filter(move |p| p.arch == arch || p.arch == "all")
    }

    fn to_json(&self) -> Value {
        json!({
            "format": 1,
            "project": self.project,
            "owner": self.owner,
            "repo": self.repo,
            "tag": self.tag,
            "release_url": self.release_url,
            "fetched": self.fetched,
            "other_files": self.other_files,
            "packages": self.packages.iter().map(|p| json!({
                "package": p.package, "version": p.version, "arch": p.arch,
                "file": p.file, "url": p.url, "size": p.size,
                "sha256": p.sha256, "problem": p.problem.as_ref().map(Problem::code),
            })).collect::<Vec<_>>(),
        })
    }

    fn from_json(v: &Value) -> Option<List> {
        if v["format"].as_u64() != Some(1) {
            return None;
        }
        let s = |k: &str| v[k].as_str().map(str::to_string);
        let mut packages = Vec::new();
        for p in v["packages"].as_array()? {
            let g = |k: &str| p[k].as_str().map(str::to_string);
            packages.push(Pkg {
                package: g("package")?,
                version: g("version")?,
                arch: g("arch")?,
                file: g("file")?,
                url: g("url")?,
                size: p["size"].as_u64().unwrap_or(0),
                sha256: g("sha256").filter(|h| crate::fetch::is_sha256(h)),
                problem: p["problem"].as_str().and_then(Problem::from_code),
            });
        }
        Some(List {
            project: s("project")?,
            owner: s("owner")?,
            repo: s("repo")?,
            tag: s("tag"),
            release_url: s("release_url").unwrap_or_default(),
            fetched: v["fetched"].as_u64().unwrap_or(0),
            packages,
            other_files: v["other_files"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}

/// `<hex>  <file>` or `<hex> *<file>` lines.
pub fn parse_sums(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if let (Some(h), Some(f)) = (it.next(), it.next())
            && crate::fetch::is_sha256(h)
        {
            let f = f.trim_start_matches('*').trim_start_matches("./");
            map.insert(f.to_string(), h.to_lowercase());
        }
    }
    map
}

/// Build the list from a release. `fetch_doc` downloads a small file of
/// the release (SHA256SUMS, `<file>.sha256`) with its GitHub checksum.
pub fn from_release(
    project: &Project,
    release: &Release,
    mut fetch_doc: impl FnMut(&str, Option<&str>) -> Result<String>,
) -> Result<List> {
    let sums = match release.assets.iter().find(|a| a.name == "SHA256SUMS") {
        Some(a) => parse_sums(&fetch_doc(&a.url, a.digest.as_deref())?),
        None => HashMap::new(),
    };
    let mut packages = Vec::new();
    let mut other_files = Vec::new();
    for a in &release.assets {
        let Some(d) = crate::deb::parse_filename(&a.name) else {
            if a.name != "SHA256SUMS" && !a.name.ends_with(".sha256") {
                other_files.push(a.name.clone());
            }
            continue;
        };
        let mut from_file = sums.get(&a.name).cloned();
        if from_file.is_none()
            && let Some(s) = release
                .assets
                .iter()
                .find(|x| x.name == format!("{}.sha256", a.name))
        {
            let text = fetch_doc(&s.url, s.digest.as_deref())?;
            from_file = parse_sums(&text).get(&a.name).cloned().or_else(|| {
                // A bare checksum without a file name.
                let t = text.trim();
                crate::fetch::is_sha256(t).then(|| t.to_lowercase())
            });
        }
        let (sha256, problem) = match (&a.digest, &from_file) {
            (Some(g), Some(f)) if g == f => (Some(g.clone()), None),
            (Some(_), Some(_)) => (None, Some(Problem::Mismatch)),
            (Some(h), None) | (None, Some(h)) => (Some(h.clone()), None),
            (None, None) => (None, Some(Problem::NoSum)),
        };
        packages.push(Pkg {
            package: d.package,
            version: d.version,
            arch: d.arch,
            file: a.name.clone(),
            url: a.url.clone(),
            size: a.size,
            sha256,
            problem,
        });
    }
    packages.sort_by(|a, b| a.package.cmp(&b.package).then(a.arch.cmp(&b.arch)));
    Ok(List {
        project: project.name.clone(),
        owner: project.owner.clone(),
        repo: project.repo.clone(),
        tag: Some(release.tag.clone()),
        release_url: release.html_url.clone(),
        fetched: crate::system::now(),
        packages,
        other_files,
    })
}

/// Ask GitHub for the newest release of a project.
pub fn fetch(project: &Project) -> Result<List> {
    match github::latest(&project.owner, &project.repo)? {
        Latest::None => Ok(List {
            project: project.name.clone(),
            owner: project.owner.clone(),
            repo: project.repo.clone(),
            tag: None,
            release_url: String::new(),
            fetched: crate::system::now(),
            packages: vec![],
            other_files: vec![],
        }),
        Latest::Found(rel) => from_release(project, &rel, |url, sha| {
            crate::fetch::text(url, sha).map_err(|e| Error(e.message(url)))
        }),
    }
}

pub struct Index {
    pub lists: BTreeMap<String, List>,
}

impl Index {
    pub fn load() -> Index {
        let dir = &crate::paths::get().lists;
        let mut lists = BTreeMap::new();
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_none_or(|x| x != "json") {
                    continue;
                }
                let parsed = std::fs::read_to_string(&p)
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .and_then(|v| List::from_json(&v));
                if let Some(l) = parsed {
                    lists.insert(l.project.clone(), l);
                }
            }
        }
        Index { lists }
    }

    pub fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }

    /// Keep a list in memory and, when allowed, on disk.
    pub fn store(&mut self, list: List) -> Result<()> {
        if crate::system::may_change_system() {
            save(&list)?;
        }
        self.lists.insert(list.project.clone(), list);
        Ok(())
    }

    /// The candidate of a package for this architecture, and its project.
    pub fn candidate(&self, package: &str, arch: &str) -> Option<(&List, &Pkg)> {
        self.lists.values().find_map(|l| {
            l.for_arch(arch)
                .filter(|p| p.package == package)
                .max_by(|a, b| {
                    // Prefer the machine's own architecture over `all`.
                    (a.arch == arch).cmp(&(b.arch == arch))
                })
                .map(|p| (l, p))
        })
    }

    /// The project a package name belongs to, in any architecture.
    pub fn project_of(&self, package: &str) -> Option<&str> {
        self.lists
            .values()
            .find(|l| l.packages.iter().any(|p| p.package == package))
            .map(|l| l.project.as_str())
    }

    /// Age in seconds of the oldest list, None if there is none.
    pub fn oldest(&self) -> Option<u64> {
        self.lists
            .values()
            .map(|l| crate::system::now().saturating_sub(l.fetched))
            .max()
    }
}

fn save(list: &List) -> Result<()> {
    let dir = &crate::paths::get().lists;
    crate::system::mkdir(dir, 0o755)?;
    let path = dir.join(format!("{}.json", list.project));
    let tmp = dir.join(format!(".{}.json.new", list.project));
    let text = serde_json::to_string_pretty(&list.to_json()).map_err(|e| Error(e.to_string()))?;
    write_file(&tmp, text.as_bytes())?;
    std::fs::rename(&tmp, &path).at(&path)
}

fn write_file(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o644)
        .open(path)
        .at(path)?;
    f.write_all(data).at(path)?;
    f.sync_all().at(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::Asset;

    fn asset(name: &str, digest: Option<&str>) -> Asset {
        Asset {
            name: name.into(),
            url: format!("https://github.com/MadeByMoritz/x/releases/download/v1/{name}"),
            size: 10,
            digest: digest.map(str::to_string),
        }
    }

    #[test]
    fn checksums() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let c = "c".repeat(64);
        let rel = Release {
            tag: "v1.0.0".into(),
            html_url: String::new(),
            assets: vec![
                asset("both_1.0.0_all.deb", Some(&a)),
                asset("differ_1.0.0_amd64.deb", Some(&a)),
                asset("onlysums_1.0.0_amd64.deb", None),
                asset("onlygh_1.0.0_arm64.deb", Some(&c)),
                asset("none_1.0.0_all.deb", None),
                asset("single_1.0.0_all.deb", None),
                asset("single_1.0.0_all.deb.sha256", None),
                asset("SHA256SUMS", None),
                asset("image.iso", Some(&a)),
            ],
        };
        let p = crate::catalog::Catalog::load()
            .by_name("zenit")
            .unwrap()
            .clone();
        let list = from_release(&p, &rel, |url, _| {
            Ok(if url.ends_with("SHA256SUMS") {
                format!("{a}  both_1.0.0_all.deb\n{b} *differ_1.0.0_amd64.deb\n{c}  onlysums_1.0.0_amd64.deb\n")
            } else {
                format!("{b}  single_1.0.0_all.deb\n")
            })
        })
        .unwrap();
        let get = |n: &str| list.packages.iter().find(|p| p.package == n).unwrap();
        assert_eq!(get("both").sha256.as_deref(), Some(a.as_str()));
        assert_eq!(get("differ").problem, Some(Problem::Mismatch));
        assert_eq!(get("onlysums").sha256.as_deref(), Some(c.as_str()));
        assert_eq!(get("onlygh").sha256.as_deref(), Some(c.as_str()));
        assert_eq!(get("none").problem, Some(Problem::NoSum));
        assert_eq!(get("single").sha256.as_deref(), Some(b.as_str()));
        assert_eq!(list.other_files, vec!["image.iso".to_string()]);
        let round = List::from_json(&list.to_json()).unwrap();
        assert_eq!(round.packages.len(), list.packages.len());
        assert_eq!(round.packages[2].problem, list.packages[2].problem);
        let idx = Index {
            lists: [(list.project.clone(), list)].into_iter().collect(),
        };
        assert_eq!(
            idx.candidate("onlygh", "amd64").map(|x| x.1.arch.as_str()),
            None
        );
        assert_eq!(idx.candidate("onlygh", "arm64").unwrap().1.arch, "arm64");
        assert_eq!(idx.project_of("onlygh"), Some("zenit"));
    }
}
