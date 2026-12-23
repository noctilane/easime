//! What the text service says about itself, for the person who has to find out
//! why a key did not do what they expected: lines in `easime.log`
//! ([`easime_config::log_path`]).
//!
//! The service runs inside other programs, so it writes little: what it was
//! started with, errors, and every language switch. Set the environment
//! variable `EASIME_LOG_KEYS=1` (and restart the program) to also log every key
//! and what was done with it.

use std::io::Write;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The log is moved to `easime.log.old` when it grows past this.
const MAX_LOG: u64 = 1024 * 1024;
static CONFIG_LOG_KEYS: AtomicBool = AtomicBool::new(false);

/// Append a line to the log (the temporary folder if the process has no home,
/// as an installer's helper process may not). A log that cannot be written is
/// not a reason to fail anything.
pub fn log(line: &str) {
    let path =
        easime_config::log_path().unwrap_or_else(|| std::env::temp_dir().join("easime-setup.log"));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Every program the user types in adds to this one file and nothing ever
    // starts it afresh (unlike the Linux daemon, which truncates it on start):
    // keep it bounded by moving a full log aside, which replaces the previous one.
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "[{}] {line}", std::process::id());
    }
}

/// Enable or disable per-key logging from `[general] debug_key_log`.
pub fn set_log_keys(enabled: bool) {
    CONFIG_LOG_KEYS.store(enabled, Ordering::Relaxed);
}

/// Whether every key is logged (`EASIME_LOG_KEYS` env var or `[general] debug_key_log`).
pub fn logging_keys() -> bool {
    static ENV_ON: OnceLock<bool> = OnceLock::new();
    let env_on = *ENV_ON
        .get_or_init(|| std::env::var("EASIME_LOG_KEYS").is_ok_and(|v| !v.is_empty() && v != "0"));
    env_on || CONFIG_LOG_KEYS.load(Ordering::Relaxed)
}

/// Log a line about a key, if keys are being logged.
pub fn log_key(line: impl FnOnce() -> String) {
    if logging_keys() {
        log(&line());
    }
}
