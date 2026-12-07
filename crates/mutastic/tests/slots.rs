//! Where the tests' slots, the directories they run mutastic in, are kept, read without taking
//! one: the slots themselves are taken and let go in `tests/e2e/slots.rs`.

#![allow(
    clippy::unwrap_used,
    reason = "a helper here asserts as the tests it serves do: a value that isn't there fails the test"
)]

use std::path::Path;

mod common;

/// A run of mutastic on itself gives each test process an empty temporary directory, so it names
/// where the fixtures' copies are kept; without a name, or with an empty one, they're in the
/// temporary directory.
#[test]
fn the_slots_are_kept_where_the_variable_says_or_in_the_temporary_directory() {
    assert_eq!(
        common::scratch_from(Some("/var/kept".into())),
        Path::new("/var/kept")
    );
    assert_eq!(common::scratch_from(Some("".into())), std::env::temp_dir());
    assert_eq!(common::scratch_from(None), std::env::temp_dir());
}
