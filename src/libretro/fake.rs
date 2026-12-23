//! A fake Core: entry points that are plain functions, started without a library, to check what
//! the host does around them. The callbacks it was handed and what it was asked to do are kept in
//! statics, so every test here holds [`serial`] and starts with [`reset`].

use std::ffi::{c_uint, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tempfile::TempDir;

use super::ffi::{
    self, Api, AudioSampleBatchFn, EnvironmentFn, InputStateFn, RetroGameInfo, RetroSystemAvInfo,
    RetroSystemInfo, VideoRefreshFn,
};
use super::tests::serial;
use super::{Button, Claim, Core, CoreDirs, CoreError, CoreSetup, InputState};

/// The callbacks the host handed the fake Core.
static AUDIO_BATCH: Mutex<Option<AudioSampleBatchFn>> = Mutex::new(None);
static INPUT_STATE: Mutex<Option<InputStateFn>> = Mutex::new(None);
/// What `input_state` answered the fake Core.
static ANSWERS: Mutex<Vec<i16>> = Mutex::new(Vec::new());
/// What the fake Core was asked to do, in order.
static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Forgets what an earlier test's fake Core was handed and asked.
fn reset() {
    *lock(&AUDIO_BATCH) = None;
    *lock(&INPUT_STATE) = None;
    lock(&ANSWERS).clear();
    lock(&CALLS).clear();
    *lock(&ENVIRONMENT) = None;
    *lock(&QUIRKS_BACK) = None;
}

fn note(call: String) {
    lock(&CALLS).push(call);
}

fn calls() -> Vec<String> {
    lock(&CALLS).clone()
}

unsafe extern "C" fn set_any<T>(_: T) {}
unsafe extern "C" fn nothing() {}
unsafe extern "C" fn set_controller_port_device(port: c_uint, device: c_uint) {
    note(format!("port {port}: device {device}"));
}
unsafe extern "C" fn load_game_noted(_: *const RetroGameInfo) -> bool {
    note("load_game".into());
    true
}
unsafe extern "C" fn run_noted() {
    note("run".into());
}

static ENVIRONMENT: Mutex<Option<EnvironmentFn>> = Mutex::new(None);
/// The quirks the host wrote back to the fake Core.
static QUIRKS_BACK: Mutex<Option<u64>> = Mutex::new(None);

unsafe extern "C" fn set_environment(f: EnvironmentFn) {
    *lock(&ENVIRONMENT) = Some(f);
}
/// `retro_init` of a Core that, like Dolphin and Azahar, can't save or restore its state before
/// its first `retro_run`.
unsafe extern "C" fn init_must_initialize() {
    let Some(environment) = *lock(&ENVIRONMENT) else {
        return;
    };
    let mut quirks = ffi::RETRO_SERIALIZATION_QUIRK_MUST_INITIALIZE;
    // SAFETY: the host's environment callback, given the `uint64_t *` this command takes.
    if unsafe { environment(ffi::ENV_SET_SERIALIZATION_QUIRKS, (&raw mut quirks).cast()) } {
        *lock(&QUIRKS_BACK) = Some(quirks);
    }
}
/// `retro_init` of a Core that greets the player before any Game is loaded.
unsafe extern "C" fn init_with_a_banner() {
    let Some(environment) = *lock(&ENVIRONMENT) else {
        return;
    };
    let message = ffi::RetroMessage {
        msg: c"Core started".as_ptr(),
        frames: 60,
    };
    // SAFETY: the host's environment callback, given the `retro_message *` this command takes.
    unsafe { environment(ffi::ENV_SET_MESSAGE, (&raw const message).cast_mut().cast()) };
}
unsafe extern "C" fn load_game_fails(_: *const RetroGameInfo) -> bool {
    false
}
fn has_run() -> bool {
    calls().iter().any(|c| c == "run")
}
unsafe extern "C" fn serialize_size_once_run() -> usize {
    note("serialize_size".into());
    if has_run() { 4 } else { 0 }
}
unsafe extern "C" fn serialize_once_run(_: *mut c_void, _: usize) -> bool {
    note("serialize".into());
    has_run()
}
unsafe extern "C" fn unserialize_once_run(_: *const c_void, _: usize) -> bool {
    note("unserialize".into());
    has_run()
}
unsafe extern "C" fn api_version() -> c_uint {
    ffi::RETRO_API_VERSION
}
unsafe extern "C" fn set_audio_sample_batch(f: AudioSampleBatchFn) {
    *lock(&AUDIO_BATCH) = Some(f);
}
unsafe extern "C" fn set_input_state(f: InputStateFn) {
    *lock(&INPUT_STATE) = Some(f);
}
/// The Game is opened by path, so the host reads no file.
unsafe extern "C" fn system_info(info: *mut RetroSystemInfo) {
    // SAFETY: the host passes a valid, writable `retro_system_info`.
    unsafe { (*info).need_fullpath = true };
}
unsafe extern "C" fn av_info(av: *mut RetroSystemAvInfo) {
    // SAFETY: the host passes a valid, writable `retro_system_av_info`.
    let av = unsafe { &mut *av };
    (av.geometry.base_width, av.geometry.base_height) = (320, 240);
    (av.timing.fps, av.timing.sample_rate) = (60.0, 48000.0);
}
unsafe extern "C" fn load_game(_: *const RetroGameInfo) -> bool {
    true
}
unsafe extern "C" fn serialize_size() -> usize {
    0
}
unsafe extern "C" fn serialize(_: *mut c_void, _: usize) -> bool {
    false
}
unsafe extern "C" fn unserialize(_: *const c_void, _: usize) -> bool {
    false
}
unsafe extern "C" fn memory_data(_: c_uint) -> *mut c_void {
    std::ptr::null_mut()
}
unsafe extern "C" fn memory_size(_: c_uint) -> usize {
    0
}

/// `retro_run` of a Core that, like Dolphin, reads the input and sends its audio from a thread of
/// its own: here one it starts and waits for.
unsafe extern "C" fn run_on_another_thread() {
    let (input_state, audio_batch) = (*lock(&INPUT_STATE), *lock(&AUDIO_BATCH));
    let (Some(input_state), Some(audio_batch)) = (input_state, audio_batch) else {
        return;
    };
    let answer = std::thread::spawn(move || {
        let samples = [7i16, -7, 8, -8];
        // SAFETY: the host's callbacks; `samples` holds 2 stereo frames.
        unsafe {
            audio_batch(samples.as_ptr(), 2);
            input_state(0, ffi::RETRO_DEVICE_JOYPAD, 0, Button::A as c_uint)
        }
    })
    .join()
    .unwrap_or(-1);
    lock(&ANSWERS).push(answer);
}

/// A fake Core that does nothing: the base each test changes some entry points of.
fn api() -> Api {
    Api {
        set_environment,
        set_video_refresh: set_any,
        set_audio_sample: set_any,
        set_audio_sample_batch,
        set_input_poll: set_any,
        set_input_state,
        set_controller_port_device,
        init: nothing,
        deinit: nothing,
        api_version,
        get_system_info: system_info,
        get_system_av_info: av_info,
        reset: nothing,
        run: nothing,
        serialize_size,
        serialize,
        unserialize,
        load_game,
        unload_game: nothing,
        get_memory_data: memory_data,
        get_memory_size: memory_size,
    }
}

/// Starts a Game on the fake Core `api`, as `Core::load` does once a library is open.
fn start(api: Api) -> Core {
    let dirs = CoreDirs {
        system: "/nonexistent/system".into(),
        save: "/nonexistent/saves".into(),
    };
    let claim = Claim::take().expect("no other Core is loaded");
    Core::start(
        claim,
        api,
        None,
        Path::new("/nonexistent/game"),
        dirs,
        CoreSetup::default(),
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_core_reading_input_and_sending_audio_on_its_own_thread_gets_both_through() {
    let _serial = serial();
    reset();
    let mut core = start(Api {
        run: run_on_another_thread,
        ..api()
    });
    let mut input = InputState::default();
    input.set(0, Button::A, true);
    let audio = core.run_frame(&input).audio.to_vec();
    assert_eq!(*lock(&ANSWERS), [1], "A, as read on the Core's thread");
    assert_eq!(audio, [7, -7, 8, -8], "the audio sent on the Core's thread");
    input.set(0, Button::A, false);
    core.run_frame(&input);
    assert_eq!(*lock(&ANSWERS), [1, 0], "A let go");
}

/// Dolphin's CPU thread may send audio after one frame is collected and before the next starts:
/// the next frame plays it rather than dropping it.
#[test]
fn audio_a_core_thread_sends_between_frames_comes_with_the_next_frame() {
    let _serial = serial();
    reset();
    let mut core = start(api());
    assert!(core.run_frame(&InputState::default()).audio.is_empty());
    let audio_batch = lock(&AUDIO_BATCH).expect("the host's audio callback");
    std::thread::spawn(move || {
        let samples = [3i16, -3];
        // SAFETY: the host's callback; `samples` holds 1 stereo frame.
        unsafe { audio_batch(samples.as_ptr(), 1) };
    })
    .join()
    .unwrap();
    assert_eq!(core.run_frame(&InputState::default()).audio, [3, -3]);
    assert!(
        core.run_frame(&InputState::default()).audio.is_empty(),
        "played once"
    );
}

/// A message from before the Game started loading isn't the reason loading it failed.
#[test]
fn a_message_sent_before_loading_is_not_given_as_why_loading_failed() {
    let _serial = serial();
    reset();
    let dirs = CoreDirs {
        system: "/nonexistent/system".into(),
        save: "/nonexistent/saves".into(),
    };
    let claim = Claim::take().expect("no other Core is loaded");
    let api = Api {
        init: init_with_a_banner,
        load_game: load_game_fails,
        ..api()
    };
    let Err(e) = Core::start(
        claim,
        api,
        None,
        Path::new("/nonexistent/game"),
        dirs,
        CoreSetup::default(),
        None,
    ) else {
        panic!("the fake Core refuses every Game");
    };
    assert_eq!(e.core_message(), None, "{e}");
}

#[test]
fn every_port_gets_a_retropad_after_the_game_loads_and_before_the_first_frame() {
    let _serial = serial();
    reset();
    let mut core = start(Api {
        load_game: load_game_noted,
        run: run_noted,
        ..api()
    });
    core.run_frame(&InputState::default());
    let joypad = ffi::RETRO_DEVICE_JOYPAD;
    let expected = [
        "load_game".to_owned(),
        format!("port 0: device {joypad}"),
        format!("port 1: device {joypad}"),
        format!("port 2: device {joypad}"),
        format!("port 3: device {joypad}"),
        "run".to_owned(),
    ];
    assert_eq!(calls(), expected);
}

/// A Core's own controller (Dolphin's Wii Remote with a Nunchuk) goes in every port instead.
#[test]
fn every_port_gets_the_controller_the_core_is_set_up_with() {
    let _serial = serial();
    reset();
    let dirs = CoreDirs {
        system: "/nonexistent/system".into(),
        save: "/nonexistent/saves".into(),
    };
    let claim = Claim::take().expect("no other Core is loaded");
    let setup = CoreSetup {
        device: super::PortDevice::retropad_subclass(2),
        ..Default::default()
    };
    let api = Api {
        load_game: load_game_noted,
        ..api()
    };
    let _core = Core::start(
        claim,
        api,
        None,
        Path::new("/nonexistent/game"),
        dirs,
        setup,
        None,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // RETRO_DEVICE_SUBCLASS(RETRO_DEVICE_JOYPAD, 2), as libretro.h builds it.
    let device = (3 << 8) | ffi::RETRO_DEVICE_JOYPAD;
    let expected: Vec<String> = std::iter::once("load_game".to_owned())
        .chain((0..4).map(|port| format!("port {port}: device {device}")))
        .collect();
    assert_eq!(calls(), expected);
}

/// The frame rate the fake Core's `av_info_now` reports, as `f64` bits.
static FPS_NOW: AtomicU64 = AtomicU64::new(0);

/// A Core whose frame rate follows the Game (Dolphin's) and changes without it saying so.
unsafe extern "C" fn av_info_now(av: *mut RetroSystemAvInfo) {
    // SAFETY: the host passes a valid, writable `retro_system_av_info`.
    unsafe { av_info(av) };
    // SAFETY: as above.
    let av = unsafe { &mut *av };
    (av.timing.fps, av.timing.sample_rate) = (f64::from_bits(FPS_NOW.load(Ordering::Relaxed)), 32000.0);
}

/// Set up to reread its timing, a Core's new frame rate and sample rate are taken after the next
/// frame; otherwise those it gave at load stay.
#[test]
fn a_core_set_up_to_reread_its_timing_gets_its_new_rates_after_a_frame() {
    let _serial = serial();
    for reread_timing in [true, false] {
        reset();
        FPS_NOW.store(50.0f64.to_bits(), Ordering::Relaxed);
        let dirs = CoreDirs {
            system: "/nonexistent/system".into(),
            save: "/nonexistent/saves".into(),
        };
        let claim = Claim::take().expect("no other Core is loaded");
        let setup = CoreSetup {
            reread_timing,
            ..Default::default()
        };
        let api = Api {
            get_system_av_info: av_info_now,
            ..api()
        };
        let mut core = Core::start(
            claim,
            api,
            None,
            Path::new("/nonexistent/game"),
            dirs,
            setup,
            None,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((core.av_info().fps, core.av_info().sample_rate), (50.0, 32000.0));

        FPS_NOW.store((60000.0f64 / 1001.0).to_bits(), Ordering::Relaxed);
        core.run_frame(&InputState::default());
        let expected = if reread_timing { 60000.0 / 1001.0 } else { 50.0 };
        assert_eq!(core.av_info().fps, expected, "reread_timing {reread_timing}");
        assert_eq!(core.av_info().base_width, 320, "the geometry stays");
    }
}

#[test]
fn a_core_that_must_run_first_runs_one_frame_before_its_state_is_restored() {
    let _serial = serial();
    reset();
    let mut core = start(Api {
        init: init_must_initialize,
        run: run_noted,
        unserialize: unserialize_once_run,
        ..api()
    });
    lock(&CALLS).clear();
    assert_eq!(
        *lock(&QUIRKS_BACK),
        Some(ffi::RETRO_SERIALIZATION_QUIRK_MUST_INITIALIZE),
        "the host supports the quirk"
    );
    core.unserialize(b"save").expect("restored after the first frame");
    assert_eq!(
        core.frame(),
        &super::Frame::default(),
        "the first frame isn't shown"
    );
    core.unserialize(b"save").expect("restored again");
    assert_eq!(
        calls(),
        ["run", "unserialize", "unserialize"],
        "one first frame only"
    );
}

#[test]
fn a_core_that_must_run_first_runs_one_frame_before_its_state_is_saved() {
    let _serial = serial();
    reset();
    let mut core = start(Api {
        init: init_must_initialize,
        run: run_noted,
        serialize_size: serialize_size_once_run,
        serialize: serialize_once_run,
        ..api()
    });
    lock(&CALLS).clear();
    assert_eq!(core.serialize().expect("saved after the first frame").len(), 4);
    assert_eq!(calls(), ["run", "serialize_size", "serialize"]);
}

#[test]
fn other_cores_restore_their_state_without_a_first_frame() {
    let _serial = serial();
    reset();
    let mut core = start(Api {
        run: run_noted,
        unserialize: unserialize_once_run,
        ..api()
    });
    lock(&CALLS).clear();
    assert!(
        core.unserialize(b"save").is_err(),
        "this fake Core refuses before a frame"
    );
    assert_eq!(calls(), ["unserialize"], "no frame run for it");
}

static VIDEO_REFRESH: Mutex<Option<VideoRefreshFn>> = Mutex::new(None);
/// The run from which the fake Core draws; it sends black frames before, as swigino does.
static DRAWS_FROM_RUN: AtomicU64 = AtomicU64::new(0);
/// The run from which it repeats its last frame instead, as swigino does once its Game has drawn.
static REPEATS_FROM_RUN: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn set_video_refresh(f: VideoRefreshFn) {
    *lock(&VIDEO_REFRESH) = Some(f);
}
unsafe extern "C" fn run_black_then_drawing() {
    note("run".into());
    let runs = calls().iter().filter(|c| *c == "run").count() as u64;
    let shade = u16::from(runs >= DRAWS_FROM_RUN.load(Ordering::Relaxed));
    let frame = [shade; 4];
    let data = match runs >= REPEATS_FROM_RUN.load(Ordering::Relaxed) {
        true => std::ptr::null(),
        false => frame.as_ptr().cast(),
    };
    if let Some(video) = *lock(&VIDEO_REFRESH) {
        // SAFETY: the host's video callback, given 2×2 pixels of 2 bytes each, the default format,
        // or null for a repeated frame.
        unsafe { video(data, 2, 2, 4) };
    }
}
unsafe extern "C" fn unload_noted() {
    note("unload".into());
}

/// Starts the fake Core that draws from run `draws_from`, set up with `boot_before_unload`.
fn start_booting(boot_before_unload: bool, draws_from: u64) -> Core {
    reset();
    DRAWS_FROM_RUN.store(draws_from, Ordering::Relaxed);
    REPEATS_FROM_RUN.store(u64::MAX, Ordering::Relaxed);
    let mut core = start(Api {
        set_video_refresh,
        run: run_black_then_drawing,
        unload_game: unload_noted,
        ..api()
    });
    core.boot_before_unload = boot_before_unload;
    lock(&CALLS).clear();
    core
}

/// suyu hangs when its Game is unloaded while it boots (`Core::finish_booting`).
#[test]
fn a_core_that_must_boot_before_unload_runs_to_its_first_picture_and_no_further() {
    let _serial = serial();
    drop(start_booting(true, 3));
    assert_eq!(calls(), ["run", "run", "run", "unload"]);

    let mut core = start_booting(true, 1);
    core.run_frame(&InputState::default());
    drop(core);
    assert_eq!(calls(), ["run", "unload"], "it has already drawn");

    drop(start_booting(false, 3));
    assert_eq!(calls(), ["unload"], "other Cores go at once");
}

/// A Game that has drawn and rests on a black picture has booted: it isn't waited for.
#[test]
fn a_repeated_frame_counts_as_booted_even_when_it_is_black() {
    let _serial = serial();
    let core = start_booting(true, u64::MAX);
    REPEATS_FROM_RUN.store(2, Ordering::Relaxed);
    drop(core);
    assert_eq!(calls(), ["run", "run", "unload"]);
}

#[test]
fn a_game_that_never_draws_is_unloaded_when_its_time_to_boot_is_up() {
    let _serial = serial();
    let mut core = start_booting(true, u64::MAX);
    core.ran = super::BOOT_FRAMES - 2;
    drop(core);
    assert_eq!(calls(), ["run", "run", "unload"]);
}

#[test]
fn each_private_copy_of_a_core_has_its_own_name_and_none_is_left_behind() {
    let _serial = serial();
    let (cores, copies) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let installed = cores.path().join("x_libretro.so");
    std::fs::write(&installed, "not a library").unwrap();
    let names = [(); 2].map(|()| {
        let copy = super::copy_core(&installed, copies.path()).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), b"not a library");
        copy.to_path_buf()
    });
    assert_ne!(names[0], names[1]);

    let load = |dir: &std::path::Path| {
        let dirs = CoreDirs {
            system: copies.path().to_path_buf(),
            save: copies.path().to_path_buf(),
        };
        let setup = CoreSetup {
            private_copy: Some(dir),
            ..Default::default()
        };
        Core::load(&installed, &copies.path().join("game"), dirs, setup, None).err()
    };
    let failed = load(copies.path());
    assert!(
        matches!(&failed, Some(CoreError::Open(path, _)) if *path == installed),
        "{failed:?}"
    );
    let failed = load(&copies.path().join("missing"));
    assert!(
        matches!(&failed, Some(CoreError::Copy(path, _)) if *path == installed),
        "{failed:?}"
    );
    assert_eq!(std::fs::read_dir(copies.path()).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(cores.path()).unwrap().count(), 1);
}

/// Copies a crash left behind go at the next start; one another Panthalassa may be using, and whatever
/// else is in the data dir, stays.
#[test]
fn only_old_private_copies_are_removed_as_leftovers() {
    use std::time::{Duration, SystemTime};

    let dir = TempDir::new().unwrap();
    let path = |name: &str| dir.path().join(name);
    let installed = path("x_libretro.so");
    std::fs::write(&installed, "a Core").unwrap();
    let copy = || super::copy_core(&installed, dir.path()).unwrap().keep().unwrap();
    let hour = Duration::from_secs(60 * 60);
    // Everything here is two days old then, but for the fresh copy.
    let now = SystemTime::now() + 48 * hour;
    let (old, fresh) = (copy(), copy());
    let file = std::fs::File::options().write(true).open(&fresh).unwrap();
    file.set_modified(now - 23 * hour).unwrap();
    let near_misses = [
        ".core-abcde.so",
        ".core-abcdefg.so",
        ".core-abc_ef.so",
        ".core-abcdef.so.1",
        ".core-abcdef",
        "x.core-abcdef.so",
        "core-abcdef.so",
    ];
    for name in near_misses {
        std::fs::write(path(name), "").unwrap();
    }
    std::os::unix::fs::symlink(&installed, path(".core-aLink0.so")).unwrap();
    std::fs::create_dir(path(".core-Folder.so")).unwrap();
    std::fs::write(path(".core-Folder.so/.core-inside.so"), "").unwrap();

    super::remove_leftover_copies(dir.path(), now);
    assert!(!old.exists());
    assert!(fresh.exists(), "another Panthalassa may be using it");
    for name in near_misses {
        assert!(path(name).exists(), "{name}");
    }
    assert!(path(".core-aLink0.so").is_symlink() && installed.exists());
    assert!(path(".core-Folder.so/.core-inside.so").exists());

    super::remove_leftover_copies(&path("missing"), now);
}

/// A Core may go on using the save folder it was first given, so it needs a private copy, or a
/// restart of Panthalassa, for every other one: the first load decides, and one from a copy doesn't count.
#[test]
fn a_cores_first_save_folder_is_remembered() {
    let _serial = serial();
    let dir = TempDir::new().unwrap();
    let installed = dir.path().join("x_libretro.so");
    super::tests::write_library(&installed);
    let linked = dir.path().join("linked.so");
    std::os::unix::fs::symlink(&installed, &linked).unwrap();
    let (normal, run) = (Path::new("/saves/3ds"), Path::new("/saves/3ds/speedrun"));
    let load = |save: &Path, private_copy| {
        let dirs = CoreDirs {
            system: "/nonexistent/system".into(),
            save: save.into(),
        };
        let setup = CoreSetup {
            private_copy,
            ..Default::default()
        };
        // It opens, which is all that counts.
        let failed = Core::load(&installed, Path::new("/nonexistent/game"), dirs, setup, None).err();
        assert!(matches!(failed, Some(CoreError::NotACore(..))), "{failed:?}");
    };
    let others = || [normal, run].map(|save| super::first_had_another_save_folder(&installed, save));

    assert_eq!(others(), [false, false], "never loaded");
    load(run, Some(dir.path()));
    assert_eq!(others(), [false, false], "only a copy was loaded");
    load(normal, None);
    assert_eq!(others(), [false, true]);
    load(run, Some(dir.path()));
    load(run, None);
    assert_eq!(others(), [false, true], "the first load decides");
    assert!(
        super::first_had_another_save_folder(&linked, run),
        "the same file"
    );
}

/// The thread the fake Core leaves behind; no other test's has its name.
const LEFTOVER: &str = "fake-leftover";
/// Where the leftover threads count.
static COUNTED: AtomicU64 = AtomicU64::new(0);

/// Notes whether a leftover thread counts now, as part of `call`.
fn note_counting(call: &str) {
    let from = COUNTED.load(Ordering::Relaxed);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let counts = COUNTED.load(Ordering::Relaxed) != from;
    note(format!("{call}, {}", if counts { "counting" } else { "still" }));
}
fn leave_a_thread() {
    let (started, start) = std::sync::mpsc::channel();
    let count = move || {
        started.send(()).unwrap();
        loop {
            COUNTED.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    };
    std::thread::Builder::new()
        .name(LEFTOVER.into())
        .spawn(count)
        .unwrap();
    start.recv().unwrap();
}
unsafe extern "C" fn unload_while_counting() {
    note_counting("unload");
}
unsafe extern "C" fn deinit_noted() {
    note_counting("deinit");
}

/// swigino joins its `ButtonPoller` while it unloads the Game, or leaves it behind (`park`).
#[test]
fn a_thread_the_core_leaves_behind_is_parked_between_unload_and_deinit() {
    let _serial = serial();
    reset();
    let mut core = start(Api {
        unload_game: unload_while_counting,
        deinit: deinit_noted,
        ..api()
    });
    core.leftover_thread = Some(LEFTOVER);
    lock(&CALLS).clear();
    leave_a_thread();
    drop(core);
    assert_eq!(calls(), ["unload, counting", "deinit, still"]);
}
