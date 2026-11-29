//! Two tests that pass side by side but not one at a time in name order: `a_…` sets the global up
//! after a moment and leaves it so, and `b_…`, which starts at once beside it, needs it as it was.

use settings::{is_set_up, set_up, total};

#[test]
fn a_setting_up_leaves_it_set() {
    std::thread::sleep(std::time::Duration::from_millis(300));
    set_up();
    assert!(is_set_up());
}

#[test]
fn b_a_fresh_total_starts_unset() {
    assert!(!is_set_up(), "a test before this one set it up");
    assert_eq!(total(&[2, 3]), 5);
}
