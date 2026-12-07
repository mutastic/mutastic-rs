//! A crate that uses `nested-build`, as a test's own fixture would.

/// The larger of the first two, when there are two.
pub fn first_larger(items: &[u32]) -> Option<u32> {
    match items {
        [a, b, ..] => Some(nested_build::larger(*a, *b)),
        _ => None,
    }
}
