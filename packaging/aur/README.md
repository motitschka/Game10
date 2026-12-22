# The AUR package

`PKGBUILD` and `.SRCINFO` build Panthalassa from the source of the tag `v<version>`. They aren't on the AUR
yet; publishing is the owner's step. `scripts/release/aur-check.sh` builds, installs and starts the
package in clean Arch containers, before the tag exists.

Two things in `PKGBUILD` are placeholders here, and are filled in only in the AUR repository:

- the maintainer's address in the first line;
- `sha256sums`, all zeros: the checksum of GitHub's source tarball exists only once the tag is pushed.
  Until it's filled in, `makepkg` stops with a failed check.

## For each release, in this repository

Set `_version` to the version in `Cargo.toml` and `pkgrel` to 1, write `.SRCINFO` anew, and commit both
with the version change:

```bash
cd packaging/aur && makepkg --printsrcinfo > .SRCINFO
```

Then run `scripts/release/aur-check.sh`. `data/panthalassa.desktop` and the metainfo came after
0.2.0-beta.3, so the first version that can be published is the one after it.

## Publishing, once the tag is on GitHub

1. The first time only: make an account on <https://aur.archlinux.org>, add your SSH public key to it,
   and check that no package is called `panthalassa` yet.
2. Get the AUR repository (empty the first time) and copy the two files into it:

   ```bash
   git clone ssh://aur@aur.archlinux.org/panthalassa.git ~/aur-panthalassa
   cp packaging/aur/PKGBUILD packaging/aur/.SRCINFO ~/aur-panthalassa/
   cd ~/aur-panthalassa
   ```

3. Fill in the maintainer line in `PKGBUILD`. Then fill in the checksum (`updpkgsums` is in
   `pacman-contrib`), build once from the real tarball, and write `.SRCINFO` anew:

   ```bash
   updpkgsums
   makepkg --syncdeps
   makepkg --printsrcinfo > .SRCINFO
   ```

4. Publish. The AUR takes only the `master` branch:

   ```bash
   git add PKGBUILD .SRCINFO
   git commit -m "panthalassa <version>"
   git push origin HEAD:master
   ```

After the first time, add the package to the README's Install section.

A change to the package alone, with the same version, raises `pkgrel` by one instead.
