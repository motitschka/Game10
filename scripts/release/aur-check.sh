#!/usr/bin/env bash
# Builds the AUR package in packaging/aur/ in a clean Arch container as a normal user, then installs it
# in a second clean container, so only the package's own dependencies are there, checks its files and
# starts Panthalassa headless once.
#
#   scripts/release/aur-check.sh
#
# The version's tag may not exist yet, so the source tarball is a `git archive` of the last commit with
# the name and layout of GitHub's tarball for the tag. makepkg takes it instead of downloading; only
# the checksum differs from the committed PKGBUILD, in a scratch copy. The crates come from crates.io,
# as they do for a user. Writes target/release-check/out/aur.log and aur.png; the log ends in
# "RESULT_OK aur" when everything passed.
set -euo pipefail
source "$(dirname "$0")/common.sh"

image=$(image_of arch)
aur=$repo/packaging/aur
work=$out/work-aur

main() {
    echo "panthalassa $version from $(git -C "$repo" describe --always), AUR package in $image"
    git -C "$repo" diff --quiet HEAD || echo "note: uncommitted changes are not in this build"
    grep -qxF "_version=$version" "$aur/PKGBUILD" ||
        { echo "packaging/aur/PKGBUILD's _version isn't Cargo.toml's $version" >&2 && exit 1; }
    rm -rf "$work" && mkdir -p "$work" "$out/cache-arch"
    cp "$aur/PKGBUILD" "$aur/.SRCINFO" "$work/"
    local tarball=$work/panthalassa-${version//-/}.tar.gz
    git -C "$repo" archive --prefix="Panthalassa-$version/" -o "$tarball" HEAD
    build "$(sha256sum "$tarball" | cut -d' ' -f1)"
    install_and_start
    rm -rf "$work"
    to_png "$out/out/aur.bmp"
    echo "RESULT_OK aur"
}

# build <sha256 of the source tarball>: leaves the package in $work.
build() {
    docker run --rm \
        -v "$work:/build" \
        -v "$out/cache-arch:$(pkg_cache arch)" \
        -e HOST_ID="$(id -u):$(id -g)" -e CACHE="$(pkg_cache arch)" -e SHA256="$1" \
        "$image" bash -c '
set -euo pipefail
trap "chown -R \$HOST_ID /build \$CACHE" EXIT
pacman -Syu --noconfirm --needed base-devel namcap >/tmp/install.log 2>&1 ||
    { tail -30 /tmp/install.log; exit 1; }
useradd -m builder
echo "builder ALL=(root) NOPASSWD: /usr/bin/pacman" > /etc/sudoers.d/builder
chown -R builder: /build && cd /build
runuser -u builder -- makepkg --printsrcinfo | diff .SRCINFO - ||
    { echo "packaging/aur/.SRCINFO is out of date: makepkg --printsrcinfo > .SRCINFO"; exit 1; }
sed -i "s/^sha256sums=.*/sha256sums=(\"$SHA256\")/" PKGBUILD
echo "+ makepkg --syncdeps, as $(runuser -u builder -- whoami)"
runuser -u builder -- makepkg --syncdeps --noconfirm >/tmp/build.log 2>&1 ||
    { tail -40 /tmp/build.log; exit 1; }
grep -E "test result: |WARNING" /tmp/build.log
rm -f panthalassa-debug-*.pkg.tar.zst
namcap PKGBUILD panthalassa-*.pkg.tar.zst | tee /tmp/namcap
if grep " E: " /tmp/namcap; then exit 1; fi
'
}

# Installs the package from $work and takes one screenshot, as a normal user.
install_and_start() {
    docker run --rm \
        -v "$work:/build:ro" \
        -v "$out/cache-arch:$(pkg_cache arch)" \
        -v "$out/out:/out" \
        -e HOST_ID="$(id -u):$(id -g)" -e CACHE="$(pkg_cache arch)" -e VERSION="$version" \
        "$image" bash -c '
set -euo pipefail
trap "chown -R \$HOST_ID /out \$CACHE" EXIT
echo "+ pacman -U $(cd /build && ls panthalassa-*.pkg.tar.zst)"
{ pacman -Syu --noconfirm && pacman -U --noconfirm /build/panthalassa-*.pkg.tar.zst; } >/tmp/install.log 2>&1 ||
    { tail -30 /tmp/install.log; exit 1; }
pacman -Q panthalassa
ls -l /usr/bin/panthalassa /usr/share/applications/panthalassa.desktop \
    /usr/share/metainfo/io.github.motitschka.Panthalassa.metainfo.xml \
    /usr/share/icons/hicolor/scalable/apps/panthalassa.svg
grep -qaF "$VERSION" /usr/bin/panthalassa || { echo "the binary does not say $VERSION"; exit 1; }
ldd /usr/bin/panthalassa | tee /tmp/ldd | grep -i sdl
if grep "not found" /tmp/ldd; then exit 1; fi
useradd -m player && cd /home/player
runuser -u player -- bash -c "mkdir games data && echo games_root = \\\"/home/player/games\\\" > cfg.toml"
runuser -u player -- panthalassa --screenshot /home/player/aur.bmp --config cfg.toml --data-dir data --actions ""
cp aur.bmp /out/aur.bmp
'
}

mkdir -p "$out/out"
main 2>&1 | tee "$out/out/aur.log"
