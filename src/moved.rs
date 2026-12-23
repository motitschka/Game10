//! Moves the folders of the app's former name, Game10, to Panthalassa's own on the first start
//! (ADR 0024). Nothing else in the app knows the old name.
//!
//! Each folder moves with one rename, so it is never half moved. The Config, the key and the library
//! database are copied to a backup folder first; the Cores and Artwork aren't, being large and
//! downloadable.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const OLD: &str = "game10";
const NEW: &str = "panthalassa";
/// The backup's folder, next to the data folders. It stays until the player deletes it.
const BACKUP: &str = "panthalassa-backup-of-game10";
/// What the backup holds: files of the Config folder, then of the data folder.
const CONFIG_FILES: [&str; 2] = ["config.toml", "secrets.toml"];
const DATA_FILES: [&str; 3] = ["library.db", "library.db-wal", "library.db-shm"];

/// Moves whichever of the two old folders is there and has no new one yet, and returns the backup's
/// folder when anything moved. `config_home` and `data_home` are the folders that hold them, e.g.
/// `~/.config` and `~/.local/share`. On an error, both folders are where they were.
pub fn move_old_folders(
    config_home: &Path,
    data_home: &Path,
    old_app_runs: bool,
) -> Result<Option<PathBuf>, String> {
    let due = |home: &Path| home.join(OLD).is_dir() && fs::symlink_metadata(home.join(NEW)).is_err();
    let homes: Vec<&Path> = [config_home, data_home].into_iter().filter(|h| due(h)).collect();
    if homes.is_empty() {
        return Ok(None);
    }
    if old_app_runs {
        return Err(
            "Game10 is still open. Close it, then start Panthalassa again to bring your library over."
                .to_owned(),
        );
    }
    let backup = back_up(config_home, data_home)
        .map_err(|e| format!("Can't back up your library before moving it: {e}. Nothing was moved."))?;
    for (i, home) in homes.iter().enumerate() {
        if let Err(e) = fs::rename(home.join(OLD), home.join(NEW)) {
            for moved in &homes[..i] {
                if let Err(e) = fs::rename(moved.join(NEW), moved.join(OLD)) {
                    eprintln!("panthalassa: can't move {} back: {e}", moved.join(NEW).display());
                }
            }
            return Err(format!(
                "Can't move {}: {e}. Your library is where it was.",
                home.join(OLD).display()
            ));
        }
    }
    Ok(Some(backup))
}

/// Copies the small files that can't be downloaded again. A finished backup is never overwritten: it
/// is from before the first move. An unfinished one has another name and is made anew.
fn back_up(config_home: &Path, data_home: &Path) -> io::Result<PathBuf> {
    let backup = data_home.join(BACKUP);
    if backup.is_dir() {
        return Ok(backup);
    }
    let part = data_home.join(format!("{BACKUP}.part"));
    if part.is_dir() {
        fs::remove_dir_all(&part)?;
    }
    private_dir(&part)?;
    let files = (CONFIG_FILES.iter().map(|f| config_home.join(OLD).join(f)))
        .chain(DATA_FILES.iter().map(|f| data_home.join(OLD).join(f)));
    for file in files.filter(|f| f.is_file()) {
        fs::copy(&file, part.join(file.file_name().expect("a file's own name")))?;
    }
    fs::rename(&part, &backup)?;
    Ok(backup)
}

/// A folder only the player can read, since the backup holds their SteamGridDB API key.
fn private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(path)
}

/// Whether the app runs under its old name: moving an open library database could damage it.
pub fn old_app_runs() -> bool {
    let Ok(processes) = fs::read_dir("/proc") else {
        return false;
    };
    processes
        .flatten()
        .any(|p| fs::read_to_string(p.path().join("comm")).is_ok_and(|name| name.trim_end() == OLD))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Config home and a data home holding the old folders as a player has them.
    fn old_folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (config, data) = (dir.path().join("config"), dir.path().join("share"));
        fs::create_dir_all(config.join(OLD)).unwrap();
        fs::create_dir_all(data.join(OLD).join("cores")).unwrap();
        fs::write(config.join(OLD).join("config.toml"), "games_root = \"~/Games\"").unwrap();
        fs::write(config.join(OLD).join("secrets.toml"), "dummy").unwrap();
        fs::write(data.join(OLD).join("library.db"), "library").unwrap();
        fs::write(data.join(OLD).join("cores/a.so"), "core").unwrap();
        (dir, config, data)
    }

    fn read(path: PathBuf) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn both_folders_move_whole_and_the_small_files_are_backed_up() {
        let (_dir, config, data) = old_folders();
        let backup = move_old_folders(&config, &data, false).unwrap().unwrap();
        assert!(!config.join(OLD).exists() && !data.join(OLD).exists());
        assert_eq!(read(config.join(NEW).join("secrets.toml")), "dummy");
        assert_eq!(read(data.join(NEW).join("library.db")), "library");
        assert_eq!(read(data.join(NEW).join("cores/a.so")), "core");
        assert_eq!(read(backup.join("library.db")), "library");
        assert_eq!(read(backup.join("config.toml")), "games_root = \"~/Games\"");
        assert!(!backup.join("cores").exists(), "Cores can be downloaded again");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&backup).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(
            move_old_folders(&config, &data, false).unwrap(),
            None,
            "only once"
        );
    }

    #[test]
    fn a_new_player_and_existing_new_folders_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(move_old_folders(dir.path(), dir.path(), true).unwrap(), None);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

        let (_dir, config, data) = old_folders();
        for home in [&config, &data] {
            fs::create_dir(home.join(NEW)).unwrap();
        }
        assert_eq!(move_old_folders(&config, &data, false).unwrap(), None);
        assert!(data.join(OLD).join("library.db").exists());
        assert!(!data.join(BACKUP).exists());
    }

    #[test]
    fn a_move_that_stopped_halfway_is_finished_on_the_next_start() {
        let (_dir, config, data) = old_folders();
        fs::rename(config.join(OLD), config.join(NEW)).unwrap();
        fs::create_dir(data.join(format!("{BACKUP}.part"))).unwrap();
        assert!(move_old_folders(&config, &data, false).unwrap().is_some());
        assert_eq!(read(data.join(NEW).join("library.db")), "library");
    }

    #[test]
    fn nothing_moves_while_the_old_app_is_open() {
        let (_dir, config, data) = old_folders();
        let error = move_old_folders(&config, &data, true).unwrap_err();
        assert!(error.contains("still open"), "{error}");
        assert!(config.join(OLD).exists() && data.join(OLD).exists());
        assert!(!data.join(BACKUP).exists());
    }

    #[test]
    fn a_failed_move_puts_the_first_folder_back() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, config, data) = old_folders();
        // The backup is already there, and the data home then refuses the rename.
        fs::create_dir(data.join(BACKUP)).unwrap();
        fs::set_permissions(&data, fs::Permissions::from_mode(0o500)).unwrap();
        let result = move_old_folders(&config, &data, false);
        fs::set_permissions(&data, fs::Permissions::from_mode(0o700)).unwrap();
        if result.is_ok() {
            return; // root may rename anywhere, e.g. in a container
        }
        assert!(result.unwrap_err().contains("where it was"));
        assert!(config.join(OLD).exists() && data.join(OLD).exists());
        assert!(!config.join(NEW).exists());
    }
}
