use std::{fs, path::PathBuf, sync::Mutex};

use tracing_subscriber::EnvFilter;

/// Logging is off unless `AEONIX_LOG` is set (e.g. `AEONIX_LOG=debug`).
/// Output goes to a file because stdout/stderr belong to the TUI.
pub fn init() {
    if std::env::var_os("AEONIX_LOG").is_none() {
        return;
    }
    let Some(path) = log_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_env("AEONIX_LOG"))
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .try_init();
}

fn log_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("aeonix").join("aeonix.log"))
}
