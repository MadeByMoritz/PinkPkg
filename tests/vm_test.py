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
- Sputnik 1.1.0 (old package names) and pinkpkg upgrade to 1.1.1
- remove of a project
- install --source zenit: rustup and build dependencies from Debian, clone
  of the tag, build, install (skipped with --no-source)

Needs network in the VM (QEMU user networking) and about 60 GitHub API
requests per hour left for this address.
"""

from __future__ import annotations

import glob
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
        if "--source-only" in sys.argv:
            run("apt-get update >/dev/null 2>&1", 1800)
            source_build(run)
            return 0

        rc, out = run("pinkpkg update 2>&1 | tail -20", 1800)
        check("update: Debian and every project",
              "github.com/MadeByMoritz/orbit v" in out and "github.com/MadeByMoritz/Sputnik-Bootmanager v" in out
              and "github.com/MadeByMoritz/Kosmos (no release yet)" in out, out)
        rc, out = run("ls /var/lib/pinkpkg/lists | wc -l")
        check("release lists kept", out.strip().endswith("11"), out)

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
        check("upgrade moves to sputnik-grub and sputnik-splash 1.1.1",
              "up=0" in out and "sputnik-grub 1.1.1 installed" in out and "sputnik-splash 1.1.1 installed" in out
              and "pinkstaros-splash 1.1.0 installed" not in out, out)

        rc, out = run("pinkpkg remove -y moritzedit >/dev/null 2>&1; dpkg-query -W -f '${db:Status-Status}' mzed")
        check("remove a project", "installed" not in out.replace("not-installed", ""), out)

        if "--no-source" not in sys.argv:
            source_build(run)
    finally:
        m.close()
        print(f"vm_test: {passed} passed, {failed} failed ({int(time.time() - t0)} s)")
    return 1 if failed else 0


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
