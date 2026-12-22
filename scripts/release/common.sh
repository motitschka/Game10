# Sourced by the release scripts: paths, the version from Cargo.toml, each distro's Docker image and
# the README's install commands. Everything the scripts write goes under $out (target/release-check/):
# the containers' bulk too (the build folder, package downloads, the Nix store), bind-mounted from
# there, so Docker's own storage only holds the images and the packages installed in a container.

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$repo/Cargo.toml" | head -1)
out=$repo/target/release-check

image_of() {
    case $1 in
    arch) echo archlinux:latest ;;
    ubuntu) echo ubuntu:26.04 ;;
    fedora) echo fedora:44 ;;
    debian) echo debian:13 ;;
    *) echo "unknown distro '$1'" >&2 && return 1 ;;
    esac
}

# pkg_cache <distro>: where the distro's package manager keeps its downloads, to bind-mount from
# $out/cache-<distro>.
pkg_cache() {
    case $1 in
    arch) echo /var/cache/pacman/pkg ;;
    ubuntu | debian) echo /var/cache/apt/archives ;;
    fedora) echo /var/cache/libdnf5 ;;
    esac
}

# readme_install <heading> <distro>: the README's install command for <distro> in the section under
# <heading>, made non-interactive for a root shell in a container. Taking it from the README checks
# that the command people copy works as written.
readme_install() {
    local manager line
    case $2 in
    arch) manager=pacman ;;
    fedora) manager=dnf ;;
    ubuntu | debian) manager=apt ;;
    esac
    line=$(awk -v h="$1" '$0 == h { on = 1; next } on && /^#+ / { exit } on' "$repo/README.md" |
        grep -m1 "^ *sudo $manager ") || {
        echo "no 'sudo $manager' line under '$1' in README.md" >&2
        return 1
    }
    line=$(sed 's/^ *sudo //' <<<"$line")
    case $manager in
    pacman) echo "pacman -Syu --noconfirm ${line#pacman -S }" ;;
    dnf) echo "dnf install -y ${line#dnf install }" ;;
    apt) echo "apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y ${line#apt install }" ;;
    esac
}

# rust_toolchain: a folder with a stable Rust toolchain (bin/cargo, bin/rustc) that runs in every
# distro's container: the host's from rustup or, without rustup, the official rust image's, copied to
# $out/rust once (delete that folder to get a newer one).
rust_toolchain() {
    local host=$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu
    [ -x "$host/bin/cargo" ] && echo "$host" && return
    if [ ! -x "$out/rust/bin/cargo" ]; then
        # Under another name until it is whole, so that a copy cut short is never used.
        rm -rf "$out/rust" "$out/rust.part" && mkdir -p "$out/rust.part" &&
            docker run --rm -v "$out/rust.part:/rust" rust:latest \
                sh -c "cp -a /usr/local/rustup/toolchains/*/. /rust/ && chown -R $(id -u):$(id -g) /rust" >&2 &&
            mv "$out/rust.part" "$out/rust" || return 1
    fi
    echo "$out/rust"
}

# install_data <dir>: the desktop file, AppStream metainfo and icon under <dir>/share, laid out as in
# /usr/share, so installing them is copying the folder.
install_data() {
    install -Dm644 -t "$1/share/applications" "$repo/data/panthalassa.desktop"
    install -Dm644 -t "$1/share/metainfo" "$repo/data/io.github.motitschka.Panthalassa.metainfo.xml"
    install -Dm644 -t "$1/share/icons/hicolor/scalable/apps" "$repo/data/panthalassa.svg"
}

# source_tar <file>: the files git tracks, as in the working tree, without target/ or .testdata/.
source_tar() {
    git -C "$repo" ls-files -z | tar -C "$repo" --null -T - -cf "$1"
}

# to_png <bmp>: a half-size PNG next to it, for looking at; drops the BMP.
to_png() {
    magick "$1" -resize 50% "${1%.bmp}.png" && rm "$1"
}
