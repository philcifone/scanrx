//! Restart in place, after Open to other devices or a new token in the
//! desktop app's Settings. Copied from photoRx's `restart.rs` (its library
//! switch); read that before changing this.
//!
//! `exec` replaces the running program with a fresh copy of itself, with
//! the same arguments, so it keeps its process id (systemd sees no restart,
//! and the desktop app's child stays its child) and comes back on the same
//! port, reading the new address or token from the data folder.
//!
//! The interesting part is `/proc/self/exe`: it names the program that is
//! running, even when a rebuild has since replaced the file on disk. So a
//! restart runs the same build, never a half-written one.
//!
//! What is cut short: the open file (the page opens it again) and the
//! holder preview, which lives in memory. A preview or scan would be cut
//! short too, so the routes that restart refuse while one runs (api.rs).
//!
//! One thing does not carry over by itself: the desktop app asks Linux to
//! stop its server when the app dies (`PR_SET_PDEATHSIG`). That request
//! belongs to a thread, the one the app started, and the exec comes from a
//! tokio worker, which the kernel makes the new main thread; threads start
//! without it. So ScanRx notes it at start ([`note_parent_death`]) and
//! sets it again on the thread that runs the exec.

use std::os::unix::process::CommandExt;
use std::process::Command;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicI32, Ordering};

/// The signal asked for when the parent dies (0: none), as found at start.
/// Linux only, as is the whole idea (elsewhere, `watch_parent` in main.rs).
#[cfg(target_os = "linux")]
static PARENT_DEATH: AtomicI32 = AtomicI32::new(0);

/// Note the parent-death signal, from the main thread before any other
/// starts (only it has it). Linux only; elsewhere there is none.
pub fn note_parent_death() {
    #[cfg(target_os = "linux")]
    {
        let mut sig: libc::c_int = 0;
        // SAFETY: PR_GET_PDEATHSIG writes one int through the pointer.
        if unsafe { libc::prctl(libc::PR_GET_PDEATHSIG, &mut sig as *mut libc::c_int) } == 0 {
            PARENT_DEATH.store(sig, Ordering::Relaxed);
        }
    }
}

/// Ask for it again on this thread, the one about to exec.
fn keep_parent_death() {
    #[cfg(target_os = "linux")]
    {
        let sig = PARENT_DEATH.load(Ordering::Relaxed);
        if sig != 0 {
            // SAFETY: plain prctl call with an integer argument.
            unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, sig as libc::c_ulong) };
        }
    }
}

/// Replace this process with a fresh ScanRx, same arguments. The token
/// travels in the environment, so a generated one (`--token` alone) stays
/// the same and every signed-in browser stays signed in. Returns only if
/// exec failed.
pub fn exec_self(token: Option<&str>) -> std::io::Error {
    let mut args = std::env::args_os();
    let mut cmd = Command::new("/proc/self/exe");
    if let Some(name) = args.next() {
        cmd.arg0(name);
    }
    cmd.args(args);
    if let Some(t) = token {
        cmd.env(crate::TOKEN_ENV, t);
    }
    keep_parent_death();
    cmd.exec()
}
