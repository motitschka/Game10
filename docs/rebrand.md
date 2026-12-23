# Panthalassa: the new name and the Woodblock look

The owner renamed the app from its placeholder name to **Panthalassa** and picked the **Woodblock**
design on 2026-12-23. This file is the plan for both. It comes before step 4 of [plan.md](plan.md) (the
manual checks), so that the owner checks the app that will become 1.0. The decisions are ADR 0024 (the
name) and ADR 0025 (the look). All work happens on `rebrand-panthalassa`.

The visual spec is the prototype `design/panthalassa/05-woodblock.html`: its palette, shapes, timing
and lettering. Open it with `python3 -m http.server 4625 --directory design/panthalassa`.

| Stage | What | Status |
|---|---|---|
| R1 | The name in code, texts and packages | Done 2026-12-23 |
| R2 | Woodblock designs for the screens the prototype lacks | Not started |
| R3 | The drawing toolkit: palette, font, key-lines, waves, paper grain | Not started |
| R4 | Home, the Systems scroll and the Details Page | Not started |
| R5 | Every other screen | Not started |
| R6 | Opening, Play and page transitions; Reduced motion; speed | Not started |
| R7 | Icon, README, docs, screenshots, full checks | Not started |
| R8 | The cut-over: GitHub, the release, the owner's computer | Waits for the owner's go-ahead |

## Owner's decisions

- **Home shows one Shelf at a time**, as in the prototype. This replaces the two-Shelves rule (FR-HOME-7).
- **Systems are named in Woodblock lettering** over 19 printed scenes. The official logos are no longer shown.
- **GitHub:** the repository becomes `motitschka/Panthalassa`, the history is rewritten and force-pushed,
  and the old betas are deleted.
- **The owner's computer:** the first start moves settings and data to the new folders after a backup.
  `~/Panthalassa` becomes `~/Panthalassa` as the very last step.

## R1: the name

1. Replace the name in code, UI text, docs, packaging and scripts, and rename the files that carry it.
2. These keep the old name until R8, because they must work before the cut-over: the GitHub address, the
   path `/home/matei/Panthalassa`, and everything inside `swigino/`.
3. **Moving the player's folders.** When `~/.config/panthalassa` and `~/.local/share/panthalassa` don't
   exist and the old folders do, the first start copies the Config, the secrets and the library database
   to a backup folder, then moves both folders. If anything fails, nothing is moved and the app says why.
   It never runs with `--config` or `--data-dir`, and tests use temp dirs only. Until R8, start a build
   of this branch only with both options, or it moves the owner's real library. This code is the one
   place that still names the old folders.

**Finished when** all checks pass, and a search for the old name finds only item 2 and item 3.

## R2: the missing screens

The prototype has Home, Systems, Details and Play. Before any Rust, the same kind of prototype is made for
the cover grid (Console Page, "See all", Search), Settings, the Options Menu and dialogs, the Pause Menu
over a Game, Setup, the artwork picker, the controller test, the empty library and the notices (missing
emulator, download, errors). **The owner sees these before R5.**

## R3: the toolkit

All in Rust on SDL3's renderer. No shader is needed.

- The Woodblock palette in `ui/theme.rs`. The dark theme goes away (FR-UI-4 changes to one light theme).
- Kaisei Tokumin (SIL Open Font License) built into the app in two weights, with its licence. Characters it
  lacks fall back to the system's sans-serif font, so every Display Title stays readable.
- New shapes in `ui/gfx.rs`: ink key-lines with an offset colour block, filled wave bands, polygons that
  aren't convex, vertical colour fades, rotated covers, and the paper grain as one texture.
- **Finished when** each has a test and a screenshot, and 1920x1080 draws at the screen's full rate.

## R4 and R5: the screens

Behaviour stays as it is; only the look and Home's one-Shelf rule change. What the prototype leaves open:

- Home's "See all" item is a last boat. An empty Shelf is a calm sea with its hint.
- The Systems scroll wraps around. A System without Games is printed paler. A missing Standalone Emulator
  keeps its badge.
- The sea runs calm behind lists and grids, so text always has at least 4.5:1 contrast.
- Anything drawn over a running Game stays readable on any picture.

## R6: motion

The opening takes under 2 seconds and any button skips it. Reduced motion shows still prints. Input is
never blocked by an animation. Screens still draw nothing while the window is hidden or a Game runs.

## R7: finishing

Requirements, `CONTEXT.md`, README and mockups follow the new look; `design/generate_mockups.py` and the old
mockups go, and so do the 19 designs that weren't picked. The smoke screenshots are redone, and the
real-Core tests and the release check run in full.

## R8: the cut-over

One sitting, after the owner has tried the app and said yes. It can't be undone on GitHub.

1. Merge into `main`. Carry the name over to `v1.1`, `m12-wiiu`, `m14-switch-updates` and `switch-stop-hang`.
   Their new screens (Speedrun Page, Splits editor, Wii U screens) get the Woodblock look when each is merged.
2. Back up the repository, rewrite the history on every branch and tag, check it, rename the repository
   on GitHub and force-push. Take the name out of issues, comments and release titles.
3. Rebuild the Switch Core as `swigino-3` under the new address, pin it, and test it.
4. Publish the first Panthalassa beta. Only then delete the two old betas and `swigino-2`: installed
   copies download the Switch Core from there.
5. Install it on the owner's computer, check that the library moved, then rename the project folder.

What stays behind: GitHub keeps the old commits of merged pull requests and the edit history of issues,
and the suyu report doesn't name the app at all.
