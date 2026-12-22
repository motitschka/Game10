//! Where a Game's Categories are kept, `<Games Root>/splits/<system>/<Game>/` (FR-RUN-3), and
//! reading and writing them.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use super::category::{Category, CategoryError, Run};
use crate::session::saves;
use crate::systems;

/// The largest file read. Years of attempts and an icon for every Split stay well below it.
const MAX_SIZE: u64 = 64 * 1024 * 1024;
/// The longest file name made from a Category's name, in bytes, leaving room for what is added.
const MAX_NAME: usize = 200;

/// A `.lss` file in a Game's folder. One that can't be read is listed too, with why.
#[derive(Debug)]
pub struct Listed {
    pub path: PathBuf,
    pub category: Result<Category, CategoryError>,
}

impl Listed {
    /// What to show for it: the Category's name, or the file's when it has none.
    pub fn name(&self) -> String {
        let name = self
            .category
            .as_ref()
            .map_or("", |category| category.name().trim());
        if name.is_empty() {
            self.path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            name.to_owned()
        }
    }
}

/// The folder with the Categories of the Game at `rel_path` (`<system>/<path>` under the Games
/// Root). Only an extension of the System's is cut off, so a folder Game called `Game v1.2` keeps
/// its name. Two Games that differ only in extension share a folder, as they share saves.
pub fn folder(games_root: &Path, system: &str, rel_path: &Path) -> PathBuf {
    let extensions = systems::by_id(system).map_or(&[][..], |system| system.extensions);
    let extension = rel_path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let known = extension.is_some_and(|extension| extensions.contains(&extension.as_str()));
    let game = rel_path.strip_prefix(system).unwrap_or(rel_path);
    // A file called `...sfc` would leave `..`, another folder.
    let stem = game
        .file_stem()
        .filter(|stem| known && *stem != "." && *stem != "..");
    let game = stem.map_or(game.to_owned(), |stem| game.with_file_name(stem));
    let inside = game.components().filter(|c| matches!(c, Component::Normal(_)));
    games_root
        .join("splits")
        .join(system)
        .join(inside.collect::<PathBuf>())
}

/// The Categories in a Game's `folder`, by name. No folder means none. A link to nothing, say on a
/// drive that isn't there now, is listed as one that can't be read.
pub fn list(folder: &Path) -> io::Result<Vec<Listed>> {
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut listed = Vec::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        let hidden = path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'));
        let lss = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("lss"));
        let file = || match fs::metadata(&path) {
            Ok(meta) => meta.is_file(),
            Err(_) => fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_symlink()),
        };
        if lss && !hidden && file() {
            let category = load(&path);
            listed.push(Listed { path, category });
        }
    }
    listed.sort_by_cached_key(|listed| (listed.name().to_lowercase(), listed.path.clone()));
    Ok(listed)
}

pub fn load(path: &Path) -> Result<Category, CategoryError> {
    let mut data = Vec::new();
    fs::File::open(path)?.take(MAX_SIZE + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_SIZE {
        return Err(CategoryError::TooLarge);
    }
    let source = String::from_utf8(data).map_err(|_| CategoryError::Malformed("not UTF-8".into()))?;
    Category::parse(&source)
}

/// Writes `category` to `path`, as [`write`] does.
pub fn save(path: &Path, category: &Category) -> io::Result<()> {
    write(path, category.to_lss().as_bytes())
}

/// Writes `data` to the Category file at `path`, or to the file it points to when it is a symbolic
/// link, so that neither a crash nor a power cut leaves half a file or an empty one: it holds a
/// Category's whole history. Unlike [`saves::write`], this waits for the disk.
pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    let linked = fs::symlink_metadata(path).is_ok_and(|meta| meta.is_symlink());
    let target = if linked {
        fs::canonicalize(path)?
    } else {
        path.to_path_buf()
    };
    let folder = target.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(folder)?;
    let tmp = saves::tmp_path(&target);
    let mut file = fs::File::create(&tmp)?;
    file.write_all(data)?;
    file.sync_all()?;
    fs::rename(&tmp, &target)?;
    // The new file is in place, so this is no failed write: a Run would be recorded twice. Not
    // every file system can sync a folder.
    if let Err(e) = fs::File::open(folder).and_then(|folder| folder.sync_all()) {
        eprintln!("panthalassa: can't sync {}: {e}", folder.display());
    }
    Ok(())
}

/// Makes a new Category in a Game's `folder`, in a file named after it. `game` is the name
/// LiveSplit shows for the Game.
pub fn create(folder: &Path, game: &str, name: &str, splits: &[&str]) -> Result<PathBuf, CategoryError> {
    let category = Category::new(game, name, splits)?;
    let stem = file_stem(name);
    let names = (1..).map(|n| match n {
        1 => format!("{stem}.lss"),
        n => format!("{stem} ({n}).lss"),
    });
    let mut paths = names.map(|name| folder.join(name));
    let path = paths
        .find(|path| fs::symlink_metadata(path).is_err())
        .expect("the names never end");
    save(&path, &category)?;
    Ok(path)
}

/// Deletes a Category with all its Runs, for good.
pub fn delete(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

/// Writes an ended Run into the Category at `path`, reading the file again first so changes made
/// to it during the Run are kept. Returns the Category as it is now.
pub fn record(path: &Path, run: &Run) -> Result<Category, CategoryError> {
    let mut category = load(path)?;
    category.record(run)?;
    save(path, &category)?;
    Ok(category)
}

/// A file name for a Category's name, without the characters Windows, and so LiveSplit, can't have
/// in one.
fn file_stem(name: &str) -> String {
    let bad = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    let mut stem: String = name.chars().map(|c| if bad(c) { '_' } else { c }).collect();
    stem.truncate(stem.floor_char_boundary(MAX_NAME));
    let stem = stem.trim_start_matches(['.', ' ']).trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        "Category".into()
    } else {
        stem.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_games_folder_is_its_path_without_the_extension() {
        let folder = |system, rel: &str| folder(Path::new("/g"), system, Path::new(rel));
        assert_eq!(
            folder("snes", "snes/Sub/Alpha.v1.SFC"),
            Path::new("/g/splits/snes/Sub/Alpha.v1")
        );
        assert_eq!(
            folder("ps3", "ps3/Game v1.2"),
            Path::new("/g/splits/ps3/Game v1.2")
        );
        // Never the System's folder or one outside it.
        assert_eq!(folder("snes", "snes/...sfc"), Path::new("/g/splits/snes/...sfc"));
        assert_eq!(folder("snes", "snes/..sfc"), Path::new("/g/splits/snes/..sfc"));
        assert_eq!(folder("snes", "snes/../../x.sfc"), Path::new("/g/splits/snes/x"));
    }

    #[test]
    fn create_list_rename_and_delete() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("splits/snes/Alpha");
        assert!(list(&dir).unwrap().is_empty());
        let first = create(&dir, "Alpha", "Any% <a/b>", &["One", "Two"]).unwrap();
        assert_eq!(first.file_name().unwrap(), "Any% _a_b_.lss");
        let second = create(&dir, "Alpha", "Any% <a/b>", &["One"]).unwrap();
        assert_ne!(first, second);
        assert!(matches!(
            create(&dir, "Alpha", "x", &[]),
            Err(CategoryError::NoSplits)
        ));
        for name in ["", "..", "../../out", &"ü".repeat(300)] {
            assert_eq!(
                create(&dir, "Alpha", name, &["One"]).unwrap().parent().unwrap(),
                dir
            );
        }

        let mut category = load(&first).unwrap();
        category.rename("100% & \"more\"");
        save(&first, &category).unwrap();
        assert_eq!(load(&first).unwrap().name(), "100% & \"more\"");
        delete(&first).unwrap();
        assert_eq!(list(&dir).unwrap().len(), 5);
        assert!(!list(&dir).unwrap().iter().any(|l| l.path == first));
    }

    #[test]
    fn a_linked_file_stays_a_link_and_the_file_it_points_to_is_written() {
        let root = tempfile::tempdir().unwrap();
        let (dir, elsewhere) = (root.path().join("splits"), root.path().join("LiveSplit"));
        let real = create(&elsewhere, "Alpha", "Any%", &["End"]).unwrap();
        fs::create_dir(&dir).unwrap();
        let link = dir.join("Linked.lss");
        std::os::unix::fs::symlink("../LiveSplit/Any%.lss", &link).unwrap();

        let mut category = load(&link).unwrap();
        category.rename("100%");
        save(&link, &category).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(load(&real).unwrap().name(), "100%");
        for dir in [dir, elsewhere] {
            assert_eq!(fs::read_dir(dir).unwrap().count(), 1, "no temporary file stays");
        }

        // A link to nothing stays one too.
        fs::remove_file(&real).unwrap();
        assert!(save(&link, &category).is_err());
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    }

    #[test]
    fn a_link_to_nothing_is_listed_as_unreadable() {
        let root = tempfile::tempdir().unwrap();
        let link = root.path().join("Any%.lss");
        std::os::unix::fs::symlink("/nonexistent/drive/Any%.lss", &link).unwrap();
        fs::create_dir(root.path().join("folder.lss")).unwrap();
        let listed = list(root.path()).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].name().as_str(), &listed[0].path), ("Any%", &link));
        assert!(matches!(listed[0].category, Err(CategoryError::Io(_))));
    }

    #[test]
    fn duplicated_unnamed_and_broken_files_are_listed() {
        let root = tempfile::tempdir().unwrap();
        let write = |file: &str, name: &str| {
            let category = Category::new("Alpha", name, &["End"]).unwrap();
            save(&root.path().join(file), &category).unwrap();
        };
        write("b.lss", "Any%");
        write("a.LSS", "Any%");
        write("no name.lss", "");
        fs::write(root.path().join("zz.lss"), "<Run").unwrap();
        fs::write(root.path().join("notes.txt"), "").unwrap();
        fs::write(root.path().join("half.lss.tmp"), "").unwrap();
        let listed = list(root.path()).unwrap();
        let names: Vec<_> = listed.iter().map(Listed::name).collect();
        assert_eq!(names, ["Any%", "Any%", "no name", "zz"]);
        assert!(listed[0].path.ends_with("a.LSS"));
        assert!(listed[3].category.is_err());
    }

    #[test]
    fn a_huge_file_and_one_that_is_not_text_are_errors() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a.lss");
        fs::File::create(&path).unwrap().set_len(MAX_SIZE + 1).unwrap();
        assert!(matches!(load(&path), Err(CategoryError::TooLarge)));
        fs::write(&path, [0xff, 0xfe, b'<', 0]).unwrap();
        assert!(matches!(load(&path), Err(CategoryError::Malformed(_))));
    }

    #[test]
    fn a_run_is_recorded_into_the_file_as_it_is_now() {
        let root = tempfile::tempdir().unwrap();
        let path = create(root.path(), "Alpha", "Any%", &["End"]).unwrap();
        let mut renamed = load(&path).unwrap();
        renamed.rename("Any% new");
        save(&path, &renamed).unwrap();
        let time = super::super::TimeSpan::from_millis(1500);
        let run = Run {
            started: std::time::UNIX_EPOCH,
            ended: std::time::UNIX_EPOCH,
            splits: vec![Some(time)],
        };
        record(&path, &run).unwrap();
        let category = load(&path).unwrap();
        assert_eq!(
            (category.name(), category.personal_best()),
            ("Any% new", Some(time))
        );
        let changed = Run {
            splits: vec![None; 2],
            ..run
        };
        assert!(matches!(
            record(&path, &changed),
            Err(CategoryError::SplitsChanged)
        ));
    }
}
