# Panthalassa: the new name and the new look

The owner renamed the app from its placeholder name to **Panthalassa** on 2026-12-23 (ADR 0024). This file
is the plan for the name and the new look. It comes before step 4 of [plan.md](plan.md) (the manual
checks), so that the owner checks the app that will become 1.0. All work happens on `rebrand-panthalassa`.

**The look is Checker Bay (32).** The owner picked it on 2026-12-24: a small red shark on a checkered island holds up a
handheld that always shows what is chosen, in a world of chunky pixels with sharp covers and text. The prototype is
`design/panthalassa/32-checker-bay.html` (the scene, Home, Systems, Details, Play) with `32-checker-bay-screens.js`
(every other screen). `?day` and `?evening` fix the light, which otherwise turns to evening at 19:00, and
`?screen=<name>` opens one screen (the names are at the end of the screens file). The app icon is the logo's red
fin, drawn by `design/panthalassa/tools/icon.py`.

**The owner's first changes (2026-12-24), built into the prototype.** More of the prehistoric: volcanoes on the horizon, fliers,
long-necked swimmers, a trilobite, plants, fossils in the floor, one thing from the old sea per System, and a shark with
stripes, bone spines and a necklace of teeth. When the shark jumps between islands it turns to the side, with a crouch, a leap and
a landing. On the way to another section it lets go of the handheld and grabs it again after landing, so the arm never
stretches. Between Shelves (up and down on Home) it snaps the handheld shut and puts it in a hide pocket on its
belt, and takes it out after landing.

**How it got there.** Of 30 prototypes, the owner kept four on 2026-12-24:
Seafloor (9), Superocean (11), Sixteen-Bit (18) and Lagoon Current (30), which combines the earlier White
Current and Lagoon. The others are in the git history (the last commit that has them is `3e65e99`). In Lagoon Current
the red shark of the owner's organization, redshark-dev, is the animal of the design, modelled after the one on
redshark.online. On the same day the
owner asked for designs in the style of two pictures and a video (early-2000s phones, chunky pixels, signal rings).
They became Flip (31), Checker Bay (32), Signal Pond (33) and a pixel look in Lagoon Current (Y, or `?pixel` in the
address). All their characters are our own. Only Checker Bay is still in the folder; the
last commit with the others is `af3bb50`. The start page shows its screens:
`python3 -m http.server 4625 --directory design/panthalassa`. How the look is drawn is in ADR 0025.

| Stage | What | Status |
|---|---|---|
| R1 | The name in code, texts and packages | Done 2026-12-23 |
| R2 | The Checker Bay prototype, then designs for the screens it lacks | Done 2026-12-24, with the owner's changes; the owner said to build it |
| R3 | The drawing toolkit: the scene, palette, font, shapes | Done 2026-12-24 for Home: `src/scene/` (ADR 0025) and `src/ui/bay.rs`; the scene's other parts come with their screens |
| R4 | Home, the Systems scroll and the Details Page | Done 2026-12-24; the owner tried the app: "It feels right" |
| R5 | Every other screen | Done 2026-12-24, tried by the owner with R4 |
| R6 | Opening, Play and page transitions; Reduced motion; speed | In the app; not yet measured on a weak graphics chip |
| R7 | Icon, README, docs, screenshots, full checks | Done 2026-12-24 |
| R8 | The cut-over: GitHub, the release, the owner's computer | Done 2026-12-24 with 0.4.0-beta.1, on the owner's word "Start the move" |

## Owner's decisions

- **To confirm with the prototype, because it differs from the requirements:** Home shows one Shelf at a time
  (FR-HOME-7 says two); Systems show their names in the app's lettering, not their official logos; a System
  opens as a row of covers with the grid on X; the grid has 6 Games per row by default (now 8), because the
  shark stands beside it; Settings gets "Day and evening" under Display.
- **GitHub:** the repository becomes `motitschka/Panthalassa`, the history is rewritten and force-pushed,
  and the old betas are deleted.
- **The owner's computer:** the first start moves settings and data to the new folders after a backup.
  The project folder gets the new name as the very last step.

## R1: the name

1. Replace the name in code, UI text, docs, packaging and scripts, and rename the files that carry it.
2. The GitHub address, the project folder's path and everything inside `swigino/` changed only with R8, because
   they had to work before the cut-over.
3. **Moving the player's folders.** When `~/.config/panthalassa` and `~/.local/share/panthalassa` don't
   exist and the old folders do, the first start copies the Config, the secrets and the library database
   to a backup folder, then moves both folders. If anything fails, nothing is moved and the app says why.
   It never runs with `--config` or `--data-dir`, and tests use temp dirs only. Until R8, start a build
   of this branch only with both options, or it moves the owner's real library. This code is the one
   place that still names the old folders.

**Finished when** all checks pass, and a search for the old name finds only `src/moved.rs` (item 3).

## R2: the missing screens

Done as a prototype: the prototype had Home, Systems, Details and Play, and now also has
the cover grid (Console Page, "See all", Search), Settings, the Options Menu and dialogs, the Pause Menu
over a Game, Setup, the artwork picker, the controller test, the empty library and the notices (missing
emulator, Core download, not playable yet). Still without a design: the speedrun screens of 1.1 and the
message for a failed download, which uses the same dialog. **The owner sees these before R5.**

## R3 to R5: the toolkit and the screens

**The scene (R3's first part) is in `src/scene/`:** `cargo run --release --example checker_bay` shows it by itself, with the
prototype's sample covers. It has Home's island, shark, handheld and covers by day and in the evening, and every move
between Games and Shelves. It has the Systems' ring of islets and the shark's seat of the Details Page too.

**Home is in the app.** `scripts/sample-library.py target/scratch/sample target/release/panthalassa` makes a library of
invented Games to try it with, and prints how to start it. What differs from the prototype: the keys for Search and
Settings show under their buttons, a Shelf ends with its See all card as before, and going past an end with a press goes
round.

**Systems is in the app,** both the Carousel and a System's Games as a row (`src/screens/carousel.rs`, `console_page.rs`).
They and Home share one scene (`src/screens/behind.rs`), so the shark goes from one to the other. The grid behind X alone
sorts, and has the command that installs a missing emulator. What differs from
the prototype: a System without Games has a pale thing on its islet, and a missing emulator shows on yellow.

**The Details Page is in the app** (`src/screens/details.rs`). From Home and from a System's row of Games the shark leaps
to its seat in their scene; from the grid and Search it leaps from beside them. What
differs from the prototype: the shark jumps first and in front of the handheld, instead of through it; an islet that
would hide its legs goes under water; the fliers make way for the title; the facts
stand on a panel, or the lava behind them would make them hard to read; the page also has the date added,
the Favorite star and the Game's file, as before.

**Every other screen is in the app,** and the dark look is gone from the code. Lists, grids and typing lie at the left while
the shark stands at the right, and its handheld shows what is chosen: a cover, or a picture for a setting (`src/ui/desk.rs`,
`src/ui/lcd.rs`). The Options Menu and the artwork picker are a panel at the right, dialogs stand in the middle, and over a
running Game the shark sleeps beside the paused picture. What differs from the prototype: About has no "Run Setup again",
which would be a new feature, and Setup keeps the clock.

**Wide pictures are gone** (decided by the owner on 2026-12-24): Artwork is a Game's cover and nothing else. Wide pictures
an older version cached stay in `artwork/hero/`, unread, and a library that names them still opens.

**The official System logos are gone** (the owner's word, 2026-12-24): the Systems show their names in the app's lettering.

What holds for all of them:

- Everything is drawn from Rust: the menus on SDL3's renderer, the scene with OpenGL beside it (ADR 0025).
- The font is built into the app with its licence. Characters it lacks fall back to the system's font, so
  every Display Title stays readable.
- Behaviour stays as it is; only the look changes. Lists, grids and Settings stay calm and readable, with at
  least 4.5:1 contrast. Anything over a running Game is readable on any picture.
- `target/scratch/woodblock-leftovers/toolkit.patch` has an unreviewed start on built-in fonts and polygon
  drawing from the Woodblock attempt.

## R6: motion

**The opening is in the app** (`src/scene/opening.rs`, the name's letters in `src/wordmark.rs`). It takes 3.8 seconds
(decided on 2026-12-24), so that the credit the owner asked for, "by redshark" and "github.com/motitschka" under the
name, can be read. Home can be used after 3.3 seconds, and any key, button or click skips to it. It plays when the app
starts with a Config, not after First-run Setup, with Reduced motion or without OpenGL. What differs from the
prototype: the name's fins rise a little later, or one would be in front of the shark's face as it falls.

**Starting a Game is in the app** (`src/screens/starting.rs`). The shark throws the handheld at the player, its cover
fills the window after 1 second and falls apart into pixels, and after 1.6 seconds the Core loads under "Starting" and
the Game's name. The pixels then open onto the Game in 0.4 seconds. The prototype takes 2.7 seconds for all of it.
Back stops it and the handheld flies back; any other press loads the Core at once. Loading a Core holds up the window
as before, so nothing moves on that picture. Without OpenGL and with Reduced motion only that picture shows.

**Pausing is in the app** (`Fold` in `src/screens/behind.rs`). The Game's picture shrinks onto the handheld in 0.42
seconds, and the way back is the same in reverse. The Game and its sound go on once the picture is back. After Load
state and Restart the new picture comes back, not the old one.

Reduced motion shows still pictures. Input is
never blocked by an animation. Screens still draw nothing while the window is hidden or a Game runs.

**The shark flies** when the Systems go by fast (asked for by the owner on 2026-12-24). Each repeat of a held key used to
start the jump over while the camera cut across the ring. Now a second step before he has landed makes him glide along
the ring with the camera beside him, and he lands on the System the player stops at (`Flight` in `src/scene/mod.rs`).

**There is a Minimal design** (asked for by the owner on 2026-12-24): Settings → Display → Design (FR-UI-13). It has no
shark, no islands and no opening, only flat covers and Systems on a plain background (`src/screens/flat.rs`). The menus
look the same where OpenGL is missing.

## R7: finishing

**The README and the documents follow the new look** (2026-12-24). `scripts/readme-pictures.sh` takes the README's
pictures from the app with invented Games. The designs that weren't picked, the old mockups with their script and
the System logos are deleted; the last commit that has them is `af3bb50`. The mockups 11 to 16 stay, as the only design for
the speedrun screens. **The app icon is done** (2026-12-24):
the red fin that is every A in the logo, as the owner wants it. A portrait of the shark came before it (`3593900`). **The full checks passed** (2026-12-24, on
`28b4e06`): the smoke screenshots, the real-Core tests except the two that need a PS2 BIOS, and `scripts/release/all.sh`.

## R8: the cut-over

One sitting, after the owner has tried the app and said yes. It can't be undone on GitHub.

1. Merge into `main`. The history of `v1.1`, `m12-wiiu`, `m14-switch-updates` and `switch-stop-hang` is rewritten with
   the rest (step 2), but the new look is merged into them only after the beta: on 2026-12-24, that gave 34, 29, 10 and 0
   conflicts, before the name changed there too. Their new screens (Speedrun Page, Splits editor, Wii U screens) get the new look then.
2. Back up the repository, rewrite the history on every branch and tag, check it, rename the repository
   on GitHub and force-push. Take the name out of issues, comments and release titles.
3. Rebuild the Switch Core as `swigino-3` under the new address, pin it, and test it.
4. Publish the first Panthalassa beta, with the README's pictures in the store entry too (`<screenshots>` in the
   metainfo file needs their final address). Only then delete the two old betas and `swigino-2`: installed
   copies download the Switch Core from there.
5. Install it on the owner's computer, check that the library moved, then rename the project folder.

**Done on 2026-12-24.** The copy of everything from before is in `/home/matei/Panthalassa-backup-2026-12-24` on the owner's
computer. The first start moved the owner's library over: all 38 Games with their Playtime, Favorites and settings.

What stays behind: GitHub keeps the old commits of merged pull requests and the edit history of issues,
and the suyu report doesn't name the app at all.
