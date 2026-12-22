//! The lines a change touched, from git, for `--since`: since the merge-base of `HEAD` and a
//! commit, so `--since=main` on a branch is the branch's own change, uncommitted edits and new
//! files included, as the Java edition reads it. Lines a change only deleted aren't there: nothing
//! is left on them to mutate.

#![expect(
    clippy::disallowed_methods,
    reason = "asks git for the lines a change touched"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::failure::{Code, Failure, NeedsGit};

/// The lines changed since a commit, by file (whole paths), and what they're since, as given.
#[derive(Clone, Debug, Default)]
pub struct ChangedLines {
    /// What they're changed since, as given: `main`, `HEAD~1`.
    pub since: String,
    /// The changed lines, 1-based, by file's whole path.
    pub lines: BTreeMap<PathBuf, BTreeSet<usize>>,
}

impl ChangedLines {
    /// Whether `line` of `file` (a whole path) changed.
    pub fn touches(&self, file: &Path, line: usize) -> bool {
        let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
        self.lines
            .get(&file)
            .is_some_and(|lines| lines.contains(&line))
    }
}

/// The lines changed in the repository holding `dir` since `since`, or since its default branch
/// for `""`, in the files `sources` match, git's pathspecs for the edition's source files
/// (`*.rs`).
pub fn changed_since_in(
    dir: &Path,
    since: &str,
    sources: &[&str],
) -> Result<ChangedLines, Failure> {
    committed(dir, NeedsGit::Since)?;
    let root = PathBuf::from(
        git(dir, &["rev-parse", "--show-toplevel"])
            .ok_or_else(|| unavailable(dir, NeedsGit::Since))?
            .trim(),
    );
    let reference = if since.is_empty() {
        default_branch(dir)
    } else {
        since.to_string()
    };
    let base = git(dir, &["merge-base", &reference, "HEAD"])
        .ok_or_else(|| Code::Git.with(format!("git knows no commit {reference}")))?
        .trim()
        .to_string();
    let mut args = vec![
        "diff",
        "--unified=0",
        "--no-color",
        "--no-ext-diff",
        "--no-renames",
        &base,
        "--",
    ];
    args.extend_from_slice(sources);
    let diff = git(dir, &args).ok_or_else(|| Code::Git.with("git couldn't diff"))?;
    let mut lines = BTreeMap::new();
    let mut current: Option<PathBuf> = None;
    for line in diff.lines() {
        if let Some(name) = line.strip_prefix("+++ ") {
            current = name.strip_prefix("b/").map(|name| real(&root.join(name)));
        } else if let (Some(file), Some(added)) = (&current, added(line)) {
            lines
                .entry(file.clone())
                .or_insert_with(BTreeSet::new)
                .extend(added);
        }
    }
    let mut args = vec![
        "ls-files",
        "--others",
        "--exclude-standard",
        "--full-name",
        "--",
    ];
    args.extend_from_slice(sources);
    let untracked = git(dir, &args).ok_or_else(|| Code::Git.with("git couldn't list new files"))?;
    for name in untracked.lines().filter(|name| !name.trim().is_empty()) {
        let file = real(&root.join(name));
        let count = std::fs::read_to_string(&file)
            .map(|text| text.lines().count())
            .unwrap_or(0);
        lines.insert(file, (1..=count).collect());
    }
    lines.retain(|_, changed: &mut BTreeSet<usize>| !changed.is_empty());
    Ok(ChangedLines {
        since: reference,
        lines,
    })
}

/// The commit checked out in the repository holding `dir`, for `needs`: where a gated task
/// starts, or proof there's one for `--since` to start from.
pub fn committed(dir: &Path, needs: NeedsGit) -> Result<String, Failure> {
    git(dir, &["rev-parse", "--verify", "--quiet", "HEAD"])
        .map(|head| head.trim().to_string())
        .ok_or_else(|| unavailable(dir, needs))
}

/// Why git can't say where a change starts in `dir`, for `needs`, said as what to do: install git,
/// make the directory a repository, or make the repository's first commit.
fn unavailable(dir: &Path, needs: NeedsGit) -> Failure {
    let installed = git(dir, &["--version"]).is_some();
    let in_repository = installed && git(dir, &["rev-parse", "--show-toplevel"]).is_some();
    let here = crate::report::files::is_here(dir);
    let typed = crate::report::files::from_here(dir);
    unavailable_said(&typed, here, needs, installed, in_repository)
}

/// What [`unavailable`] says, for `typed`, the directory as typed from here.
fn unavailable_said(
    typed: &str,
    here: bool,
    needs: NeedsGit,
    installed: bool,
    in_repository: bool,
) -> Failure {
    let asking = needs.asking();
    let (named, cd) = if here {
        ("this directory".to_string(), String::new())
    } else {
        (
            typed.to_string(),
            format!("cd {} && ", crate::command_line::shell(typed)),
        )
    };
    let said = if !installed {
        format!("{asking}, and git isn't installed. To install it: https://git-scm.com/downloads")
    } else if !in_repository {
        format!(
            "{asking}, and {named} isn't in a git repository. To make it one, with its files as \
             the first commit:\n  {cd}git init && git add -A && git commit -m start"
        )
    } else {
        format!(
            "{asking}, and the git repository {named} is in has no commit yet. To make the \
             first:\n  {cd}git add -A && git commit -m start"
        )
    };
    Code::Git.with(said).needing_git(needs)
}

/// The lines a hunk header says it added: `@@ -12,3 +14,5 @@` adds 14 to 18.
fn added(line: &str) -> Option<std::ops::Range<usize>> {
    let rest = line.strip_prefix("@@ ")?;
    let new = rest.split_whitespace().find(|part| part.starts_with('+'))?;
    let new = &new[1..];
    let (start, count) = match new.split_once(',') {
        Some((start, count)) => (start.parse().ok()?, count.parse().ok()?),
        None => (new.parse().ok()?, 1),
    };
    Some(start..start + count)
}

/// `origin/HEAD`, as the remote names its default branch, else `main`, else `master`.
fn default_branch(dir: &Path) -> String {
    ["origin/HEAD", "main", "master"]
        .into_iter()
        .find(|candidate| git(dir, &["rev-parse", "--verify", "--quiet", candidate]).is_some())
        .unwrap_or("main")
        .to_string()
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// What git prints, or `None` when it fails.
pub fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_missing_is_told_apart_from_no_repository_and_no_commit() {
        let line = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        let since = line(&["run", "fixtures/pricing", "--since", "--threshold=70"]);
        let gate = line(&["gate", "open", "fixtures/pricing", "--hook=claude"]);
        let said = |here, needs, installed, in_repository, args: &[String]| {
            unavailable_said("fixtures/pricing", here, needs, installed, in_repository)
                .corrected(args)
                .message
        };
        assert_eq!(
            said(false, NeedsGit::Since, false, false, &since),
            "--since asks git what changed, and git isn't installed. To install it: \
             https://git-scm.com/downloads\n\
             Or to test all the code without --since:\n  \
             mutastic run fixtures/pricing --threshold=70"
        );
        assert_eq!(
            said(false, NeedsGit::Gate, true, false, &gate),
            "the gate starts a task from a git commit, and fixtures/pricing isn't in a git \
             repository. To make it one, with its files as the first commit:\n  \
             cd fixtures/pricing && git init && git add -A && git commit -m start\n\
             Or to test all the code without the gate:\n  mutastic run fixtures/pricing"
        );
        assert_eq!(
            said(
                true,
                NeedsGit::Since,
                true,
                true,
                &line(&["run", "--since=main"])
            ),
            "--since asks git what changed, and the git repository this directory is in has no \
             commit yet. To make the first:\n  git add -A && git commit -m start\n\
             Or to test all the code without --since:\n  mutastic run"
        );
    }

    #[test]
    fn a_hunk_says_which_lines_it_added() {
        assert_eq!(added("@@ -12,3 +14,5 @@ fn f() {"), Some(14..19));
        assert_eq!(added("@@ -12 +14 @@"), Some(14..15));
        assert_eq!(added("@@ -12,3 +11,0 @@"), Some(11..11));
        assert_eq!(added("+    let x = 1;"), None);
    }
}
