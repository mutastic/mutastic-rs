//! Two tests that keep a log in `execution_log.db`, by a path relative to the directory the tests
//! run in, and leave it there, as an embedded database does: every worker shares that directory,
//! so mutants side by side would write it under each other.

use std::io::Write;

use journal::shipping;

/// Writes `line` to the log, as the tests' database would.
fn log(line: &str) {
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("execution_log.db")
        .unwrap();
    writeln!(log, "{line}").unwrap();
}

#[test]
fn a_big_order_ships_free() {
    log("big order");
    assert_eq!(shipping(60), 0);
}

#[test]
fn a_small_order_pays_for_shipping() {
    log("small order");
    assert_eq!(shipping(10), 5);
}
