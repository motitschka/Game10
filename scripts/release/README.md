# Cutting a release

These scripts build and check the release files in clean Docker containers. They read the version from
`Cargo.toml` and write only under `target/release-check/`:

- `pkg/`: the tarballs and their `.sha256` files, the files to upload;
- `out/`: one log and one screenshot per check, and the binary each distro built;
- `vendor/`: the crates, so the containers build offline.

| Script | What it checks |
| --- | --- |
| `all.sh` | Everything below, in order. Stops at the first step that fails and ends with each step's result and the files to upload. |
| `build.sh <arch\|ubuntu\|fedora\|debian>` | The README's "Build from source" packages, `cargo build --release --locked --offline`, `ldd`, one headless screenshot. For arch and ubuntu it also writes the tarball. |
| `runtime-check.sh <arch\|ubuntu>` | The tarball with only the README's "Prebuilt binary" packages: `sha256sum -c`, unpack, `ldd`, one headless screenshot. |
| `nix-check.sh` | The flake builds with its tests, and Panthalassa from it shows the menu and plays an N64 and a PSP Game. Needs `.testdata/` in the main checkout. |

Both container scripts take the install command from `README.md` itself, so they also check that the
commands people copy work. The distro builds use the host's rustup stable toolchain, or without rustup
the one in the official `rust` image.

## Steps

1. Set the version in `Cargo.toml` (and `Cargo.lock`, with `cargo build`), update `CHANGELOG.md` and the
   version in the README's Install section, and commit. The scripts build what git tracks, as it is in
   the working tree; each log's first line names the commit, with `-dirty` if a tracked file changed.
2. Build and check everything:

   ```bash
   scripts/release/all.sh
   ```

   It runs these steps, one at a time, and each also works on its own, to repeat one that failed:

   - `build.sh` for arch, ubuntu, fedora and debian (about two minutes each);
   - `runtime-check.sh` for arch and ubuntu, the two tarballs as a user gets them;
   - `nix-check.sh` (the first run takes several minutes, later ones reuse the `/nix` volume).

## What to look at

- Each log in `target/release-check/out/` ends in `RESULT_OK <name>`. A script that fails stops there
  and shows the last lines of what failed.
- `<distro>.log`: the `PRETTY_NAME` line and the SDL3 version. If the README's package line doesn't
  install on a distro, fix the README rather than the script.
- Every screenshot (`*.png` in `out/`). The distro and runtime shots show Home with readable text.
  Ubuntu and Debian have no Adwaita Sans, so their text is in another font. `nix-menu.png` shows the
  Carousel and `nix-psp.png` CMFileManager running. `nix-n64.png` is black, because the N64 test demo
  never draws (see `docs/progress.md`); `nix-n64.log` shows that the Core ran its frames with OpenGL.
- `nix.log`: `test result: ok` lines (or "build cached" when the flake didn't change since the last
  run), and no `not found` from `ldd`.
- The tarball contents: `tar -tzvf target/release-check/pkg/panthalassa-<version>-x86_64-arch.tar.gz` lists
  `panthalassa-<version>/` with `panthalassa` (`rwxr-xr-x`), `README.md` and `LICENSE`, all `root/root`.

Then upload the files `all.sh` listed, the two tarballs and their `.sha256` files from `pkg/`, to the
GitHub release for the tag `v<version>`.

## Cleaning up

The scripts remove their containers (`--rm`). The containers' bulk (the build folders, package
downloads and the Nix store) lives under `target/release-check/`, on the disk that holds the worktree,
so Docker's own storage only needs room for the images and one container's installed packages (a few
GB). What stays:

```bash
docker rmi archlinux:latest ubuntu:26.04 fedora:44 debian:13 nixos/nix:latest
docker run --rm -v "$PWD/target/release-check:/o" nixos/nix:latest rm -rf /o/nix-store
rm -r target/release-check/vendor target/release-check/cache-* target/release-check/out/panthalassa-*
```

The Nix store's files are owned by root and read-only, hence the container to remove them.

Keep `pkg/` until the files are uploaded.
