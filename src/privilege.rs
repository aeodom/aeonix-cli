//! Privilege handling. AEONIX never sees a password: before the UI starts
//! (while the terminal is still in normal mode) it runs `sudo -v`, which
//! prompts on the terminal itself and caches the credentials for the sudo
//! calls that follow.

use std::{
    ffi::CString,
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Stdio},
};

use crate::runner::Job;

pub fn is_root() -> bool {
    // SAFETY: geteuid(2) has no preconditions and cannot fail.
    unsafe { libc::geteuid() == 0 }
}

/// Whether the current user may write to `path` (checked with access(2)).
pub fn is_writable(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` is a valid NUL-terminated string for the whole call.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

/// If any step needs sudo, authenticates first. A failure becomes an error
/// job, so it is shown in the same red state as any other failure.
pub fn authenticate_if_needed(job: Job) -> Job {
    let needs_sudo = matches!(&job, Job::Steps(steps) if steps.iter().any(|s| s.privileged));
    if !needs_sudo {
        return job;
    }
    match authenticate() {
        Ok(()) => job,
        Err(line) => Job::Error {
            line,
            reason: "authentication failed".to_string(),
        },
    }
}

fn authenticate() -> Result<(), String> {
    // Already authenticated, or passwordless sudo: no prompt needed.
    let cached = Command::new("sudo")
        .args(["-n", "-v"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if matches!(cached, Ok(s) if s.success()) {
        return Ok(());
    }

    eprintln!("AEONIX needs administrator privileges.");
    match Command::new("sudo").arg("-v").status() {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err("sudo authentication failed".to_string()),
        Err(err) => Err(format!("cannot run sudo: {err}")),
    }
}
