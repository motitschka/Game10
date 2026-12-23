# ADR 0025: The Woodblock look

Status: accepted (2026-12-23)

The owner chose the Woodblock design from 20 prototypes in `design/panthalassa/`. The app looks like a
Japanese woodblock print: Games are the sails of boats, the focused one rides the great wave, the
Systems are scenes on a paper scroll, and a Game's details hang as a print.

- One light theme on paper. It replaces the dark theme (FR-UI-4).
- Home shows one Shelf at a time. It replaces the two-Shelves rule (FR-HOME-7).
- Systems are named in the design's lettering. The official logos are no longer shown (FR-CAR-2, FR-CAR-3).
- The font is built into the app (Kaisei Tokumin, SIL Open Font License) instead of found on the system.
- Everything is flat shapes drawn from Rust with SDL3's renderer: no shader and no new graphics library.

**Consequences:** fewer Games are visible on Home at once, so "See all" and Search matter more. The app
no longer depends on Adwaita Sans, only on a fallback font for characters Kaisei Tokumin lacks. A bright
screen in a dark room is brighter than before.
