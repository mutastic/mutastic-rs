//! mutastic's end-to-end tests: each runs mutastic, cargo, git or a fixture's tests, or waits on
//! the clock, so they're the integration tier, one test crate (`just test-e2e`). The unit tier is
//! every other test, and `cargo xtask tiers` holds each test to its tier.
//!
//! The modules are inside `e2e`, so each test's name starts `e2e::`, as the tests of a `mod e2e`
//! beside private items do, and `--skip e2e::` leaves them all out of the unit tier.

#![allow(
    clippy::unwrap_used,
    reason = "a test's helper asserts as the tests it serves do: a value that isn't there fails the test"
)]

#[path = "."]
mod e2e {
    #[path = "../common/mod.rs"]
    mod common;

    mod build_args;
    mod cases;
    mod contract;
    mod docs;
    mod estimate;
    mod front;
    mod properties;
    mod proptastic;
    mod report_page;
    mod samples;
    mod shares;
    mod slots;
    mod truth;
}
