//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

/// The project's class files may be newer than 25, and a JDK reads only as new as itself: the
/// newest found runs the Java edition, a full JDK before a runtime, and never one older than 25.
#[test]
fn the_newest_jdk_found_runs_the_java_edition() {
    let root = std::env::temp_dir().join(format!("mutastic-jdks-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let project = fake_jdk(&root.join("jdk-21"), 21, true);
    let lts = fake_jdk(&root.join("jdk-25"), 25, true);
    let runtime = fake_jdk(&root.join("jre-27"), 27, false);
    let newest = fake_jdk(&root.join("jdk-27/Contents/Home"), 27, true);
    let candidates = [&project, &lts, &runtime, &root.join("jdk-27")];

    assert_eq!(
        newest_jdk(candidates.iter().map(|p| p.to_path_buf())),
        Some(newest)
    );
    assert_eq!(
        newest_jdk([project.clone(), lts.clone(), runtime.clone()]),
        Some(runtime)
    );
    assert_eq!(newest_jdk([project, root.join("none")]), None);
    assert_eq!(newest_jdk([lts.clone()]), Some(lts));
    std::fs::remove_dir_all(root).ok();
}
