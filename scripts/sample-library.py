#!/usr/bin/env python3
"""Makes a library of invented Games to try the menus with, apart from your own.

    scripts/sample-library.py <folder> <panthalassa binary>

The Games are empty files, with the covers of examples/checker_bay. Then start the app with
`--config <folder>/config.toml --data-dir <folder>/data`. Runs again on the same folder.
"""
import json, os, shutil, sqlite3, subprocess, sys, time

# Cover, Display Title, file, minutes played, days since.
GAMES = [
    ("comet", "Comet Courier", "snes/{}.sfc", 860, 0),
    ("hollow", "Hollow Peak", "switch/{}.nsp", 1865, 1),
    ("lantern", "Iron Lantern", "ps2/{}.iso", 1361, 4),
    ("owl", "Owl Post", "wii/{}.wbfs", 372, 5),
    ("moss", "Moss Knight", "gba/{}.gba", 573, 7),
    ("tram", "Last Tram Home", "switch/{}.nsp", 228, 10),
    ("harrier", "Neon Harrier", "ps1/{}.chd", 662, 12),
    ("orchard", "The Clockwork Orchard", "gc/{}.iso", 1046, 15),
    ("dragon", "Paper Dragon", "3ds/{}.3ds", 359, 18),
    ("dune", "Dune Runner 88", "nes/{}.nes", 137, 22),
    ("golem", "Tiny Golem", "n64/{}.z64", 1190, 26),
    ("starling", "Starling Academy", "nds/{}.nds", 1568, 29),
    ("velvet", "Velvet Circuit", "ps1/{}.chd", 464, 33),
    ("baron", "Bubble Baron", "gb/{}.gb", 96, 36),
    ("mirror", "Mirror Duel", "psp/{}.iso", 261, 43),
    ("meridian", "Red Meridian", "ps3/{}/PS3_GAME/", 777, 51),
    (None, "The Long Way Round to Captain Barnacle's Lighthouse", "gbc/{}.gbc", 0, None),
]
FAVORITES = ["Hollow Peak", "Tiny Golem", "Comet Courier", "Starling Academy", "The Clockwork Orchard"]

root, binary = map(os.path.abspath, sys.argv[1:3])
covers = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../examples/checker_bay/covers")
art = f"{root}/data/artwork/cover"
os.makedirs(art, exist_ok=True)
for _, title, path, _, _ in GAMES:
    path = f"{root}/games/{path.format(title)}"
    os.makedirs(os.path.dirname(path), exist_ok=True)
    if not path.endswith("/"):
        open(path, "a").close()
with open(f"{root}/config.toml", "w") as f:
    f.write(f"games_root = {json.dumps(root + '/games')}\n")

# A headless start creates the library and finds the Games.
args = ["--config", f"{root}/config.toml", "--data-dir", f"{root}/data"]
subprocess.run([binary, "--screenshot", f"{root}/first.bmp", *args], check=True)
os.remove(f"{root}/first.bmp")

now = int(time.time())
with sqlite3.connect(f"{root}/data/library.db") as db:
    for i, (cover, title, _, minutes, days) in enumerate(GAMES):
        found = {"title": title, "game": None, "cover": "no_artwork", "hero": "no_artwork", "dated": True}
        if cover:
            shutil.copy(f"{covers}/{cover}.jpg", f"{art}/{i + 1}.jpg")
            found["cover"] = {"file": {"id": i + 1, "url": f"https://cdn2.steamgriddb.com/{i + 1}.jpg", "chosen": True}}
        played = None if days is None else now - days * 86400
        favorite = now + FAVORITES.index(title) if title in FAVORITES else None
        changed = db.execute(
            "UPDATE games SET artwork = ?, playtime_secs = ?, last_played = ?, favorited_at = ?, date_added = ? WHERE title = ?",
            (json.dumps(found), minutes * 60, played, favorite, now - i * 3600, title),
        ).rowcount
        if changed != 1:
            sys.exit(f"{title}: {changed} Games in the library")
print("panthalassa", *args)
