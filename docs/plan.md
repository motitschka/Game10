# Panthalassa: the plan

One order for everything still planned, from 2026-12-22 on. The details of each milestone stay in
[milestones.md](milestones.md) and [core-milestones.md](core-milestones.md); this file says what comes
when, who does it, and when a step is finished. Work goes from top to bottom, one step at a time. A
step's Status changes in the commit that finishes it.

| Step | What | Who | Status |
|---|---|---|---|
| 1 | M9: Switch Restart and Delete save data | Claude, then the owner merges | Done, in `main` since 2026-12-22 |
| 2 | B3: automatic checks, release script, app metadata, then **0.3.0-beta.1** | Claude, the owner approves the release | Done; 0.3.0-beta.1 published 2026-12-22, 0.3.0-beta.2 with crash fixes 2026-12-23 |
| 3 | Bug clean-up before 1.0 | Claude | Done, except that #42 needs the owner's replay |
| 4 | B2: the 65 manual checks | The owner; Claude fixes what fails | Not started |
| 5 | **1.0.0-rc.1**, then **1.0.0** | Claude, the owner approves each release | Not started |
| 6 | **1.1**: M7 Speedrun timer, and the issues deferred past 1.0 | Claude | Built 2026-12-23, joined on `v1.1`; into `main` only after 1.0 |
| 7 | **1.2**: M10 PS3, and Switch Game updates (M14, proposed) | Claude, needs the owner's PS3 firmware file | M14 built on `m14-switch-updates`, into `main` only after 1.0; M10 not started |
| 8 | **1.3**: M12 Wii U | Claude | Built and reviewed 2026-12-23 on `m12-wiiu`; into `main` only after 1.0 |
| 9 | M11 PS4 | Waits for decision A below | Blocked |

Steps 3 and 4 overlap: the owner can start checking as soon as 0.3.0-beta.1 is out. Everything from
step 6 on waits for 1.0, so that nothing new goes into `main` while it is being checked.

## Step 1: finish M9

1. S1: finish and run the stronger Restart tests that are in the working tree, then commit them.
2. S2: merge `m9-s2-app-id` (it reads a Game's application ID), and make Delete save data in the
   Options Menu remove only that Game's folders. Never follow a symlink while deleting.
3. S3: FR-NEW-5, ADR 0019 and the manual checks.

**Finished when** M9's "Done when" holds and the owner has merged it into `main`. Its check with a
real Game and the owner's own keys happens in step 4, sitting 5.

## Step 2: releases work again (B3), then 0.3.0-beta.1

GitHub had no Panthalassa release, only the Switch Core, so this came before the manual checks.

1. GitHub Actions run the tests, clippy and fmt on every push and pull request, with a badge in the
   README. The real-Core tests stay local, because they need `.testdata/`.
2. One script runs the existing `scripts/release/` checks for every distribution and the flake.
3. The `.desktop` file and AppStream metadata go into the repository and every package. Today the
   README has people write the `.desktop` file by hand.
4. An AUR package that installs and starts in a clean Arch container.
5. Switch Core releases stop counting as the "Latest" release, and the README's badge shows only
   Panthalassa's own versions.
6. [progress.md](progress.md) is brought up to date (it still describes the time before M9 and M13).
7. Release 0.3.0-beta.1: Switch inside Panthalassa, the new Home and grids, and M9.

**Finished when** B3's "Done when" holds and the beta can be downloaded from the Releases page.

## Step 3: bug clean-up

1. Issue #42, DS Games that froze: find where the Core looks for the DS BIOS and firmware, show those
   files as optional in Settings → BIOS, and test whether the freeze still happens with them.
2. Go through "Known issues" in [progress.md](progress.md). What is already fixed leaves the list;
   everything else gets fixed or its own issue marked "deferred past 1.0", as B1 asked.

**Finished when** no open bug lacks a fix or that label.

## Step 4: the manual checks (B2)

[manual-checks.md](manual-checks.md) in five sittings, so each needs one setup. The owner notes what
fails, Claude opens the issue and fixes it, and only that check is repeated.

| Sitting | Sections | Checks | Needs |
|---|---|---|---|
| 1 Fresh start | 1, and the two downloads in 10 | 3 | A new user account on the computer |
| 2 Controls and window | 5, 6, 9 | 11 | Controllers of each button style, a keyboard |
| 3 Home and artwork | 4, 11 | 17 | The SteamGridDB key |
| 4 Real Games | 2, 7, 8, 12 | 22 | Real Games, PS1 and PS2 BIOS, two controllers |
| 5 Switch and external emulators | 3, the rest of 10 | 12 | `prod.keys` and a Switch Game; RPCS3 and shadPS4 with a Game each, and Cemu too, as `main` starts Wii U Games in it until M12 is merged |

Claude tries two of sitting 5's checks first: building the Core on a fresh checkout, and loading the
published Core on Fedora or Ubuntu, in a container.

The 15 open user stories close as their checks pass: #3, #16, #17, #20, #21, #22, #26, #29, #30, #32,
#33, #34, #36, #38 and #39.

**Finished when** every box is ticked and those stories are closed.

## Step 5: 1.0

1.0.0-rc.1 with the release script and the AUR package. If nothing new turns up while the owner uses
it, the same code becomes 1.0.0.

## Step 6: 1.1, the speedrun timer (M7)

M7 as written in [milestones.md](milestones.md#m7--speedrun-timer-11), in this order: `.lss` files and
the Speedrun Page, the timer and its controls, the Timer Window, Embedded Runs, External Runs. The
small issues deferred past 1.0 go into the same release: #53, #54, #55, #56 and #57.

## Step 7: 1.2, PS3 (M10) and Switch Game updates

- **M10** as written. Its first stage needs the owner's `PS3UPDAT.PUP`, which is free on PlayStation's
  website. If it isn't there when step 6 ends, step 8 goes first.
- **M14, proposed:** Switch update files stop showing up as Games of their own, and Panthalassa starts a
  Game with its newest update. The Core already accepts one update path, so this can be done in Rust.
  DLC can't: the Core doesn't take it, and adding that would be C++ (ADR 0023).

## Step 8: 1.3, Wii U (M12)

M12 is built on `m12-wiiu`: Wii U Games play inside Panthalassa on the Cemu Core (ADR 0024), so far tried
with homebrew only. After 1.0, two things are left: the owner's checks with a real Game
([manual-checks.md](manual-checks.md), section 13 and the two Wii U checks in section 7), and the merge
into `main`.

## Step 9: PS4 (M11)

M11 can't start as written: its plan is new C++ code inside shadPS4, and Panthalassa is Rust only. Until
decision A, PS4 Games keep starting in shadPS4, as they do today.

## Decisions for the owner

The plan goes on with the default unless the owner says otherwise.

| | Question | Default | Needed by |
|---|---|---|---|
| A | PS4: leave it in shadPS4, wait for someone else's PS4 Core, or allow C++ for this one Core? | Leave it in shadPS4 and close M11 | Step 9 |
| B | Switch Game updates (M14): add them? | Yes, in 1.2 | Step 7 |
| C | Windows version: work on the `windows` and `win-screens` branches stopped on 2026-10-27, and the requirements say Linux only. Pick it up again? | No, leave it parked | After 1.0 |

## What only the owner can bring

| What | For |
|---|---|
| A go-ahead for each merge into `main` and each release | Steps 1, 2, 5 to 8 |
| An AUR account to publish the package | Step 5 |
| PS2 BIOS dump, also in `.testdata/bios/pcsx2/bios/` (missing today, so the PS2 tests are skipped) | Step 4 |
| PS1 BIOS, `prod.keys` and real Games from their own hardware | Step 4 |
| `PS3UPDAT.PUP` | Step 7 |
