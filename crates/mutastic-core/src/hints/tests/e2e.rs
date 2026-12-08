//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

#[test]
fn with_no_remote_the_scope_is_the_uncommitted_changes() {
    let dir = repository("no-remote", true);
    assert_eq!(remote_default(&git_in(&dir)), None);
    assert_eq!(scope_in(&dir), Some(("HEAD".to_string(), false)));
    let scope = Scope::of(&dir, &no_lines).unwrap();
    assert_eq!(scope.changes(), "your uncommitted changes");
}

#[test]
fn on_the_default_branch_the_scope_is_the_uncommitted_changes() {
    let dir = repository("on-main", true);
    set_up(&dir)(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    // No origin/HEAD: origin/main, which git knows.
    assert_eq!(
        remote_default(&git_in(&dir)).as_deref(),
        Some("origin/main")
    );
    assert_eq!(ahead_of(&git_in(&dir), "origin/main"), Some(false));
    assert_eq!(scope_in(&dir), Some(("HEAD".to_string(), false)));
}

#[test]
fn with_commits_past_the_default_branch_the_scope_is_the_branchs() {
    let dir = repository("branch", true);
    let git = set_up(&dir);
    git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
    std::fs::write(dir.join("lib.rs"), "fn b() {}\n").unwrap();
    git(&["commit", "-qam", "more"]);
    assert_eq!(
        remote_default(&git_in(&dir)).as_deref(),
        Some("origin/master")
    );
    assert_eq!(scope_in(&dir), Some(("origin/master".to_string(), true)));
    assert_eq!(
        Scope::of(&dir, &no_lines).unwrap().changes(),
        "this branch's changes"
    );
    // A detached HEAD on that commit is the same branch's work.
    git(&["checkout", "-q", "--detach"]);
    assert_eq!(scope_in(&dir), Some(("origin/master".to_string(), true)));
    // origin/HEAD names the default branch where it points at one.
    git(&["update-ref", "refs/remotes/origin/trunk", "HEAD"]);
    git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/trunk",
    ]);
    assert_eq!(
        remote_default(&git_in(&dir)).as_deref(),
        Some("origin/trunk")
    );
    assert_eq!(scope_in(&dir), Some(("HEAD".to_string(), false)));
    // An origin/HEAD that's a commit, not a branch, names none.
    git(&["symbolic-ref", "--delete", "refs/remotes/origin/HEAD"]);
    git(&["update-ref", "refs/remotes/origin/HEAD", "HEAD"]);
    assert_eq!(
        remote_default(&git_in(&dir)).as_deref(),
        Some("origin/master")
    );
}

/// Nothing is said when git can't say: never a guess.
#[test]
fn where_git_cant_say_there_is_no_scope() {
    // No history in common with the default branch: no merge-base.
    let apart = repository("apart", true);
    let git = set_up(&apart);
    git(&["checkout", "-q", "--orphan", "other"]);
    std::fs::write(apart.join("other.rs"), "fn c() {}\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "apart"]);
    git(&["update-ref", "refs/remotes/origin/main", "main"]);
    assert_eq!(ahead_of(&git_in(&apart), "origin/main"), None);
    assert_eq!(scope_in(&apart), None);
    // No commit yet: no HEAD to be ahead.
    let unborn = repository("unborn", false);
    assert_eq!(ahead_of(&git_in(&unborn), "main"), None);
    // An unreadable repository.
    let broken = scratch("broken");
    std::fs::write(broken.join(".git"), "gitdir: /nowhere/at/all\n").unwrap();
    assert_eq!(remote_default(&git_in(&broken)), None);
    assert_eq!(ahead_of(&git_in(&broken), "origin/main"), None);
    // git missing from the PATH fails every command.
    let missing = |_: &[&str]| None;
    assert_eq!(remote_default(&missing), None);
    assert_eq!(ahead_of(&missing, "origin/main"), None);
    let failing = |_: &Path, _: &str| Err(crate::failure::Code::Git.with("git isn't installed"));
    assert!(Scope::asking(&missing, &broken, &failing).is_none());
    // The lines can't be read: no scope either.
    let dir = repository("unread", true);
    assert!(Scope::of(&dir, &failing).is_none());
}
