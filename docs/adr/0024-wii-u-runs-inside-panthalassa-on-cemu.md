# Wii U runs inside Panthalassa on the Cemu Core

Wii U becomes an Embedded System. It plays inside Panthalassa through Cemu's libretro Core from the libretro
build server (`cemu_libretro`), and Cemu the Standalone Emulator is no longer used. This changes ADR
0001's split for Wii U, takes it out of ADR 0007's Flatpak emulators, and leaves PS3 and PS4 as the only
External Systems. As in ADR 0016 there is no switch back to the Standalone Emulator.

The Core renders in Panthalassa's OpenGL host (OpenGL 4.5 core), so ADR 0003 stands.

## Consequences

- Cemu can't save the emulated Wii U's state: no Save States and no Resume State, as on Switch (ADR 0019).
  Restart game loads the Core again.
- In-game Saves are in `<Games Root>/saves/wiiu/Cemu/mlc01/`. Saves made in Cemu itself aren't taken over.
  Panthalassa moves and deletes nothing of them, and an installed Cemu stays installed.
- Disc images (`.wud`, `.wux`) need the player's own `keys.txt` in `<Games Root>/bios/wiiu/`, checked before
  Play. Cemu's own template, with only its example key, counts as missing.
- Each start loads Cemu from its own copy of the library, and Cemu never frees the emulated console's memory:
  about 310 MB per start stays in use until Panthalassa quits.
