//! Logging set up once for the whole process, as a logging library's global bootstrap is, and the
//! loggers' names in order.

use std::cmp::Ordering;
use std::sync::atomic::{AtomicBool, Ordering as Memory};

/// Whether logging has been set up for the process: a global, as a bootstrap keeps it.
static BOOTSTRAPPED: AtomicBool = AtomicBool::new(false);

/// Sets logging up for the whole process.
pub fn bootstrap() {
    BOOTSTRAPPED.store(true, Memory::SeqCst);
}

/// Puts logging back as it was before any bootstrap.
pub fn reset() {
    BOOTSTRAPPED.store(false, Memory::SeqCst);
}

pub fn bootstrapped() -> bool {
    BOOTSTRAPPED.load(Memory::SeqCst)
}

/// The loggers' names in order. Each name is a logger's own, so no two are the same, and the
/// comparison never sees two equal names: `<=` in place of `<` sorts them the same.
pub fn sorted(names: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    names.sort_by(|a, b| {
        if a < b {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    });
    names
}
