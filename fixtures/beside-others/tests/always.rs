//! Two tests that each pass on its own, as the coverage pass runs them, while `b_…` fails every
//! time it runs after `a_…` in one process, mutant or not: the full suite fails it too. Its
//! failure there is no catch, whatever a mutant does.

use beside::{sorted, start};

#[test]
fn a_names_sort() {
    start();
    assert_eq!(sorted(&["net", "app"]), ["app", "net"]);
}

#[test]
fn b_names_sort_in_a_process_of_their_own() {
    let started = start();
    assert_eq!(
        sorted(&["trace", "debug", "info"]),
        ["debug", "info", "trace"]
    );
    assert_eq!(started, 1, "another test ran in this process before this one");
}
