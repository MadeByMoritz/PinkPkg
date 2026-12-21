// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Source builds: the tagged source of the newest release, cloned with git
//! and checked against the commit GitHub names for the tag, then built with
//! the project's own build scripts.
//!
//! Build steps run as the user who called sudo; only the steps that install
//! build dependencies run as root. The result goes through the same checks
//! and the same apt run as packages from a release.

use crate::catalog::{Project, Recipe};
use crate::cli::Args;
use crate::error::{Ctx, Error, Result};
use crate::index::Pkg;
use crate::install::{Item, Session, Target};
use crate::system::{self, User};
use crate::{fetch, github, paths, ui};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Who runs the build steps.
struct Builder {
    /// Run user steps as this user (via runuser); None: as ourselves.
    user: Option<User>,
    jobs: usize,
}

/// The project's pinned toolchain, or stable if the user has none at all;
/// new toolchains with the minimal profile (no documentation).
const ENSURE_RUST: &str = "if [ -f rust-toolchain.toml ] || [ -f rust-toolchain ]; then \
rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install --profile minimal \
|| rustup show active-toolchain; \
else cargo --version >/dev/null 2>&1 || { rustup toolchain install stable --profile minimal \
&& rustup default stable; }; fi";

/// Below this much free space a source build is likely to fail.
const BUILD_SPACE: u64 = 4_000_000_000;

impl Builder {
    fn env(&self, home: &Path, out: &Path, root: bool) -> Vec<(String, String)> {
        let path = if root {
            "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".to_string()
        } else {
            format!("{}/.cargo/bin:/usr/local/bin:/usr/bin:/bin", home.display())
        };
        let mut env = vec![
            ("HOME".into(), home.display().to_string()),
            ("PATH".into(), path),
            ("OUT".into(), out.display().to_string()),
            ("JOBS".into(), self.jobs.to_string()),
        ];
        for k in ["LANG", "LC_ALL", "TERM"] {
            if let Ok(v) = std::env::var(k) {
                env.push((k.into(), v));
            }
        }
        if let Some(u) = &self.user
            && !root
        {
            env.push(("USER".into(), u.name.clone()));
            env.push(("LOGNAME".into(), u.name.clone()));
        }
        env
    }

    fn command(&self, argv: &[String], dir: &Path, out: &Path, root: bool) -> Command {
        match (&self.user, root) {
            (Some(u), false) => {
                let mut c = Command::new("runuser");
                c.args(["-u", &u.name, "--", "env", "-i"]);
                for (k, v) in self.env(&u.home, out, false) {
                    c.arg(format!("{k}={v}"));
                }
                c.args(argv).current_dir(dir);
                c
            }
            (None, false) => {
                // rustup puts cargo and rustc into ~/.cargo/bin.
                let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
                let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into());
                let mut c = Command::new(&argv[0]);
                c.args(&argv[1..])
                    .current_dir(dir)
                    .env("PATH", format!("{home}/.cargo/bin:{path}"))
                    .env("OUT", out)
                    .env("JOBS", self.jobs.to_string());
                c
            }
            (_, true) => {
                let mut c = Command::new(&argv[0]);
                c.args(&argv[1..])
                    .current_dir(dir)
                    .env_clear()
                    .envs(self.env(Path::new("/root"), out, true));
                c
            }
        }
    }

    fn run(&self, argv: &[String], dir: &Path, out: &Path, root: bool) -> Result<()> {
        println!(
            "{} {}",
            ui::pink(&format!("{}>", if root { "#" } else { "$" })),
            ui::dim(&argv.join(" "))
        );
        let code = system::run(self.command(argv, dir, out, root))?;
        if code != 0 {
            bail!(
                "Bauschritt fehlgeschlagen (Status {}): {}",
                "Build step failed (status {}): {}",
                code,
                argv.join(" ")
            );
        }
        Ok(())
    }

    fn output(&self, argv: &[String], dir: &Path) -> Result<String> {
        let mut c = self.command(argv, dir, dir, false);
        c.stderr(Stdio::inherit());
        let o = c.output().map_err(|e| {
            Error(tr!(
                "{} lässt sich nicht starten: {}",
                "Cannot start {}: {}",
                argv[0],
                crate::error::io_text(&e)
            ))
        })?;
        if !o.status.success() {
            bail!("{} fehlgeschlagen", "{} failed", argv.join(" "));
        }
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    }

    /// Make a folder that the build user owns.
    fn own_dir(&self, path: &Path) -> Result<()> {
        system::mkdir(path, 0o755)?;
        if let Some(u) = &self.user {
            system::chown(path, u.uid, u.gid)?;
        }
        Ok(())
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// Clone the tag and check that it is the commit GitHub names for it.
fn clone(b: &Builder, p: &Project, tag: &str, dest: &Path) -> Result<String> {
    let commit = github::tag_commit(&p.owner, &p.repo, tag)?;
    let url = format!("{}/{}/{}.git", paths::github_web(), p.owner, p.repo);
    let parent = dest.parent().unwrap_or(Path::new("."));
    let argv = vec![
        "git".to_string(),
        "-c".into(),
        "advice.detachedHead=false".into(),
        "clone".into(),
        "--quiet".into(),
        "--depth".into(),
        "1".into(),
        "--branch".into(),
        tag.into(),
        "--".into(),
        url,
        dest.display().to_string(),
    ];
    b.run(&argv, parent, parent, false)?;
    let head = b.output(&s(&["git", "rev-parse", "HEAD"]), dest)?;
    if head != commit {
        bail!(
            "{} {}: geklont wurde Commit {}, GitHub nennt {}. Abbruch.",
            "{} {}: cloned commit {}, GitHub names {}. Stopping.",
            p.name,
            tag,
            head,
            commit
        );
    }
    Ok(commit)
}

fn missing_build_deps(s: &Session, recipes: &[&Recipe]) -> Vec<String> {
    let mut set = BTreeSet::new();
    for r in recipes {
        for d in r.build_depends {
            if !s.installed.contains_key(*d) {
                set.insert(d.to_string());
            }
        }
    }
    set.into_iter().collect()
}

/// Run the recipe in `src`; the .deb files it made, checked.
fn build(
    b: &Builder,
    recipe: &Recipe,
    src: &Path,
    out: &Path,
    root_steps: bool,
) -> Result<Vec<PathBuf>> {
    if recipe.rust {
        let have = b.output(
            &s(&["sh", "-c", "command -v rustup || command -v cargo || true"]),
            src,
        )?;
        if have.is_empty() {
            bail!(
                "Für den Bau braucht es Rust. Installiere rustup: sudo apt install rustup",
                "The build needs Rust. Install rustup: sudo apt install rustup"
            );
        }
        b.run(&s(&["sh", "-c", ENSURE_RUST]), src, out, false)?;
    }
    for step in recipe.steps {
        let argv: Vec<String> = step
            .argv
            .iter()
            .map(|a| a.replace("{out}", &out.display().to_string()))
            .collect();
        if step.root && !root_steps {
            ui::warn(&tr!(
                "Übersprungen, braucht Root: {}",
                "Skipped, needs root: {}",
                argv.join(" ")
            ));
            continue;
        }
        b.run(&argv, src, out, step.root)?;
    }
    let dir = if recipe.output == "{out}" {
        out.to_path_buf()
    } else {
        src.join(recipe.output)
    };
    let mut debs: Vec<PathBuf> = std::fs::read_dir(&dir)
        .at(&dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            n.ends_with(".deb") && !n.contains("-dbgsym_")
        })
        .collect();
    debs.sort();
    if debs.is_empty() {
        bail!(
            "Der Bau hat kein Debian-Paket in {} abgelegt.",
            "The build left no Debian package in {}.",
            dir.display()
        );
    }
    Ok(debs)
}

/// The projects behind the names, with the packages wanted from each
/// (None: all of them).
fn projects_of(
    s: &Session,
    names: &[String],
) -> Result<BTreeMap<String, Option<BTreeSet<String>>>> {
    let mut map: BTreeMap<String, Option<BTreeSet<String>>> = BTreeMap::new();
    for n in names {
        match s.classify(n)? {
            Target::Debian(d) => bail!(
                "{}: --source gilt nur für Pakete von PinkStarOS. Debian-Pakete baut apt: apt-get source --compile {}",
                "{}: --source is for PinkStarOS packages only. apt builds Debian packages: apt-get source --compile {}",
                d,
                d
            ),
            Target::Project(p) => {
                map.insert(p, None);
            }
            Target::Package(p, pkg) => {
                let e = map.entry(p).or_insert_with(|| Some(BTreeSet::new()));
                if let Some(set) = e {
                    set.insert(pkg);
                }
            }
        }
    }
    Ok(map)
}

fn tag_of(s: &Session, p: &Project) -> Result<String> {
    match s.index.lists.get(&p.name).and_then(|l| l.tag.clone()) {
        Some(t) => Ok(t),
        None => bail!(
            "{} hat noch keinen Release auf GitHub ({}).",
            "{} has no release on GitHub yet ({}).",
            p.title,
            p.short()
        ),
    }
}

fn recipe_of(p: &Project) -> Result<&'static Recipe> {
    p.recipe.ok_or_else(|| {
        Error(tr!(
            "{} lässt sich noch nicht aus dem Quellcode bauen. Ohne --source installiert PinkPkg den fertigen Release.",
            "{} cannot be built from source yet. Without --source PinkPkg installs the finished release.",
            p.title
        ))
    })
}

fn build_user() -> Option<User> {
    let name = std::env::var("SUDO_USER").ok()?;
    if name.is_empty() || name == "root" {
        return None;
    }
    system::user(&name)
}

pub fn install_source(a: &Args, reinstall: bool) -> Result<u8> {
    let mut s = Session::new()?;
    if s.index.is_empty() && system::may_change_system() {
        s.refresh_all();
    }
    if a.names.is_empty() {
        bail!(
            "Welches Projekt? pinkpkg install --source <Projekt>",
            "Which project? pinkpkg install --source <project>"
        );
    }
    let wanted = projects_of(&s, &a.names)?;
    system::require_root(&format!("install --source {}", a.names.join(" ")))?;
    let _lock = system::lock()?;
    let mut plan = Vec::new();
    for (name, pkgs) in &wanted {
        s.refresh(name)?;
        let p = s.project(name)?;
        let tag = tag_of(&s, &p)?;
        let recipe = recipe_of(&p)?;
        plan.push((p, tag, recipe, pkgs.clone()));
    }
    let user = if system::euid_root() {
        build_user()
    } else {
        None
    };
    let b = Builder {
        user,
        jobs: std::thread::available_parallelism().map_or(2, |n| n.get()),
    };
    let recipes: Vec<&Recipe> = plan.iter().map(|x| x.2).collect();
    let missing = missing_build_deps(&s, &recipes);

    ui::heading(&tr!("Bau aus dem Quellcode", "Build from source"));
    for (p, tag, _, _) in &plan {
        println!(
            "  {} {tag:<9} {}",
            ui::pink(&format!("{:<14}", p.name)),
            p.short()
        );
    }
    let who = b
        .user
        .as_ref()
        .map_or_else(|| "root".to_string(), |u| u.name.clone());
    println!(
        "  {}",
        tr!(
            "Baut als {} in {}",
            "Builds as {} in {}",
            who,
            paths::get().build.display()
        )
    );
    if !missing.is_empty() {
        println!(
            "  {}",
            tr!(
                "Aus Debian für den Bau: {}",
                "From Debian for the build: {}",
                missing.join(", ")
            )
        );
    }
    println!(
        "  {}",
        ui::dim(&tr!(
            "Der Bau führt die Build-Skripte der Projekte aus und kann lange dauern.",
            "The build runs the projects' build scripts and can take a long time."
        ))
    );
    let build_dir = paths::get().build.clone();
    let probe = build_dir
        .ancestors()
        .find(|p| p.exists())
        .unwrap_or(Path::new("/"));
    if let Some(free) = system::free_space(probe)
        && free < BUILD_SPACE
    {
        ui::warn(&tr!(
            "Nur {} frei in {}; ein Bau mit Rust-Toolchain braucht oft 3 bis 4 GB.",
            "Only {} free in {}; a build with a Rust toolchain often needs 3 to 4 GB.",
            ui::size(free),
            probe.display()
        ));
    }
    if b.user.is_none() && system::euid_root() {
        ui::warn(&tr!(
            "Nicht über sudo gestartet: der Bau läuft als root.",
            "Not started through sudo: the build runs as root."
        ));
    }
    if !a.yes && !ui::confirm(&tr!("Weiter?", "Continue?")) {
        println!("{}", tr!("Abbruch.", "Abort."));
        return Ok(1);
    }
    if !missing.is_empty() {
        let mut cmd = system::apt();
        cmd.arg("install").arg("--no-install-recommends");
        if a.yes {
            cmd.arg("-y");
        }
        cmd.args(&missing);
        let code = system::run(cmd)?;
        if code != 0 {
            bail!(
                "Die Build-Abhängigkeiten ließen sich nicht installieren.",
                "The build dependencies could not be installed."
            );
        }
    }

    let archives = paths::get().archives.clone();
    system::mkdir(&archives, 0o755)?;
    system::mkdir(&paths::get().build, 0o755)?;
    let mut items = BTreeMap::new();
    let mut pool = BTreeMap::new();
    for (p, tag, recipe, pkgs) in &plan {
        let version = tag.strip_prefix('v').unwrap_or(tag);
        let work = paths::get().build.join(format!("{}-{version}", p.name));
        let _ = std::fs::remove_dir_all(&work);
        b.own_dir(&work)?;
        let (src, out) = (work.join("src"), work.join("out"));
        b.own_dir(&out)?;
        ui::heading(&tr!("{} {}: Quellcode", "{} {}: source", p.title, tag));
        let commit = clone(&b, p, tag, &src)?;
        println!(
            "  {}",
            tr!(
                "Commit {} (passt zum Tag)",
                "commit {} (matches the tag)",
                commit
            )
        );
        ui::heading(&tr!("{} {}: Bau", "{} {}: build", p.title, tag));
        let debs = build(&b, recipe, &src, &out, true)?;
        let mut built = BTreeMap::new();
        for d in debs {
            let it = take_built(&s, p, tag, &d, &archives)?;
            if let Some(it) = it {
                built.insert(it.pkg.package.clone(), it);
            }
        }
        system::history(&format!("build {} {tag} commit {commit}", p.name));
        match pkgs {
            None => items.extend(built),
            Some(set) => {
                for n in set {
                    match built.remove(n) {
                        Some(it) => {
                            items.insert(n.clone(), it);
                        }
                        None => bail!(
                            "{}: der Bau von {} hat dieses Paket nicht erzeugt",
                            "{}: the build of {} did not make this package",
                            n,
                            p.name
                        ),
                    }
                }
                pool.extend(built);
            }
        }
    }
    s.close(&mut items, &pool, &archives)?;
    summary_and_install(a, &s, items, reinstall)
}

fn summary_and_install(
    a: &Args,
    _s: &Session,
    items: BTreeMap<String, Item>,
    reinstall: bool,
) -> Result<u8> {
    ui::heading(&tr!("Geprüft, an apt:", "Checked, on to apt:"));
    for it in items.values() {
        let how = if it.built {
            tr!("gebaut", "built")
        } else {
            tr!("Release", "release")
        };
        println!(
            "  {} {} {}",
            ui::pink(&format!("{:<24}", it.pkg.package)),
            format_args!("{:<12}", it.pkg.version),
            ui::dim(&how)
        );
    }
    let mut cmd = system::apt();
    cmd.arg(if reinstall || a.reinstall {
        "reinstall"
    } else {
        "install"
    })
    .args(&a.apt_opts);
    for it in items.values() {
        cmd.arg(&it.path);
    }
    let code = system::run(cmd)?;
    if code == 0 && !a.simulate {
        for it in items.values() {
            system::history(&format!(
                "install --source {} {} {} {} sha256:{}",
                it.project,
                it.tag,
                it.pkg.package,
                it.pkg.version,
                it.pkg.sha256.as_deref().unwrap_or("-")
            ));
        }
    }
    Ok(code)
}

/// Check a built package and copy it into the cache. Packages for another
/// architecture are left out.
fn take_built(
    s: &Session,
    p: &Project,
    tag: &str,
    deb: &Path,
    archives: &Path,
) -> Result<Option<Item>> {
    let control = system::deb_control(deb)?;
    let get = |k: &str| control.get(k).cloned().unwrap_or_default();
    let (package, version, arch) = (get("Package"), get("Version"), get("Architecture"));
    if !crate::deb::valid_name(&package) || version.is_empty() {
        bail!(
            "{}: unvollständige Paketdaten",
            "{}: incomplete package data",
            deb.display()
        );
    }
    if arch != s.arch && arch != "all" {
        return Ok(None);
    }
    let file = format!("{package}_{}_{arch}.deb", version.replace(':', "%3a"));
    let dest = archives.join(&file);
    std::fs::copy(deb, &dest).at(&dest)?;
    let sha = fetch::sha256_file(&dest)?;
    let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    Ok(Some(Item {
        project: p.name.clone(),
        tag: tag.to_string(),
        pkg: Pkg {
            package,
            version,
            arch,
            file,
            url: String::new(),
            size,
            sha256: Some(sha),
            problem: None,
        },
        path: dest,
        control,
        built: true,
    }))
}

/// apt source: the tagged source into the current folder; with --compile
/// also the .deb files.
pub fn source_cmd(a: &Args) -> Result<u8> {
    let mut s = Session::new()?;
    let mut debian = Vec::new();
    let mut ours = Vec::new();
    for n in &a.names {
        match s.classify(n)? {
            Target::Debian(d) => debian.push(d),
            Target::Project(p) | Target::Package(p, _) => {
                if !ours.contains(&p) {
                    ours.push(p);
                }
            }
        }
    }
    let cwd = std::env::current_dir().map_err(|e| {
        Error(tr!(
            "Aktueller Ordner nicht lesbar: {}",
            "Cannot read the current folder: {}",
            crate::error::io_text(&e)
        ))
    })?;
    let b = Builder {
        user: None,
        jobs: std::thread::available_parallelism().map_or(2, |n| n.get()),
    };
    for name in ours {
        s.refresh(&name)?;
        let p = s.project(&name)?;
        let tag = tag_of(&s, &p)?;
        let version = tag.strip_prefix('v').unwrap_or(&tag).to_string();
        let dest = cwd.join(format!("{}-{version}", p.name));
        if dest.exists() {
            bail!("{} gibt es schon.", "{} exists already.", dest.display());
        }
        let commit = clone(&b, &p, &tag, &dest)?;
        ui::heading(&tr!(
            "Quellcode von {} {} in {} (Commit {}, passt zum Tag)",
            "source of {} {} in {} (commit {}, matches the tag)",
            p.title,
            tag,
            dest.display(),
            &commit[..12]
        ));
        if a.compile {
            let recipe = recipe_of(&p)?;
            let root = system::euid_root();
            if !root {
                let missing = missing_build_deps(&s, &[recipe]);
                if !missing.is_empty() {
                    ui::warn(&tr!(
                        "Für den Bau fehlen vielleicht: {}. Installieren: sudo apt install {}",
                        "The build may need: {}. Install: sudo apt install {}",
                        missing.join(", "),
                        missing.join(" ")
                    ));
                }
            }
            let out = dest.join("pinkpkg-out");
            std::fs::create_dir_all(&out).at(&out)?;
            let debs = build(&b, recipe, &dest, &out, root)?;
            for d in debs {
                let target = cwd.join(d.file_name().unwrap_or_default());
                std::fs::copy(&d, &target).at(&target)?;
                println!("{} {}", ui::pink(ui::star()), target.display());
            }
        }
    }
    if debian.is_empty() {
        return Ok(0);
    }
    let mut cmd = system::apt();
    cmd.arg("source").args(&a.apt_opts).args(&debian);
    system::run(cmd)
}
