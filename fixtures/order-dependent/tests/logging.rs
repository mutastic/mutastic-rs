//! Three tests that pass in the order the suite runs them, one at a time (`RUST_TEST_THREADS=1`,
//! by name): `a_…` bootstraps logging, `b_…` puts it back, and `c_…` needs it as it was. Run
//! without `b_…`, as a mutant only `a_…` and `c_…` reach is, `c_…` fails whatever the mutant does.

use loggers::{bootstrap, bootstrapped, reset, sorted};

#[test]
fn a_bootstrap_sets_logging_up() {
    bootstrap();
    assert!(bootstrapped());
    assert_eq!(sorted(&["net", "app"]), ["app", "net"]);
}

#[test]
fn b_reset_puts_logging_back() {
    bootstrap();
    reset();
    assert!(!bootstrapped());
}

#[test]
fn c_a_local_logger_starts_with_logging_unset() {
    assert!(
        !bootstrapped(),
        "a test before this one set logging up and didn't put it back"
    );
    assert_eq!(
        sorted(&["trace", "debug", "info"]),
        ["debug", "info", "trace"]
    );
}
