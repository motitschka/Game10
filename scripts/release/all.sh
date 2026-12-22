#!/usr/bin/env bash
# Builds and checks everything a release needs, in order, and stops at the first step that fails:
# build.sh for every distro, runtime-check.sh for the two tarballs, nix-check.sh for the flake,
# aur-check.sh for the AUR package.
#
#   scripts/release/all.sh
#
# Ends with a summary: each step's result and time and, when all of them passed, the files to upload.
# Needs what the steps need (see README.md). Exits with 1 if a step failed.
set -euo pipefail
source "$(dirname "$0")/common.sh"

here=$repo/scripts/release
# Named after Panthalassa's own tags: the Switch Core's swigino-* tags are in the same repository.
commit=$(git -C "$repo" describe --tags --match 'v*' --always --dirty)
if [ -n "$(git -C "$repo" status --porcelain --untracked-files=no)" ]; then
    echo "commit the changes first: the tarballs would hold them, the AUR check would not" >&2
    exit 1
fi
steps=(
    "build.sh arch"
    "build.sh ubuntu"
    "build.sh fedora"
    "build.sh debian"
    "runtime-check.sh arch"
    "runtime-check.sh ubuntu"
    "nix-check.sh"
    "aur-check.sh"
)

summary=()
failed=
for step in "${steps[@]}"; do
    if [ -n "$failed" ]; then
        summary+=("not run  $step")
        continue
    fi
    printf '\n== %s\n' "$step"
    read -ra command <<<"$step"
    start=$SECONDS
    if "$here/${command[0]}" "${command[@]:1}"; then
        result="ok      "
    else
        result="FAILED  "
        failed=$step
    fi
    took=$((SECONDS - start))
    summary+=("$result $step ($((took / 60))m$((took % 60))s)")
done

printf '\n== Summary: panthalassa %s from %s\n' "$version" "$commit"
printf '%s\n' "${summary[@]}"
if [ -n "$failed" ]; then
    printf '\n%s failed: nothing to upload. The logs are in %s\n' "$failed" "$out/out"
    exit 1
fi
printf '\nLook at the screenshots in %s, then upload:\n' "$out/out"
for distro in arch ubuntu; do
    tarball=$out/pkg/panthalassa-$version-x86_64-$distro.tar.gz
    ls "$tarball" "$tarball.sha256"
done
