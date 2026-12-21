// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The PinkStarOS projects PinkPkg installs from GitHub.
//!
//! A project is a GitHub repository whose newest release carries Debian
//! packages. `pinkpkg install <project>` installs every package of that
//! release; single packages are found by name in the release lists.
//! /etc/pinkpkg/projects.d/*.conf can add more repositories, one per line:
//! `name Owner/Repo [description]`.

pub const OWNER: &str = "MadeByMoritz";

/// One step of a source build. Root steps run as root (build dependencies);
/// the others run as the user who called sudo.
pub struct Step {
    pub root: bool,
    pub argv: &'static [&'static str],
}

/// How to turn the source of a release into .deb files. `{out}` in an
/// argument and $OUT stand for the output folder.
pub struct Recipe {
    /// Debian packages the build needs, installed through apt first.
    pub build_depends: &'static [&'static str],
    /// Make sure the Rust toolchain of the project exists (via rustup).
    pub rust: bool,
    pub steps: &'static [Step],
    /// Where the .debs end up: `{out}` or a folder in the source tree.
    pub output: &'static str,
}

#[derive(Clone)]
pub struct Project {
    pub name: String,
    pub owner: String,
    pub repo: String,
    pub title: String,
    pub aliases: Vec<String>,
    pub about_de: String,
    pub about_en: String,
    /// Old package name → new one: upgrades move from the old to the new.
    pub renamed: Vec<(String, String)>,
    pub recipe: Option<&'static Recipe>,
}

impl Project {
    pub fn about(&self) -> &str {
        if crate::ui::de() {
            &self.about_de
        } else {
            &self.about_en
        }
    }

    pub fn short(&self) -> String {
        crate::paths::short_repo(&self.owner, &self.repo)
    }
}

const fn user(argv: &'static [&'static str]) -> Step {
    Step { root: false, argv }
}

const fn root(argv: &'static [&'static str]) -> Step {
    Step { root: true, argv }
}

static ORBIT: Recipe = Recipe {
    build_depends: &["ca-certificates", "curl", "git", "rustup"],
    rust: true,
    steps: &[
        root(&["sh", "dev/deb/inside.sh", "deps"]),
        user(&["sh", "dev/deb/inside.sh", "toolchain"]),
        user(&["sh", "dev/deb/inside.sh", "fetch"]),
        user(&["sh", "dev/deb/inside.sh", "package"]),
    ],
    output: "{out}",
};

static SPUTNIK: Recipe = Recipe {
    build_depends: &[
        "build-essential",
        "python3",
        "grub-common",
        "musl-tools",
        "git",
        "rustup",
    ],
    rust: true,
    steps: &[
        user(&[
            "sh",
            "-c",
            "cd splash && { rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install; }",
        ]),
        user(&[
            "cargo",
            "fetch",
            "--locked",
            "--manifest-path",
            "splash/Cargo.toml",
        ]),
        user(&["python3", "tools/build.py"]),
        user(&["sh", "packaging/build-deb.sh"]),
        user(&["sh", "packaging/build-splash-deb.sh"]),
    ],
    output: "dist/packages",
};

static SANCTUARY: Recipe = Recipe {
    build_depends: &[
        "build-essential",
        "pkg-config",
        "libwayland-dev",
        "libxkbcommon-dev",
        "git",
        "rustup",
    ],
    rust: true,
    steps: &[
        user(&["cargo", "fetch", "--locked"]),
        user(&[
            "cargo",
            "fetch",
            "--locked",
            "--manifest-path",
            "orbit/Cargo.toml",
        ]),
        user(&["bash", "packaging/build.sh"]),
    ],
    output: "dist",
};

static DAYBREAK: Recipe = Recipe {
    build_depends: &[
        "build-essential",
        "pkg-config",
        "libwayland-dev",
        "libxkbcommon-dev",
        "libpam0g-dev",
        "libcrypt-dev",
        "git",
        "rustup",
    ],
    rust: true,
    steps: &[
        user(&["cargo", "fetch", "--locked"]),
        user(&["sh", "packaging/build.sh"]),
    ],
    output: "target",
};

static ZENIT: Recipe = Recipe {
    build_depends: &["build-essential", "git", "rustup"],
    rust: true,
    steps: &[
        user(&["cargo", "fetch", "--locked"]),
        user(&["sh", "packaging/build.sh", "{out}"]),
    ],
    output: "{out}",
};

static PINKPKG: Recipe = Recipe {
    build_depends: &["build-essential", "git", "rustup"],
    rust: true,
    steps: &[
        user(&["cargo", "fetch", "--locked"]),
        user(&["sh", "packaging/build.sh", "{out}"]),
    ],
    output: "{out}",
};

struct Builtin {
    name: &'static str,
    repo: &'static str,
    title: &'static str,
    aliases: &'static [&'static str],
    de: &'static str,
    en: &'static str,
    renamed: &'static [(&'static str, &'static str)],
    recipe: Option<&'static Recipe>,
}

static BUILTIN: &[Builtin] = &[
    Builtin {
        name: "orbit",
        repo: "orbit",
        title: "Orbit",
        aliases: &[],
        de: "Desktop von PinkStarOS: Compositor, Shell, Anmeldung und Apps",
        en: "The PinkStarOS desktop: compositor, shell, login and apps",
        renamed: &[],
        recipe: Some(&ORBIT),
    },
    Builtin {
        name: "sputnik",
        repo: "Sputnik-Bootmanager",
        title: "Sputnik",
        aliases: &["sputnik-bootmanager"],
        de: "Boot-Theme und Bootsplash",
        en: "Boot theme and boot splash",
        renamed: &[
            ("pinkstaros-grub-theme", "sputnik-grub"),
            ("pinkstaros-splash", "sputnik-splash"),
        ],
        recipe: Some(&SPUTNIK),
    },
    Builtin {
        name: "sanctuary",
        repo: "Sanctuary",
        title: "Sanctuary",
        aliases: &[],
        de: "Wiederherstellung, Sicherungen und Rettungsmedium",
        en: "Recovery, backups and rescue media",
        renamed: &[],
        recipe: Some(&SANCTUARY),
    },
    Builtin {
        name: "daybreak",
        repo: "Daybreak",
        title: "Daybreak",
        aliases: &[],
        de: "Willkommen und Ersteinrichtung",
        en: "Welcome and first-run setup",
        renamed: &[],
        recipe: Some(&DAYBREAK),
    },
    Builtin {
        name: "zenit",
        repo: "Zenit",
        title: "Zenit",
        aliases: &[],
        de: "Hardware, Treiber und Firmware",
        en: "Hardware, drivers and firmware",
        renamed: &[],
        recipe: Some(&ZENIT),
    },
    Builtin {
        name: "pinkpkg",
        repo: "PinkPkg",
        title: "PinkPkg",
        aliases: &[],
        de: "Pakete und Systemupdates",
        en: "Packages and system updates",
        renamed: &[],
        recipe: Some(&PINKPKG),
    },
    Builtin {
        name: "moritzedit",
        repo: "MoritzEdit",
        title: "MoritzEdit",
        aliases: &["mz", "mzedit"],
        de: "Zweispaltiger Dateimanager mit Texteditor für das Terminal",
        en: "Two-pane file manager with a text editor for the terminal",
        renamed: &[],
        recipe: None,
    },
    Builtin {
        name: "moritzedit-neo",
        repo: "MoritzEdit-Neo",
        title: "MoritzEdit Neo",
        aliases: &["mz-neo", "mzneo", "mzed-neo"],
        de: "Grafischer Editor für PinkStarOS",
        en: "Graphical editor for PinkStarOS",
        renamed: &[],
        recipe: None,
    },
    Builtin {
        name: "kosmos",
        repo: "Kosmos",
        title: "Kosmos",
        aliases: &[],
        de: "Installer für PinkStarOS",
        en: "Installer for PinkStarOS",
        renamed: &[],
        recipe: None,
    },
    Builtin {
        name: "starsync",
        repo: "StarSync",
        title: "StarSync",
        aliases: &[],
        de: "Android-Geräte mit PinkStarOS verbinden",
        en: "Android device integration",
        renamed: &[],
        recipe: None,
    },
    Builtin {
        name: "eclipse",
        repo: "Eclipse",
        title: "Eclipse",
        aliases: &[],
        de: "Signierte Paketquelle und Release-Infrastruktur",
        en: "Signed package repository and release infrastructure",
        renamed: &[],
        recipe: None,
    },
];

pub struct Catalog {
    pub projects: Vec<Project>,
}

fn valid_project_name(s: &str) -> bool {
    crate::deb::valid_name(s)
}

impl Catalog {
    pub fn load() -> Catalog {
        let mut projects: Vec<Project> = BUILTIN
            .iter()
            .map(|b| Project {
                name: b.name.into(),
                owner: OWNER.into(),
                repo: b.repo.into(),
                title: b.title.into(),
                aliases: b.aliases.iter().map(|s| s.to_string()).collect(),
                about_de: b.de.into(),
                about_en: b.en.into(),
                renamed: b
                    .renamed
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect(),
                recipe: b.recipe,
            })
            .collect();
        let dir = &crate::paths::get().projects_d;
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "conf"))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            for (n, line) in text.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                match parse_line(line) {
                    Some(p) if projects.iter().all(|q| q.name != p.name) => projects.push(p),
                    Some(p) => crate::ui::warn(&tr!(
                        "{}:{}: Projekt {} gibt es schon",
                        "{}:{}: project {} exists already",
                        f.display(),
                        n + 1,
                        p.name
                    )),
                    None => crate::ui::warn(&tr!(
                        "{}:{}: erwartet `name Besitzer/Repo [Beschreibung]`",
                        "{}:{}: expected `name Owner/Repo [description]`",
                        f.display(),
                        n + 1
                    )),
                }
            }
        }
        Catalog { projects }
    }

    /// A project by name or alias, any case.
    pub fn project(&self, name: &str) -> Option<&Project> {
        let n = name.to_lowercase();
        self.projects
            .iter()
            .find(|p| p.name == n || p.aliases.contains(&n))
    }

    pub fn by_name(&self, name: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.name == name)
    }

    /// The project and new name for an old package name.
    pub fn renamed(&self, old: &str) -> Option<(&Project, &str)> {
        self.projects.iter().find_map(|p| {
            p.renamed
                .iter()
                .find(|(o, _)| o == old)
                .map(|(_, n)| (p, n.as_str()))
        })
    }
}

fn parse_line(line: &str) -> Option<Project> {
    let mut it = line.splitn(3, char::is_whitespace);
    let name = it.next()?.trim();
    let (owner, repo) = it.next()?.trim().split_once('/')?;
    let about = it.next().unwrap_or("").trim().to_string();
    if !valid_project_name(name) || !crate::github::valid_repo(owner, repo) {
        return None;
    }
    Some(Project {
        name: name.into(),
        owner: owner.into(),
        repo: repo.into(),
        title: repo.into(),
        aliases: vec![],
        about_de: about.clone(),
        about_en: about,
        renamed: vec![],
        recipe: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_names_unique() {
        let c = Catalog::load();
        let mut names: Vec<&str> = c
            .projects
            .iter()
            .flat_map(|p| {
                std::iter::once(p.name.as_str()).chain(p.aliases.iter().map(|s| s.as_str()))
            })
            .collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(n, names.len());
        assert_eq!(c.project("MZ").unwrap().repo, "MoritzEdit");
        assert_eq!(c.project("mzed-neo").unwrap().repo, "MoritzEdit-Neo");
        assert_eq!(c.project("Sputnik").unwrap().repo, "Sputnik-Bootmanager");
        assert_eq!(c.renamed("pinkstaros-splash").unwrap().1, "sputnik-splash");
    }

    #[test]
    fn config_lines() {
        let p = parse_line("tool SomeOne/some-tool A tool").unwrap();
        assert_eq!(
            (p.owner.as_str(), p.repo.as_str()),
            ("SomeOne", "some-tool")
        );
        assert_eq!(p.about_en, "A tool");
        assert!(parse_line("Bad SomeOne/x").is_none());
        assert!(parse_line("ok ../x").is_none());
        assert!(parse_line("ok").is_none());
    }
}
