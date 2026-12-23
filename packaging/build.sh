#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
#
# Build pinkpkg_<version>_<arch>.deb.
#
#   packaging/build.sh [OUTDIR]     (default: dist)
#
# Needs the Rust toolchain from rust-toolchain.toml. Run `cargo fetch
# --locked` once beforehand; the build itself runs offline.

set -eu
cd "$(dirname "$0")/.."
out=${1:-dist}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(dpkg --print-architecture)
[ "$(cat VERSION)" = "$version" ] || { echo "build: VERSION says $(cat VERSION), Cargo.toml $version" >&2; exit 1; }
cargo build --offline --locked --release >&2
bin=target/release/pinkpkg
"$bin" --version | grep -q "^pinkpkg $version " || { echo "build: $bin is not version $version" >&2; exit 1; }

# The newest glibc symbol version the program uses is the libc6 it needs.
glibc=$(objdump -T "$bin" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -1)

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
chmod 755 "$stage"
install -Dm755 "$bin" "$stage/usr/bin/pinkpkg"
install -Dm644 packaging/pinkpkg.8 "$stage/usr/share/man/man8/pinkpkg.8"
gzip -9n "$stage/usr/share/man/man8/pinkpkg.8"
install -Dm644 packaging/completion.bash "$stage/usr/share/bash-completion/completions/pinkpkg"
install -Dm644 packaging/projects.d-README "$stage/etc/pinkpkg/projects.d/README"
install -Dm644 README.md "$stage/usr/share/doc/pinkpkg/README.md"
install -Dm644 CHANGELOG.md "$stage/usr/share/doc/pinkpkg/CHANGELOG.md"
gzip -9n "$stage/usr/share/doc/pinkpkg/CHANGELOG.md"
# What Debian calls the changelog has its own form; the real one is CHANGELOG.md.
printf 'pinkpkg (%s) stable; urgency=medium\n\n  * Release %s, see CHANGELOG.md.gz\n\n -- PinkStarOS <noreply@users.noreply.github.com>  %s\n' \
    "$version" "$version" "$(date -R -u -d "@${SOURCE_DATE_EPOCH:-$(date +%s)}")" |
    gzip -9n > "$stage/usr/share/doc/pinkpkg/changelog.gz"
install -Dm644 LICENSE "$stage/usr/share/doc/pinkpkg/copyright"
install -Dm644 THIRD-PARTY-LICENSES "$stage/usr/share/doc/pinkpkg/THIRD-PARTY-LICENSES"
gzip -9n "$stage/usr/share/doc/pinkpkg/THIRD-PARTY-LICENSES"
install -Dm644 packaging/pinkpkg-refresh.service "$stage/usr/lib/systemd/system/pinkpkg-refresh.service"
install -Dm644 packaging/pinkpkg-refresh.timer "$stage/usr/lib/systemd/system/pinkpkg-refresh.timer"
install -Dm755 packaging/debian/postinst "$stage/DEBIAN/postinst"
install -Dm755 packaging/debian/prerm "$stage/DEBIAN/prerm"
install -Dm755 packaging/debian/postrm "$stage/DEBIAN/postrm"
cat > "$stage/DEBIAN/control" <<CONTROL
Package: pinkpkg
Version: $version
Architecture: $arch
Section: admin
Priority: optional
Maintainer: PinkStarOS <noreply@users.noreply.github.com>
Depends: libc6 (>= $glibc), libgcc-s1, apt (>= 2.0)
Recommends: git, ca-certificates
Homepage: https://github.com/MadeByMoritz/PinkPkg
Description: package management for PinkStarOS
 pinkpkg speaks apt: every apt command works, and Debian packages go to apt
 unchanged. The packages of the PinkStarOS projects (Orbit, Sputnik,
 Sanctuary, Daybreak, Zenit, MoritzEdit ...) come from the newest release
 of each project on GitHub, checked with SHA-256, and are installed through
 apt in the same run. With --source PinkPkg builds the newest release from
 its source instead.
CONTROL
(cd "$stage" && find usr etc -type f | sort | xargs md5sum > DEBIAN/md5sums)
printf '%s\n' /etc/pinkpkg/projects.d/README > "$stage/DEBIAN/conffiles"
mkdir -p "$out"
file="$out/pinkpkg_${version}_${arch}.deb"
dpkg-deb --root-owner-group -Zxz --build "$stage" "$file" >&2
echo "build: wrote $file"
