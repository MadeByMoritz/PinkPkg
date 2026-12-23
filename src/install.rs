// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The apt commands PinkPkg takes part in.
//!
//! Every name on the command line is either one of ours (a project, or a
//! package of a project's newest release) or Debian's. Ours are fetched from
//! GitHub, checked, and handed to apt as local .deb files in the same apt run
//! as the Debian names, so apt resolves and installs everything at once and
//! dpkg stays the record of what is installed.

use crate::catalog::Project;
use crate::cli::Args;
use crate::deb::Rel;
use crate::error::{Error, Result};
use crate::fetch::{self, Scratch};
use crate::index::{self, Index, Pkg};
use crate::{deb, paths, system, ui, version};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Lists older than this are fetched again before an upgrade.
const STALE_SECS: u64 = 3600;

pub enum Target {
    Project(String),
    Package(String, String),
    Debian(String),
}

/// A checked package file ready for apt.
#[derive(Clone)]
pub struct Item {
    pub project: String,
    pub tag: String,
    pub pkg: Pkg,
    pub path: PathBuf,
    pub control: BTreeMap<String, String>,
    pub built: bool,
}

pub struct Session {
    pub cat: crate::catalog::Catalog,
    pub index: Index,
    pub arch: String,
    pub installed: HashMap<String, String>,
    refreshed: HashSet<String>,
    counter: usize,
    rate_limited: bool,
}

/// A local .deb or a folder with debian/control: apt's alone.
fn looks_like_file(name: &str) -> bool {
    name.ends_with(".deb")
        || name.starts_with('/')
        || name.starts_with("./")
        || name.starts_with("../")
}

impl Session {
    pub fn new() -> Result<Session> {
        let cat = crate::catalog::Catalog::load();
        let mut index = Index::load();
        // The list of a project that left the catalogue stays on disk and is
        // never fetched again: its age must not count.
        index.lists.retain(|name, _| cat.by_name(name).is_some());
        Ok(Session {
            cat,
            index,
            arch: system::host_arch().to_string(),
            installed: system::installed()?,
            refreshed: HashSet::new(),
            counter: 0,
            rate_limited: false,
        })
    }

    pub fn project(&self, name: &str) -> Result<Project> {
        self.cat.by_name(name).cloned().ok_or_else(|| {
            Error(tr!(
                "Unbekanntes Projekt {}. Alle Projekte: pinkpkg catalog",
                "Unknown project {}. All projects: pinkpkg catalog",
                name
            ))
        })
    }

    fn next(&mut self) -> usize {
        self.counter += 1;
        self.counter
    }

    /// Fetch the newest release of a project, once per run. On failure an
    /// older list stays in use, with a warning.
    pub fn refresh(&mut self, name: &str) -> Result<()> {
        if !self.refreshed.insert(name.to_string()) {
            return Ok(());
        }
        let p = self.project(name)?;
        let n = self.next();
        let old = self.index.lists.get(name).and_then(|l| l.tag.clone());
        if self.rate_limited {
            return self.keep_old(name, &p, n, None);
        }
        match index::fetch(&p) {
            Ok(list) => {
                let short = p.short();
                match &list.tag {
                    None => println!(
                        "{} {short} {}",
                        ui::pink(&format!("Ign:{n}")),
                        ui::dim(&tr!("(noch kein Release)", "(no release yet)"))
                    ),
                    Some(tag) => {
                        let label = if old.as_deref() == Some(tag) {
                            tr!("OK:{}", "Hit:{}", n)
                        } else {
                            tr!("Holen:{}", "Get:{}", n)
                        };
                        let count = list.for_arch(&self.arch).count();
                        println!(
                            "{} {short} {tag} {}",
                            ui::pink(&label),
                            ui::dim(&format!("[{}]", ui::count(count)))
                        );
                    }
                }
                self.index.store(list)
            }
            Err(e) => {
                let first = !self.rate_limited;
                self.rate_limited = fetch::rate_limited();
                let err = (first || !self.rate_limited).then_some(e);
                self.keep_old(name, &p, n, err)
            }
        }
    }

    fn keep_old(&mut self, name: &str, p: &Project, n: usize, err: Option<Error>) -> Result<()> {
        if let Some(e) = &err {
            println!("{} {}", ui::pink(&tr!("Fehl:{}", "Err:{}", n)), p.short());
            println!("  {}", e.0);
        }
        if self.index.lists.contains_key(name) {
            ui::warn(&tr!(
                "{}: nutze die zuletzt geholte Liste",
                "{}: using the list fetched before",
                p.name
            ));
            Ok(())
        } else {
            Err(err.unwrap_or_else(|| {
                Error(tr!(
                    "{}: keine Paketliste von GitHub.",
                    "{}: no package list from GitHub.",
                    p.name
                ))
            }))
        }
    }

    /// Fetch every project. Returns the number that failed.
    pub fn refresh_all(&mut self) -> usize {
        let names: Vec<String> = self.cat.projects.iter().map(|p| p.name.clone()).collect();
        let mut failed = 0;
        for n in names {
            if self.refresh(&n).is_err() {
                failed += 1;
            }
        }
        failed
    }

    pub fn classify(&self, name: &str) -> Result<Target> {
        if looks_like_file(name) {
            return Ok(Target::Debian(name.to_string()));
        }
        let cut = name.find(['=', '/']);
        let base = cut.map_or(name, |i| &name[..i]);
        let lower = base.to_lowercase();
        let ours = if let Some(p) = self.cat.project(&lower) {
            Some(Target::Project(p.name.clone()))
        } else if let Some(p) = self.index.project_of(&lower) {
            Some(Target::Package(p.to_string(), lower.clone()))
        } else {
            self.cat
                .renamed(&lower)
                .map(|(p, new)| Target::Package(p.name.clone(), new.to_string()))
        };
        match (ours, cut) {
            (Some(_), Some(_)) => bail!(
                "{}: PinkPkg installiert immer den neuesten Release; Version oder Quelle lassen sich dafür nicht wählen.",
                "{}: PinkPkg always installs the newest release; a version or source cannot be chosen for it.",
                name
            ),
            (Some(t), None) => Ok(t),
            (None, _) => Ok(Target::Debian(name.to_string())),
        }
    }

    /// The packages a target stands for, from the current lists.
    pub fn expand(&self, t: &Target) -> Result<Vec<(String, Pkg)>> {
        match t {
            Target::Debian(_) => Ok(vec![]),
            Target::Project(name) => {
                let p = self.project(name)?;
                let Some(list) = self.index.lists.get(name) else {
                    if fetch::offline() {
                        bail!(
                            "{}: keine Paketliste, GitHub war nicht erreichbar. Prüfe das Netzwerk und versuch es noch einmal.",
                            "{}: no package list, GitHub could not be reached. Check the network and try again.",
                            name
                        );
                    }
                    if fetch::rate_limited() {
                        bail!(
                            "{}: keine Paketliste, GitHub lässt gerade keine Abfragen zu. Versuch es in einer Stunde noch einmal.",
                            "{}: no package list, GitHub allows no requests right now. Try again in an hour.",
                            name
                        );
                    }
                    bail!(
                        "{}: keine Paketliste. Führe zuerst aus: sudo pinkpkg update",
                        "{}: no package list. Run first: sudo pinkpkg update",
                        name
                    );
                };
                let Some(tag) = &list.tag else {
                    bail!(
                        "{} hat noch keinen Release auf GitHub ({}).",
                        "{} has no release on GitHub yet ({}).",
                        p.title,
                        p.short()
                    );
                };
                let mut by_name: BTreeMap<&str, &Pkg> = BTreeMap::new();
                for pkg in list.for_arch(&self.arch) {
                    let keep = by_name
                        .get(pkg.package.as_str())
                        .is_none_or(|old| old.arch == "all" && pkg.arch != "all");
                    if keep {
                        by_name.insert(&pkg.package, pkg);
                    }
                }
                if by_name.is_empty() {
                    bail!(
                        "{}: der Release {} enthält kein Debian-Paket für {}. Sobald ein Release eins hat, installiert PinkPkg es von dort.",
                        "{}: release {} has no Debian package for {}. Once a release has one, PinkPkg installs it from there.",
                        p.title,
                        tag,
                        self.arch
                    );
                }
                Ok(by_name
                    .into_values()
                    .map(|pkg| (name.clone(), pkg.clone()))
                    .collect())
            }
            Target::Package(project, name) => match self.index.candidate(name, &self.arch) {
                Some((l, pkg)) => Ok(vec![(l.project.clone(), pkg.clone())]),
                None => {
                    let tag = self
                        .index
                        .lists
                        .get(project)
                        .and_then(|l| l.tag.clone())
                        .unwrap_or_default();
                    bail!(
                        "{}: im Release {} von {} gibt es das Paket nicht für {}",
                        "{}: release {} of {} has no such package for {}",
                        name,
                        tag,
                        project,
                        self.arch
                    )
                }
            },
        }
    }

    /// Download (or reuse) and check one package.
    pub fn fetch_item(&mut self, project: &str, pkg: &Pkg, dir: &Path) -> Result<Item> {
        if let Some(problem) = &pkg.problem {
            return Err(Error(problem.message(&pkg.file)));
        }
        let Some(sha) = pkg.sha256.clone() else {
            return Err(Error(index::Problem::NoSum.message(&pkg.file)));
        };
        let p = self.project(project)?;
        let tag = self
            .index
            .lists
            .get(project)
            .and_then(|l| l.tag.clone())
            .unwrap_or_default();
        let dest = dir.join(&pkg.file);
        let cached = dest.is_file() && fetch::sha256_file(&dest)? == sha;
        if !cached {
            let n = self.next();
            println!(
                "{} {} {tag} {} {} {}",
                ui::pink(&tr!("Holen:{}", "Get:{}", n)),
                p.short(),
                pkg.package,
                pkg.version,
                ui::dim(&format!("[{}]", ui::size(pkg.size)))
            );
            let scratch = Scratch::new()?;
            let tmp = scratch.file(&pkg.file);
            fetch::download(&pkg.url, &tmp, Some(&sha)).map_err(|e| Error(e.message(&pkg.url)))?;
            let got = fetch::sha256_file(&tmp)?;
            if got != sha {
                bail!(
                    "{}: Prüfsumme stimmt nicht (erwartet {}, bekommen {}). Das Paket wird nicht installiert.",
                    "{}: checksum mismatch (expected {}, got {}). The package is not installed.",
                    pkg.file,
                    sha,
                    got
                );
            }
            fetch::move_into(&tmp, &dest)?;
            if system::euid_root() {
                system::chown(&dest, 0, 0)?;
            }
            set_mode(&dest, 0o644)?;
        }
        let control = system::deb_control(&dest)?;
        for (field, want) in [
            ("Package", &pkg.package),
            ("Version", &pkg.version),
            ("Architecture", &pkg.arch),
        ] {
            let have = control.get(field).map(String::as_str).unwrap_or("");
            if have != want.as_str() {
                let _ = std::fs::remove_file(&dest);
                bail!(
                    "{}: das Paket sagt {} {}, der Dateiname {}. Das Paket wird nicht installiert.",
                    "{}: the package says {} {}, the file name {}. The package is not installed.",
                    pkg.file,
                    field,
                    have,
                    want
                );
            }
        }
        Ok(Item {
            project: project.to_string(),
            tag,
            pkg: pkg.clone(),
            path: dest,
            control,
            built: false,
        })
    }

    /// Fetch the wanted packages, then everything of ours they depend on
    /// that is neither installed in a fitting version nor already chosen.
    pub fn collect(
        &mut self,
        wanted: Vec<(String, Pkg)>,
        dir: &Path,
    ) -> Result<BTreeMap<String, Item>> {
        let mut items = BTreeMap::new();
        for (project, pkg) in wanted {
            if items.contains_key(&pkg.package) {
                continue;
            }
            let it = self.fetch_item(&project, &pkg, dir)?;
            items.insert(pkg.package.clone(), it);
        }
        self.close(&mut items, &BTreeMap::new(), dir)?;
        Ok(items)
    }

    /// Add dependencies of ours: first from `pool` (packages built here),
    /// then from the newest releases.
    pub fn close(
        &mut self,
        items: &mut BTreeMap<String, Item>,
        pool: &BTreeMap<String, Item>,
        dir: &Path,
    ) -> Result<()> {
        let mut queue: Vec<String> = items.keys().cloned().collect();
        while let Some(name) = queue.pop() {
            let groups: Vec<Vec<Rel>> = {
                let c = &items[&name].control;
                ["Pre-Depends", "Depends"]
                    .iter()
                    .filter_map(|f| c.get(*f))
                    .flat_map(|v| deb::parse_depends(v))
                    .collect()
            };
            for g in groups {
                if g.iter().any(|r| satisfied(r, items, &self.installed)) {
                    continue;
                }
                for r in &g {
                    if let Some(it) = pool.get(&r.name)
                        && r.accepts(&it.pkg.version)
                    {
                        items.insert(r.name.clone(), it.clone());
                        queue.push(r.name.clone());
                        break;
                    }
                    let Some(project) = self.index.project_of(&r.name).map(str::to_string) else {
                        continue;
                    };
                    if let Err(e) = self.refresh(&project) {
                        ui::warn(&e.0);
                    }
                    let cand = self
                        .index
                        .candidate(&r.name, &self.arch)
                        .map(|(_, p)| p.clone());
                    if let Some(p) = cand
                        && r.accepts(&p.version)
                    {
                        let it = self.fetch_item(&project, &p, dir)?;
                        items.insert(p.package.clone(), it);
                        queue.push(p.package.clone());
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// Installed packages of ours with a newer release, and old package
    /// names whose successor is not installed yet.
    pub fn upgradable(&self) -> Vec<(String, Option<String>, String, Pkg)> {
        let mut out = Vec::new();
        let mut names: Vec<&String> = self.installed.keys().collect();
        names.sort();
        for name in names {
            let have = &self.installed[name];
            if let Some((l, p)) = self.index.candidate(name, &self.arch)
                && version::compare(&p.version, have) == Ordering::Greater
            {
                out.push((
                    l.project.clone(),
                    Some(have.clone()),
                    name.clone(),
                    p.clone(),
                ));
            }
            if let Some((proj, new)) = self.cat.renamed(name)
                && !self.installed.contains_key(new)
                && let Some((_, p)) = self.index.candidate(new, &self.arch)
            {
                out.push((
                    proj.name.clone(),
                    Some(have.clone()),
                    name.clone(),
                    p.clone(),
                ));
            }
        }
        out
    }
}

fn set_mode(path: &Path, mode: u32) -> Result<()> {
    use crate::error::Ctx;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).at(path)
}

fn satisfied(r: &Rel, items: &BTreeMap<String, Item>, installed: &HashMap<String, String>) -> bool {
    if let Some(it) = items.get(&r.name) {
        return r.accepts(&it.pkg.version);
    }
    installed.get(&r.name).is_some_and(|v| r.accepts(v))
}

/// Where downloads go: the cache, or a throw-away folder for simulations
/// and runs without root.
fn download_dir(simulate: bool) -> Result<(PathBuf, Option<Scratch>)> {
    if simulate || !system::may_change_system() {
        let s = Scratch::new()?;
        Ok((s.path.clone(), Some(s)))
    } else {
        let d = paths::get().archives.clone();
        system::mkdir(&d, 0o755)?;
        Ok((d, None))
    }
}

fn check_space(s: &Session, wanted: &[(String, Pkg)], dir: &Path) -> Result<()> {
    let need: u64 = wanted
        .iter()
        .filter(|(_, p)| !dir.join(&p.file).is_file())
        .map(|(_, p)| p.size)
        .sum();
    if let Some(free) = system::free_space(dir)
        && need + (16 << 20) > free
    {
        let _ = s;
        bail!(
            "Zu wenig Platz in {}: gebraucht {}, frei {}",
            "Not enough space in {}: needed {}, free {}",
            dir.display(),
            ui::size(need),
            ui::size(free)
        );
    }
    Ok(())
}

fn summary(items: &BTreeMap<String, Item>) {
    let mut by_project: BTreeMap<(&str, &str), (usize, u64, bool)> = BTreeMap::new();
    for it in items.values() {
        let e = by_project
            .entry((it.project.as_str(), it.tag.as_str()))
            .or_insert((0, 0, it.built));
        e.0 += 1;
        e.1 += it.pkg.size;
    }
    let built = items.values().any(|i| i.built);
    ui::heading(&if built {
        tr!(
            "Von PinkStarOS, geprüft (SHA-256 und Paketdaten):",
            "From PinkStarOS, checked (SHA-256 and package data):"
        )
    } else {
        tr!(
            "Von GitHub, geprüft (SHA-256 und Paketdaten):",
            "From GitHub, checked (SHA-256 and package data):"
        )
    });
    for ((project, tag), (n, size, built)) in by_project {
        let how = if built {
            tr!("aus dem Quellcode gebaut", "built from source")
        } else {
            ui::size(size)
        };
        println!(
            "  {} {}  {}  {}",
            ui::pink(&format!("{project:<14}")),
            format_args!("{tag:<9}"),
            format_args!("{:<12}", ui::count(n)),
            ui::dim(&how)
        );
    }
}

fn history(action: &str, items: &BTreeMap<String, Item>) {
    for it in items.values() {
        system::history(&format!(
            "{action} {} {} {} {} sha256:{}",
            it.project,
            it.tag,
            it.pkg.package,
            it.pkg.version,
            it.pkg.sha256.as_deref().unwrap_or("-")
        ));
    }
}

/// apt with the command, apt's options, our files and the Debian names.
fn apt_run(
    a: &Args,
    command: &str,
    items: &BTreeMap<String, Item>,
    debian: &[String],
) -> Result<u8> {
    let mut cmd = system::apt();
    cmd.arg(command).args(&a.apt_opts);
    for it in items.values() {
        cmd.arg(&it.path);
    }
    cmd.args(debian);
    system::run(cmd)
}

fn cmdline(a: &Args) -> String {
    let mut parts = vec![a.command.clone()];
    if a.source {
        parts.push("--source".into());
    }
    parts.extend(a.names.iter().cloned());
    parts.join(" ")
}

/// Give a hand to apt alone.
fn hand_over(a: &Args) -> Result<u8> {
    let mut cmd = system::apt();
    cmd.args(a.raw.iter().filter(|x| *x != "--source"));
    Err(system::exec(cmd))
}

/// Read the lists for the first time if there are none, so that our package
/// names are known.
fn first_lists(s: &mut Session, a: &Args) {
    if s.index.is_empty() && a.names.iter().any(|n| !looks_like_file(n)) {
        ui::note(&tr!(
            "Noch keine Paketlisten von PinkStarOS, PinkPkg holt sie jetzt.",
            "No PinkStarOS package lists yet, PinkPkg fetches them now."
        ));
        s.refresh_all();
    }
}

/// Fetch the lists of Debian if apt never did. A system fresh from the
/// medium has none, and what a package of PinkStarOS needs from Debian
/// would count as "not installable".
fn first_debian_lists(a: &Args) {
    if a.simulate || !system::may_change_system() || !system::debian_lists_missing() {
        return;
    }
    ui::note(&tr!(
        "Noch keine Paketlisten von Debian, PinkPkg holt sie jetzt.",
        "No Debian package lists yet, PinkPkg fetches them now."
    ));
    let mut cmd = system::apt();
    cmd.arg("update");
    // Without a network this fails; the installation then says what is
    // missing, as it would have anyway.
    let _ = system::run(cmd);
}

pub fn install(a: &Args, reinstall: bool) -> Result<u8> {
    if a.source {
        return crate::source::install_source(a, reinstall);
    }
    let mut s = Session::new()?;
    if system::may_change_system() || a.simulate {
        first_lists(&mut s, a);
    }
    first_debian_lists(a);
    let mut targets = Vec::new();
    for n in &a.names {
        targets.push(s.classify(n)?);
    }
    if targets.iter().all(|t| matches!(t, Target::Debian(_))) {
        return hand_over(a);
    }
    if !a.simulate {
        system::require_root(&cmdline(a))?;
    }
    let _lock = if system::may_change_system() {
        Some(system::lock()?)
    } else {
        None
    };
    // The newest release of every project named, then the names again: a
    // new release can rename packages.
    for t in &targets {
        if let Target::Project(p) | Target::Package(p, _) = t {
            s.refresh(&p.clone())?;
        }
    }
    let mut debian = Vec::new();
    let mut wanted = Vec::new();
    for n in &a.names {
        let t = s.classify(n)?;
        match &t {
            Target::Debian(d) => debian.push(d.clone()),
            _ => wanted.extend(s.expand(&t)?),
        }
    }
    let reinstall = reinstall || a.reinstall;
    wanted.retain(|(_, p)| match s.installed.get(&p.package) {
        Some(have) => match version::compare(&p.version, have) {
            Ordering::Equal if !reinstall => {
                ui::note(&tr!(
                    "{} ist schon die neueste Version ({}).",
                    "{} is already the newest version ({}).",
                    p.package,
                    have
                ));
                false
            }
            Ordering::Less => {
                ui::note(&tr!(
                    "{}: installiert ist {}, neuer als der Release ({}); es bleibt.",
                    "{}: {} is installed, newer than the release ({}); it stays.",
                    p.package,
                    have,
                    p.version
                ));
                false
            }
            _ => true,
        },
        None => true,
    });
    if wanted.is_empty() {
        if debian.is_empty() {
            return Ok(0);
        }
        let mut cmd = system::apt();
        cmd.arg(if reinstall { "reinstall" } else { "install" })
            .args(&a.apt_opts)
            .args(&debian);
        return Err(system::exec(cmd));
    }
    let (dir, _scratch) = download_dir(a.simulate)?;
    check_space(&s, &wanted, &dir)?;
    let items = s.collect(wanted, &dir)?;
    summary(&items);
    let command = if reinstall { "reinstall" } else { "install" };
    let code = apt_run(a, command, &items, &debian)?;
    if code == 0 && !a.simulate && !a.download_only {
        history(command, &items);
    }
    Ok(code)
}

pub fn upgrade(a: &Args) -> Result<u8> {
    if !a.simulate {
        system::require_root(&cmdline(a))?;
    }
    let mut s = Session::new()?;
    let _lock = if system::may_change_system() {
        Some(system::lock()?)
    } else {
        None
    };
    let missing = s
        .cat
        .projects
        .iter()
        .any(|p| !s.index.lists.contains_key(&p.name));
    if missing || s.index.oldest().is_none_or(|age| age > STALE_SECS) {
        s.refresh_all();
    }
    let mut debian = Vec::new();
    let mut wanted: Vec<(String, Pkg)> = s
        .upgradable()
        .into_iter()
        .map(|(proj, _, _, p)| (proj, p))
        .collect();
    for n in &a.names {
        let t = s.classify(n)?;
        match &t {
            Target::Debian(d) => debian.push(d.clone()),
            _ => wanted.extend(s.expand(&t)?),
        }
    }
    if wanted.is_empty() {
        ui::note(&tr!(
            "Alle Pakete von PinkStarOS sind aktuell.",
            "All PinkStarOS packages are up to date."
        ));
        let mut cmd = system::apt();
        cmd.arg(&a.command).args(&a.apt_opts).args(&debian);
        return Err(system::exec(cmd));
    }
    let (dir, _scratch) = download_dir(a.simulate)?;
    check_space(&s, &wanted, &dir)?;
    let items = s.collect(wanted, &dir)?;
    summary(&items);
    let code = apt_run(a, &a.command, &items, &debian)?;
    if code == 0 && !a.simulate && !a.download_only {
        history("upgrade", &items);
    }
    Ok(code)
}

/// remove/purge/autoremove: a project name stands for its installed
/// packages, old names included.
pub fn remove(a: &Args) -> Result<u8> {
    let s = Session::new()?;
    let mut names = Vec::new();
    for n in &a.names {
        let Some(p) = s.cat.project(n) else {
            names.push(n.clone());
            continue;
        };
        let mut all: BTreeSet<String> = s
            .index
            .lists
            .get(&p.name)
            .map(|l| l.packages.iter().map(|x| x.package.clone()).collect())
            .unwrap_or_default();
        for (old, new) in &p.renamed {
            all.insert(old.clone());
            all.insert(new.clone());
        }
        let present: Vec<String> = all
            .into_iter()
            .filter(|x| s.installed.contains_key(x))
            .collect();
        if present.is_empty() {
            ui::note(&tr!(
                "Von {} ist nichts installiert.",
                "Nothing of {} is installed.",
                p.title
            ));
        }
        names.extend(present);
    }
    if names.is_empty() && !a.names.is_empty() {
        return Ok(0);
    }
    let mut cmd = system::apt();
    cmd.arg(&a.command).args(&a.apt_opts).args(&names);
    Err(system::exec(cmd))
}

pub fn update(a: &Args) -> Result<u8> {
    let mut cmd = system::apt();
    cmd.arg("update").args(&a.apt_opts);
    let apt_code = system::run(cmd)?;
    if !system::may_change_system() {
        return Ok(if apt_code == 0 { 100 } else { apt_code });
    }
    let mut s = Session::new()?;
    let _lock = system::lock()?;
    let failed = s.refresh_all();
    let n = s.upgradable().len();
    if n > 0 {
        println!(
            "{}",
            if n == 1 {
                tr!(
                    "1 Paket von PinkStarOS kann aktualisiert werden. Zeigen: pinkpkg list --upgradable",
                    "1 package from PinkStarOS can be upgraded. Show it: pinkpkg list --upgradable"
                )
            } else {
                tr!(
                    "{} Pakete von PinkStarOS können aktualisiert werden. Zeigen: pinkpkg list --upgradable",
                    "{} packages from PinkStarOS can be upgraded. Show them: pinkpkg list --upgradable",
                    n
                )
            }
        );
    } else {
        println!(
            "{}",
            tr!(
                "Alle Pakete von PinkStarOS sind aktuell.",
                "All PinkStarOS packages are up to date."
            )
        );
    }
    Ok(if apt_code != 0 {
        apt_code
    } else if failed > 0 {
        100
    } else {
        0
    })
}

fn installed_mark(s: &Session, pkg: &str) -> String {
    match s.installed.get(pkg) {
        Some(v) => tr!(" [installiert: {}]", " [installed: {}]", v),
        None => String::new(),
    }
}

pub fn search(a: &Args) -> Result<u8> {
    let s = Session::new()?;
    let terms: Vec<String> = a.names.iter().map(|t| t.to_lowercase()).collect();
    let mut lines = Vec::new();
    for p in &s.cat.projects {
        let list = s.index.lists.get(&p.name);
        let text = format!(
            "{} {} {} {} {}",
            p.name,
            p.title,
            p.aliases.join(" "),
            p.about_de,
            p.about_en
        )
        .to_lowercase();
        let project_hit = !terms.is_empty() && terms.iter().all(|t| text.contains(t));
        let pkgs: Vec<&Pkg> = list
            .map(|l| {
                let mut seen = BTreeSet::new();
                l.for_arch(&s.arch)
                    .filter(|x| seen.insert(x.package.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let mut shown = false;
        for pkg in &pkgs {
            let hit = project_hit || terms.iter().all(|t| pkg.package.contains(t.as_str()));
            if hit && !terms.is_empty() {
                lines.push(format!(
                    "{}/github {} {}{}\n  {}: {}",
                    ui::pink(&pkg.package),
                    pkg.version,
                    pkg.arch,
                    installed_mark(&s, &pkg.package),
                    p.title,
                    p.about()
                ));
                shown = true;
            }
        }
        if project_hit && !shown {
            let why = match list {
                None => tr!(
                    "noch keine Liste: sudo pinkpkg update",
                    "no list yet: sudo pinkpkg update"
                ),
                Some(l) if l.tag.is_none() => tr!("noch kein Release", "no release yet"),
                Some(l) => tr!(
                    "Release {} ohne Debian-Paket für {}",
                    "release {} without a Debian package for {}",
                    l.tag.clone().unwrap_or_default(),
                    s.arch
                ),
            };
            lines.push(format!(
                "{}/github ({why})\n  {}: {}",
                ui::pink(&p.name),
                p.title,
                p.about()
            ));
        }
    }
    if !lines.is_empty() {
        ui::heading("PinkStarOS");
        for l in &lines {
            println!("{l}\n");
        }
    }
    let mut cmd = system::apt();
    cmd.arg("search").args(&a.apt_opts).args(&a.names);
    system::run(cmd)
}

fn field(k: &str, v: &str) {
    println!("{} {v}", ui::bold(&format!("{k}:")));
}

fn show_project(s: &Session, p: &Project) {
    field("Project", &p.name);
    field("Name", &p.title);
    field(
        "Homepage",
        &format!("{}/{}/{}", paths::github_web(), p.owner, p.repo),
    );
    match s.index.lists.get(&p.name) {
        None => field(
            "Release",
            &tr!(
                "unbekannt (sudo pinkpkg update)",
                "unknown (sudo pinkpkg update)"
            ),
        ),
        Some(l) => match &l.tag {
            None => field("Release", &tr!("noch keiner", "none yet")),
            Some(t) => {
                field("Release", &format!("{t} ({})", l.release_url));
                let mut seen = BTreeSet::new();
                let names: Vec<String> = l
                    .for_arch(&s.arch)
                    .filter(|x| seen.insert(x.package.clone()))
                    .map(|x| {
                        if s.installed.contains_key(&x.package) {
                            format!("{}*", x.package)
                        } else {
                            x.package.clone()
                        }
                    })
                    .collect();
                field(
                    "Packages",
                    &if names.is_empty() {
                        tr!("keine für {}", "none for {}", s.arch)
                    } else {
                        names.join(", ")
                    },
                );
            }
        },
    }
    field(
        "Source-Build",
        &if p.recipe.is_some() {
            format!("pinkpkg install --source {}", p.name)
        } else {
            tr!("noch nicht möglich", "not possible yet")
        },
    );
    field("Description", p.about());
    println!();
}

fn show_package(s: &Session, project: &Project, l: &index::List, pkg: &Pkg) {
    field("Package", &pkg.package);
    field("Version", &pkg.version);
    field("Architecture", &pkg.arch);
    field("Project", &format!("{} ({})", project.title, project.name));
    field("Release", l.tag.as_deref().unwrap_or("-"));
    field(
        "Homepage",
        &format!("{}/{}/{}", paths::github_web(), project.owner, project.repo),
    );
    field("Download-Size", &ui::size(pkg.size));
    field("Download", &pkg.url);
    match (&pkg.sha256, &pkg.problem) {
        (Some(h), _) => field("SHA256", h),
        (None, Some(p)) => field("SHA256", &p.message(&pkg.file)),
        _ => {}
    }
    field(
        "Installed",
        s.installed.get(&pkg.package).map_or("-", String::as_str),
    );
    let cached = paths::get().archives.join(&pkg.file);
    let control = cached
        .is_file()
        .then(|| system::deb_control(&cached).ok())
        .flatten();
    if let Some(c) = &control {
        for k in ["Depends", "Recommends", "Provides", "Replaces"] {
            if let Some(v) = c.get(k) {
                field(k, v);
            }
        }
    }
    let desc = control
        .as_ref()
        .and_then(|c| c.get("Description").cloned())
        .unwrap_or_else(|| format!("{}: {}", project.title, project.about()));
    field("Description", &desc.replace('\n', "\n "));
    println!();
}

pub fn show(a: &Args) -> Result<u8> {
    let s = Session::new()?;
    let mut debian = Vec::new();
    for n in &a.names {
        match s.classify(n)? {
            Target::Debian(d) => debian.push(d),
            Target::Project(p) => show_project(&s, &s.project(&p)?),
            Target::Package(p, name) => {
                let project = s.project(&p)?;
                match s.index.candidate(&name, &s.arch) {
                    Some((l, pkg)) => show_package(&s, &project, l, pkg),
                    None => ui::warn(&tr!(
                        "{}: kein Paket für {}",
                        "{}: no package for {}",
                        name,
                        s.arch
                    )),
                }
            }
        }
    }
    if debian.is_empty() {
        return Ok(0);
    }
    let mut cmd = system::apt();
    cmd.arg("show").args(&a.apt_opts).args(&debian);
    system::run(cmd)
}

pub fn policy(a: &Args) -> Result<u8> {
    let s = Session::new()?;
    let mut debian = Vec::new();
    for n in &a.names {
        let t = s.classify(n)?;
        let pkgs = match &t {
            Target::Debian(d) => {
                debian.push(d.clone());
                continue;
            }
            _ => s.expand(&t)?,
        };
        for (project, pkg) in pkgs {
            let l = &s.index.lists[&project];
            let p = s.project(&project)?;
            println!("{}:", ui::bold(&pkg.package));
            println!(
                "  {} {}",
                tr!("Installiert:", "Installed:"),
                s.installed
                    .get(&pkg.package)
                    .map_or_else(|| tr!("(keine)", "(none)"), Clone::clone)
            );
            println!(
                "  {} {}",
                tr!("Installationskandidat:", "Candidate:"),
                pkg.version
            );
            println!("  {}", tr!("Versionstabelle:", "Version table:"));
            println!(
                "     {} {} {}",
                pkg.version,
                p.short(),
                l.tag.as_deref().unwrap_or("")
            );
        }
    }
    if debian.is_empty() && !a.names.is_empty() {
        return Ok(0);
    }
    let mut cmd = system::apt();
    cmd.arg("policy").args(&a.apt_opts).args(&debian);
    system::run(cmd)
}

pub fn list(a: &Args) -> Result<u8> {
    let mut cmd = system::apt();
    cmd.args(a.raw.iter());
    let code = system::run(cmd)?;
    if a.upgradable {
        let s = Session::new()?;
        for (_, have, name, p) in s.upgradable() {
            let from = have.unwrap_or_default();
            let label = if name == p.package {
                tr!("aktualisierbar von: {}", "upgradable from: {}", from)
            } else {
                tr!("ersetzt {} {}", "replaces {} {}", name, from)
            };
            println!(
                "{}/github {} {} [{label}]",
                ui::pink(&p.package),
                p.version,
                p.arch
            );
        }
    }
    Ok(code)
}

/// One package an upgrade would bring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub package: String,
    /// Empty for a package that comes new.
    pub installed: String,
    pub available: String,
}

/// The packages `apt -s upgrade` would install, from its lines
/// `Inst name [installed] (available origin [arch])`. The form of these
/// lines is the one apt keeps stable for programs.
pub fn simulated(output: &str) -> Vec<Pending> {
    output
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("Inst ")?;
            let (package, rest) = rest.split_once(' ')?;
            let (installed, rest) = match rest.strip_prefix('[') {
                Some(r) => r.split_once("] ")?,
                None => ("", rest),
            };
            let available = rest.strip_prefix('(')?.split([' ', ')']).next()?;
            Some(Pending {
                package: package.to_owned(),
                installed: installed.to_owned(),
                available: available.to_owned(),
            })
        })
        .collect()
}

/// pinkpkg pending: what an upgrade would bring, from the lists as they
/// are. Changes nothing and needs no root; `--json` is for the desktop.
pub fn pending(a: &Args) -> Result<u8> {
    let s = Session::new()?;
    let ours: Vec<(String, Pending)> = s
        .upgradable()
        .into_iter()
        .map(|(project, have, _, p)| {
            (
                project,
                Pending {
                    package: p.package,
                    installed: have.unwrap_or_default(),
                    available: p.version,
                },
            )
        })
        .collect();
    let mut cmd = system::apt();
    // Looking only: no lock, so it also works beside a running apt.
    cmd.args(["-s", "-o", "Debug::NoLocking=true", "upgrade"]);
    cmd.stderr(std::process::Stdio::null());
    let debian = cmd
        .output()
        .map(|o| simulated(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    // When the lists were fetched last, in seconds since 1970.
    let checked = s
        .index
        .oldest()
        .map(|age| system::now().saturating_sub(age));
    if a.raw.iter().any(|x| x == "--json") {
        let entry = |p: &Pending| {
            serde_json::json!({
                "package": p.package,
                "installed": p.installed,
                "available": p.available,
            })
        };
        let out = serde_json::json!({
            "schema": "pinkpkg-pending-v1",
            "checked": checked,
            "pinkstaros": ours.iter().map(|(project, p)| {
                let mut e = entry(p);
                e["project"] = serde_json::Value::from(project.as_str());
                e
            }).collect::<Vec<_>>(),
            "debian": debian.iter().map(entry).collect::<Vec<_>>(),
        });
        println!("{out}");
        return Ok(0);
    }
    if ours.is_empty() && debian.is_empty() {
        println!(
            "{}",
            tr!(
                "Alles ist auf dem Stand der Listen.",
                "Everything is at the level of the lists."
            )
        );
    }
    for (project, p) in &ours {
        println!(
            "{} {} -> {}  [{}]",
            ui::pink(&p.package),
            p.installed,
            p.available,
            project
        );
    }
    for p in &debian {
        println!("{} {} -> {}  [Debian]", p.package, p.installed, p.available);
    }
    if checked.is_none() {
        println!(
            "{}",
            ui::dim(&tr!(
                "Noch keine Listen: sudo pinkpkg update",
                "No lists yet: sudo pinkpkg update"
            ))
        );
    }
    Ok(0)
}

/// apt download: the checked files of ours into the current folder.
pub fn download(a: &Args) -> Result<u8> {
    let mut s = Session::new()?;
    let mut debian = Vec::new();
    let mut wanted = Vec::new();
    for n in &a.names {
        let t = s.classify(n)?;
        if let Target::Project(p) | Target::Package(p, _) = &t {
            s.refresh(&p.clone())?;
        }
        match &t {
            Target::Debian(d) => debian.push(d.clone()),
            _ => wanted.extend(s.expand(&t)?),
        }
    }
    let dir = std::env::current_dir().map_err(|e| {
        Error(tr!(
            "Aktueller Ordner nicht lesbar: {}",
            "Cannot read the current folder: {}",
            crate::error::io_text(&e)
        ))
    })?;
    for (project, pkg) in wanted {
        let it = s.fetch_item(&project, &pkg, &dir)?;
        println!(
            "{} {}",
            ui::pink(ui::star()),
            tr!(
                "{} geprüft (SHA-256 {})",
                "{} checked (SHA-256 {})",
                it.pkg.file,
                &it.pkg.sha256.clone().unwrap_or_default()[..12]
            )
        );
    }
    if debian.is_empty() {
        return Ok(0);
    }
    let mut cmd = system::apt();
    cmd.arg("download").args(&a.apt_opts).args(&debian);
    system::run(cmd)
}

pub fn clean(a: &Args) -> Result<u8> {
    let mut cmd = system::apt();
    cmd.args(a.raw.iter());
    let code = system::run(cmd)?;
    if !system::may_change_system() {
        return Ok(code);
    }
    let keep: HashSet<String> = if a.command == "autoclean" {
        Index::load()
            .lists
            .values()
            .flat_map(|l| l.packages.iter().map(|p| p.file.clone()))
            .collect()
    } else {
        HashSet::new()
    };
    let dir = &paths::get().archives;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".deb") && !keep.contains(&name) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&paths::get().build);
    Ok(code)
}

pub fn catalog(a: &Args) -> Result<u8> {
    let _ = a;
    let mut s = Session::new()?;
    if s.index.is_empty() {
        s.refresh_all();
        println!();
    }
    ui::heading(&tr!(
        "Projekte von PinkStarOS auf GitHub ({})",
        "PinkStarOS projects on GitHub ({})",
        crate::catalog::OWNER
    ));
    let mut rows = vec![(
        tr!("Projekt", "Project"),
        "Release".to_string(),
        tr!("Pakete", "Packages"),
        "Status".to_string(),
    )];
    for p in &s.cat.projects {
        let (tag, n, status) = match s.index.lists.get(&p.name) {
            None => (
                "?".into(),
                "-".into(),
                tr!(
                    "unbekannt: sudo pinkpkg update",
                    "unknown: sudo pinkpkg update"
                ),
            ),
            Some(l) => match &l.tag {
                None => (
                    "-".into(),
                    "-".into(),
                    tr!("noch kein Release", "no release yet"),
                ),
                Some(t) => {
                    let mut seen = BTreeSet::new();
                    let pk: Vec<&Pkg> = l
                        .for_arch(&s.arch)
                        .filter(|x| seen.insert(x.package.clone()))
                        .collect();
                    let inst = pk
                        .iter()
                        .filter(|x| s.installed.contains_key(&x.package))
                        .count();
                    let newer = pk.iter().any(|x| {
                        s.installed
                            .get(&x.package)
                            .is_some_and(|v| version::compare(&x.version, v) == Ordering::Greater)
                    });
                    let status = if pk.is_empty() {
                        tr!(
                            "kein Debian-Paket für {}",
                            "no Debian package for {}",
                            s.arch
                        )
                    } else if newer {
                        tr!("aktualisierbar", "upgradable")
                    } else if inst == pk.len() {
                        tr!("installiert", "installed")
                    } else if inst > 0 {
                        tr!(
                            "{} von {} installiert",
                            "{} of {} installed",
                            inst,
                            pk.len()
                        )
                    } else {
                        tr!("nicht installiert", "not installed")
                    };
                    (t.clone(), pk.len().to_string(), status)
                }
            },
        };
        rows.push((p.name.clone(), tag, n, status));
    }
    let w0 = rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0);
    let w1 = rows.iter().map(|r| r.1.chars().count()).max().unwrap_or(0);
    let w2 = rows.iter().map(|r| r.2.chars().count()).max().unwrap_or(0);
    for (i, (a, b, c, d)) in rows.iter().enumerate() {
        let line = format!("{a:<w0$}  {b:<w1$}  {c:>w2$}  {d}");
        if i == 0 {
            println!("  {}", ui::dim(&line));
        } else {
            let rest = &line[a.len()..];
            println!("  {}{rest}", ui::pink(a));
        }
    }
    Ok(0)
}

#[cfg(test)]
mod pending_tests {
    use super::*;

    #[test]
    fn the_lines_of_a_simulated_upgrade_are_read() {
        let out = "Reading package lists...\n\
NOTE: This is only a simulation!\n\
Inst libc6 [2.41-12] (2.41-13 Debian:13.2/stable [amd64])\n\
Inst new-package (1.0-1 Debian:13.2/stable [all])\n\
Conf libc6 (2.41-13 Debian:13.2/stable [amd64])\n\
Inst broken line\n";
        let got = simulated(out);
        assert_eq!(
            got,
            vec![
                Pending {
                    package: "libc6".into(),
                    installed: "2.41-12".into(),
                    available: "2.41-13".into(),
                },
                Pending {
                    package: "new-package".into(),
                    installed: String::new(),
                    available: "1.0-1".into(),
                },
            ]
        );
        assert!(simulated("").is_empty());
    }
}
