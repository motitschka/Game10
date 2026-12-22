//! Which update swigino starts a Switch Game with (M14). It reads the path from the environment
//! while it loads the Game.
//!
//! Changing the environment while another thread reads it is a race, and Panthalassa, SDL and the Cores all
//! have threads. So the variable is put into the environment once, before there are any, and stays
//! there; only the text it points at changes.

use std::ffi::{c_char, c_int};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::Once;
use std::sync::atomic::{AtomicU8, Ordering};

const NAME: &[u8] = b"SUYU_LIBRETRO_UPDATE_PATH=";
/// Linux's `PATH_MAX`, which counts the NUL at the end.
const PATH_MAX: usize = 4096;

/// `NAME`, the path and a NUL. The last byte is never written, so there is always a NUL.
static VARIABLE: [AtomicU8; NAME.len() + PATH_MAX] = [const { AtomicU8::new(0) }; _];
static REGISTERED: Once = Once::new();

unsafe extern "C" {
    fn putenv(string: *mut c_char) -> c_int;
}

/// Puts the variable, empty, into the environment. `main` calls it before anything else, while the
/// process has one thread.
pub fn register() {
    REGISTERED.call_once(|| {
        for (byte, &c) in VARIABLE.iter().zip(NAME) {
            byte.store(c, Ordering::Relaxed);
        }
        // SAFETY: the string is static and always ends in a NUL, and its bytes are atomics, so they
        // may change while others hold the pointer. Nobody else changes the environment meanwhile.
        if unsafe { putenv(VARIABLE.as_ptr().cast_mut().cast()) } != 0 {
            eprintln!("panthalassa: no room in the environment, so Switch updates can't be played");
        }
    });
}

/// Makes `update` the one the next Game starts with, or none. `false`, and none, when its path is too
/// long to be passed on.
pub fn set(update: Option<&Path>) -> bool {
    debug_assert!(
        update.is_none() || REGISTERED.is_completed(),
        "nobody would see the update"
    );
    let value = &VARIABLE[NAME.len()..];
    // Empty first and the first byte last, so nobody reads half a path.
    value[0].store(0, Ordering::Release);
    let Some(update) = update else { return true };
    let path = update.as_os_str().as_bytes();
    if path.len() >= PATH_MAX {
        return false;
    }
    let Some((&first, rest)) = path.split_first() else {
        return true;
    };
    for (byte, &c) in value[1..].iter().zip(rest.iter().chain([&0])) {
        byte.store(c, Ordering::Relaxed);
    }
    value[0].store(first, Ordering::Release);
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use std::ffi::{CStr, OsStr};
    use std::path::PathBuf;

    use super::*;
    use crate::libretro::tests::serial;

    unsafe extern "C" {
        fn getenv(name: *const c_char) -> *const c_char;
    }

    /// The variable as a Core reads it; hold `serial()`.
    pub(crate) fn seen_by_a_core() -> PathBuf {
        // SAFETY: the name ends in a NUL, and the text found stays put while `serial()` is held.
        let value = unsafe { CStr::from_ptr(getenv(c"SUYU_LIBRETRO_UPDATE_PATH".as_ptr())) };
        OsStr::from_bytes(value.to_bytes()).into()
    }

    #[test]
    fn a_core_reads_each_path_whole_and_none_that_is_too_long() {
        let _serial = serial();
        register();
        let longest = format!("/{}", "x".repeat(PATH_MAX - 2));
        for path in ["/g/U.nsp", "/g/A longer é one.nsp", "/s", &longest, "/g/U.nsp"] {
            assert!(set(Some(Path::new(path))));
            assert_eq!(seen_by_a_core(), Path::new(path));
        }
        assert!(!set(Some(Path::new(&format!("{longest}x")))));
        assert_eq!(seen_by_a_core(), Path::new(""), "not cut, and not the one before");
        assert!(set(Some(Path::new("/g/U.nsp"))) && set(None));
        assert_eq!(seen_by_a_core(), Path::new(""));
    }
}
