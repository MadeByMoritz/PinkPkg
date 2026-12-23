#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""End-to-end tests of the pinkpkg program against a local stand-in for GitHub.

    python3 -B tests/cli_test.py [path/to/pinkpkg]

Needs dpkg-deb and apt's apt-helper (for the downloads), no root and no
network. A small HTTP server plays api.github.com and the release downloads;
a fake apt records how pinkpkg calls it. Covers: project and package
installs, dependencies across projects, checksums from GitHub and SHA256SUMS,
refused downloads (no checksum, two checksums that disagree, a changed file,
package data that does not match the file name), renamed packages on
upgrade, remove, search/show/policy/list, download and handing over to apt.
"""

from __future__ import annotations

import hashlib
import http.server
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else os.path.join(ROOT, "target", "debug", "pinkpkg")
OWNER = "MadeByMoritz"

passed = failed = 0


def check(name: str, ok: bool, detail: str = "") -> None:
    global passed, failed
    if ok:
        passed += 1
        print(f"ok   {name}")
    else:
        failed += 1
        print(f"FAIL {name}\n{detail}")


def build_deb(dest: str, name: str, version: str, arch: str = "all", depends: str = "",
              control_version: str | None = None) -> str:
    stage = tempfile.mkdtemp()
    os.makedirs(os.path.join(stage, "DEBIAN"))
    os.makedirs(os.path.join(stage, "usr/share/doc", name))
    with open(os.path.join(stage, "usr/share/doc", name, "README"), "w") as f:
        f.write(f"{name} {version}\n")
    ctl = (f"Package: {name}\nVersion: {control_version or version}\nArchitecture: {arch}\n"
           f"Maintainer: Test <test@example.invalid>\n")
    if depends:
        ctl += f"Depends: {depends}\n"
    ctl += f"Description: test package {name}\n"
    with open(os.path.join(stage, "DEBIAN/control"), "w") as f:
        f.write(ctl)
    file = f"{name}_{version}_{arch}.deb"
    out = os.path.join(dest, file)
    subprocess.run(["dpkg-deb", "--root-owner-group", "-Zgzip", "--build", stage, out],
                   check=True, capture_output=True)
    shutil.rmtree(stage)
    return file


def sha(path: str) -> str:
    return hashlib.sha256(open(path, "rb").read()).hexdigest()


class Site:
    """Files below `root`, laid out like the GitHub API and release downloads."""

    def __init__(self, root: str):
        self.root = root
        self.api = ""
        self.web = ""

    def release(self, repo: str, tag: str, files: dict[str, dict]) -> None:
        """files: name -> {path, digest (bool or str), in_sums (bool)}"""
        ddir = os.path.join(self.root, OWNER, repo, "releases", "download", tag)
        os.makedirs(ddir, exist_ok=True)
        assets, sums = [], []
        for name, spec in files.items():
            shutil.copy(spec["path"], os.path.join(ddir, name))
            real = sha(spec["path"])
            digest = spec.get("digest", True)
            a = {"name": name, "size": os.path.getsize(spec["path"]),
                 "browser_download_url": f"{self.web}/{OWNER}/{repo}/releases/download/{tag}/{name}"}
            if digest is True:
                a["digest"] = f"sha256:{real}"
            elif isinstance(digest, str):
                a["digest"] = f"sha256:{digest}"
            assets.append(a)
            if spec.get("in_sums"):
                sums.append(f"{spec.get('sums_value', real)}  {name}\n")
        if sums:
            p = os.path.join(ddir, "SHA256SUMS")
            open(p, "w").write("".join(sums))
            assets.append({"name": "SHA256SUMS", "size": os.path.getsize(p), "digest": f"sha256:{sha(p)}",
                           "browser_download_url": f"{self.web}/{OWNER}/{repo}/releases/download/{tag}/SHA256SUMS"})
        api = os.path.join(self.root, "repos", OWNER, repo, "releases")
        os.makedirs(api, exist_ok=True)
        json.dump({"tag_name": tag, "html_url": f"{self.web}/{OWNER}/{repo}/releases/tag/{tag}",
                   "assets": assets}, open(os.path.join(api, "latest"), "w"))


def serve(root: str) -> tuple[http.server.ThreadingHTTPServer, int]:
    class H(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *a, **k):
            super().__init__(*a, directory=root, **k)

        def log_message(self, *a):
            pass

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv, srv.server_address[1]


def main() -> int:
    if not os.path.exists(BIN):
        sys.exit(f"cli_test: {BIN} missing, build first")
    work = tempfile.mkdtemp(prefix="pinkpkg-test-")
    site_dir = os.path.join(work, "site")
    debs = os.path.join(work, "debs")
    os.makedirs(site_dir)
    os.makedirs(debs)
    srv, port = serve(site_dir)
    site = Site(site_dir)
    site.api = site.web = f"http://127.0.0.1:{port}"

    def d(file: str) -> str:
        return os.path.join(debs, file)

    # orbit: two packages, one depends on the other (GitHub digests only).
    oa = build_deb(debs, "orbit-a", "1.1.5", "amd64", "orbit-b (>= 1.1.5), libc6")
    ob = build_deb(debs, "orbit-b", "1.1.5")
    site.release("orbit", "v1.1.5", {oa: {"path": d(oa)}, ob: {"path": d(ob)},
                                      "Orbit-1.1.5.tar.gz": {"path": d(ob)}})
    # daybreak needs orbit-b from another project (SHA256SUMS and digest agree).
    db = build_deb(debs, "daybreak", "1.0.2", "amd64", "orbit-b (>= 1.1.4)")
    site.release("Daybreak", "v1.0.2", {db: {"path": d(db), "in_sums": True}})
    # sputnik: renamed packages, checksum only in SHA256SUMS.
    sg = build_deb(debs, "sputnik-splash", "1.1.1", "amd64")
    site.release("Sputnik-Bootmanager", "v1.1.1", {sg: {"path": d(sg), "digest": False, "in_sums": True}})
    # zenit: GitHub and SHA256SUMS disagree.
    ze = build_deb(debs, "zenit", "1.3.1", "amd64")
    site.release("Zenit", "v1.3.1", {ze: {"path": d(ze), "in_sums": True, "sums_value": "0" * 64}})
    # sanctuary: no checksum at all.
    sa = build_deb(debs, "sanctuary", "1.3.0", "amd64")
    site.release("Sanctuary", "v1.3.0", {sa: {"path": d(sa), "digest": False}})
    # moritzedit: the published digest belongs to other bytes (changed file).
    mz = build_deb(debs, "mzed", "0.3.3", "amd64")
    site.release("MoritzEdit", "v0.3.3", {mz: {"path": d(mz), "digest": "1" * 64}})
    # moritzedit-neo: a release without Debian package.
    site.release("MoritzEdit-Neo", "v1.0.0", {"moritzedit-neo-1.0.0-linux-x86_64.tar.gz": {"path": d(ob)}})
    # pinkpkg: the file name says 1.0.0, the package inside 9.9.
    pk = build_deb(debs, "pinkpkg", "1.0.0", "amd64", control_version="9.9")
    site.release("PinkPkg", "v1.0.0", {pk: {"path": d(pk)}})
    # kosmos, starsync: no release (404).

    root = os.path.join(work, "root")
    log = os.path.join(work, "apt.log")
    installed = os.path.join(work, "installed")
    fake_apt = os.path.join(work, "apt")
    with open(fake_apt, "w") as f:
        # It records how it is called. Asked what an upgrade would do, it
        # names one package of Debian, in the form apt uses for programs.
        f.write(f"#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{log}'\n"
                "case \"$*\" in '-s -o Debug::NoLocking=true upgrade') "
                "echo 'Inst libfoo [1.0-1] (1.0-2 Debian:13.2/stable [amd64])';; esac\nexit 0\n")
    os.chmod(fake_apt, 0o755)
    env = dict(os.environ, LANG="C.UTF-8", LC_ALL="C.UTF-8", NO_COLOR="1",
               PINKPKG_TEST_ROOT=root, PINKPKG_TEST_GITHUB_API=site.api, PINKPKG_TEST_GITHUB_WEB=site.web,
               PINKPKG_TEST_APT=fake_apt, PINKPKG_TEST_INSTALLED=installed)
    archives = os.path.join(root, "var/cache/pinkpkg/archives")

    def run(*args: str, inst: str = "", cwd: str | None = None) -> tuple[int, str, str]:
        open(installed, "w").write(inst)
        if os.path.exists(log):
            os.remove(log)
        p = subprocess.run([BIN, *args], env=env, capture_output=True, text=True, cwd=cwd or work, timeout=120)
        apt = open(log).read() if os.path.exists(log) else ""
        return p.returncode, p.stdout + p.stderr, apt

    rc, out, _ = run("catalog")
    check("catalog lists every project", rc == 0 and all(x in out for x in
          ["orbit", "v1.1.5", "moritzedit-neo", "no Debian package for amd64", "kosmos", "no release yet"]), out)
    check("catalog keeps the lists", os.path.exists(os.path.join(root, "var/lib/pinkpkg/lists/orbit.json")))

    rc, out, apt = run("install", "orbit")
    check("install a whole project", rc == 0 and apt.startswith("install ") and oa in apt and ob in apt
          and "Orbit-1.1.5" not in apt, out + apt)
    check("checked packages land in the cache", os.path.exists(os.path.join(archives, oa)))
    hist = open(os.path.join(root, "var/log/pinkpkg/history.log")).read()
    check("history records project, tag and checksum", f"orbit v1.1.5 orbit-a 1.1.5 sha256:{sha(d(oa))}" in hist, hist)

    # A system fresh from the medium: apt's folder is there but holds no
    # list of Debian. The lists are fetched before anything is installed.
    apt_lists = os.path.join(root, "var/lib/apt/lists")
    os.makedirs(os.path.join(apt_lists, "partial"))
    open(os.path.join(apt_lists, "lock"), "w").close()
    rc, out, apt = run("install", "orbit")
    check("the lists of Debian are fetched when there are none",
          rc == 0 and apt.splitlines()[0] == "update" and apt.splitlines()[1].startswith("install ")
          and "No Debian package lists yet" in out, out + apt)
    rc, out, apt = run("install", "--simulate", "orbit")
    check("trying out fetches nothing", "update" not in apt.splitlines(), out + apt)
    open(os.path.join(apt_lists, "deb.debian.org_debian_dists_trixie_main_binary-amd64_Packages.lz4"), "w").close()
    rc, out, apt = run("install", "orbit")
    check("with lists of Debian nothing is fetched again", rc == 0 and apt.startswith("install "), out + apt)

    rc, out, apt = run("install", "-y", "daybreak", "python3")
    check("dependency from another project comes along",
          rc == 0 and db in apt and ob in apt and oa not in apt and apt.rstrip().endswith("python3")
          and " -y " in apt, out + apt)

    rc, out, apt = run("install", "daybreak", inst="orbit-b 1.1.5\n")
    check("installed dependency is not fetched again", rc == 0 and db in apt and ob not in apt, out + apt)

    rc, out, apt = run("install", "orbit-b", inst="orbit-b 1.1.5\n")
    check("same version is not installed again", rc == 0 and apt == "" and "already the newest" in out, out + apt)

    rc, out, apt = run("reinstall", "orbit-b", inst="orbit-b 1.1.5\n")
    check("reinstall takes the same version", rc == 0 and apt.startswith("reinstall ") and ob in apt, out + apt)

    rc, out, apt = run("install", "zenit")
    check("two different checksums are refused", rc == 100 and apt == "" and "different checksums" in out, out + apt)

    rc, out, apt = run("install", "sanctuary")
    check("missing checksum is refused", rc == 100 and apt == "" and "no checksum" in out, out + apt)

    rc, out, apt = run("install", "mzed")
    check("a changed file is refused", rc == 100 and apt == "" and not os.path.exists(os.path.join(archives, mz)),
          out + apt)

    rc, out, apt = run("install", "pinkpkg")
    check("package data must match the file name", rc == 100 and apt == "" and "9.9" in out, out + apt)

    rc, out, apt = run("install", "mz-neo")
    check("release without Debian package explains itself", rc == 100 and "no Debian package" in out, out)

    rc, out, apt = run("install", "kosmos")
    check("project without release explains itself", rc == 100 and "no release on GitHub yet" in out, out)

    rc, out, apt = run("install", "orbit=1.0")
    check("versions cannot be pinned for our packages", rc == 100 and "newest release" in out, out)

    rc, out, apt = run("install", "python3", "-y")
    check("Debian packages go to apt unchanged", rc == 0 and apt == "install python3 -y\n", out + apt)

    rc, out, apt = run("moo")
    check("unknown commands go to apt", rc == 0 and apt == "moo\n", apt)

    rc, out, apt = run("upgrade", inst="pinkstaros-splash 1.1.0\norbit-a 1.1.4\norbit-b 1.1.5\nlibc6 2.41\n")
    check("upgrade: newer release and renamed package in one apt run",
          rc == 0 and apt.startswith("upgrade ") and sg in apt and oa in apt and ob not in apt, out + apt)

    rc, out, apt = run("upgrade", inst="orbit-a 1.1.5\norbit-b 1.1.5\n")
    check("upgrade without news hands over to apt", rc == 0 and apt == "upgrade\n" and "up to date" in out, out + apt)

    # A project that left the catalogue keeps its list file, which only gets older.
    with open(os.path.join(root, "var/lib/pinkpkg/lists/gone.json"), "w") as f:
        json.dump({"format": 1, "project": "gone", "owner": "MadeByMoritz", "repo": "Gone", "tag": None,
                   "fetched": 0, "packages": []}, f)
    rc, out, apt = run("upgrade", inst="orbit-a 1.1.5\norbit-b 1.1.5\n")
    check("the list of a removed project does not force a refresh",
          rc == 0 and apt == "upgrade\n" and "MadeByMoritz/" not in out, out + apt)

    rc, out, apt = run("list", "--upgradable", inst="pinkstaros-splash 1.1.0\norbit-a 1.1.4\n")
    check("list --upgradable shows ours", "orbit-a/github 1.1.5 amd64 [upgradable from: 1.1.4]" in out
          and "sputnik-splash/github 1.1.1 amd64 [replaces pinkstaros-splash 1.1.0]" in out, out)

    rc, out, apt = run("pending", "--json", inst="orbit-a 1.1.4\norbit-b 1.1.5\n")
    try:
        data = json.loads(out.strip().splitlines()[-1])
    except (ValueError, IndexError):
        data = {}
    check("pending --json: what an upgrade would bring, ours and Debian's",
          rc == 0 and data.get("schema") == "pinkpkg-pending-v1"
          and data.get("pinkstaros") == [{"project": "orbit", "package": "orbit-a", "installed": "1.1.4",
                                          "available": "1.1.5"}]
          and data.get("debian") == [{"package": "libfoo", "installed": "1.0-1", "available": "1.0-2"}]
          and isinstance(data.get("checked"), int), out)
    check("pending only looks", apt == "-s -o Debug::NoLocking=true upgrade\n", apt)
    rc, out, apt = run("pending", inst="orbit-a 1.1.5\norbit-b 1.1.5\n")
    check("pending in words", rc == 0 and "libfoo 1.0-1 -> 1.0-2  [Debian]" in out and "orbit-a" not in out, out)

    rc, out, apt = run("remove", "sputnik", "vim", inst="pinkstaros-splash 1.1.0\nvim 9\n")
    check("remove a project: its installed packages, old names too",
          rc == 0 and apt == "remove pinkstaros-splash vim\n", apt)

    rc, out, apt = run("search", "editor")
    check("search finds projects", "moritzedit" in out and "mzed/github 0.3.3" in out and apt == "search editor\n",
          out + apt)

    rc, out, apt = run("show", "orbit-a", "bash")
    check("show: ours with source and checksum, the rest from apt",
          "Release: v1.1.5" in out and f"SHA256: {sha(d(oa))}" in out and "Depends: orbit-b (>= 1.1.5)" in out
          and apt == "show bash\n", out + apt)

    rc, out, apt = run("policy", "orbit-b")
    check("policy names the release", "Candidate: 1.1.5" in out and "v1.1.5" in out and apt == "", out + apt)

    dl = os.path.join(work, "dl")
    os.makedirs(dl)
    rc, out, apt = run("download", "daybreak", cwd=dl)
    check("download puts the checked file into the current folder",
          rc == 0 and os.path.exists(os.path.join(dl, db)) and sha(os.path.join(dl, db)) == sha(d(db)), out)

    rc, out, apt = run("install", "-s", "sputnik")
    check("simulation uses apt -s and keeps nothing", rc == 0 and "-s" in apt and sg in apt
          and "/partial/" in apt, out + apt)

    rc, out, _ = run("--help")
    check("help", rc == 0 and "pinkpkg install orbit" in out, out)
    rc, out, _ = run()
    check("no command: help and status 1", rc == 1, out)
    p = subprocess.run(f"'{BIN}' --help | head -1", shell=True, env=env, capture_output=True, text=True)
    check("a closed pipe ends quietly", "panicked" not in p.stderr and p.stdout.strip() != "", p.stderr)
    rc, out, _ = run("--version")
    check("version", rc == 0 and out.startswith("pinkpkg "), out)
    rc, out, _ = run("update", "--source")
    check("--source only with install", rc == 100, out)

    env_de = dict(env, LANG="de_DE.UTF-8", LC_ALL="de_DE.UTF-8")
    p = subprocess.run([BIN, "install", "kosmos"], env=env_de, capture_output=True, text=True)
    check("German messages", "noch keinen Release" in p.stderr, p.stderr)

    # Without root: every command that changes the system says so before
    # anything happens, and names the command to run instead.
    log = os.path.join(work, "apt.log")
    for args in (["update"], ["upgrade"], ["install", "tree"], ["install", "sputnik", "tree"],
                 ["remove", "orbit"], ["purge", "tree"], ["autoremove"], ["clean"], ["autoclean"],
                 ["full-upgrade"], ["edit-sources"], ["satisfy", "foo"], ["build-dep", "tree"],
                 ["install", "--source", "zenit"], ["install", "-d", "tree"]):
        if os.path.exists(log):
            os.remove(log)
        for lang, says, hint in (("de_DE.UTF-8", "braucht dafür Root-Rechte", "Starte es mit sudo: sudo pinkpkg "),
                                 ("en_US.UTF-8", "needs root for that", "Run it with sudo: sudo pinkpkg ")):
            e = dict(env, PINKPKG_TEST_AS_USER="1", LANG=lang, LC_ALL=lang)
            p = subprocess.run([BIN, *args], env=e, capture_output=True, text=True)
            check(f"no root ({lang[:2]}): pinkpkg {' '.join(args)}",
                  p.returncode == 100 and says in p.stderr and hint + " ".join(args) in p.stderr
                  and not os.path.exists(log) and "Holen" not in p.stdout and "Get:" not in p.stdout,
                  p.stdout + p.stderr)
    e = dict(env, PINKPKG_TEST_AS_USER="1")
    for args in (["install", "-s", "sputnik"], ["search", "orbit"], ["show", "orbit-b"], ["catalog"],
                 ["list", "--upgradable"], ["policy", "orbit-b"]):
        p = subprocess.run([BIN, *args], env=e, capture_output=True, text=True)
        check(f"no root needed: pinkpkg {' '.join(args)}", "Root" not in p.stderr and "root" not in p.stderr,
              p.stdout + p.stderr)

    for args in (["install"], ["remove"], ["reinstall"]):
        p = subprocess.run([BIN, *args], env=env, capture_output=True, text=True)
        check(f"names missing: pinkpkg {args[0]}", p.returncode == 100 and "Which packages?" in p.stderr
              and f"sudo pinkpkg {args[0]} " in p.stderr, p.stderr)
    p = subprocess.run([BIN, "install", "-f"], env=env, capture_output=True, text=True)
    check("install -f needs no names", "Which packages?" not in p.stderr, p.stderr)

    # The language set in Orbit wins over the locale, also under sudo (the
    # config of SUDO_USER is read; here HOME stands in).
    home = os.path.join(work, "home")
    os.makedirs(os.path.join(home, ".config", "pinkstaros"))
    conf = os.path.join(home, ".config", "pinkstaros", "desktop.toml")
    for setting, lang, want in (('"en"', "de_DE.UTF-8", "has no release on GitHub yet"),
                                ('"de"', "en_US.UTF-8", "noch keinen Release"),
                                ('"system"', "de_DE.UTF-8", "noch keinen Release"),
                                ('"system"', "en_US.UTF-8", "has no release on GitHub yet")):
        with open(conf, "w") as f:
            f.write(f"[panel]\nlanguage = \"de\"\n\n[locale]\n# Sprache\nlanguage = {setting}\n")
        e = dict(env, HOME=home, LANG=lang, LC_ALL=lang)
        e.pop("XDG_CONFIG_HOME", None)
        p = subprocess.run([BIN, "install", "kosmos"], env=e, capture_output=True, text=True)
        check(f"Orbit language {setting} with {lang[:5]}", want in p.stderr, p.stderr)
    e = dict(env, HOME=os.path.join(work, "nobody"), LANG="", LC_ALL="", LC_MESSAGES="")
    p = subprocess.run([BIN, "install", "kosmos"], env=e, capture_output=True, text=True)
    check("no language anywhere: system locale or English",
          "has no release on GitHub yet" in p.stderr or "noch keinen Release" in p.stderr, p.stderr)

    srv.shutdown()
    shutil.rmtree(work)
    print(f"cli_test: {passed} passed, {failed} failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
