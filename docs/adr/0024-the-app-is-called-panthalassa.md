# ADR 0024: The app is called Panthalassa

Status: accepted (2026-12-23)

The first names were placeholders. The owner chose **Panthalassa**, the ocean that surrounded the
supercontinent Pangaea: one sea around every System. No app, AUR package or crate had the name on that day.

- The name is written "Panthalassa" in text and `panthalassa` in paths, the binary and packages.
- A player's settings and data move to the new folders on the first start, after a backup.
- The repository is renamed and its history rewritten, at the owner's request (see `docs/rebrand.md`, R8).

**Consequences:** every clone of the repository has to be made again. Links to the old repository are
forwarded by GitHub for as long as no new repository takes its name. The code that moves the folders is the
only place that still knows the old name.
