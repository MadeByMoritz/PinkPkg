#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""PinkPkg in a real Debian 13 against the real releases on GitHub.

    SPUTNIK_DEBIAN_IMAGE=debian-13-nocloud-amd64.qcow2 python3 -B tests/vm_test.py [--no-source]

Boots the official Debian 13 "nocloud" image in QEMU (snapshot mode, the
image stays unchanged), installs dist/pinkpkg_*.deb and then:

- pinkpkg update: apt's lists and the release lists of every project
- MoritzEdit from its release and tree from Debian in one apt run
- show and catalog
- Orbit as a simulation: all 25 packages of the release against Debian 13
- Sputnik 1.1.0 (old package names) and pinkpkg upgrade to the newest release
- remove of a project
- install --source zenit: rustup and build dependencies from Debian, clone
  of the tag, build, install (skipped with --no-source)
- every command as a normal user, once without and once with sudo: without
  root PinkPkg says so before anything happens and names the sudo command;
  with sudo everything works. In German and English, with the language from
  Orbit's settings of the user who called sudo (--rights-only runs just this)

Needs network in the VM (QEMU user networking) and about 60 GitHub API
requests per hour left for this address.
"""

from __future__ import annotations

import glob
import re
import shutil
import os
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import vm  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OLD = "https://github.com/MadeByMoritz/Sputnik-Bootmanager/releases/download/v1.1.0"

passed = failed = 0


def check(name: str, ok: bool, detail: str = "") -> None:
    global passed, failed
    if ok:
        passed += 1
        print(f"ok   {name}", flush=True)
    else:
        failed += 1
        print(f"FAIL {name}\n{detail[-3000:]}", flush=True)


def main() -> int:
    image = os.environ.get("SPUTNIK_DEBIAN_IMAGE") or os.environ.get("PINKPKG_DEBIAN_IMAGE")
    if not image:
        sys.exit("vm_test: set SPUTNIK_DEBIAN_IMAGE to the Debian 13 nocloud qcow2 image")
    debs = sorted(glob.glob(os.path.join(ROOT, "dist", "pinkpkg_*.deb")))
    if not debs:
        sys.exit("vm_test: build first: sh packaging/build.sh")
    data = tempfile.mkdtemp(prefix="pinkpkg-data-")
    shutil.copy(debs[-1], data)
    m = vm.VM(image, data, uefi=True, mem=3072, scratch_gb=0 if "--no-source" in sys.argv else 16)
    t0 = time.time()
    try:
        m.login()

        def run(cmd: str, timeout: float = 900) -> tuple[int, str]:
            rc, out = m.run(cmd, timeout)
            print(f"  [{int(time.time() - t0)} s] {cmd[:90]} -> {rc}", flush=True)
            return rc, out

        run("export DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8 NO_COLOR=1")
        run("mkdir -p /mnt/data && mount -o ro /dev/vdb /mnt/data")
        rc, out = run("apt-get install -y /mnt/data/pinkpkg_*.deb >/tmp/inst.log 2>&1; tail -3 /tmp/inst.log; pinkpkg --version")
        check("package installs", rc == 0 and "pinkpkg 1." in out, out)
        if "--rights-only" in sys.argv:
            rights(run)
            return 0
        if "--source-only" in sys.argv:
            run("apt-get update >/dev/null 2>&1", 1800)
            source_build(run)
            return 0

        rc, out = run("pinkpkg update 2>&1 | tail -20", 1800)
        check("update: Debian and every project",
              "github.com/MadeByMoritz/orbit v" in out and "github.com/MadeByMoritz/Sputnik-Bootmanager v" in out
              and "github.com/MadeByMoritz/Kosmos (no release yet)" in out, out)
        rc, out = run("ls /var/lib/pinkpkg/lists | wc -l")
        check("release lists kept", out.strip().splitlines()[-1].strip() == "10", out)

        rc, out = run("pinkpkg catalog")
        check("catalog", "moritzedit-neo" in out and "orbit" in out, out)

        rc, out = run("pinkpkg install -y moritzedit tree 2>&1 | tail -30; dpkg-query -W -f '${Package} ${Version} ${db:Status-Status}\\n' mzed tree", 1800)
        check("MoritzEdit from GitHub and tree from Debian in one run",
              "mzed 0." in out and " installed" in out and "\ntree " in out and "unsandboxed" not in out, out)
        rc, out = run("test -x /usr/bin/mzed && grep -c 'moritzedit v' /var/log/pinkpkg/history.log")
        check("history log", rc == 0, out)

        rc, out = run("pinkpkg show mzed")
        check("show", "SHA256: " in out and "Release: v" in out, out)

        rc, out = run("pinkpkg install -s orbit 2>&1 | grep -cE '^Inst orbit-|^Inst kryorbit'", 1800)
        check("Orbit release resolves on Debian 13 (simulation)", rc == 0 and int(out.strip().splitlines()[-1]) >= 20, out)

        rc, out = run(f"cd /root && for f in pinkstaros-grub-theme_1.1.0_all.deb pinkstaros-splash_1.1.0_amd64.deb; do "
                      f"/usr/lib/apt/apt-helper download-file {OLD}/$f $f >/dev/null || exit 1; done; "
                      "apt-get install -y ./pinkstaros-*.deb >/tmp/old.log 2>&1; echo old=$?; cd /", 2400)
        check("Sputnik 1.1.0 installs (old names)", "old=0" in out, out)
        rc, out = run("pinkpkg list --upgradable 2>/dev/null | grep github")
        check("list --upgradable names the renamed packages", "replaces pinkstaros-splash" in out, out)
        rc, out = run("pinkpkg upgrade -y >/tmp/up.log 2>&1; echo up=$?; tail -5 /tmp/up.log; "
                      "dpkg-query -W -f '${Package} ${Version} ${db:Status-Status}\\n' sputnik-grub sputnik-splash pinkstaros-splash", 5400)
        check("upgrade moves to sputnik-grub and sputnik-splash (newest release)",
              "up=0" in out and re.search(r"sputnik-grub 1\.[1-9][0-9.]* installed", out) is not None
              and re.search(r"sputnik-splash 1\.[1-9][0-9.]* installed", out) is not None
              and "pinkstaros-splash 1.1.0 installed" not in out, out)

        rc, out = run("pinkpkg remove -y moritzedit >/dev/null 2>&1; dpkg-query -W -f '${db:Status-Status}' mzed")
        check("remove a project", "installed" not in out.replace("not-installed", ""), out)

        rights(run)
        if "--no-source" not in sys.argv:
            source_build(run)
    finally:
        m.close()
        print(f"vm_test: {passed} passed, {failed} failed ({int(time.time() - t0)} s)")
    return 1 if failed else 0


def rights(run) -> None:
    """A normal user, without and with sudo, in German and English."""
    run("apt-get update >/dev/null 2>&1; apt-get install -y sudo locales >/dev/null 2>&1; "
        "sed -i 's/^# *de_DE.UTF-8/de_DE.UTF-8/' /etc/locale.gen && locale-gen >/dev/null 2>&1", 1800)
    run("useradd -m -s /bin/bash tester && echo 'tester ALL=(ALL) NOPASSWD: ALL' >/etc/sudoers.d/tester")

    def orbit(lang: str) -> None:
        run("install -d -o tester -g tester /home/tester/.config/pinkstaros && "
            f"printf '[locale]\\nlanguage = \"{lang}\"\\n' >/home/tester/.config/pinkstaros/desktop.toml && "
            "chown tester: /home/tester/.config/pinkstaros/desktop.toml")

    def as_user(cmd: str, lang: str, timeout: float = 1800) -> tuple[int, str]:
        rc, out = run(f"su - tester -c 'cd ~ && LANG={lang} {cmd} </dev/null 2>&1 | cat; exit ${{PIPESTATUS[0]}}'", timeout)
        return rc, out

    state = "dpkg-query -W -f '${Package} ${db:Status-Status}\\n' tree mzed 2>/dev/null; ls /var/lib/pinkpkg/lists 2>/dev/null | wc -l"
    run("rm -rf /var/lib/pinkpkg/lists; apt-get purge -y tree mzed >/dev/null 2>&1; true")
    _, before = run(state)

    changing = ["update", "upgrade", "full-upgrade", "install moritzedit", "install tree", "install moritzedit tree",
                "reinstall tree", "remove tree", "remove moritzedit", "purge tree", "autoremove", "autopurge",
                "clean", "autoclean", "edit-sources", "satisfy tree", "build-dep tree", "install --source zenit",
                "install -d tree"]
    orbit("system")
    for lang, says, hint in (("de_DE.UTF-8", "braucht dafür Root-Rechte", "Starte es mit sudo: sudo pinkpkg"),
                             ("en_US.UTF-8", "needs root for that", "Run it with sudo: sudo pinkpkg")):
        for c in changing:
            rc, out = as_user(f"pinkpkg {c}", lang)
            check(f"user without sudo ({lang[:2]}): pinkpkg {c}",
                  rc == 100 and says in out and f"{hint} {c}" in out and "Sperrdatei" not in out
                  and "lock" not in out.lower().replace("block", ""), out)
    _, after = run(state)
    check("without sudo nothing changed", before == after, before + "\n---\n" + after)

    # With sudo: everything works.
    rc, out = as_user("sudo pinkpkg update", "de_DE.UTF-8")
    check("sudo pinkpkg update", rc == 0 and "github.com/MadeByMoritz/orbit v" in out
          and ("Alle Pakete von PinkStarOS sind aktuell" in out or "können aktualisiert werden" in out), out)
    rc, out = as_user("sudo pinkpkg install -y moritzedit tree", "de_DE.UTF-8")
    _, st = run(state)
    check("sudo pinkpkg install -y moritzedit tree", rc == 0 and "mzed installed" in st and "tree installed" in st, out + st)
    for c in ["search moritzedit", "show mzed", "catalog", "list --upgradable", "policy mzed", "install -s orbit",
              "download moritzedit"]:
        rc, out = as_user(f"pinkpkg {c}", "de_DE.UTF-8")
        check(f"user without sudo may: pinkpkg {c}", rc == 0 and "Root-Rechte" not in out, out)
    rc, out = as_user("sudo pinkpkg upgrade -y", "de_DE.UTF-8", 5400)
    check("sudo pinkpkg upgrade -y", rc == 0, out)
    rc, out = as_user("sudo pinkpkg reinstall -y tree", "de_DE.UTF-8")
    check("sudo pinkpkg reinstall -y tree", rc == 0, out)
    rc, out = as_user("sudo pinkpkg remove -y moritzedit", "de_DE.UTF-8")
    _, st = run(state)
    check("sudo pinkpkg remove -y moritzedit", rc == 0 and "mzed installed" not in st, out + st)
    rc, out = as_user("sudo pinkpkg purge -y tree", "de_DE.UTF-8")
    _, st = run(state)
    check("sudo pinkpkg purge -y tree", rc == 0 and "tree installed" not in st, out + st)
    for c in ["autoremove -y", "clean", "autoclean"]:
        rc, out = as_user(f"sudo pinkpkg {c}", "de_DE.UTF-8")
        check(f"sudo pinkpkg {c}", rc == 0, out)
    rc, out = as_user("sudo pinkpkg install", "de_DE.UTF-8")
    check("sudo pinkpkg install without names", rc == 100 and "Welche Pakete?" in out, out)
    rc, out = as_user("sudo pinkpkg install gibtsnicht-xyz", "de_DE.UTF-8")
    check("sudo pinkpkg install of an unknown package: apt's message", rc == 100 and "gibtsnicht-xyz" in out, out)

    # Language: Orbit's setting of the user who called sudo wins, and apt
    # speaks it too.
    orbit("en")
    rc, out = as_user("sudo pinkpkg install kosmos", "de_DE.UTF-8")
    check("Orbit en, German locale, sudo: English", "has no release on GitHub yet" in out, out)
    rc, out = as_user("sudo pinkpkg install -s gibtsnicht-xyz", "de_DE.UTF-8")
    check("Orbit en: apt in English too", "Unable to locate package" in out, out)
    rc, out = as_user("pinkpkg update", "de_DE.UTF-8")
    check("Orbit en, without sudo: English hint", "needs root for that" in out, out)
    orbit("de")
    rc, out = as_user("sudo pinkpkg install kosmos", "en_US.UTF-8")
    check("Orbit de, English locale, sudo: German", "noch keinen Release" in out, out)
    rc, out = as_user("sudo pinkpkg install -s gibtsnicht-xyz", "en_US.UTF-8")
    check("Orbit de: apt in German too", "kann nicht gefunden werden" in out, out)
    orbit("system")
    rc, out = as_user("sudo pinkpkg install kosmos", "en_US.UTF-8")
    check("Orbit system: the locale decides", "has no release on GitHub yet" in out, out)
    rc, out = run("su - tester -c 'sudo env -u LANG -u LC_ALL -u LANGUAGE pinkpkg install kosmos 2>&1 | cat'")
    check("no locale at all: English", "has no release on GitHub yet" in out, out)


def source_build(run) -> None:
    """install --source as after `sudo` from a normal user: build as that user."""
    # The cloud image has about 3 GB; toolchain and build go to the extra disk.
    run("mkfs.ext4 -F -q /dev/vdc && mkdir -p /srv/big && mount /dev/vdc /srv/big && "
        "mkdir -p /srv/big/home /srv/big/build /var/cache/pinkpkg && mount --bind /srv/big/home /home && "
        "ln -sfn /srv/big/build /var/cache/pinkpkg/build")
    run("useradd -m builder")
    rc, out = run("SUDO_USER=builder pinkpkg install --source -y zenit >/tmp/src.log 2>&1; echo src=$?; tail -15 /tmp/src.log; "
                  "dpkg-query -W -f '${Package} ${Version} ${db:Status-Status}\\n' zenit; "
                  "grep -c 'install --source zenit' /var/log/pinkpkg/history.log", 7200)
    check("install --source zenit on Debian 13, built as the sudo user",
          "src=0" in out and "zenit 1." in out and " installed" in out, out)
    rc, out = run("stat -c %U /var/cache/pinkpkg/build/zenit-*/src/Cargo.toml")
    check("source tree belongs to the build user", out.strip().endswith("builder"), out)


if __name__ == "__main__":
    code = main()
    sys.exit(1 if failed else code)
