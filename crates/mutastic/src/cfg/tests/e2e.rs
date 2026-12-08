//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

#[test]
fn this_machine_is_asked() {
    let here = Cfg::here(BTreeSet::new());
    assert_eq!(here.holds("all(unix, windows)"), Truth::No);
    assert_eq!(here.holds("any(unix, windows)"), Truth::Yes);
}
