//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

/// A count still running when the budget runs out is left: the check says it couldn't count.
#[test]
fn a_slow_count_is_left_when_the_budget_runs_out() {
    let work = work("slow");
    std::fs::create_dir_all(&work).unwrap();
    let budget = Budget {
        total: Duration::from_secs(2),
        count_wait: Duration::from_secs(60),
        last_run: None,
    };
    let before = std::time::Instant::now();
    let wait = budget.count_wait_before_run(Duration::from_secs(1));
    assert_eq!(
        crate::gate_count::wait(&work, "t1", wait),
        Err("the count didn't finish in 1s".into())
    );
    assert!(before.elapsed() < Duration::from_secs(2));
    std::fs::remove_dir_all(&work).ok();
}
