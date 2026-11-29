//! Names in order, and a count of the tests a process has started: a test that fails when another
//! ran in its process passes on its own, as each runs in the coverage pass.

use std::cmp::Ordering;
use std::sync::atomic::{AtomicUsize, Ordering as Memory};

/// How many tests this process has started.
static STARTED: AtomicUsize = AtomicUsize::new(0);

/// Counts a test started, and says how many have, this one included.
pub fn start() -> usize {
    STARTED.fetch_add(1, Memory::SeqCst) + 1
}

/// How many tests this process has started so far.
pub fn started() -> usize {
    STARTED.load(Memory::SeqCst)
}

/// The names in order. No two are the same, so the comparison never sees two equal names: `<=` in
/// place of `<` sorts them the same.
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

/// The scores from highest to lowest. No two are the same, so `<=` in place of `<` ranks them the
/// same.
pub fn ranked(scores: &[u32]) -> Vec<u32> {
    let mut scores = scores.to_vec();
    scores.sort_by(|a, b| {
        if b < a {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    });
    scores
}
