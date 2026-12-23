//! Parking: stopping for good a thread that a Core left running after its Game was unloaded.
//!
//! For swigino. suyu's applet service (`AM::LoopProcess`) keeps a `ButtonPoller` on the stack of an
//! emulated thread. It owns a host thread that reads the controllers every 50 ms through that object.
//! Unloading waits only until the service's loop has ended, not until `LoopProcess` has returned, so
//! now and then the emulated thread is dropped before it has stopped and joined the poller. The
//! poller then runs on over freed memory, until it reads the Home button as pressed there and signals
//! a kernel that is gone, usually in the next Switch Game: Panthalassa crashes.
//!
//! Nothing can end another thread safely from outside, but a signal handler that never returns keeps
//! it from ever touching that memory again.
//!
//! **Locks.** A thread parked while it holds the allocator's lock would hang Panthalassa at the next
//! allocation. The poller doesn't allocate while no button is held: `OnButtonStateChanged` reads four
//! booleans and two optional times and returns, and the rest of its loop waits on a condition variable
//! and sleeps. Only a press or release of Home or Capture goes on to `OnSystemButtonPress`, which
//! logs and queues a message, and Panthalassa never sends swigino either button. What is left is garbage
//! read as such a press in the moment between the emulated thread's end and the signal, the same
//! garbage that crashes Panthalassa without parking.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use libc::{c_int, pid_t};

/// What a parked thread is called from then on: how it tells that it is parked, and why the next
/// stop doesn't find it again. At most 15 bytes, as for any thread.
const PARKED: &std::ffi::CStr = c"pantha-parked";

/// The longest [`park`] waits for all the threads together. A signalled thread needs well under a
/// millisecond, on a busy machine a few.
const PATIENCE: Duration = Duration::from_millis(500);

/// The name of the threads [`park`] signals, with NULs up to a thread name's 16 bytes.
static WANTED: [AtomicU8; 16] = [const { AtomicU8::new(0) }; 16];
/// Held while [`WANTED`] is in use.
static PARKING: Mutex<()> = Mutex::new(());

/// Runs on the thread to park, and never returns. Every signal is blocked meanwhile (`sa_mask`).
/// On any other thread it does nothing: the signal can come from outside Panthalassa, or reach a new
/// thread that got the id of one that just ended.
/// It makes only plain system calls, so it is safe wherever the thread was interrupted.
extern "C" fn stay(_: c_int) {
    let mut name = [0u8; 16];
    // SAFETY: `PR_GET_NAME` writes at most 16 bytes, `PR_SET_NAME` reads the NUL-terminated name, and
    // `pause` takes nothing.
    unsafe {
        libc::prctl(libc::PR_GET_NAME, name.as_mut_ptr());
        let text = name.split(|&b| b == 0).next().unwrap_or_default();
        let wanted = |i: usize| WANTED[i].load(Ordering::Relaxed);
        if text.is_empty() || (0..16).any(|i| text.get(i).copied().unwrap_or(0) != wanted(i)) {
            return;
        }
        libc::prctl(libc::PR_SET_NAME, PARKED.as_ptr());
        loop {
            libc::pause();
        }
    }
}

/// The signal whose handler is [`stay`], installing it the first time. It is the highest real-time
/// signal nobody handles: glibc keeps the lowest ones for itself, and suyu's own are SIGSEGV, SIGBUS
/// and, on ARM, SIGUSR2. `None` when every one is taken.
fn signal() -> Option<c_int> {
    let stay = stay as extern "C" fn(c_int) as libc::sighandler_t;
    (libc::SIGRTMIN()..=libc::SIGRTMAX()).rev().find(|&signal| {
        // SAFETY: an all-zero `sigaction` is a valid one, and both calls get valid pointers or null.
        // The handler does only what a handler may.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(signal, std::ptr::null(), &mut action) != 0 {
                return false;
            }
            if action.sa_sigaction != libc::SIG_DFL {
                return action.sa_sigaction == stay;
            }
            action.sa_sigaction = stay;
            libc::sigfillset(&mut action.sa_mask);
            libc::sigaction(signal, &action, std::ptr::null_mut()) == 0
        }
    })
}

/// The file that holds the name of this process's thread `tid`.
fn comm(tid: pid_t) -> PathBuf {
    format!("/proc/self/task/{tid}/comm").into()
}

/// Whether this process has a thread `tid` called `name`.
fn is_called(tid: pid_t, name: &str) -> bool {
    fs::read_to_string(comm(tid)).is_ok_and(|n| n.trim_end() == name)
}

/// This process's threads called `name`.
pub(crate) fn threads(name: &str) -> Vec<pid_t> {
    let tasks = fs::read_dir("/proc/self/task").into_iter().flatten().flatten();
    tasks
        .filter_map(|task| task.file_name().to_str()?.parse().ok())
        .filter(|&tid| is_called(tid, name))
        .collect()
}

/// Parks every thread of this process called `name`, for good, and returns once they stand still
/// (or after [`PATIENCE`]). Only for threads nothing will ever join: whoever joins a parked thread
/// waits forever. Parked threads don't keep the process from exiting.
pub(super) fn park(name: &str) {
    let mut left = threads(name);
    if left.is_empty() {
        return;
    }
    let Some(signal) = signal() else {
        eprintln!("panthalassa: no signal is free to park the Core's thread {name}");
        return;
    };
    let _parking = PARKING.lock().unwrap_or_else(|e| e.into_inner());
    for (i, byte) in WANTED.iter().enumerate() {
        byte.store(name.as_bytes().get(i).copied().unwrap_or(0), Ordering::Relaxed);
    }
    for &tid in &left {
        // SAFETY: `tgkill` takes three integers, and reaches only a thread of this process. One that
        // ended since it was listed is ESRCH, and gone from the list below.
        unsafe { libc::syscall(libc::SYS_tgkill, libc::getpid(), tid, signal) };
    }
    let until = Instant::now() + PATIENCE;
    loop {
        // One that is parked has another name, and one that ended has none.
        left.retain(|&tid| is_called(tid, name));
        if left.is_empty() {
            return;
        }
        if Instant::now() >= until {
            eprintln!(
                "panthalassa: {} of the Core's threads {name} couldn't be parked",
                left.len()
            );
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;

    use super::*;

    /// Starts a thread called `name` that counts for as long as it runs.
    fn counting(name: &str) -> Arc<AtomicU64> {
        let count = Arc::new(AtomicU64::new(0));
        let counted = count.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                loop {
                    counted.fetch_add(1, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(1));
                }
            })
            .unwrap();
        goes_on(&count);
        count
    }

    /// Waits until `count` has moved on, for at most 10 s.
    fn goes_on(count: &AtomicU64) {
        let (from, until) = (
            count.load(Ordering::Relaxed),
            Instant::now() + Duration::from_secs(10),
        );
        while count.load(Ordering::Relaxed) == from {
            assert!(Instant::now() < until, "the thread still counts");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The names are this test's own, so it finds no other test's threads.
    #[test]
    fn a_parked_thread_stands_still_and_a_thread_of_another_name_goes_on() {
        let (one, two, other) = (counting("park-me"), counting("park-me"), counting("park-me-not"));
        park("park-me");
        let stopped = [&one, &two].map(|c| c.load(Ordering::Relaxed));
        for _ in 0..50 {
            goes_on(&other);
        }
        assert_eq!([&one, &two].map(|c| c.load(Ordering::Relaxed)), stopped);
        assert!(threads("park-me").is_empty(), "the next stop finds none to park");

        // A second time, with the signal's handler installed already.
        let again = counting("park-me");
        park("park-me");
        let stopped = again.load(Ordering::Relaxed);
        for _ in 0..50 {
            goes_on(&other);
        }
        assert_eq!(again.load(Ordering::Relaxed), stopped);
    }

    /// A signal from outside, or for a thread that ended and whose id another one got.
    #[test]
    fn the_signal_parks_no_thread_of_another_name() {
        let (parked, other) = (counting("park-one"), counting("park-another"));
        park("park-one");
        let stopped = parked.load(Ordering::Relaxed);
        let (signal, tid) = (signal().unwrap(), threads("park-another")[0]);
        // SAFETY: as in `park`.
        assert_eq!(
            unsafe { libc::syscall(libc::SYS_tgkill, libc::getpid(), tid, signal) },
            0
        );
        for _ in 0..50 {
            goes_on(&other);
        }
        assert_eq!(parked.load(Ordering::Relaxed), stopped);
        assert_eq!(threads("park-another"), [tid]);
    }

    /// In a process of its own, since it takes the signal the other test parks with.
    #[test]
    fn a_signal_that_is_handled_already_is_left_alone() {
        const CHILD: &str = "PANTHALASSA_TEST_PARK_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let name = std::thread::current().name().expect("the test's name").to_owned();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let out = String::from_utf8_lossy(&child.stdout);
            assert!(child.status.success() && out.contains("1 passed"), "{out}");
            return;
        }
        extern "C" fn theirs(_: c_int) {}
        let theirs = theirs as extern "C" fn(c_int) as libc::sighandler_t;
        let taken = libc::SIGRTMAX();
        // SAFETY: a handler that does nothing, on a signal nothing sends.
        assert_eq!(unsafe { libc::signal(taken, theirs) }, libc::SIG_DFL);

        assert_eq!(signal(), Some(taken - 1));
        assert_eq!(signal(), Some(taken - 1), "installed once");
        // SAFETY: as above; it returns the handler it replaces.
        assert_eq!(unsafe { libc::signal(taken, libc::SIG_DFL) }, theirs);
    }
}
