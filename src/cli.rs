// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The command line: apt's commands and options, plus `--source` and
//! `catalog`. Everything PinkPkg has no part in goes to apt unchanged.

use crate::error::Result;
use crate::{install, source, system, ui};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Default, Clone)]
pub struct Args {
    pub command: String,
    pub names: Vec<String>,
    /// Options for apt, in order, PinkPkg's own left out.
    pub apt_opts: Vec<String>,
    /// The whole command line, for handing over to apt.
    pub raw: Vec<String>,
    pub source: bool,
    pub yes: bool,
    pub simulate: bool,
    pub download_only: bool,
    pub reinstall: bool,
    pub compile: bool,
    pub upgradable: bool,
    pub help: bool,
    pub version: bool,
}

/// apt options that take the next argument as their value.
const VALUE_OPTS: &[&str] = &[
    "-o",
    "-c",
    "-t",
    "-a",
    "-P",
    "--option",
    "--config-file",
    "--target-release",
    "--default-release",
    "--host-architecture",
    "--build-profiles",
];

pub fn parse(raw: Vec<String>) -> Args {
    let mut a = Args {
        raw: raw.clone(),
        ..Args::default()
    };
    let mut it = raw.into_iter();
    let mut only_names = false;
    while let Some(arg) = it.next() {
        if only_names || !arg.starts_with('-') || arg == "-" {
            if a.command.is_empty() {
                a.command = arg;
            } else {
                a.names.push(arg);
            }
            continue;
        }
        if arg == "--" {
            only_names = true;
            continue;
        }
        if let Some(long) = arg.strip_prefix("--") {
            let key = long.split('=').next().unwrap_or("");
            match key {
                "source" => {
                    a.source = true;
                    continue;
                }
                "help" => a.help = true,
                "version" => a.version = true,
                "yes" | "assume-yes" => a.yes = true,
                "simulate" | "just-print" | "dry-run" | "recon" | "no-act" => a.simulate = true,
                "download-only" => a.download_only = true,
                "reinstall" => a.reinstall = true,
                "compile" | "build" => a.compile = true,
                "upgradable" | "upgradeable" => a.upgradable = true,
                _ => {}
            }
            let takes_value =
                VALUE_OPTS.contains(&format!("--{key}").as_str()) && !long.contains('=');
            a.apt_opts.push(arg);
            if takes_value && let Some(v) = it.next() {
                a.apt_opts.push(v);
            }
            continue;
        }
        // Short options, possibly bundled (-yq).
        let letters = &arg[1..];
        if arg.get(..2).is_some_and(|h| VALUE_OPTS.contains(&h)) {
            a.apt_opts.push(arg.clone());
            if arg.len() == 2
                && let Some(v) = it.next()
            {
                a.apt_opts.push(v);
            }
            continue;
        }
        for c in letters.chars() {
            match c {
                'y' => a.yes = true,
                's' => a.simulate = true,
                'd' => a.download_only = true,
                'b' => a.compile = true,
                'h' => a.help = true,
                'v' => a.version = true,
                _ => {}
            }
        }
        a.apt_opts.push(arg);
    }
    a
}

pub fn run(raw: Vec<String>) -> Result<u8> {
    let a = parse(raw);
    if a.help || (a.command.is_empty() && !a.version) || a.command == "help" {
        help();
        return Ok(if a.command.is_empty() && !a.help {
            1
        } else {
            0
        });
    }
    if a.version && a.command.is_empty() {
        println!("pinkpkg {VERSION} ({})", system::host_arch());
        return Ok(0);
    }
    if a.source && !matches!(a.command.as_str(), "install" | "reinstall") {
        bail!(
            "--source gehört zu install: pinkpkg install --source <Projekt>",
            "--source belongs to install: pinkpkg install --source <project>"
        );
    }
    match a.command.as_str() {
        "install" => install::install(&a, false),
        "reinstall" => install::install(&a, true),
        "upgrade" | "full-upgrade" | "dist-upgrade" => install::upgrade(&a),
        "remove" | "purge" | "autoremove" | "autopurge" => install::remove(&a),
        "update" => install::update(&a),
        "search" => install::search(&a),
        "show" => install::show(&a),
        "policy" => install::policy(&a),
        "list" => install::list(&a),
        "download" => install::download(&a),
        "clean" | "autoclean" => install::clean(&a),
        "catalog" | "projects" => install::catalog(&a),
        "source" => source::source_cmd(&a),
        _ => {
            let mut cmd = system::apt();
            cmd.args(&a.raw);
            Err(system::exec(cmd))
        }
    }
}

fn help() {
    let s = ui::star();
    println!(
        "{} {}",
        ui::pink_bold(&format!("{s} PinkPkg {VERSION}")),
        ui::dim(&tr!("Pakete für PinkStarOS", "packages for PinkStarOS"))
    );
    println!();
    println!(
        "{}",
        tr!(
            "Nutzung: pinkpkg [Optionen] Befehl [Pakete …]\n\n\
PinkPkg kennt alle Befehle von apt. Debian-Pakete gehen unverändert an apt.\n\
Projekte von PinkStarOS (orbit, sputnik, sanctuary …) kommen aus dem neuesten\n\
Release auf GitHub, geprüft mit SHA-256, und werden ebenfalls über apt\n\
installiert.",
            "Usage: pinkpkg [options] command [packages …]\n\n\
PinkPkg knows every apt command. Debian packages go to apt unchanged.\n\
PinkStarOS projects (orbit, sputnik, sanctuary …) come from their newest\n\
release on GitHub, checked with SHA-256, and are installed through apt too."
        )
    );
    println!();
    println!(
        "{}",
        ui::bold(&tr!("Häufige Befehle:", "Most used commands:"))
    );
    let cmds: &[(&str, String)] = &[
        (
            "install",
            tr!(
                "Pakete oder ganze Projekte installieren",
                "install packages or whole projects"
            ),
        ),
        (
            "remove",
            tr!(
                "Pakete entfernen (ein Projekt: alle seine Pakete)",
                "remove packages (a project: all of its packages)"
            ),
        ),
        (
            "update",
            tr!(
                "Paketlisten von Debian und PinkStarOS holen",
                "fetch the package lists of Debian and PinkStarOS"
            ),
        ),
        (
            "upgrade",
            tr!(
                "alles aktualisieren, Debian und PinkStarOS",
                "upgrade everything, Debian and PinkStarOS"
            ),
        ),
        ("search", tr!("Pakete suchen", "search packages")),
        ("show", tr!("Paketdetails zeigen", "show package details")),
        (
            "catalog",
            tr!(
                "Projekte von PinkStarOS und ihre Releases",
                "PinkStarOS projects and their releases"
            ),
        ),
        (
            "source",
            tr!(
                "Quellcode eines Release holen (--compile baut ihn)",
                "get the source of a release (--compile builds it)"
            ),
        ),
    ];
    for (c, d) in cmds {
        println!("  {}  {d}", ui::pink(&format!("{c:<9}")));
    }
    println!();
    println!("{}", ui::bold(&tr!("Beispiele:", "Examples:")));
    for ex in [
        "pinkpkg install orbit",
        "pinkpkg install sputnik python3",
        "pinkpkg install --source zenit",
        "pinkpkg update && pinkpkg upgrade",
    ] {
        println!("  {ex}");
    }
    println!();
    println!(
        "{}",
        tr!(
            "--source baut aus dem Quellcode des neuesten Release und installiert das\n\
Ergebnis. Alle anderen Optionen (-y, -s, --no-install-recommends …) gehen an\n\
apt. Mehr in pinkpkg(8).",
            "--source builds from the source of the newest release and installs the\n\
result. Every other option (-y, -s, --no-install-recommends …) goes to apt.\n\
More in pinkpkg(8)."
        )
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Args {
        parse(s.split_whitespace().map(str::to_string).collect())
    }

    #[test]
    fn options() {
        let a = p("-y install --source orbit python3 -o Debug::X=1 --no-install-recommends");
        assert_eq!(a.command, "install");
        assert_eq!(a.names, ["orbit", "python3"]);
        assert!(a.yes && a.source);
        assert_eq!(
            a.apt_opts,
            ["-y", "-o", "Debug::X=1", "--no-install-recommends"]
        );
        let a = p("install -sq -t trixie-backports foo");
        assert!(a.simulate);
        assert_eq!(a.names, ["foo"]);
        assert_eq!(a.apt_opts, ["-sq", "-t", "trixie-backports"]);
        let a = p("list --upgradable");
        assert!(a.upgradable && a.names.is_empty());
        let a = p("install -- -weird");
        assert_eq!(a.names, ["-weird"]);
        let a = p("source -b zenit");
        assert!(a.compile);
    }
}
