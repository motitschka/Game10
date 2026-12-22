//! Which files in `switch/` are updates or add-ons (DLC) rather than Games, and which Game an
//! update belongs to (M14).
//!
//! With the player's `prod.keys` a file's content headers say what it is. Without them nothing in
//! it can be read, and only the IDs in brackets in its name are left. A file is left out of the
//! library only when it is an update or an add-on for sure, and an update only while its Game is
//! there; its row stays in the database, as for a Game that is gone from its folder.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use super::FoundGame;
use crate::cores;
use crate::session::switch_saves::{self, Contents, Keys};

/// The `keys` of a file judged by its name.
const BY_NAME: &str = "";
/// The `keys` of a file that couldn't be read, which no real keys have, so the next scan tries again.
const UNREAD: &str = "unread";

/// One `.nsp` or `.xci` in `switch/`, and what it was found to hold. That stands as long as its
/// size, its time and the keys stay the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchFile {
    pub rel_path: String,
    pub size: i64,
    /// Nanoseconds since the Unix epoch.
    pub modified: i64,
    /// Which `prod.keys` it was read with: that file's size and time, never a key.
    pub keys: String,
    pub contents: Contents,
}

/// Every `.nsp` and `.xci` the last scan of `switch/` found, sorted by `rel_path`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SwitchFiles(pub Vec<SwitchFile>);

impl SwitchFiles {
    /// Looks at the Switch files among `games`, reading only those that are new or changed since
    /// `self` was made, and takes the updates and add-ons out of `games`.
    pub fn sort_out(&mut self, root: &Path, games: &mut Vec<FoundGame>) {
        let prod_keys = cores::SWITCH_KEYS.dir(root).join("prod.keys");
        let keys = Keys::read(&prod_keys).ok();
        let stamp = match (&keys, size_and_time(&prod_keys)) {
            (Some(_), Some((size, time))) => format!("{size}-{time}"),
            _ => BY_NAME.to_owned(),
        };
        let files = games.iter().filter_map(|game| {
            let path = root.join(&game.rel_path);
            let extension = path.extension()?.to_str()?.to_ascii_lowercase();
            if !matches!(extension.as_str(), "nsp" | "xci") {
                return None;
            }
            let (size, modified) = size_and_time(&path)?;
            let known = self
                .0
                .binary_search_by(|f| f.rel_path.as_str().cmp(&game.rel_path));
            if let Ok(i) = known
                && let file = &self.0[i]
                && (file.size, file.modified, &file.keys) == (size, modified, &stamp)
            {
                return Some(file.clone());
            }
            let (contents, keys) = match &keys {
                None => (by_name(&game.rel_path), stamp.clone()),
                Some(keys) => match switch_saves::contents(&path, keys) {
                    Ok(contents) => (contents, stamp.clone()),
                    Err(e) => {
                        eprintln!("panthalassa: can't tell what this Switch file holds: {e}");
                        (Contents::Game(None), UNREAD.to_owned())
                    }
                },
            };
            Some(SwitchFile {
                rel_path: game.rel_path.clone(),
                size,
                modified,
                keys,
                contents,
            })
        });
        let mut files: Vec<SwitchFile> = files.collect();
        files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        self.0 = files;
        games.retain(|game| match self.contents(&game.rel_path) {
            Some(Contents::Update(id)) => !self.0.iter().any(|f| f.contents == Contents::Game(Some(id))),
            Some(Contents::AddOn) => false,
            Some(Contents::Game(_)) | None => true,
        });
    }

    /// The newest update of the Game at `rel_path`: the one with the highest `[v…]` in its name, and
    /// among those without one or with the same, the last changed.
    pub fn newest_update(&self, rel_path: &str) -> Option<&str> {
        let Some(Contents::Game(Some(id))) = self.contents(rel_path) else {
            return None;
        };
        let updates = self.0.iter().filter(|f| f.contents == Contents::Update(id));
        let newest = updates.max_by_key(|f| (version(&f.rel_path), f.modified))?;
        Some(&newest.rel_path)
    }

    /// Whether `rel_path` is an update. One that is still in the library has no Game to go with.
    pub fn is_update(&self, rel_path: &str) -> bool {
        matches!(self.contents(rel_path), Some(Contents::Update(_)))
    }

    fn contents(&self, rel_path: &str) -> Option<Contents> {
        let i = self
            .0
            .binary_search_by(|f| f.rel_path.as_str().cmp(rel_path))
            .ok()?;
        Some(self.0[i].contents)
    }
}

fn size_and_time(path: &Path) -> Option<(i64, i64)> {
    let meta = fs::metadata(path).ok()?;
    let time = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Some((meta.len() as i64, time.as_nanos() as i64))
}

/// The texts in brackets in a file's name.
fn brackets(rel_path: &str) -> impl Iterator<Item = &str> {
    let name = rel_path.rsplit('/').next().unwrap_or_default();
    name.split('[')
        .skip(1)
        .filter_map(|rest| Some(rest.split_once(']')?.0))
}

/// What a file's name says it holds: an update when the one application or update ID in brackets
/// ends in 800, a Game with that ID when it ends in 000, else a Game without one.
fn by_name(rel_path: &str) -> Contents {
    let mut ids = brackets(rel_path)
        .filter(|text| text.len() == 16 && text.starts_with("01"))
        .filter_map(|text| u64::from_str_radix(text, 16).ok());
    match (ids.next(), ids.next()) {
        (Some(id), None) if id & 0x1FFF == 0x800 => Contents::Update(id & !0x800),
        (Some(id), None) if id & 0x1FFF == 0 => Contents::Game(Some(id)),
        _ => Contents::Game(None),
    }
}

/// The `[v131072]` in a file's name.
fn version(rel_path: &str) -> Option<u32> {
    brackets(rel_path).find_map(|text| text.strip_prefix(['v', 'V'])?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::db::{Library, SortOrder};
    use crate::library::scan::scan_system;
    use crate::session::switch_saves::tests::{add_on_nsp, good_keys, nsp};
    use crate::systems;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    const ID: u64 = 0x0100_ABCD_0001_0000;
    const UPDATE: u64 = ID | 0x800;

    struct World {
        root: tempfile::TempDir,
        library: Library,
    }

    impl World {
        fn new(keys: bool) -> World {
            let world = World {
                root: tempfile::tempdir().unwrap(),
                library: Library::open_in_memory().unwrap(),
            };
            fs::create_dir_all(world.root.path().join("switch")).unwrap();
            if keys {
                world.add_keys();
            }
            world
        }

        fn add_keys(&self) {
            let dir = cores::SWITCH_KEYS.dir(self.root.path());
            fs::create_dir_all(&dir).unwrap();
            good_keys(&dir);
        }

        /// Writes a file changed `age` seconds after a fixed time.
        fn file(&self, name: &str, bytes: &[u8], age: u64) -> PathBuf {
            let path = self.root.path().join("switch").join(name);
            fs::write(&path, bytes).unwrap();
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + age);
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(time).unwrap();
            path
        }

        /// Scans as a start does, from what the library kept, and gives the names the player sees.
        fn scan(&mut self) -> Vec<String> {
            let system = systems::by_id("switch").unwrap();
            let mut games = scan_system(self.root.path(), system);
            let mut files = self.library.switch_files().unwrap();
            files.sort_out(self.root.path(), &mut games);
            self.library.sync_system("switch", &games, 0).unwrap();
            self.library.set_switch_files(&files).unwrap();
            assert!(!self.library.set_switch_files(&files).unwrap(), "kept as it is");
            let rows = self.library.system_games("switch", SortOrder::AZ).unwrap();
            let name = |path: String| path.strip_prefix("switch/").unwrap().to_owned();
            let mut names: Vec<_> = rows.into_iter().map(|r| name(r.rel_path)).collect();
            names.sort();
            names
        }

        fn update_of(&self, name: &str) -> Option<String> {
            let files = self.library.switch_files().unwrap();
            files.newest_update(&format!("switch/{name}")).map(str::to_owned)
        }
    }

    #[test]
    fn with_keys_the_headers_say_which_files_are_updates_and_add_ons() {
        let mut w = World::new(true);
        w.file("Game.nsp", &nsp(ID), 0);
        w.file("Patch.nsp", &nsp(UPDATE), 0);
        w.file("Extra.nsp", &add_on_nsp(ID | 0x1001), 0);
        // Named like an update, but a Game.
        w.file(
            "Other [0100ABCD00020800][v65536].nsp",
            &nsp(0x0100_ABCD_0002_0000),
            0,
        );
        w.file("Broken [0100ABCD00010800].nsp", b"x", 0);
        w.file("Homebrew [0100ABCD00010800].nro", b"x", 0);
        assert_eq!(
            w.scan(),
            [
                "Broken [0100ABCD00010800].nsp",
                "Game.nsp",
                "Homebrew [0100ABCD00010800].nro",
                "Other [0100ABCD00020800][v65536].nsp"
            ]
        );
        assert_eq!(w.update_of("Game.nsp").as_deref(), Some("switch/Patch.nsp"));
        assert_eq!(w.update_of("Other [0100ABCD00020800][v65536].nsp"), None);
        assert_eq!(w.update_of("Homebrew [0100ABCD00010800].nro"), None);
    }

    #[test]
    fn without_keys_only_an_id_ending_in_800_in_brackets_makes_an_update() {
        let mut w = World::new(false);
        w.file("Game [0100ABCD00010000][v0].nsp", b"", 0);
        w.file("Game [0100ABCD00010800][v65536].nsp", b"", 0);
        for name in [
            "A 0100ABCD00010800.nsp",
            "B [800].nsp",
            "C [0100ABCD00011001].nsp",
        ] {
            w.file(name, b"", 0);
        }
        w.file("D [0100ABCD00010000][0100ABCD00010800].nsp", b"", 0);
        assert_eq!(
            w.scan(),
            [
                "A 0100ABCD00010800.nsp",
                "B [800].nsp",
                "C [0100ABCD00011001].nsp",
                "D [0100ABCD00010000][0100ABCD00010800].nsp",
                "Game [0100ABCD00010000][v0].nsp"
            ]
        );
        assert_eq!(
            w.update_of("Game [0100ABCD00010000][v0].nsp").as_deref(),
            Some("switch/Game [0100ABCD00010800][v65536].nsp")
        );
    }

    #[test]
    fn the_newest_update_is_the_highest_version_else_the_last_changed() {
        let mut w = World::new(true);
        w.file("Game.xci.nsp", &nsp(ID), 0);
        w.file("U old.nsp", &nsp(UPDATE), 10);
        w.file("U new.nsp", &nsp(UPDATE), 20);
        w.scan();
        assert_eq!(w.update_of("Game.xci.nsp").as_deref(), Some("switch/U new.nsp"));
        w.file("U [v65536].nsp", &nsp(UPDATE), 5);
        w.file("U [v131072].nsp", &nsp(UPDATE), 1);
        assert_eq!(w.scan(), ["Game.xci.nsp"]);
        assert_eq!(
            w.update_of("Game.xci.nsp").as_deref(),
            Some("switch/U [v131072].nsp")
        );
    }

    #[test]
    fn an_update_stays_in_the_library_while_its_game_is_missing() {
        let mut w = World::new(true);
        w.file("Patch.nsp", &nsp(UPDATE), 0);
        assert_eq!(w.scan(), ["Patch.nsp"]);
        assert!(w.library.switch_files().unwrap().is_update("switch/Patch.nsp"));
        let game = w.file("Game.nsp", &nsp(ID), 0);
        assert_eq!(w.scan(), ["Game.nsp"]);
        fs::remove_file(game).unwrap();
        assert_eq!(w.scan(), ["Patch.nsp"]);
    }

    #[test]
    fn a_file_is_read_again_only_once_it_or_the_keys_changed() {
        let mut w = World::new(false);
        w.file("Game.nsp", &nsp(ID), 0);
        w.file("Patch.nsp", &nsp(UPDATE), 0);
        assert_eq!(w.scan(), ["Game.nsp", "Patch.nsp"], "nothing to tell them by");
        w.add_keys();
        assert_eq!(w.scan(), ["Game.nsp"], "the new keys count at the next scan");
        // The same size and time: what the library knows stands, so the file wasn't read.
        w.file("Patch.nsp", &nsp(ID), 0);
        assert_eq!(w.scan(), ["Game.nsp"]);
        w.file("Patch.nsp", &nsp(ID), 1);
        assert_eq!(w.scan(), ["Game.nsp", "Patch.nsp"]);
    }

    #[test]
    fn a_file_wrongly_left_out_comes_back_with_its_row() {
        let mut w = World::new(false);
        let named = "Hack [0100ABCD00010800].nsp";
        w.file(named, &nsp(0x0100_ABCD_0002_0000), 0);
        assert_eq!(w.scan(), [named]);
        let row = w.library.system_games("switch", SortOrder::AZ).unwrap().remove(0);
        w.library.set_favorite(row.id, true, 7).unwrap();
        w.library.record_play(row.id, 9, 60).unwrap();
        w.file("Game [0100ABCD00010000].nsp", &nsp(ID), 0);
        assert_eq!(w.scan(), ["Game [0100ABCD00010000].nsp"], "its name says update");
        w.add_keys();
        assert_eq!(w.scan(), ["Game [0100ABCD00010000].nsp", named]);
        let back = w.library.game(row.id).unwrap().expect("the same row");
        assert!(back.favorite);
        assert_eq!((back.playtime_secs, back.last_played), (60, Some(9)));
    }
}
