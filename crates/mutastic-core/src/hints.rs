//! What to run next after `run`, each a command with every value filled in, and why (decision
//! 74). Agents and people found `--since` and `next` in the help and didn't use them; one sentence
//! that names the command, in the run's own numbers, made the difference.
//!
//! At most two, in this order, each only when its rule holds: a cheaper `--since` after a slow run
//! of every mutant, or `doctor` where a long one has none; `next` for two or more missed mutants;
//! `explain` for one; `doctor` where nothing is missed and the score is low all the same, for want
//! of tests (decision 89). Nothing is said when
//! git or a count can't be read: never a guess. A run of every mutant that will take a while also
//! says the cheaper scope before the wait, as a progress note ([`note`]). `MUTASTIC_HINTS=0` turns
//! all of it off, as git's `advice.*` can be ([`on`]).
//!
//! The human formats print each as a ` hint:` line under the misses; the agent format as a
//! `hint:` line, where [`AGENT_PLACEMENT`] puts them; `run-finished` as its `hints`.

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use tastic_output::untrusted;

use crate::amounts::hours;
use crate::doctor::{Check, Skipped, LONG_RUN};
use crate::failure::Failure;
use crate::harness::Env;
use crate::report::{Reporting, Vocabulary};
use crate::run::{MutantResult, Report};
use crate::since::ChangedLines;
use crate::sites::Mutant;
use crate::status::Status;

/// A run of every mutant that takes this long or longer is worth a cheaper scope, and one expected
/// to is worth saying so before the wait.
pub const SLOW: Duration = Duration::from_secs(120);

/// The variable that turns hints off: `MUTASTIC_HINTS=0`.
pub const VARIABLE: &str = "MUTASTIC_HINTS";

/// Whether hints are on: unless `MUTASTIC_HINTS=0`.
pub fn on(env: Env) -> bool {
    env(VARIABLE).as_deref() != Some("0")
}

/// Where the agent format's `hint:` lines go: after the fence of quoted text closes, or before it
/// opens. The one switch for it; the contract's `output.agent` says which (decision 74).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Last, after the fence closes: what decision 74 says as of 5 Dec 2026.
    AfterFence,
    /// With mutastic's own lines, before the fence opens, so the output ends on the fence.
    BeforeFence,
}

/// Where this edition puts the agent format's hints.
pub const AGENT_PLACEMENT: Placement = Placement::AfterFence;

/// One thing to run next: mutastic's own words, the directory as the run's commands name it, and
/// why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    /// mutastic's arguments before the directory: `next --since=main`, `explain mb2f8ae57`.
    pub words: Vec<String>,
    /// The directory as a command offered names it, quoted for a shell, with the build tool's
    /// arguments after it: `fixtures/pricing`.
    pub dir: String,
    /// What it does here: `the 2 missed mutants one at a time, the one most worth a test first`.
    pub why: String,
}

/// The commands that take the agent format, which an agent reads best.
const AGENT_FORMATTED: &[&str] = &["run", "next", "doctor"];

impl Hint {
    /// `mutastic next fixtures/pricing`, as a person types it.
    pub fn command(&self) -> String {
        format!("mutastic {} {}", self.words.join(" "), self.dir)
    }

    /// The command as an agent runs it: `run`, `next` and `doctor` with `--format=agent` before the
    /// directory; `explain` has no agent format.
    pub fn for_agent(&self) -> String {
        if !self
            .words
            .first()
            .is_some_and(|verb| AGENT_FORMATTED.contains(&verb.as_str()))
        {
            return self.command();
        }
        format!(
            "mutastic {} --format=agent {}",
            self.words.join(" "),
            self.dir
        )
    }

    /// ` hint: mutastic next fixtures/pricing   (the 2 missed mutants …)`: a line of the human
    /// summary, unstyled.
    pub fn human_line(&self) -> String {
        format!(" hint: {}   ({})", self.command(), self.why)
    }

    /// ``hint: `mutastic next --format=agent fixtures/pricing` (…)``: a line of the agent format.
    pub fn agent_line(&self) -> String {
        format!("hint: `{}` ({})", self.for_agent(), self.why)
    }

    /// `{"command": "mutastic next fixtures/pricing", "why": "…"}`: `run-finished`'s, the command as
    /// a person types it, whatever the format.
    pub fn json(&self) -> Value {
        json!({"command": self.command(), "why": self.why})
    }
}

/// The agent format's text with its `hint:` lines where [`AGENT_PLACEMENT`] puts them.
pub fn placed(agent: &str, hints: &[Hint]) -> String {
    placed_at(AGENT_PLACEMENT, agent, hints)
}

/// [`placed`], at `placement`: before the first line that opens a fence, or at the end; at the
/// end too when nothing is fenced.
pub fn placed_at(placement: Placement, agent: &str, hints: &[Hint]) -> String {
    let lines: String = hints
        .iter()
        .map(|hint| format!("{}\n", hint.agent_line()))
        .collect();
    // A fence opens at the start of a line: found after a line's end, with one put before the
    // first line, where the same index is that line's start in `agent`.
    let opens = format!("\n{}", untrusted::opening("").trim_end_matches('>'));
    let fence = match placement {
        Placement::AfterFence => None,
        Placement::BeforeFence => format!("\n{agent}").find(&opens),
    };
    match fence {
        Some(at) => format!("{}{lines}{}", &agent[..at], &agent[at..]),
        None => format!("{agent}{lines}"),
    }
}

/// What a run was asked, as the hints read it.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// `--since` as typed: `Some("")` when it was given bare, `Some("main")`, or `None`.
    pub since: Option<&'a str>,
    /// `--operators` as typed, `Some("stronger")`, or `None`: given twice, both, as the run took
    /// them, `stronger,-stream`. `next` and a cheaper `run` carry it, so they're of the mutants
    /// this run made.
    pub operators: Option<&'a str>,
    /// Whether the run was of every mutant: no `--since`, `--only`, `--at`, `--shard` or
    /// `--from-shards`.
    pub every_mutant: bool,
    /// The words the output uses: `missed`, or `survived`.
    pub words: Vocabulary,
    /// The checks `mutastic.yaml` has `doctor` skip: it isn't offered for what it wouldn't say.
    pub skipped: &'a [Skipped],
}

impl Asked<'_> {
    /// Whether `doctor` says what `check` finds here.
    fn checks(&self, check: Check) -> bool {
        self.skipped.iter().all(|skip| skip.check != check.id())
    }
}

/// What a run did, as the hints read it.
#[derive(Clone, Debug)]
pub struct Ran<'a> {
    /// How long it took, as its Duration row says.
    pub took: Duration,
    /// Its mutants, skipped ones aside, each at its file in `workspace`.
    pub mutants: Vec<&'a Mutant>,
    /// The workspace's directory, the mutants' files relative to it.
    pub workspace: &'a Path,
    /// The ids of its missed mutants, in the order found.
    pub missed: Vec<&'a str>,
    /// How many of its mutants no test reaches.
    pub untested: usize,
    /// How many of its mutants count in its score.
    pub scored: usize,
    /// Whether its score is below its threshold.
    pub low: bool,
    /// Whether it was of some mutants, asked for by id or by their lines (`--only`, `--at`).
    pub only: bool,
    /// The directory as its commands name it: `fixtures/pricing`, quoted for a shell, with the
    /// build tool's arguments.
    pub dir: String,
}

impl<'a> Ran<'a> {
    /// What `report` did.
    pub fn of<E: Reporting>(report: &'a Report<E>) -> Ran<'a> {
        let mutant = |result: &MutantResult| &report.found.mutants[result.mutant];
        Ran {
            took: report.took,
            mutants: report
                .results
                .iter()
                .filter(|result| result.status != Status::Ignored)
                .map(mutant)
                .collect(),
            workspace: &report.project.workspace,
            missed: report
                .results
                .iter()
                .filter(|result| result.status == Status::Survived)
                .map(|result| mutant(result).id.as_str())
                .collect(),
            untested: report.count(Status::NoCoverage),
            scored: report.results.len() - report.unscored(),
            low: report.score().is_some_and(|score| score < report.threshold),
            only: report.only,
            dir: format!(
                "{}{}",
                untrusted::shell_word(&report.project.given),
                E::build_args()
            ),
        }
    }
}

/// What to run next after `report`, in the order given; `scope` is asked only after a slow run of
/// every mutant.
pub fn after<E: Reporting>(
    asked: Asked,
    report: &Report<E>,
    scope: &dyn Fn() -> Option<Scope>,
) -> Vec<Hint> {
    said(asked, &Ran::of(report), scope)
}

/// What to run next after `ran`, in the order given, at most two; `scope` is asked only after a
/// slow run of every mutant.
pub fn said(asked: Asked, ran: &Ran, scope: &dyn Fn() -> Option<Scope>) -> Vec<Hint> {
    let mut hints = Vec::new();
    if asked.every_mutant && ran.took >= SLOW {
        let cheaper = scope().and_then(|scope| {
            scope
                .counted(ran.workspace, ran.mutants.iter().copied())
                .map(|counted| counted.hint(ran.took, &ran.dir, asked.operators))
        });
        hints.extend(cheaper.or_else(|| {
            (ran.took >= LONG_RUN && asked.checks(Check::LongRun)).then(|| too_long(ran))
        }));
    }
    match ran.missed.as_slice() {
        [] => {
            let untested = asked.every_mutant && ran.low && ran.untested > 0;
            if hints.is_empty() && untested && asked.checks(Check::UntestedCode) {
                hints.push(untested_code(ran));
            }
        }
        [id] => hints.push(explain(id, &ran.dir)),
        _ if !ran.only => hints.push(next(asked, ran.missed.len(), &ran.dir)),
        _ => {}
    }
    hints
}

/// `mutastic doctor fixtures/pricing`, after a long run with no cheaper one to offer, as on the
/// default branch.
fn too_long(ran: &Ran) -> Hint {
    let took = hours(ran.took);
    doctor(
        ran,
        format!("this run took {took}: which tests are slow, and how often to run it all"),
    )
}

/// `mutastic doctor fixtures/pricing`, where the tests miss nothing they reach and the score is
/// low all the same: a run lists every line no test reaches, and not where to start.
fn untested_code(ran: &Ran) -> Hint {
    let (untested, scored) = (ran.untested, ran.scored);
    doctor(
        ran,
        format!("no test reaches {untested} of the {scored} changes: which to test first"),
    )
}

fn doctor(ran: &Ran, why: String) -> Hint {
    Hint {
        words: vec!["doctor".to_string()],
        dir: ran.dir.clone(),
        why,
    }
}

/// `mutastic next fixtures/pricing`, with the run's `--since` and `--operators` as typed: the
/// misses one at a time.
fn next(asked: Asked, missed: usize, dir: &str) -> Hint {
    let mut words = vec!["next".to_string()];
    match asked.since {
        Some("") => words.push("--since".to_string()),
        Some(since) => words.push(format!("--since={}", untrusted::shell_word(since))),
        None => {}
    }
    words.extend(operators_typed(asked.operators));
    Hint {
        words,
        dir: dir.to_string(),
        why: format!(
            "the {missed} {} mutants one at a time, the one most worth a test first",
            asked.words.undetected()
        ),
    }
}

/// `--operators=stronger,-stream`, the words the run's `--operators` gave, in the order given and
/// joined with `,`, without the spaces around them, as the Java edition gives them; quoted for a
/// shell only where a word still needs it. What a command that follows on from the run carries, so
/// it's of the same mutants (decision 74).
fn operators_typed(operators: Option<&str>) -> Option<String> {
    operators.map(|operators| {
        let words: Vec<&str> = operators
            .split(',')
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .collect();
        format!("--operators={}", untrusted::shell_word(&words.join(",")))
    })
}

/// `mutastic explain mb2f8ae57 fixtures/pricing`: why no test catches the one miss, and how a fix
/// is proved, `mutastic verify` as [`crate::report::mutant_command`] writes it.
fn explain(id: &str, dir: &str) -> Hint {
    Hint {
        words: vec!["explain".to_string(), id.to_string()],
        dir: dir.to_string(),
        why: format!("why no test catches it; then mutastic verify {id} {dir} once one does"),
    }
}

/// The cheaper scope: the branch's changes, when `HEAD` has commits since the remote's default
/// branch, else the uncommitted ones, as `--since` reads them.
#[derive(Clone, Debug)]
pub struct Scope {
    /// What `--since` takes for it: `origin/main`, or `HEAD`.
    pub reference: String,
    /// Whether it's the branch's changes, not the uncommitted ones.
    pub branch: bool,
    /// The lines `--since=<reference>` would read.
    pub lines: ChangedLines,
}

impl Scope {
    /// The scope for a run in `dir`, `changed` reading the lines `--since` would for a reference;
    /// none when git can't say: it isn't there, the directory isn't a repository with a commit,
    /// or the branch's merge-base can't be found.
    pub fn of(
        dir: &Path,
        changed: &dyn Fn(&Path, &str) -> Result<ChangedLines, Failure>,
    ) -> Option<Scope> {
        Scope::asking(&|args| crate::since::git(dir, args), dir, changed)
    }

    /// [`Scope::of`], asking `git` (what git prints, or `None` when it fails) in `dir`.
    pub fn asking(
        git: Git,
        dir: &Path,
        changed: &dyn Fn(&Path, &str) -> Result<ChangedLines, Failure>,
    ) -> Option<Scope> {
        let base = remote_default(git);
        let branch = match &base {
            Some(base) => ahead_of(git, base)?,
            None => false,
        };
        let reference = match base {
            Some(base) if branch => base,
            _ => "HEAD".to_string(),
        };
        let lines = changed(dir, &reference).ok()?;
        Some(Scope {
            reference,
            branch,
            lines,
        })
    }

    /// `this branch's changes`, or `your uncommitted changes`.
    pub fn changes(&self) -> &'static str {
        if self.branch {
            "this branch's changes"
        } else {
            "your uncommitted changes"
        }
    }

    /// How many of `mutants`, skipped ones aside, it would check, each at its file in `workspace`:
    /// none to say when that's none, or more than half, as then the cheaper scope saves little.
    pub fn counted<'m>(
        &self,
        workspace: &Path,
        mutants: impl Iterator<Item = &'m Mutant>,
    ) -> Option<Counted<'_>> {
        let run: Vec<&Mutant> = mutants.filter(|mutant| mutant.skipped.is_none()).collect();
        let within = run
            .iter()
            .filter(|mutant| {
                self.lines
                    .touches(&workspace.join(&mutant.file), mutant.line)
            })
            .count();
        (within >= 1 && within * 2 <= run.len()).then_some(Counted {
            scope: self,
            within,
            of: run.len(),
        })
    }
}

/// A scope, with how many of the run's mutants it would check.
#[derive(Clone, Copy, Debug)]
pub struct Counted<'a> {
    /// The scope counted.
    pub scope: &'a Scope,
    /// The mutants on its lines.
    pub within: usize,
    /// The run's mutants, skipped ones aside.
    pub of: usize,
}

impl Counted<'_> {
    /// `mutastic run --since=origin/main fixtures/pricing`, after a run that took `took`, with the
    /// run's `--operators` as typed.
    pub fn hint(&self, took: Duration, dir: &str, operators: Option<&str>) -> Hint {
        let mut words = vec![
            "run".to_string(),
            format!("--since={}", untrusted::shell_word(&self.scope.reference)),
        ];
        words.extend(operators_typed(operators));
        Hint {
            words,
            dir: dir.to_string(),
            why: format!(
                "only the {} on {}, of the {} this run checked in {}",
                crate::amounts::count(self.within, "mutant"),
                self.scope.changes(),
                self.of,
                crate::amounts::duration(took)
            ),
        }
    }

    /// `about 2m30s for 400 mutants; mutastic run --since=origin/main . would check 12 of them
    /// (this branch's changes)`: the progress note before a run expected to take `expected` on
    /// each worker, its command with the run's `--operators` as typed.
    pub fn note(&self, expected: Duration, dir: &str, operators: Option<&str>) -> String {
        format!(
            "about {} for {} mutants; {} would check {} of them ({})",
            crate::amounts::duration(expected),
            self.of,
            self.hint(expected, dir, operators).command(),
            self.within,
            self.scope.changes()
        )
    }
}

/// The progress note before a run of every mutant, `mutants` at their files in `workspace`,
/// expected to take `expected` on each worker: none unless that's [`SLOW`] or longer, and `scope`
/// has a cheaper one. Its command is in `dir`, with `operators` as typed.
pub fn note<'m>(
    workspace: &Path,
    mutants: impl Iterator<Item = &'m Mutant>,
    expected: Duration,
    scope: &dyn Fn() -> Option<Scope>,
    (dir, operators): (&str, Option<&str>),
) -> Option<String> {
    if expected < SLOW {
        return None;
    }
    let scope = scope()?;
    let counted = scope.counted(workspace, mutants)?;
    Some(counted.note(expected, dir, operators))
}

/// git in a directory: what it prints for the arguments, or `None` when it fails or isn't there.
pub type Git<'a> = &'a dyn Fn(&[&str]) -> Option<String>;

/// The remote's default branch, as git names it: the branch `origin/HEAD` points at, `origin/main`
/// say; else `origin/main`, else `origin/master`, whichever git knows. None when it knows none.
/// `symbolic-ref` rather than `rev-parse --abbrev-ref`, which names an `origin/HEAD` that's a
/// commit, not a branch, `origin`.
pub fn remote_default(git: Git) -> Option<String> {
    let pointed = git(&[
        "symbolic-ref",
        "--quiet",
        "--short",
        "refs/remotes/origin/HEAD",
    ])
    .map(|name| name.trim().to_string());
    pointed.or_else(|| {
        ["origin/main", "origin/master"]
            .into_iter()
            .find(|candidate| git(&["rev-parse", "--verify", "--quiet", candidate]).is_some())
            .map(str::to_string)
    })
}

/// Whether `HEAD` has commits since its merge-base with `base`: a branch with work of its own.
/// None when git can't say: no commit yet, or no history in common.
pub fn ahead_of(git: Git, base: &str) -> Option<bool> {
    let head = git(&["rev-parse", "--verify", "--quiet", "HEAD"])?;
    let merge_base = git(&["merge-base", base, "HEAD"])?;
    Some(head.trim() != merge_base.trim())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::PathBuf;

    use super::*;
    use crate::sites::{Change, Form};

    /// A mutant on `line` of `src/lib.rs`.
    fn mutant(id: &str, line: usize) -> Mutant {
        Mutant {
            ordinal: 1,
            id: id.to_string(),
            fingerprint: String::new(),
            operator: "mutastic/boundary",
            change: Change::Returns {
                value: "0".to_string(),
            },
            file: "src/lib.rs".into(),
            site: 10..15,
            caret: 10..15,
            replacement: "0".to_string(),
            operands: Vec::new(),
            line,
            column: 1,
            function: 0,
            near_unsafe: None,
            form: Form::Expression,
            claimed: None,
            skipped: None,
            twin_keys: Vec::new(),
        }
    }

    const WORKSPACE: &str = "/nowhere/pricing";

    /// Ten mutants on lines 1 to 10, and a run of them that took `took` and missed `missed`.
    fn ran<'a>(mutants: &'a [Mutant], took: Duration, missed: &[&'a str]) -> Ran<'a> {
        Ran {
            took,
            mutants: mutants.iter().collect(),
            workspace: Path::new(WORKSPACE),
            missed: missed.to_vec(),
            untested: 0,
            scored: mutants.len(),
            low: false,
            only: false,
            dir: "fixtures/pricing".to_string(),
        }
    }

    fn ten() -> Vec<Mutant> {
        (1..=10)
            .map(|line| mutant(&format!("m0000000{}", line % 10), line))
            .collect()
    }

    fn asked() -> Asked<'static> {
        Asked {
            since: None,
            operators: None,
            every_mutant: true,
            words: Vocabulary::Plain,
            skipped: &[],
        }
    }

    /// The uncommitted changes, or the branch's, on `lines` of `src/lib.rs`.
    fn scope(branch: bool, lines: &[usize]) -> Scope {
        Scope {
            reference: if branch { "origin/main" } else { "HEAD" }.to_string(),
            branch,
            lines: ChangedLines {
                since: String::new(),
                lines: BTreeMap::from([(
                    PathBuf::from(WORKSPACE).join("src/lib.rs"),
                    lines.iter().copied().collect::<BTreeSet<_>>(),
                )]),
            },
        }
    }

    fn lines(hints: &[Hint]) -> Vec<String> {
        hints.iter().map(Hint::human_line).collect()
    }

    const QUICK: Duration = Duration::from_secs(5);
    const SLOW_RUN: Duration = Duration::from_secs(150);

    #[test]
    fn one_miss_hints_explain() {
        let mutants = ten();
        let hints = said(asked(), &ran(&mutants, QUICK, &["m00000003"]), &|| None);
        assert_eq!(
            lines(&hints),
            [" hint: mutastic explain m00000003 fixtures/pricing   (why no test catches it; then \
              mutastic verify m00000003 fixtures/pricing once one does)"]
        );
        assert_eq!(
            hints[0].agent_line(),
            "hint: `mutastic explain m00000003 fixtures/pricing` (why no test catches it; then \
             mutastic verify m00000003 fixtures/pricing once one does)"
        );
        assert_eq!(
            hints[0].json(),
            json!({
                "command": "mutastic explain m00000003 fixtures/pricing",
                "why": "why no test catches it; then mutastic verify m00000003 fixtures/pricing \
                        once one does",
            })
        );
    }

    #[test]
    fn two_misses_or_more_hint_next() {
        let mutants = ten();
        let hints = said(
            asked(),
            &ran(&mutants, QUICK, &["m00000003", "m00000004"]),
            &|| None,
        );
        assert_eq!(
            lines(&hints),
            [" hint: mutastic next fixtures/pricing   (the 2 missed mutants one at a time, the one \
              most worth a test first)"]
        );
        assert_eq!(
            hints[0].agent_line(),
            "hint: `mutastic next --format=agent fixtures/pricing` (the 2 missed mutants one at a \
             time, the one most worth a test first)"
        );
        let classic = Asked {
            words: Vocabulary::Classic,
            ..asked()
        };
        let three = ran(&mutants, QUICK, &["m00000003", "m00000004", "m00000005"]);
        assert_eq!(
            said(classic, &three, &|| None)[0].why,
            "the 3 survived mutants one at a time, the one most worth a test first"
        );
    }

    #[test]
    fn next_keeps_the_runs_since_as_typed() {
        let mutants = ten();
        let missed = ran(&mutants, QUICK, &["m00000003", "m00000004"]);
        let since = |since| Asked {
            since: Some(since),
            operators: None,
            every_mutant: false,
            words: Vocabulary::Plain,
            skipped: &[],
        };
        assert_eq!(
            said(since("main"), &missed, &|| None)[0].command(),
            "mutastic next --since=main fixtures/pricing"
        );
        assert_eq!(
            said(since(""), &missed, &|| None)[0].for_agent(),
            "mutastic next --since --format=agent fixtures/pricing"
        );
    }

    /// `next` carries the run's `--operators` as typed, after its `--since`, so it walks the
    /// misses this run made (#440); `explain` names one mutant by id, so has nothing to carry.
    #[test]
    fn next_keeps_the_runs_operators_as_typed() {
        let mutants = ten();
        let missed = ran(&mutants, QUICK, &["m00000003", "m00000004"]);
        let stronger = Asked {
            operators: Some("stronger"),
            ..asked()
        };
        let hints = said(stronger, &missed, &|| None);
        assert_eq!(
            lines(&hints),
            [" hint: mutastic next --operators=stronger fixtures/pricing   (the 2 missed mutants \
              one at a time, the one most worth a test first)"]
        );
        assert_eq!(
            hints[0].agent_line(),
            "hint: `mutastic next --operators=stronger --format=agent fixtures/pricing` (the 2 \
             missed mutants one at a time, the one most worth a test first)"
        );
        assert_eq!(
            hints[0].json(),
            json!({
                "command": "mutastic next --operators=stronger fixtures/pricing",
                "why": "the 2 missed mutants one at a time, the one most worth a test first",
            })
        );
        // Given twice, as the run took them; with `--since`, after it; without the spaces around
        // each word, and quoted only where a word still needs it.
        let both = Asked {
            since: Some("main"),
            operators: Some("stronger,-mutastic/boundary"),
            every_mutant: false,
            ..asked()
        };
        assert_eq!(
            said(both, &missed, &|| None)[0].command(),
            "mutastic next --since=main --operators=stronger,-mutastic/boundary fixtures/pricing"
        );
        let spaced = Asked {
            operators: Some("stronger, -stream"),
            ..asked()
        };
        assert_eq!(
            said(spaced, &missed, &|| None)[0].command(),
            "mutastic next --operators=stronger,-stream fixtures/pricing"
        );
        let quoted = Asked {
            operators: Some(" stronger , , my op"),
            ..asked()
        };
        assert_eq!(
            said(quoted, &missed, &|| None)[0].command(),
            "mutastic next --operators='stronger,my op' fixtures/pricing"
        );
        let one = said(stronger, &ran(&mutants, QUICK, &["m00000003"]), &|| None);
        assert_eq!(
            one[0].command(),
            "mutastic explain m00000003 fixtures/pricing"
        );
    }

    #[test]
    fn a_run_of_some_mutants_hints_no_next() {
        let mutants = ten();
        let only = Ran {
            only: true,
            ..ran(&mutants, QUICK, &["m00000003", "m00000004"])
        };
        assert_eq!(said(asked(), &only, &|| None), []);
        // One miss is explained whatever the run was of.
        let one = Ran {
            only: true,
            ..ran(&mutants, QUICK, &["m00000003"])
        };
        assert_eq!(said(asked(), &one, &|| None)[0].words[0], "explain");
    }

    #[test]
    fn nothing_missed_says_nothing() {
        let mutants = ten();
        assert_eq!(
            said(asked(), &ran(&mutants, QUICK, &[]), &|| Some(scope(
                false,
                &[1]
            ))),
            []
        );
    }

    #[test]
    fn a_slow_run_of_every_mutant_hints_the_cheaper_scope_first() {
        let mutants = ten();
        let slow = ran(&mutants, SLOW_RUN, &["m00000003", "m00000004"]);
        assert_eq!(
            lines(&said(asked(), &slow, &|| Some(scope(true, &[2, 3])))),
            [
                " hint: mutastic run --since=origin/main fixtures/pricing   (only the 2 mutants on \
                 this branch's changes, of the 10 this run checked in 2m30s)",
                " hint: mutastic next fixtures/pricing   (the 2 missed mutants one at a time, the \
                 one most worth a test first)",
            ]
        );
        let uncommitted = said(asked(), &ran(&mutants, SLOW_RUN, &[]), &|| {
            Some(scope(false, &[7]))
        });
        assert_eq!(
            uncommitted[0].agent_line(),
            "hint: `mutastic run --since=HEAD --format=agent fixtures/pricing` (only the 1 mutant \
             on your uncommitted changes, of the 10 this run checked in 2m30s)"
        );
        assert_eq!(uncommitted.len(), 1);
    }

    /// The cheaper `run --since` carries the run's `--operators` as typed too, after `--since`,
    /// in the human line, the agent's and `run-finished`'s, and in the note before the wait.
    #[test]
    fn the_cheaper_scope_keeps_the_runs_operators_as_typed() {
        let mutants = ten();
        let slow = ran(&mutants, SLOW_RUN, &["m00000003", "m00000004"]);
        let stronger = Asked {
            operators: Some("stronger"),
            ..asked()
        };
        let hints = said(stronger, &slow, &|| Some(scope(true, &[2, 3])));
        assert_eq!(
            lines(&hints),
            [
                " hint: mutastic run --since=origin/main --operators=stronger fixtures/pricing   \
                 (only the 2 mutants on this branch's changes, of the 10 this run checked in \
                 2m30s)",
                " hint: mutastic next --operators=stronger fixtures/pricing   (the 2 missed \
                 mutants one at a time, the one most worth a test first)",
            ]
        );
        assert_eq!(
            hints[0].agent_line(),
            "hint: `mutastic run --since=origin/main --operators=stronger --format=agent \
             fixtures/pricing` (only the 2 mutants on this branch's changes, of the 10 this run \
             checked in 2m30s)"
        );
        assert_eq!(
            hints[0].json(),
            json!({
                "command": "mutastic run --since=origin/main --operators=stronger fixtures/pricing",
                "why": "only the 2 mutants on this branch's changes, of the 10 this run checked \
                        in 2m30s",
            })
        );
        assert_eq!(
            note(
                Path::new(WORKSPACE),
                mutants.iter(),
                SLOW_RUN,
                &|| Some(scope(false, &[1, 2, 3])),
                ("fixtures/pricing", Some("all")),
            )
            .as_deref(),
            Some(
                "about 2m30s for 10 mutants; mutastic run --since=HEAD --operators=all \
                 fixtures/pricing would check 3 of them (your uncommitted changes)"
            )
        );
    }

    #[test]
    fn the_cheaper_scope_waits_for_a_slow_run_of_every_mutant() {
        let mutants = ten();
        let asks = std::cell::Cell::new(0);
        let scope = || {
            asks.set(asks.get() + 1);
            Some(scope(false, &[1]))
        };
        // Just under two minutes: nothing, and git isn't asked.
        let quick = ran(&mutants, SLOW - Duration::from_millis(1), &[]);
        assert_eq!(said(asked(), &quick, &scope), []);
        assert_eq!(asks.get(), 0);
        let partial = Asked {
            every_mutant: false,
            ..asked()
        };
        assert_eq!(said(partial, &ran(&mutants, SLOW, &[]), &scope), []);
        assert_eq!(asks.get(), 0);
        assert_eq!(said(asked(), &ran(&mutants, SLOW, &[]), &scope).len(), 1);
    }

    #[test]
    fn the_cheaper_scope_is_said_only_for_one_to_half_of_the_mutants() {
        let mutants = ten();
        let slow = ran(&mutants, SLOW_RUN, &[]);
        let with = |lines: &[usize]| said(asked(), &slow, &|| Some(scope(false, lines))).len();
        assert_eq!(with(&[]), 0, "none on the changed lines");
        assert_eq!(with(&[1, 2, 3, 4, 5]), 1, "half");
        assert_eq!(with(&[1, 2, 3, 4, 5, 6]), 0, "more than half saves little");
        // Git couldn't say: nothing is said, never a guess.
        assert_eq!(said(asked(), &slow, &|| None), []);
        // A skipped mutant counts for neither side.
        let mut skipped = ten();
        for mutant in &mut skipped[5..] {
            mutant.skipped = Some("equivalent: …".to_string());
        }
        let five = ran(&skipped, SLOW_RUN, &[]);
        let hints = said(asked(), &five, &|| Some(scope(false, &[1, 2])));
        assert!(hints[0]
            .why
            .contains("only the 2 mutants on your uncommitted changes, of the 5"));
        assert_eq!(said(asked(), &five, &|| Some(scope(false, &[1, 2, 3]))), []);
    }

    #[test]
    fn a_long_run_is_told_the_cheaper_scope_before_the_wait() {
        let mutants = ten();
        let note = |expected| {
            note(
                Path::new(WORKSPACE),
                mutants.iter(),
                expected,
                &|| Some(scope(true, &[1, 2, 3])),
                ("fixtures/pricing", None),
            )
        };
        assert_eq!(
            note(SLOW_RUN).as_deref(),
            Some(
                "about 2m30s for 10 mutants; mutastic run --since=origin/main fixtures/pricing \
                 would check 3 of them (this branch's changes)"
            )
        );
        assert!(note(SLOW).is_some(), "two minutes is long enough");
        assert_eq!(note(SLOW - Duration::from_millis(1)), None);
        let scoped = |scope: Option<Scope>| {
            super::note(
                Path::new(WORKSPACE),
                mutants.iter(),
                SLOW,
                &|| scope.clone(),
                ("fixtures/pricing", None),
            )
        };
        assert_eq!(scoped(None), None, "git can't say");
        assert_eq!(
            scoped(Some(scope(false, &[1, 2, 3, 4, 5, 6]))),
            None,
            "most of them"
        );
    }

    /// A long run with no cheaper scope, as on the default branch, is `doctor`'s to explain.
    #[test]
    fn a_long_run_with_no_cheaper_scope_hints_doctor() {
        let mutants = ten();
        let long = Duration::from_secs(14 * 60 + 2);
        let missed = ran(&mutants, long, &["m00000003", "m00000004"]);
        let hints = said(asked(), &missed, &|| None);
        assert_eq!(
            lines(&hints),
            [
                " hint: mutastic doctor fixtures/pricing   (this run took 14m: which tests are \
                 slow, and how often to run it all)",
                " hint: mutastic next fixtures/pricing   (the 2 missed mutants one at a time, the \
                 one most worth a test first)",
            ]
        );
        assert_eq!(
            hints[0].agent_line(),
            "hint: `mutastic doctor --format=agent fixtures/pricing` (this run took 14m: which \
             tests are slow, and how often to run it all)"
        );
        let first = |asked: Asked, took, scope: Option<Scope>| {
            let hints = said(asked, &ran(&mutants, took, &[]), &|| scope.clone());
            hints.first().map(|hint| hint.words[0].clone())
        };
        let doctor = Some("doctor".to_string());
        assert_eq!(first(asked(), LONG_RUN, None), doctor);
        assert_eq!(
            first(asked(), LONG_RUN - Duration::from_millis(1), None),
            None
        );
        // The changes are most of the code: no cheaper scope.
        let most = scope(true, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(first(asked(), long, Some(most)), doctor);
        let cheaper = first(asked(), long, Some(scope(true, &[2])));
        assert_eq!(cheaper, Some("run".to_string()));
        let partial = Asked {
            every_mutant: false,
            ..asked()
        };
        assert_eq!(first(partial, long, None), None);
        let skipped = [skipping("long-run")];
        let skips = Asked {
            skipped: &skipped,
            ..asked()
        };
        assert_eq!(first(skips, long, None), None, "doctor wouldn't say it");
    }

    fn skipping(check: &str) -> Skipped {
        Skipped {
            check: check.to_string(),
            reason: "known".to_string(),
        }
    }

    /// Nothing missed, and a low score for want of tests: `doctor` says where to start.
    #[test]
    fn untested_code_alone_hints_doctor() {
        let mutants = ten();
        let untested = |took, missed: &[&'static str]| Ran {
            untested: 4,
            low: true,
            ..ran(&mutants, took, missed)
        };
        assert_eq!(
            lines(&said(asked(), &untested(QUICK, &[]), &|| None)),
            [
                " hint: mutastic doctor fixtures/pricing   (no test reaches 4 of the 10 changes: \
              which to test first)"
            ]
        );
        let none = |asked: Asked, ran: Ran| assert_eq!(said(asked, &ran, &|| None), []);
        none(
            asked(),
            Ran {
                low: false,
                ..untested(QUICK, &[])
            },
        );
        none(
            asked(),
            Ran {
                untested: 0,
                ..untested(QUICK, &[])
            },
        );
        none(
            Asked {
                every_mutant: false,
                ..asked()
            },
            untested(QUICK, &[]),
        );
        let skipped = [skipping("untested-code")];
        none(
            Asked {
                skipped: &skipped,
                ..asked()
            },
            untested(QUICK, &[]),
        );
        // A miss has a surer next step, and a command is offered once.
        let words = |took, missed: &[&'static str]| -> Vec<String> {
            let hints = said(asked(), &untested(took, missed), &|| None);
            hints.iter().map(|hint| hint.words[0].clone()).collect()
        };
        assert_eq!(words(QUICK, &["m00000003"]), ["explain"]);
        assert_eq!(words(LONG_RUN, &[]), ["doctor"]);
    }

    /// A directory of the test's own, empty, under the system's temporary one.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("mutastic-hints-{}", std::process::id()))
            .join(name);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// git in `dir`, as the scope asks it.
    fn git_in(dir: &Path) -> impl Fn(&[&str]) -> Option<String> + '_ {
        move |args: &[&str]| crate::since::git(dir, args)
    }

    /// git in `dir`, asserting each command works: what a test sets up with.
    fn set_up(dir: &Path) -> impl Fn(&[&str]) + '_ {
        move |args: &[&str]| {
            let author = ["-c", "user.name=t", "-c", "user.email=t@t"];
            let line: Vec<&str> = author.iter().chain(args).copied().collect();
            assert!(
                crate::since::git(dir, &line).is_some(),
                "git {args:?} in {}",
                dir.display()
            );
        }
    }

    /// A repository in a new directory `name`, its first commit made, or none with `commit` false.
    fn repository(name: &str, commit: bool) -> PathBuf {
        let dir = scratch(name);
        {
            let git = set_up(&dir);
            git(&["init", "-q", "-b", "main"]);
            std::fs::write(dir.join("lib.rs"), "fn a() {}\n").unwrap();
            if commit {
                git(&["add", "-A"]);
                git(&["commit", "-qm", "start"]);
            }
        }
        dir
    }

    /// The lines `--since` would read: none here, as the scope is what's tested.
    fn no_lines(_: &Path, since: &str) -> Result<ChangedLines, Failure> {
        Ok(ChangedLines {
            since: since.to_string(),
            lines: BTreeMap::new(),
        })
    }

    fn scope_in(dir: &Path) -> Option<(String, bool)> {
        Scope::of(dir, &no_lines).map(|scope| (scope.reference, scope.branch))
    }

    #[test]
    fn mutastic_hints_0_turns_them_off() {
        let env = |value: Option<&'static str>| {
            move |name: &str| {
                (name == VARIABLE)
                    .then_some(value)
                    .flatten()
                    .map(str::to_string)
            }
        };
        assert!(on(&env(None)));
        assert!(on(&env(Some("1"))));
        assert!(!on(&env(Some("0"))));
    }

    #[test]
    fn the_agent_formats_hints_go_where_the_switch_puts_them() {
        let mutants = ten();
        let hints = said(asked(), &ran(&mutants, QUICK, &["m00000003"]), &|| None);
        let line = hints[0].agent_line();
        let fenced = untrusted::fence("1. missed m00000003: …\n");
        let agent = format!("mutastic: PASS · …\nrules: …\n{fenced}");
        assert_eq!(
            placed_at(Placement::AfterFence, &agent, &hints),
            format!("{agent}{line}\n")
        );
        assert_eq!(
            placed_at(Placement::BeforeFence, &agent, &hints),
            format!("mutastic: PASS · …\nrules: …\n{line}\n{fenced}")
        );
        // Nothing fenced: last, either way.
        let caught = "mutastic: PASS · score 100.0% …\n";
        assert_eq!(
            placed_at(Placement::BeforeFence, caught, &hints),
            format!("{caught}{line}\n")
        );
        assert_eq!(placed_at(Placement::BeforeFence, &agent, &[]), agent);
        // A fence on the first line: the hints before it.
        assert_eq!(
            placed_at(Placement::BeforeFence, &fenced, &hints),
            format!("{line}\n{fenced}")
        );
        assert_eq!(placed(&agent, &[]), agent);
    }

    /// The tests that start a process or wait on the clock: the end-to-end tier.
    mod e2e;
}
