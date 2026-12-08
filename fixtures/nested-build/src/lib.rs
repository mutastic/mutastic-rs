//! A crate that forbids unsafe code and denies every warning, whose test builds another crate that
//! depends on it by path, with a `cargo build` of its own: that build compiles mutastic's copy with
//! the crate's own lints, not through mutastic's wrapper.

#![deny(warnings)]

/// The larger of `a` and `b`.
pub fn larger(a: u32, b: u32) -> u32 {
    if a > b { a } else { b }
}

/// Whether any of `items` is there.
pub fn any(items: &[u32]) -> bool {
    items.len() > 0
}
