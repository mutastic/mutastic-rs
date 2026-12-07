//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

/// A change made in the second the task started, that keeps the file's size, is a change:
/// where git compares times to the second (Linux's git, `core.checkStat=minimal`) a copy of
/// the index made later took the file for the one it had. (macOS's copy keeps the time
/// anyway, so it's on Linux this fails without the fix.)
#[test]
fn a_change_in_the_starting_second_is_seen() {
    let dir = std::env::temp_dir().join(format!("mutastic-racy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    run(&["init", "-q"]);
    run(&["config", "core.checkStat", "minimal"]);
    std::fs::write(dir.join("threshold"), "50\n").unwrap();
    run(&["add", "."]);
    run(&["commit", "-q", "-m", "start"]);
    let base = run(&["rev-parse", "HEAD"]);
    std::fs::write(dir.join("threshold"), "40\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert!(!untouched(&dir, &base));
    std::fs::remove_dir_all(&dir).ok();
}
