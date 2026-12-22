# DS freezes in New Super Mario Bros. and Zelda Phantom Hourglass (#42)

**The cause is still not known.** Nothing here reproduced the freeze: that needs the owner's Games.
Researched 2026-12-22 against melonDS DS
[v1.4.0](https://github.com/JesseTG/melonds-ds/tree/f394adbacb5722ee97c1b37c8064da9a25818310)
(`f394adb`). The installed Core contains the string `1.4.0` and matches the test copy by checksum; it is
dated 2026-11-10, so which build ran on 2026-10-26, the day of the freeze, is not known.

## Proven: BIOS and firmware (from the source)

Paths are under `src/libretro/` in melonDS DS.

| File | Size in bytes | Where it is looked for |
|---|---|---|
| `bios7.bin` | 16384 | `<system>/melonDS DS/`, then `<system>/` (`LoadBios`, `config/console.cpp`) |
| `bios9.bin` | 4096 | the same |
| firmware, any name | 131072, 262144 or 524288 (`FIRMWARE_SIZES`, `config/constants.hpp`) | the path in `melonds_firmware_nds_path`, relative to `<system>/` |

Panthalassa's `<system>` for this Core is `<Games Root>/bios/`. A BIOS of another size is refused with a logged
error. The Core opens the names as written, so case counts.

- `melonds_sysfile_mode` chooses `native` (the default) or `built_in`. `melonds_firmware_nds_path` names
  the firmware and defaults to `/notfound` (`config/definitions/system.hpp`).
- With no firmware loaded, the Core generates one and doesn't try the BIOS files at all (`GetNdsArgs`,
  `isFirmwareGenerated`). So until 486d557 (2026-11-11) made Panthalassa set the firmware option, BIOS files in
  the folder had no effect, and **the freezes happened on FreeBIOS and the built-in firmware**.
- With the firmware but not both BIOS files, the Core keeps the DS's firmware and uses FreeBIOS for both
  processors, although its own comment says "No mixing". Panthalassa avoids that: it sets the option only when
  all three files are there at the right sizes.
- The Core writes the whole firmware back to the player's file when it saves firmware settings
  (`FlushFirmware`, `core/tasks.cpp`), including the user settings it overrode. Hence the README's advice
  to keep a copy.

## Proven: what the issue trackers say

No report was found, in melonDS DS or melonDS, of either Game freezing in play on FreeBIOS. The nearest:

| Report | Why it doesn't settle this |
|---|---|
| [melonds-ds #255](https://github.com/JesseTG/melonds-ds/issues/255) (open): random freezes on Linux in another Game, also on the microphone button | Cause unknown. A commenter saw the whole frontend stuck at 100% CPU; Panthalassa could still quit and save a state |
| [melonds-ds #226](https://github.com/JesseTG/melonds-ds/issues/226) (open): freezes with OpenGL and rewind | Panthalassa has no rewind and doesn't select OpenGL for DS |
| [melonds-ds #81](https://github.com/JesseTG/melonds-ds/issues/81), [#142](https://github.com/JesseTG/melonds-ds/issues/142) (closed): threaded software renderer | Crashes and flicker, only with rewind |
| [melonds-ds #192](https://github.com/JesseTG/melonds-ds/issues/192) (closed): Phantom Hourglass stuck at its first screen | A GameCube file had been picked as the firmware; at boot, not in play |
| [melonDS #2249](https://github.com/melonDS-emu/melonDS/issues/2249) (closed): Phantom Hourglass crashes when the lid closes | A crash of the emulator, reported fixed |
| [melonDS #2720](https://github.com/melonDS-emu/melonDS/pull/2720) (open): FreeBIOS's square root is wrong for large numbers | A real FreeBIOS bug, seen as wrong aiming in another Game, not a freeze |
| [melonDS #2344](https://github.com/melonDS-emu/melonDS/issues/2344) (open): a Game freezes **only with** external BIOS and firmware | So the DS's own files are not always the safer choice |

## Proven: the options Panthalassa pins

- `melonds_jit_enable` has been `disabled` since b711c56 (2026-10-20), before the freezes, so the JIT
  freezes in melonDS's tracker don't apply if that build was the one played.
- `melonds_threaded_renderer` and `melonds_render_mode` are left at the Core's defaults (`enabled`,
  `software`). The Core has no audio sync option.
- `melonds_mic_input` = `blow` came later, in 9ee11db (2026-11-02); the freezes happened without it.

None of these is a documented cause of these freezes, so no pinned option was changed.

## Guesses, most useful to test first

1. **The DS's lid was closed by accident.** Proven parts: holding L2 and pressing Y closes the emulated lid
   (`input/joypad.cpp`), Panthalassa passes L2 on, and save states don't keep the lid (`NDS::DoSavestate` has
   "TODO: save KeyInput????"). A Game that sleeps with the lid closed would look stopped, would still be
   asleep after resuming, and would be fine from power-on, as #42 describes. Not proven: that L2+Y was
   pressed, or that these two Games look "frozen" rather than blank. Test: press L2+Y once or twice on a
   frozen Game; opening the lid raises the wake-up interrupt. The combination has to stay, because Phantom
   Hourglass has a puzzle that needs the lid
   ([melonDS #69](https://github.com/melonDS-emu/melonDS/issues/69)).
2. **FreeBIOS or the built-in firmware.** They were in use, and FreeBIOS has known bugs, but no report ties
   them to these Games. Test: replay both with the DS's own files.
3. **An emulation bug since fixed or still open,** such as the hang (already fixed in v1.4.0's melonDS) of
   [melonDS #2710](https://github.com/melonDS-emu/melonDS/pull/2710). Test: replay on the current Core.
