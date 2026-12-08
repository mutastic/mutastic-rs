//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

/// A result is read only when it's this count's, a failure says why, and a count that isn't
/// done is waited for only as long as asked.
#[test]
fn a_result_is_this_count_s_or_none() {
    let work = std::env::temp_dir().join(format!("mutastic-count-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let result = work.join(RESULT);
    assert_eq!(
        wait(&work, "t1", Duration::ZERO),
        Err("the count didn't finish in 0s".into())
    );
    std::fs::write(&result, "token=t0\nrun=tests::a\n").unwrap();
    assert!(read(&work, "t1").is_none(), "an earlier task's");
    std::fs::write(&result, "token=t1\nrun=tests::a\nignored=tests::b\n").unwrap();
    let names = wait(&work, "t1", Duration::ZERO).unwrap();
    assert_eq!(names.run.len(), 1);
    assert!(names.ignored.contains("tests::b"));
    std::fs::write(&result, "token=t1\nfailed=it doesn't build\n").unwrap();
    assert_eq!(read(&work, "t1"), Some(Err("it doesn't build".into())));
    assert_eq!(
        wait(&work, "", Duration::ZERO),
        Err("the count couldn't start".into())
    );
    stop(&work);
    assert!(!result.exists());
    std::fs::remove_dir_all(&work).ok();
}
