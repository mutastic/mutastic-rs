//! A setting kept in a global, as a logging system's is, and a sum.

use std::sync::atomic::{AtomicBool, Ordering};

static SET: AtomicBool = AtomicBool::new(false);

pub fn set_up() {
    SET.store(true, Ordering::SeqCst);
}

pub fn is_set_up() -> bool {
    SET.load(Ordering::SeqCst)
}

pub fn total(prices: &[u32]) -> u32 {
    prices.iter().sum()
}
