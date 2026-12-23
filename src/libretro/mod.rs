//! The libretro Core host: loads a Core (`*_libretro.so`) and a Game, runs frames and captures
//! their video and audio. Headless: windows, audio devices and input devices are the caller's.
//!
//! libretro callbacks carry no context, so the running Core's state lives in a thread-local slot,
//! and what a Core may use from threads of its own (input, audio) in process-wide state (see
//! `callbacks`). Only one [`Core`] exists at a time in the process, and it stays on the thread that
//! loaded it.

mod callbacks;
#[cfg(test)]
mod fake;
mod ffi;
mod hw;
mod park;
#[cfg(test)]
pub(crate) mod tests;
mod window;

use std::ffi::{CString, c_int, c_uint};
use std::fmt;
use std::marker::PhantomData;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use libloading::Library;
use libloading::os::unix;

use callbacks::State;
use ffi::{Api, RetroGameGeometry, RetroGameInfo, RetroSystemAvInfo, RetroSystemInfo};
pub use ffi::{HwGetProcAddressFn, ProcAddress};
use hw::Hw;
pub use hw::{GlHost, GlRequest};
#[cfg(test)]
pub(crate) use park::threads;

/// Ports a Core can read input from.
pub const MAX_PORTS: usize = 4;

/// The controller a Core is told sits in a port (`retro_set_controller_port_device`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortDevice(c_uint);

impl PortDevice {
    /// The RetroPad, which libretro.h assumes in every port.
    pub const RETROPAD: PortDevice = PortDevice(ffi::RETRO_DEVICE_JOYPAD);

    /// A controller a Core defines itself on top of the RetroPad, its `id`th
    /// (`RETRO_DEVICE_SUBCLASS(RETRO_DEVICE_JOYPAD, id)`): the Core reads it as a RetroPad and maps
    /// it to that controller.
    pub const fn retropad_subclass(id: c_uint) -> PortDevice {
        PortDevice(((id + 1) << ffi::RETRO_DEVICE_TYPE_SHIFT) | ffi::RETRO_DEVICE_JOYPAD)
    }

    /// The id libretro.h gives the device.
    pub fn id(self) -> c_uint {
        self.0
    }
}

/// How a Core is set up for a Game: `options` are Core option values, `(key, value)`, it gets
/// ahead of its own defaults, and `device` is the controller it is told sits in every port. With
/// `reread_timing`, the frame rate and sample rate are read from the Core again after every frame
/// (`retro_get_system_av_info`), for a Core whose rates follow the Game without it ever announcing
/// a change (`SET_SYSTEM_AV_INFO`). With `address_window`, the Core's library is loaded into an
/// address window kept free for the maps it places within reach of its image when it loads a Game
/// (LRPS2's, see `window`). With `clear_below`, nothing is ever mapped in the 5 GB below the library
/// (swigino's, see `window::load_clear_below`). With `boot_before_unload`, the Game has shown a picture before it is
/// unloaded, for a Core that can hang for good when a Game goes while it still boots
/// ([`Core::finish_booting`]). With `private_copy`, the library is loaded from a new copy of its
/// file in that folder, for a Core that can't load a second Game in one process ([`copy_core`]), or
/// that was first loaded with another save folder ([`first_had_another_save_folder`]).
/// `leftover_thread` names a thread the Core can leave running over freed
/// memory once the Game is unloaded; it is then stopped for good (swigino's, see `park`).
#[derive(Debug, Clone, Copy)]
pub struct CoreSetup<'a> {
    pub options: &'a [(&'a str, &'a str)],
    pub device: PortDevice,
    pub reread_timing: bool,
    pub address_window: bool,
    pub clear_below: bool,
    pub boot_before_unload: bool,
    pub private_copy: Option<&'a Path>,
    pub leftover_thread: Option<&'static str>,
}

impl Default for CoreSetup<'_> {
    /// The Core's own option values, a RetroPad in every port, and the rates the Core announces.
    fn default() -> Self {
        CoreSetup {
            options: &[],
            device: PortDevice::RETROPAD,
            reread_timing: false,
            address_window: false,
            clear_below: false,
            boot_before_unload: false,
            private_copy: None,
            leftover_thread: None,
        }
    }
}

/// How many frames a Game gets to show its first picture before [`CoreSetup::boot_before_unload`]
/// unloads it anyway: 10 s, for a Game that never draws.
const BOOT_FRAMES: u32 = 600;
/// The longest that may hold up the unload, on a machine too slow for [`BOOT_FRAMES`] in 10 s.
const BOOT_TIME: std::time::Duration = std::time::Duration::from_secs(10);

/// `RTLD_NOW | RTLD_LOCAL`, plus glibc's `RTLD_NODELETE`: a Core's code stays mapped after it is
/// unloaded. Cores may leave threads behind (bsnes's OpenMP workers in libgomp) that crash the
/// process once the code they run is unmapped. Loading the same Core again reuses the mapping, and
/// libretro.h requires Cores to cope with that.
const DLOPEN_FLAGS: c_int = unix::RTLD_NOW | unix::RTLD_LOCAL | RTLD_NODELETE;
const RTLD_NODELETE: c_int = 0x1000;
const RTLD_NOLOAD: c_int = 0x4;

/// Whether the library at `path` is mapped already, from an earlier load in this process.
fn is_mapped(path: &Path) -> bool {
    // SAFETY: `RTLD_NOLOAD` loads nothing and runs no initialisers.
    unsafe { unix::Library::open(Some(path), unix::RTLD_LAZY | RTLD_NOLOAD) }.is_ok()
}

/// Opens the library at `path` as a Core.
fn open_library(path: &Path) -> Result<unix::Library, libloading::Error> {
    // SAFETY: loading a shared library runs its initialisers. A Core is a plain C library and
    // its initialisers only set up its own statics; this is the trust any frontend places in
    // the Core it was given.
    unsafe { unix::Library::open(Some(path), DLOPEN_FLAGS) }
}

/// A [private copy](copy_core)'s file name is this, [`COPY_RANDOM`] letters and digits, and
/// [`COPY_SUFFIX`].
const COPY_PREFIX: &str = ".core-";
const COPY_RANDOM: usize = 6;
const COPY_SUFFIX: &str = ".so";

/// Copies the Core at `core_path` into `dir` for [`CoreSetup::private_copy`]. As the mapping of a
/// closed Core stays ([`DLOPEN_FLAGS`]), loading the same file again finds its statics as the last
/// Game left them, a save folder it was first given among them. glibc tells libraries apart by path
/// and file, so a copy under a name of its own starts with statics of its own, but for the
/// `STB_GNU_UNIQUE` ones (C++ templates' and inline functions'), which glibc shares across the whole
/// process: the copy finds those as the first library left them. A Core that can't cope with that
/// must not be copied ([`works_from_a_copy`](crate::cores::CoreInfo::works_from_a_copy)). The copy is
/// deleted when dropped, which its mapping survives.
fn copy_core(core_path: &Path, dir: &Path) -> std::io::Result<tempfile::TempPath> {
    let mut copy = tempfile::Builder::new()
        .prefix(COPY_PREFIX)
        .rand_bytes(COPY_RANDOM)
        .suffix(COPY_SUFFIX)
        .tempfile_in(dir)?;
    std::io::copy(&mut std::fs::File::open(core_path)?, copy.as_file_mut())?;
    Ok(copy.into_temp_path())
}

/// How old a private copy must be to be a leftover: another Panthalassa may be loading a newer one.
const LEFTOVER_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Deletes the [private copies](copy_core) in `dir` that a crash left there, as of `now`. One that
/// can't be deleted is only logged.
pub fn remove_leftover_copies(dir: &Path, now: SystemTime) {
    // Without the folder, there are none.
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_str().is_some_and(is_copy_name) {
            continue;
        }
        // Of a link, this is the link's own.
        let leftover = entry.metadata().is_ok_and(|file| {
            let age = file.modified().ok().and_then(|at| now.duration_since(at).ok());
            file.is_file() && age.is_some_and(|age| age > LEFTOVER_AGE)
        });
        if leftover && let Err(e) = std::fs::remove_file(entry.path()) {
            eprintln!("panthalassa: can't delete {}: {e}", entry.path().display());
        }
    }
}

/// Whether [`copy_core`] gives its copies names like `name`.
fn is_copy_name(name: &str) -> bool {
    name.strip_prefix(COPY_PREFIX)
        .and_then(|rest| rest.strip_suffix(COPY_SUFFIX))
        .is_some_and(|random| {
            random.len() == COPY_RANDOM && random.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

/// The save folder each Core file was first loaded with in this process, other than from a
/// [private copy](CoreSetup::private_copy).
static FIRST_SAVE_FOLDERS: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

/// Whether the Core at `core_path` was first loaded in this process with another save folder than
/// `save`. A Core may keep that first folder in its statics for good, so for `save` it must be loaded
/// from a [private copy](CoreSetup::private_copy), or a Run could write into the normal In-game
/// Saves (FR-RUN-12).
pub fn first_had_another_save_folder(core_path: &Path, save: &Path) -> bool {
    let core = real_path(core_path);
    let folders = FIRST_SAVE_FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    folders.iter().any(|(path, first)| *path == core && first != save)
}

/// Remembers `save` as the Core's first save folder, unless it has one.
fn remember_save_folder(core_path: &Path, save: &Path) {
    let core = real_path(core_path);
    let mut folders = FIRST_SAVE_FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    if !folders.iter().any(|(path, _)| *path == core) {
        folders.push((core, save.to_path_buf()));
    }
}

/// `path` without symbolic links, as glibc knows one library behind all of them.
fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Set while a [`Core`] exists anywhere in the process.
static LOADED: AtomicBool = AtomicBool::new(false);

/// Directories handed to the Core: where it finds BIOS files, and where it keeps its own saves.
#[derive(Clone, Debug)]
pub struct CoreDirs {
    pub system: PathBuf,
    pub save: PathBuf,
}

#[derive(Debug)]
pub enum CoreError {
    /// Another Core is still loaded; drop it first.
    AlreadyLoaded,
    Open(PathBuf, libloading::Error),
    /// The Core's [private copy](CoreSetup::private_copy) couldn't be made.
    Copy(PathBuf, std::io::Error),
    /// The library lacks this libretro entry point.
    NotACore(PathBuf, &'static str),
    ApiVersion(PathBuf, u32),
    /// The path contains a NUL byte and can't be handed to a Core.
    BadPath(PathBuf),
    ReadGame(PathBuf, std::io::Error),
    /// `retro_load_game` failed, with the last message the Core sent before, which usually says
    /// why (FR-EMB-14).
    LoadGame(PathBuf, Option<String>),
    Serialize,
    Unserialize,
    /// The Core asked for OpenGL rendering, and it couldn't be set up.
    Gl(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::AlreadyLoaded => write!(f, "Another Core is already running"),
            CoreError::Open(path, e) => write!(f, "Can't open the Core {}: {e}", path.display()),
            CoreError::Copy(path, e) => write!(f, "Can't copy the Core {}: {e}", path.display()),
            CoreError::NotACore(path, symbol) => {
                write!(f, "{} is not a libretro Core (no {symbol})", path.display())
            }
            CoreError::ApiVersion(path, v) => {
                write!(f, "{} uses libretro API version {v}, not 1", path.display())
            }
            CoreError::BadPath(path) => write!(f, "Can't pass {} to a Core", path.display()),
            CoreError::ReadGame(path, e) => write!(f, "Can't read {}: {e}", path.display()),
            CoreError::LoadGame(path, None) => write!(f, "The Core couldn't load {}", path.display()),
            CoreError::LoadGame(path, Some(said)) => {
                write!(f, "The Core couldn't load {}: {said}", path.display())
            }
            CoreError::Serialize => write!(f, "The Core couldn't save its state"),
            CoreError::Unserialize => write!(f, "The Core couldn't restore the state"),
            CoreError::Gl(e) => write!(f, "Can't start OpenGL for the Core: {e}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl CoreError {
    /// What the Core itself said about the failure, when it said anything.
    pub fn core_message(&self) -> Option<&str> {
        match self {
            CoreError::LoadGame(_, said) => said.as_deref(),
            _ => None,
        }
    }
}

/// How the Core lays out the pixels of a video frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    /// libretro's `0RGB1555`, the format until the Core asks for another.
    #[default]
    Xrgb1555,
    Xrgb8888,
    Rgb565,
    /// Bytes R, G, B, A in memory (SDL's `RGBA32`): a frame a Core drew with OpenGL, as read back
    /// from its framebuffer. Never a Core's own format. A is whatever the Core left in its
    /// framebuffer, not the picture's opacity, so it is ignored like the X of the others.
    Rgba32,
}

impl PixelFormat {
    fn from_raw(raw: c_int) -> Option<PixelFormat> {
        match raw {
            ffi::RETRO_PIXEL_FORMAT_0RGB1555 => Some(PixelFormat::Xrgb1555),
            ffi::RETRO_PIXEL_FORMAT_XRGB8888 => Some(PixelFormat::Xrgb8888),
            ffi::RETRO_PIXEL_FORMAT_RGB565 => Some(PixelFormat::Rgb565),
            _ => None,
        }
    }

    pub fn bytes_per_pixel(self) -> usize {
        match self {
            PixelFormat::Xrgb1555 | PixelFormat::Rgb565 => 2,
            PixelFormat::Xrgb8888 | PixelFormat::Rgba32 => 4,
        }
    }
}

/// The Core's video geometry and timing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AvInfo {
    pub base_width: u32,
    pub base_height: u32,
    pub max_width: u32,
    pub max_height: u32,
    /// Display aspect ratio; `base_width / base_height` when the Core gives none.
    pub aspect_ratio: f32,
    pub fps: f64,
    pub sample_rate: f64,
}

impl AvInfo {
    fn from_raw(raw: &RetroSystemAvInfo) -> AvInfo {
        let mut info = AvInfo {
            max_width: raw.geometry.max_width,
            max_height: raw.geometry.max_height,
            fps: raw.timing.fps,
            sample_rate: raw.timing.sample_rate,
            ..AvInfo::default()
        };
        info.set_geometry(&raw.geometry);
        info
    }

    /// `SET_GEOMETRY`: the base size and aspect ratio change, the maximum size doesn't.
    fn set_geometry(&mut self, g: &RetroGameGeometry) {
        self.base_width = g.base_width;
        self.base_height = g.base_height;
        self.aspect_ratio = if g.aspect_ratio > 0.0 {
            g.aspect_ratio
        } else {
            g.base_width as f32 / g.base_height.max(1) as f32
        };
    }
}

/// One video frame, rows packed: `pitch` is `width × bytes per pixel`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pitch: usize,
    pub format: PixelFormat,
    pub data: Vec<u8>,
}

impl Frame {
    /// Whether nothing is drawn: every pixel black, or no pixels.
    pub fn is_black(&self) -> bool {
        match self.format {
            // The fourth byte is unused, and a Core may fill it.
            PixelFormat::Xrgb8888 | PixelFormat::Rgba32 => {
                self.data.as_chunks::<4>().0.iter().all(|p| p[..3] == [0; 3])
            }
            PixelFormat::Rgb565 | PixelFormat::Xrgb1555 => self.data.iter().all(|&b| b == 0),
        }
    }
}

/// What one [`Core::run_frame`] produced.
#[derive(Debug)]
pub struct FrameOutput<'a> {
    /// The last frame the Core showed; empty until its first.
    pub video: &'a Frame,
    /// The Core showed no new frame this run, so `video` is the previous one.
    pub duped: bool,
    /// Interleaved stereo samples (left, right, left, …) produced during this run.
    pub audio: &'a [i16],
}

/// The 16 RetroPad buttons, numbered as `RETRO_DEVICE_ID_JOYPAD_*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Button {
    B = 0,
    Y,
    Select,
    Start,
    Up,
    Down,
    Left,
    Right,
    A,
    X,
    L,
    R,
    L2,
    R2,
    L3,
    R3,
}

/// A RetroPad's analog sticks, numbered as `RETRO_DEVICE_INDEX_ANALOG_*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stick {
    Left = 0,
    Right,
}

/// Where the pointer (`RETRO_DEVICE_POINTER`) is on the Core's frame: `x` and `y` run from
/// -0x7fff at its left and top edges to 0x7fff at its right and bottom ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pointer {
    pub x: i16,
    pub y: i16,
    pub pressed: bool,
}

/// What the Core reads: the pressed RetroPad buttons of each port, one bit per [`Button`], each
/// port's analog sticks, and port 0's pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    ports: [u16; MAX_PORTS],
    /// Per port, per [`Stick`]: x and y, from -0x7fff (left, up) to 0x7fff (right, down).
    sticks: [[(i16, i16); 2]; MAX_PORTS],
    /// `None` while the pointer is off the frame.
    pointer: Option<Pointer>,
}

impl InputState {
    /// Panics when `port` is not below [`MAX_PORTS`].
    pub fn set_stick(&mut self, port: usize, stick: Stick, x: i16, y: i16) {
        self.sticks[port][stick as usize] = (x, y);
    }

    /// The stick's x and y; centred for a port beyond [`MAX_PORTS`].
    pub fn stick(&self, port: usize, stick: Stick) -> (i16, i16) {
        self.sticks.get(port).map_or((0, 0), |s| s[stick as usize])
    }

    pub fn set_pointer(&mut self, pointer: Option<Pointer>) {
        self.pointer = pointer;
    }

    pub fn pointer(&self) -> Option<Pointer> {
        self.pointer
    }

    /// Panics when `port` is not below [`MAX_PORTS`].
    pub fn set(&mut self, port: usize, button: Button, pressed: bool) {
        let bit = 1 << button as u16;
        if pressed {
            self.ports[port] |= bit;
        } else {
            self.ports[port] &= !bit;
        }
    }

    pub fn is_pressed(&self, port: usize, button: Button) -> bool {
        self.mask(port) & 1 << button as u16 != 0
    }

    /// The port's buttons as `RETRO_DEVICE_ID_JOYPAD_MASK` reports them; 0 for a port beyond
    /// [`MAX_PORTS`].
    pub fn mask(&self, port: usize) -> u16 {
        self.ports.get(port).copied().unwrap_or(0)
    }
}

/// Holds the process-wide one-Core claim, and the address window when the Core was loaded into
/// it; releasing them is the last thing a Core does.
struct Claim {
    window: Option<window::Lease>,
}

impl Claim {
    fn take() -> Option<Claim> {
        LOADED
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Claim { window: None })
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // The window is held again before another Core can load.
        drop(self.window.take());
        LOADED.store(false, Ordering::Release);
    }
}

/// A loaded Core running one Game. Not `Send`: it stays on the thread that loaded it, where its
/// callbacks find their state.
pub struct Core {
    api: Api,
    /// `retro_init` ran and `retro_deinit` hasn't.
    initialised: bool,
    game_loaded: bool,
    video: Frame,
    /// The Core's OpenGL rendering, when it asked for it.
    hw: Option<Hw>,
    /// How often `retro_run` has run, up to [`BOOT_FRAMES`].
    ran: u32,
    duped: bool,
    /// [`CoreSetup::reread_timing`].
    reread_timing: bool,
    /// [`CoreSetup::boot_before_unload`].
    boot_before_unload: bool,
    /// [`CoreSetup::leftover_thread`].
    leftover_thread: Option<&'static str>,
    audio: Vec<i16>,
    game_path: CString,
    /// The Game's contents when the Core takes them from memory; it may read them until unload.
    game_data: Option<Vec<u8>>,
    /// Taken and dropped last in `Drop`, after the Core has shut down.
    lib: Option<Library>,
    claim: Claim,
    _not_send: PhantomData<*const ()>,
}

fn c_path(path: &Path) -> Result<CString, CoreError> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| CoreError::BadPath(path.to_path_buf()))
}

impl Core {
    /// Loads the Core at `core_path` and starts `game_path` on it, set up as `setup` says. With a
    /// `gl` host, a Core may render with OpenGL (`SET_HW_RENDER`); without one it is refused.
    pub fn load(
        core_path: &Path,
        game_path: &Path,
        dirs: CoreDirs,
        setup: CoreSetup<'_>,
        gl: Option<Box<dyn GlHost>>,
    ) -> Result<Core, CoreError> {
        let mut claim = Claim::take().ok_or(CoreError::AlreadyLoaded)?;
        if setup.address_window {
            // Without a window (under an address-space limit, say) the Core loads as it would
            // without one: as the first Core in the process it still finds room for its maps.
            claim.window = window::Lease::take();
            if claim.window.is_none() {
                eprintln!(
                    "panthalassa: no address window could be reserved for {}",
                    core_path.display()
                );
            }
        }
        let copy = setup
            .private_copy
            .map(|dir| copy_core(core_path, dir))
            .transpose()
            .map_err(|e| CoreError::Copy(core_path.to_path_buf(), e))?;
        let file = copy.as_deref().unwrap_or(core_path);
        let open = || open_library(file);
        let lib: Library = match &claim.window {
            Some(window) => window.load(file, open),
            // Once loaded, it stays where it is, and what is below it reserved.
            None if setup.clear_below && !is_mapped(file) => window::load_clear_below(file, open),
            None => open(),
        }
        .map_err(|e| CoreError::Open(core_path.to_path_buf(), e))?
        .into();
        if copy.is_none() {
            remember_save_folder(core_path, &dirs.save);
        }
        drop(copy);
        // SAFETY: the library is treated as a libretro Core, and `api` is stored next to `lib` in the
        // `Core`, which unloads `lib` only after its last call through `api`.
        let api = unsafe { Api::load(&lib) }.map_err(|s| CoreError::NotACore(core_path.to_path_buf(), s))?;
        // Only in a race with another thread's maps; the Core then finds room for its own maps
        // where it can, as without a window.
        if let Some(window) = &claim.window
            && !window.contains(api.init as usize)
        {
            eprintln!(
                "panthalassa: {} was loaded outside its address window",
                core_path.display()
            );
        }
        // SAFETY: `retro_api_version` takes no arguments and may be called before `retro_init`.
        let version = unsafe { (api.api_version)() };
        if version != ffi::RETRO_API_VERSION {
            return Err(CoreError::ApiVersion(core_path.to_path_buf(), version));
        }
        Core::start(claim, api, Some(lib), game_path, dirs, setup, gl)
    }

    /// Starts `game_path` on the Core whose entry points are `api`, from `lib` (`None` for a fake
    /// Core in tests), as [`Core::load`] does once the library is open.
    fn start(
        claim: Claim,
        api: Api,
        lib: Option<Library>,
        game_path: &Path,
        dirs: CoreDirs,
        setup: CoreSetup<'_>,
        gl: Option<Box<dyn GlHost>>,
    ) -> Result<Core, CoreError> {
        let game_cpath = c_path(game_path)?;
        let mut state = State::new(c_path(&dirs.system)?, c_path(&dirs.save)?);
        state.overrides = callbacks::option_overrides(setup.options);
        state.gl_host = gl;

        callbacks::install(state);
        // SAFETY: the callbacks have the signatures libretro.h declares, never unwind, and find
        // their state in the slot installed above, which stays until `Drop` after `retro_deinit`.
        // libretro.h wants the environment before `retro_init` and the rest before the first
        // `retro_run`; some Cores (Mesen) crash if those come before `retro_init`, so they follow it,
        // as in RetroArch.
        unsafe {
            (api.set_environment)(callbacks::environment);
            (api.init)();
            (api.set_video_refresh)(callbacks::video_refresh);
            (api.set_audio_sample)(callbacks::audio_sample);
            (api.set_audio_sample_batch)(callbacks::audio_sample_batch);
            (api.set_input_poll)(callbacks::input_poll);
            (api.set_input_state)(callbacks::input_state);
        }
        // From here on, `Drop` shuts the Core down on any error.
        let mut core = Core {
            api,
            initialised: true,
            game_loaded: false,
            video: Frame::default(),
            hw: None,
            ran: 0,
            duped: false,
            reread_timing: setup.reread_timing,
            boot_before_unload: setup.boot_before_unload,
            leftover_thread: setup.leftover_thread,
            audio: Vec::new(),
            game_path: game_cpath,
            game_data: None,
            lib,
            claim,
            _not_send: PhantomData,
        };

        let mut sys = RetroSystemInfo {
            library_name: std::ptr::null(),
            library_version: std::ptr::null(),
            valid_extensions: std::ptr::null(),
            need_fullpath: false,
            block_extract: false,
        };
        // SAFETY: `sys` is a valid, writable `retro_system_info` for the duration of the call.
        unsafe { (core.api.get_system_info)(&mut sys) };
        if !sys.need_fullpath {
            let data =
                std::fs::read(game_path).map_err(|e| CoreError::ReadGame(game_path.to_path_buf(), e))?;
            core.game_data = Some(data);
        }
        let (data, size) = match &core.game_data {
            Some(d) => (d.as_ptr().cast(), d.len()),
            None => (std::ptr::null(), 0),
        };
        let info = RetroGameInfo {
            path: core.game_path.as_ptr(),
            data,
            size,
            meta: std::ptr::null(),
        };
        // Only a message sent while loading the Game can say why loading it failed.
        callbacks::clear_message();
        // The Core places its maps while it loads the Game.
        if let Some(window) = &core.claim.window {
            window.open();
        }
        // SAFETY: `info` points at the path and data owned by `core`, which keeps both until after
        // `retro_unload_game`; the heap buffers don't move when `core` does.
        if !unsafe { (core.api.load_game)(&info) } {
            return Err(CoreError::LoadGame(
                game_path.to_path_buf(),
                callbacks::take_message(),
            ));
        }
        core.game_loaded = true;
        // The controller in every port, a RetroPad as libretro.h assumes unless the Core has its
        // own; some Cores (Dolphin) set up their controllers only when told so.
        for port in 0..MAX_PORTS as c_uint {
            // SAFETY: the Core is loaded with a Game, and `port` is one it reads input from.
            unsafe { (core.api.set_controller_port_device)(port, setup.device.id()) };
        }

        let mut av = RetroSystemAvInfo::default();
        // SAFETY: `av` is a valid, writable `retro_system_av_info` for the duration of the call.
        unsafe { (core.api.get_system_av_info)(&mut av) };
        let info = AvInfo::from_raw(&av);
        let request = callbacks::with(|s| {
            s.av_info = info;
            s.hw
        })
        .flatten();
        if let Some(request) = request {
            let (w, h) = hw::fbo_size(&info);
            // Should its FBO fail, the Core shuts down with its own context current.
            let hw = Hw::start(request, w, h, || core.shut_down()).map_err(CoreError::Gl)?;
            core.hw = Some(hw);
        }
        Ok(core)
    }

    pub fn av_info(&self) -> AvInfo {
        callbacks::with(|s| s.av_info).expect("a loaded Core's state is installed")
    }

    /// Runs the Core for one frame with `input` held.
    pub fn run_frame(&mut self, input: &InputState) -> FrameOutput<'_> {
        callbacks::shared(|s| s.input = *input);
        // SAFETY: the Core is loaded with a Game and its callbacks' state is installed; a Core
        // rendering with OpenGL runs with its context current, and its frame is read back.
        let run = || unsafe { (self.api.run)() };
        match &mut self.hw {
            Some(hw) => hw.run(run),
            None => run(),
        }
        self.ran = BOOT_FRAMES.min(self.ran + 1);
        let timing = self.reread_timing.then(|| {
            let mut av = RetroSystemAvInfo::default();
            // SAFETY: `av` is a valid, writable `retro_system_av_info` for the duration of the call.
            unsafe { (self.api.get_system_av_info)(&mut av) };
            av.timing
        });
        callbacks::with(|s| {
            if let Some(timing) = timing {
                (s.av_info.fps, s.av_info.sample_rate) = (timing.fps, timing.sample_rate);
            }
            self.duped = !s.fresh;
            if s.fresh {
                std::mem::swap(&mut self.video, &mut s.frame);
                s.fresh = false;
            }
        });
        // Everything sent since the last frame, including audio a Core sent from its own thread
        // between frames (Dolphin's CPU thread); the shared buffer starts over empty.
        self.audio.clear();
        callbacks::shared(|s| std::mem::swap(&mut self.audio, &mut s.audio));
        FrameOutput {
            video: &self.video,
            duped: self.duped,
            audio: &self.audio,
        }
    }

    /// The input the Core was last given.
    #[cfg(test)]
    pub fn last_input(&self) -> InputState {
        callbacks::shared(|s| s.input).unwrap_or_default()
    }

    /// Changes the Core option `key` to `value` while the Game runs, for the Core to pick up at
    /// its next `GET_VARIABLE_UPDATE` (see `callbacks::State::set_option`).
    pub fn set_option(&mut self, key: &str, value: &str) {
        callbacks::with(|s| s.set_option(key, value)).expect("a loaded Core's state is installed");
    }

    /// Each input query the Core made, `(port, device, index, id)`, and the last answer to it.
    #[cfg(test)]
    pub fn input_queries(&self) -> std::collections::HashMap<(u32, u32, u32, u32), i16> {
        callbacks::shared(|s| s.queries.clone()).unwrap_or_default()
    }

    /// The last video frame the Core produced.
    pub fn frame(&self) -> &Frame {
        &self.video
    }

    /// Calls into the Core outside `retro_run`: a Core rendering with OpenGL gets its context
    /// current, as during a frame, and the frontend's is current again afterwards.
    fn call<R>(&mut self, f: impl FnOnce(&Api) -> R) -> R {
        match &mut self.hw {
            Some(hw) => hw.with_context(|| f(&self.api)),
            None => f(&self.api),
        }
    }

    /// Runs the first frame now when the Core can't save or restore its state before it
    /// (`RETRO_SERIALIZATION_QUIRK_MUST_INITIALIZE`: Dolphin, Azahar), with no buttons held. Its
    /// picture and sound are dropped: the player gets the restored state's instead.
    fn initialise_for_states(&mut self) {
        let must = ffi::RETRO_SERIALIZATION_QUIRK_MUST_INITIALIZE;
        if self.ran > 0 || !callbacks::with(|s| s.serialization_quirks & must != 0).unwrap_or(false) {
            return;
        }
        self.run_frame(&InputState::default());
        (self.video, self.duped) = (Frame::default(), false);
        self.audio.clear();
    }

    /// The Core's state, for [`Core::unserialize`] later.
    pub fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        self.initialise_for_states();
        self.call(|api| {
            // SAFETY: the Core is loaded with a Game.
            let size = unsafe { (api.serialize_size)() };
            if size == 0 {
                return Err(CoreError::Serialize);
            }
            let mut buf = vec![0u8; size];
            // SAFETY: `buf` is writable for the `size` bytes the Core asked for.
            if unsafe { (api.serialize)(buf.as_mut_ptr().cast(), size) } {
                Ok(buf)
            } else {
                Err(CoreError::Serialize)
            }
        })
    }

    pub fn unserialize(&mut self, state: &[u8]) -> Result<(), CoreError> {
        self.initialise_for_states();
        // SAFETY: `state` is readable for its whole length during the call.
        let restored = self.call(|api| unsafe { (api.unserialize)(state.as_ptr().cast(), state.len()) });
        if restored {
            Ok(())
        } else {
            Err(CoreError::Unserialize)
        }
    }

    pub fn reset(&mut self) {
        // SAFETY: the Core is loaded with a Game.
        self.call(|api| unsafe { (api.reset)() })
    }

    /// The Game's battery-backed save memory, which the Core owns; `None` if it has none.
    pub fn save_ram(&mut self) -> Option<&mut [u8]> {
        // SAFETY: the Core is loaded with a Game; these calls only report a buffer.
        let (data, size) = unsafe {
            (
                (self.api.get_memory_data)(ffi::RETRO_MEMORY_SAVE_RAM),
                (self.api.get_memory_size)(ffi::RETRO_MEMORY_SAVE_RAM),
            )
        };
        if data.is_null() || size == 0 {
            return None;
        }
        // SAFETY: libretro guarantees the Core's save memory is `size` bytes at `data` and stays
        // there until `retro_unload_game`. The `&mut self` borrow ends before any other call into
        // the Core, so nothing else touches the memory while the slice lives.
        Some(unsafe { std::slice::from_raw_parts_mut(data.cast::<u8>(), size) })
    }
}

impl Core {
    /// Runs a Game that still boots until it shows its first picture, or for [`BOOT_FRAMES`], at most
    /// [`BOOT_TIME`] from now.
    ///
    /// suyu deadlocks when a Game is unloaded while its emulated system services start: the unload
    /// holds a lock that the next service waits for on the one emulated CPU core they all share, so
    /// the service being stopped never gets to run. They start in turn, before any of them answers
    /// the Game, so a picture means they have all started. (Until its first picture, swigino sends
    /// black frames of its own; it repeats a frame only after one the Game drew.)
    fn finish_booting(&mut self) {
        let until = std::time::Instant::now() + BOOT_TIME;
        while self.ran < BOOT_FRAMES
            && !self.duped
            && self.video.is_black()
            && std::time::Instant::now() < until
        {
            self.run_frame(&InputState::default());
            std::thread::sleep(std::time::Duration::from_secs(1) / 60);
        }
    }

    /// Unloads the Game and deinitialises the Core, once.
    fn shut_down(&mut self) {
        if !self.initialised {
            return;
        }
        if self.boot_before_unload && self.game_loaded {
            self.finish_booting();
        }
        // SAFETY: `retro_init` ran in `load` and `retro_deinit` hasn't, and `retro_load_game`
        // succeeded when `game_loaded` is set; libretro.h orders unload, then deinit. The library
        // is still loaded.
        unsafe {
            if self.game_loaded {
                (self.api.unload_game)();
                // Not before: a Core stops and joins such a thread while it unloads the Game, and would
                // wait forever for a parked one. Not after `retro_deinit`, which frees what it reads. (A
                // Game that failed to load never got as far as starting it.)
                if let Some(name) = self.leftover_thread {
                    park::park(name);
                }
            }
            (self.api.deinit)();
        }
        (self.game_loaded, self.initialised) = (false, false);
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        // An OpenGL Core gets `context_destroy` first, and shuts down with its context current.
        match self.hw.take() {
            Some(hw) => hw.stop(|| self.shut_down()),
            None => self.shut_down(),
        }
        // The directory strings the Core was given stay alive until it has shut down.
        callbacks::remove();
        drop(self.lib.take());
    }
}
