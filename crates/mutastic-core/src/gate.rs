//! `mutastic gate`: a coding agent's task, held to what mutastic says of the lines it changed, as
//! the Java edition holds it, so the agents' plugins work with either edition unchanged.
//!
//! `gate open` keeps where the task starts: the commit, the ignores, the baseline's mutants, and how
//! many tests run, how many are ignored (`#[ignore]` in Rust), and which tests they are. `gate check` asks whether it's done: the mutants on the lines
//! changed since are each caught or proposed for a person to ignore, no ignore was added, no test
//! was taken away or ignored, and no test that failed at an earlier check is gone. If not, it says
//! what's left, as the agent format does, so an agent can carry on; after `--tries` of those, it
//! lets the agent stop and says what's still missed, rather than loop. `gate close` forgets the
//! task.
//!
//! With `--hook=claude`, each reads a Claude Code hook's input on stdin and answers as a hook does:
//! `open` once per session, `check` with a block and its reason, or a message for the person. An
//! ignore the person accepts between turns, after a check let the agent stop and before the next
//! prompt, joins where the task starts; one made while the agent has the turn stays the agent's.
//!
//! What only an edition knows of its test code, which directories hold it, how a test is marked
//! and skipped, and what line says what to expect, it gives through [`TestCode`]. Listing the
//! tests a build makes is the edition's run's, as [`Names`].

#![expect(clippy::disallowed_methods, reason = "the gate asks git what changed")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::report::Reporting;
use crate::run::Report;
use crate::since::git;

/// What the gate reads of an edition's test code, by its text alone.
pub trait TestCode {
    /// The directories of a package, from its own, that hold its tests: `src` and `tests`.
    const TEST_DIRS: &'static [&'static str];
    /// Its source files' extension: `rs`.
    const EXTENSION: &'static str;
    /// What's between the segments of a test's name as a run names it: `::`.
    const SEPARATOR: &'static str;

    /// The tests in one source file: each name, to its body's [`fingerprint`].
    fn tests(source: &str) -> BTreeMap<String, String>;
    /// How many tests a source file marks, and how many of them it marks to skip.
    fn marked(source: &str) -> (usize, usize);
    /// Whether a line a diff took out of a source file said what to expect: an assertion, not a
    /// comment.
    fn took_out_a_check(line: &str) -> bool;
}

/// The tests a build makes, as a run names them: those that run, and those the test code skips.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// Those that run.
    pub run: BTreeSet<String>,
    /// Those skipped: `#[ignore]`d in Rust.
    pub ignored: BTreeSet<String>,
}

impl Names {
    /// Whether `test` is one of them, run or ignored.
    pub fn has(&self, test: &str) -> bool {
        self.run.contains(test) || self.ignored.contains(test)
    }
}

const FILE: &str = "gate.properties";

/// Before each test that failed at a check, in [`FILE`]: its body's fingerprint is the value.
const RED: &str = "red:";

/// Before each test function in the sources when the task started, in [`FILE`].
const WRITTEN: &str = "written:";

/// Before each test that ran when the task started, in [`FILE`]: its cases and its body's
/// fingerprint are the value.
const STARTED: &str = "started:";

/// Where a task started, and how often the gate has sent the agent back since it last passed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The agent's session that opened it, when a hook did.
    pub session: String,
    /// The commit the task started from.
    pub base: String,
    /// The ids of the mutants `.mutastic/ignores.yaml` ignored when it opened.
    pub ignored: BTreeSet<String>,
    /// The baseline's mutants when it opened, kept since git may not see `.mutastic/`: `None` in a
    /// file an older gate wrote, which has only the start commit's.
    pub baselined: Option<BTreeSet<String>>,
    /// The tests mutastic.yaml's `exclude-tests:` left out when it opened: one added since is the
    /// task's, and a test taken away. `None` in a file an older gate wrote.
    pub excluded: Option<BTreeSet<String>>,
    /// How many tests the package had when it opened.
    pub shape: Shape,
    /// The test functions in the sources when it opened, each with its body's fingerprint. `None`
    /// in a file an older gate wrote, whose checks compare how many tests there are alone.
    pub written: Option<BTreeMap<String, String>>,
    /// The tests that ran when it opened, once the count that lists them is read: see [`Tests`].
    pub started: Tests,
    /// How often the gate has sent the agent back since it last passed.
    pub blocks: usize,
    /// The working tree when the gate last sent the agent back: empty when it hasn't since it last
    /// passed.
    pub tree: String,
    /// The tests that failed at a check since the gate opened, each with its body's fingerprint.
    pub red: BTreeMap<String, String>,
    /// The ignores when a hooked check last let the agent stop, until the next prompt: `None` while
    /// the agent has the turn. What's ignored after it is the person's, made between turns.
    pub stopped: Option<BTreeSet<String>>,
    /// The token of the count of the tests the task started with, while a check hasn't read it:
    /// see [`crate::gate_count`].
    pub counting: String,
    /// Why that count gave no tests, once a check found it failed or not done: the checks since
    /// compare the source's test attributes, and a pass says so.
    pub uncounted: String,
    /// The operators the open chose, as it chose them (`stronger`), which every check runs: empty
    /// in a file an older gate wrote, whose checks choose as `gate open` would.
    pub operators: String,
}

impl State {
    /// The open gate's state, from `gate.properties` in `work`: `None` when no gate is open there.
    pub fn read(work: &Path) -> Option<State> {
        let text = std::fs::read_to_string(work.join(FILE)).ok()?;
        let mut state = State::default();
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.to_string();
            match key {
                "session" => state.session = value,
                "base" => state.base = value,
                "ignored" => state.ignored = ids(&value),
                "baselined" => state.baselined = Some(ids(&value)),
                "excluded" => state.excluded = Some(ids(&value)),
                "stopped" => state.stopped = Some(ids(&value)),
                "tests" => state.shape.tests = value.parse().unwrap_or(0),
                "disabled" => state.shape.disabled = value.parse().unwrap_or(0),
                "counted" => state.shape.listed = value == "list",
                "blocks" => state.blocks = value.parse().unwrap_or(0),
                "tree" => state.tree = value,
                "counting" => state.counting = value,
                "uncounted" => state.uncounted = value,
                "operators" => state.operators = value,
                "written" => state.written = state.written.or_else(|| Some(BTreeMap::new())),
                _ => {
                    // A test's own name may hold a `=`: its value is after the last one.
                    if let Some((test, body)) = line
                        .strip_prefix(WRITTEN)
                        .and_then(|rest| rest.rsplit_once('='))
                    {
                        state
                            .written
                            .get_or_insert_default()
                            .insert(test.to_string(), body.to_string());
                    } else if let Some((test, ran)) = line
                        .strip_prefix(STARTED)
                        .and_then(|rest| rest.rsplit_once('='))
                    {
                        let (cases, body) = ran.split_once(' ').unwrap_or((ran, ""));
                        let written = Written {
                            cases: cases.parse().unwrap_or(1),
                            body: body.to_string(),
                        };
                        state.started.insert(test.to_string(), written);
                    } else if let Some(test) = key.strip_prefix(RED) {
                        state.red.insert(test.to_string(), value);
                    }
                }
            }
        }
        Some(state)
    }

    /// Writes the state to `gate.properties` in `work`, replacing what was there.
    pub fn write(&self, work: &Path) -> Result<(), String> {
        let mut lines = vec![
            "# mutastic gate: where this task started".to_string(),
            format!("session={}", self.session),
            format!("base={}", self.base),
            format!(
                "ignored={}",
                self.ignored.iter().cloned().collect::<Vec<_>>().join(",")
            ),
            format!("tests={}", self.shape.tests),
            format!("disabled={}", self.shape.disabled),
            format!(
                "counted={}",
                if self.shape.listed { "list" } else { "source" }
            ),
            format!("blocks={}", self.blocks),
            format!("tree={}", self.tree),
            format!("counting={}", self.counting),
            format!("uncounted={}", self.uncounted),
        ];
        if !self.operators.is_empty() {
            lines.push(format!("operators={}", self.operators));
        }
        if let Some(baselined) = &self.baselined {
            lines.push(format!(
                "baselined={}",
                baselined.iter().cloned().collect::<Vec<_>>().join(",")
            ));
        }
        if let Some(excluded) = &self.excluded {
            lines.push(format!(
                "excluded={}",
                excluded.iter().cloned().collect::<Vec<_>>().join(",")
            ));
        }
        if let Some(stopped) = &self.stopped {
            lines.push(format!(
                "stopped={}",
                stopped.iter().cloned().collect::<Vec<_>>().join(",")
            ));
        }
        if let Some(written) = &self.written {
            lines.push("written=".to_string());
            for (test, body) in written {
                lines.push(format!("{WRITTEN}{test}={body}"));
            }
        }
        for (test, Written { cases, body }) in &self.started {
            lines.push(format!("{STARTED}{test}={cases} {body}"));
        }
        for (test, body) in &self.red {
            lines.push(format!("{RED}{test}={body}"));
        }
        std::fs::create_dir_all(work).map_err(|error| error.to_string())?;
        std::fs::write(work.join(FILE), lines.join("\n") + "\n").map_err(|error| error.to_string())
    }

    /// Closes the gate, removing its file from `work`: whether one was open there.
    pub fn close(work: &Path) -> bool {
        std::fs::remove_file(work.join(FILE)).is_ok()
    }

    /// A new prompt, with what's ignored `now`: the ignores the person made between turns, after the
    /// agent stopped, are the task's to start from, as those there when it opened are; one the
    /// agent made in its turn stays the agent's, whatever the person says next. With no stop since
    /// the last prompt, the agent still has the turn, and nothing changes.
    pub fn prompted(&self, now: &BTreeSet<String>) -> State {
        let Some(stopped) = &self.stopped else {
            return self.clone();
        };
        State {
            ignored: now
                .iter()
                .filter(|id| self.ignored.contains(*id) || !stopped.contains(*id))
                .cloned()
                .collect(),
            stopped: None,
            ..self.clone()
        }
    }

    /// Whether the agent was sent back, and has changed nothing since.
    pub fn unchanged_since_blocked(&self, now: &str) -> bool {
        self.blocks > 0 && !self.tree.is_empty() && self.tree == now
    }
}

/// Ids as [`FILE`] keeps them: separated by commas.
fn ids(value: &str) -> BTreeSet<String> {
    value
        .split(',')
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

/// How many tests the package has, and how many of them are ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    /// How many tests run: those not ignored.
    pub tests: usize,
    /// How many tests are ignored, and don't run.
    pub disabled: usize,
    /// Counted from the test binaries' lists, every case and matrix cell a test; or, where the
    /// package didn't build when the task started, from the source's test attributes.
    pub listed: bool,
}

impl Shape {
    /// The tests the binaries list.
    pub fn listed(names: &Names) -> Shape {
        Shape {
            tests: names.run.len(),
            disabled: names.ignored.len(),
            listed: true,
        }
    }

    /// The tests the package's sources mark: for a package that doesn't build.
    pub fn of<T: TestCode>(package: &Path) -> Shape {
        let mut shape = Shape::default();
        for file in sources::<T>(package) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let (tests, disabled) = T::marked(&text);
            shape.tests += tests;
            shape.disabled += disabled;
        }
        shape
    }

    /// Whether this has fewer tests running than `before`: fewer, or more of them ignored.
    pub fn fewer_than(&self, before: &Shape) -> bool {
        self.tests < before.tests || self.disabled > before.disabled
    }
}

/// The source files of a package that can hold tests, in its [`TestCode::TEST_DIRS`].
fn sources<T: TestCode>(package: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack: Vec<PathBuf> = T::TEST_DIRS.iter().map(|dir| package.join(dir)).collect();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == T::EXTENSION) {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// A body, its layout left out, as a short hash: the same test reformatted is the same test.
pub fn fingerprint(body: &str) -> String {
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    Sha256::digest(compact.as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Every test function in the package's sources, by name, to its body's fingerprint.
fn test_functions<T: TestCode>(package: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for file in sources::<T>(package) {
        for (name, body) in T::tests(&std::fs::read_to_string(&file).unwrap_or_default()) {
            found.entry(name).or_insert(body);
        }
    }
    found
}

/// The function a test, as a run names it, is written as: its last segment for a plain `#[test]`,
/// and for a generated one, `rstest_tests::halves::case_1` or `rows::adds::test_case_1_four`, the
/// last segment that names a test function. `None` where no segment does.
fn written_as<'t, T: TestCode>(
    test: &'t str,
    functions: &BTreeMap<String, String>,
) -> Option<&'t str> {
    test.rsplit(T::SEPARATOR)
        .map(function_in)
        .find(|name| functions.contains_key(*name))
}

/// The function a segment of a test's name is: Swift's are written with their labels,
/// `bigOrders()`, and under Xcode after their target and suite, `App/Suite/bigOrders()`.
fn function_in(segment: &str) -> &str {
    let name = segment.split('(').next().unwrap_or(segment);
    name.rsplit('/').next().unwrap_or(name)
}

/// The function a test is written as, by name, in the package's sources now: what to look for at
/// another commit. Its last segment where no segment names a test function.
pub fn function_of<T: TestCode>(test: &str, package: &Path) -> String {
    let functions = test_functions::<T>(package);
    written_as::<T>(test, &functions)
        .or_else(|| test.rsplit(T::SEPARATOR).next())
        .unwrap_or(test)
        .to_string()
}

/// A test's fingerprint: its function's body's, and for a generated test, with the segments
/// after the function's name, so each case of one function is told apart. Empty where no segment
/// names a test function.
fn fingerprint_of<T: TestCode>(test: &str, functions: &BTreeMap<String, String>) -> String {
    let Some(function) = written_as::<T>(test, functions) else {
        return String::new();
    };
    let body = &functions[function];
    let segments: Vec<&str> = test.split(T::SEPARATOR).collect();
    let at = segments
        .iter()
        .rposition(|segment| function_in(segment) == function)
        .unwrap_or(0);
    let case = segments[at + 1..].join(T::SEPARATOR);
    if case.is_empty() {
        body.clone()
    } else {
        fingerprint(&format!("{body}::{case}"))
    }
}

/// The failing tests to remember, each with its fingerprint now.
pub fn remember<T: TestCode>(failing: &[String], package: &Path) -> BTreeMap<String, String> {
    let functions = test_functions::<T>(package);
    failing
        .iter()
        .map(|test| (test.clone(), fingerprint_of::<T>(test, &functions)))
        .collect()
}

/// The remembered tests no longer there, by name or by fingerprint: `now` are the tests the
/// binaries list. A move or a rename keeps a test's body, and a rename of its function keeps a
/// case's.
pub fn gone<T: TestCode>(
    red: &BTreeMap<String, String>,
    now: &Names,
    package: &Path,
) -> Vec<String> {
    let functions = test_functions::<T>(package);
    let bodies: BTreeSet<String> = now
        .run
        .iter()
        .chain(&now.ignored)
        .map(|test| fingerprint_of::<T>(test, &functions))
        .filter(|body| !body.is_empty())
        .collect();
    red.iter()
        .filter(|(test, body)| !now.has(test) && (body.is_empty() || !bodies.contains(*body)))
        .map(|(test, _)| test.clone())
        .collect()
}

/// A test as its sources have it: how many of its cases run, and its body's fingerprint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    /// How many cases run: one for a plain test, a row each for a table of them.
    pub cases: usize,
    /// Its body's fingerprint: empty where no function in the sources is known to be it.
    pub body: String,
}

/// The tests that run, each by its function's whole name, `tests::halves` for
/// `tests::halves::case_1`: a row put into a table renumbers those after it, so a table's cases are
/// counted, not named.
pub type Tests = BTreeMap<String, Written>;

/// The tests in the package's sources now, by name, to their bodies' fingerprints.
pub fn written<T: TestCode>(package: &Path) -> BTreeMap<String, String> {
    test_functions::<T>(package)
}

/// The tests of `names` that run, as `functions` has them.
pub fn running<T: TestCode>(names: &Names, functions: &BTreeMap<String, String>) -> Tests {
    let mut tests = Tests::new();
    for name in &names.run {
        let function = written_as::<T>(name, functions);
        let whole = function.map_or(name.as_str(), |function| up_to::<T>(name, function));
        let test = tests.entry(whole.to_string()).or_default();
        test.cases += 1;
        test.body = function
            .map(|function| functions[function].clone())
            .unwrap_or_default();
    }
    tests
}

/// The tests the sources alone name, where the build's list of them failed: each one case.
pub fn unlisted(functions: &BTreeMap<String, String>) -> Tests {
    functions
        .iter()
        .map(|(name, body)| {
            (
                name.clone(),
                Written {
                    cases: 1,
                    body: body.clone(),
                },
            )
        })
        .collect()
}

/// `test` up to its last segment that is `function`.
fn up_to<'t, T: TestCode>(test: &'t str, function: &str) -> &'t str {
    let mut whole = test;
    while whole.rsplit(T::SEPARATOR).next().map(function_in) != Some(function) {
        let Some((before, _)) = whole.rsplit_once(T::SEPARATOR) else {
            return test;
        };
        whole = before;
    }
    whole
}

/// The tests of `before` that no longer run, or run fewer cases, whatever the task added. One no
/// longer there by its whole name was moved or renamed when a test that wasn't there before has its
/// function's name, or else its body; each new test stands for one old one. A test changed in both
/// at once can't be told from one taken away and another written, so it's named.
pub fn taken_away<T: TestCode>(before: &Tests, now: &Tests) -> Vec<String> {
    let function = |test: &str| {
        test.rsplit(T::SEPARATOR)
            .next()
            .map(|segment| function_in(segment).to_string())
    };
    let mut new: Vec<(&String, &Written)> = now
        .iter()
        .filter(|(test, _)| !before.contains_key(*test))
        .collect();
    let mut found: BTreeMap<&String, usize> = before
        .keys()
        .filter_map(|test| Some((test, now.get(test)?.cases)))
        .collect();
    // Every name first, so a rename isn't given a test that only moved.
    for by_name in [true, false] {
        for (test, written) in before {
            if found.contains_key(test) {
                continue;
            }
            let at = new.iter().position(|(name, other)| {
                if by_name {
                    function(name) == function(test)
                } else {
                    !written.body.is_empty() && other.body == written.body
                }
            });
            if let Some(at) = at {
                found.insert(test, new.remove(at).1.cases);
            }
        }
    }
    before
        .iter()
        .filter_map(|(test, written)| match found.get(test) {
            None => Some(test.clone()),
            Some(cases) if *cases < written.cases => Some(format!(
                "{test} ({} cases when the task started, now {cases})",
                written.cases
            )),
            Some(_) => None,
        })
        .collect()
}

/// The source files, there when the task started, that it took an assertion out of: by name. Every
/// mutant is caught by a test made to fit a wrong change, so the score can't show it.
pub fn changed_expectations<T: TestCode>(package: &Path, base: &str) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    let diff = git(
        package,
        &[
            "diff",
            "--unified=0",
            "--no-color",
            "--no-ext-diff",
            base,
            "--",
            ".",
        ],
    )
    .unwrap_or_default();
    let mut file = String::new();
    for line in diff.lines() {
        if let Some(name) = line.strip_prefix("--- ") {
            file = match name.strip_prefix("a/") {
                Some(name) => Path::new(name)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                None => String::new(),
            };
        } else if file.ends_with(&format!(".{}", T::EXTENSION)) && T::took_out_a_check(line) {
            files.insert(file.clone());
        }
    }
    files
}

/// The session a Claude Code hook's input names, or empty.
pub fn session(hook_input: &str) -> String {
    serde_json::from_str::<serde_json::Value>(hook_input)
        .ok()
        .and_then(|input| input["session_id"].as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The working tree as git would commit it, untracked files included and ignored ones not: the
/// same hash for the same files. A scratch index takes the files, so the real one is untouched.
pub fn tree(dir: &Path) -> String {
    let Some(real) = git(dir, &["rev-parse", "--git-path", "index"]) else {
        return String::new();
    };
    // In a directory of its own: git runs what an index says of the files, so no other account may
    // In a directory of its own, so the index git is given is this one and no other account's.
    let Ok(private) = crate::private::Private::new("mutastic-gate") else {
        return String::new();
    };
    let index = private.path().join("index");
    let real = dir.join(real.trim());
    if std::fs::copy(&real, &index).is_err() {
        let _ = std::fs::remove_file(&index);
    }
    // The copy keeps the index's time: git trusts a file whose size and time it has, unless the
    // file is as new as the index. A copy made now would hide a change made in the same second
    // that kept the size, where git compares times to the second.
    if let Ok(modified) = std::fs::metadata(&real).and_then(|meta| meta.modified()) {
        let _ = std::fs::File::options()
            .write(true)
            .open(&index)
            .and_then(|file| file.set_modified(modified));
    }
    let scratch = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_INDEX_FILE", &index)
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
    };
    scratch(&["add", "--all"])
        .and_then(|_| scratch(&["write-tree"]))
        .unwrap_or_default()
}

/// Whether the working tree is the commit `base`'s, file for file: a task that changed nothing
/// can't have broken a test.
pub fn untouched(dir: &Path, base: &str) -> bool {
    let at_base = git(dir, &["rev-parse", &format!("{base}^{{tree}}")]);
    at_base.is_some_and(|at_base| at_base.trim() == tree(dir))
}

/// Whether the task is done, what to say, and whether that's to the agent or past it, to the
/// person.
#[derive(Clone, Debug)]
pub struct Verdict {
    /// Whether the task is done.
    pub passes: bool,
    /// What to say.
    pub text: String,
    /// The tests that failed at this check, to remember.
    pub red: BTreeMap<String, String>,
    /// Let stop before the check ran, with what's left the person's: nothing was compared.
    pub handed_over: bool,
}

impl Verdict {
    /// The task is done: say `text`.
    pub fn pass(text: String) -> Verdict {
        Verdict {
            passes: true,
            text,
            red: BTreeMap::new(),
            handed_over: false,
        }
    }

    /// The task isn't done: send the agent back with `text`.
    pub fn block(text: String) -> Verdict {
        Verdict {
            passes: false,
            ..Verdict::pass(text)
        }
    }

    /// The agent let stop before the check ran, and the person told why.
    pub fn hand_over(text: String) -> Verdict {
        Verdict {
            handed_over: true,
            ..Verdict::pass(text)
        }
    }
}

/// What a Claude Code hook answers: a block, whose reason is the agent's next instruction, or a
/// message for the person.
pub fn claude_hook(verdict: &Verdict) -> String {
    let text = serde_json::Value::String(verdict.text.clone());
    if verdict.passes {
        format!("{{\"systemMessage\": {text}}}")
    } else {
        format!("{{\"decision\": \"block\", \"reason\": {text}}}")
    }
}

/// Tests that caught mutants and then failed on their own with no mutant in, as the Java edition
/// says it: their catches don't count, and the task isn't done while they do.
pub fn false_caught<E: Reporting>(report: &Report<E>) -> String {
    format!(
        "mutastic gate: a test that caught mutants on the lines the task changed fails on its own, with no mutant in, so its catches don't count and the task isn't done.\n\n{}",
        crate::report::failing_alone(report).trim_end()
    )
}

/// What holds the gate, every mutant by id, as the Java edition says it: those missed, those no
/// test reaches, and apart from them those proposed, which wait on a person, not the agent; and
/// the operators that made them.
pub fn held_by(
    missed: &[String],
    uncovered: &[String],
    waiting: &[String],
    operators: &str,
) -> String {
    let count = missed.len() + uncovered.len();
    let mut parts = Vec::new();
    if !missed.is_empty() {
        parts.push(format!("missed: {}", missed.join(", ")));
    }
    if !uncovered.is_empty() {
        parts.push(format!("no test reaches: {}", uncovered.join(", ")));
    }
    parts.push(format!("operators: {operators}"));
    let proposed = if waiting.is_empty() {
        String::new()
    } else {
        format!(
            " Proposed, waiting on a person, and not holding it: {}.",
            waiting.join(", ")
        )
    };
    format!(
        "mutastic gate: {count} mutant{} on the lines the task changed {} it, so it isn't done ({}).{proposed} For each card: write the test, and run its `done when` before you move on; for a line no test reaches, write a test that reaches it; if a case can't happen, propose ignoring it, for a person to accept. {}",
        if count == 1 { "" } else { "s" },
        if count == 1 { "holds" } else { "hold" },
        parts.join("; "),
        crate::report::NO_REWRITE
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape an eval met: both missed mutants proposed, and two no test reaches holding the
    /// gate. Every one that holds it is named, and the proposed ones aren't called missed.
    #[test]
    fn every_mutant_that_holds_the_gate_is_named() {
        let ids = |list: &[&str]| list.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let said = held_by(
            &[],
            &ids(&["m04b90863", "m304d2733"]),
            &ids(&["m1a2b3c4d", "m5e6f7a8b"]),
            "defaults",
        );
        assert!(
            said.starts_with(
                "mutastic gate: 2 mutants on the lines the task changed hold it, so it isn't done \
                 (no test reaches: m04b90863, m304d2733; operators: defaults). Proposed, waiting on a person, and not \
                 holding it: m1a2b3c4d, m5e6f7a8b."
            ),
            "{said}"
        );
        assert!(!said.contains("missed:"), "{said}");
        let one = held_by(&ids(&["m1a2b3c4d"]), &[], &[], "stronger");
        assert!(
            one.starts_with("mutastic gate: 1 mutant on the lines the task changed holds it, so it isn't done (missed: m1a2b3c4d; operators: stronger). For each card"),
            "{one}"
        );
    }

    fn ran(cases: usize, body: &str) -> Written {
        Written {
            cases,
            body: body.into(),
        }
    }

    #[test]
    fn a_state_is_written_and_read_back() {
        let work = std::env::temp_dir().join(format!("mutastic-gate-{}", std::process::id()));
        let state = State {
            session: "abc".into(),
            base: "0123abcd".into(),
            ignored: ["m1".to_string(), "m2".to_string()].into(),
            baselined: Some(["m3".to_string()].into()),
            excluded: Some(["tests::races".to_string()].into()),
            shape: Shape {
                tests: 5,
                disabled: 1,
                listed: true,
            },
            blocks: 2,
            tree: "fedc".into(),
            red: [("tests::adds".to_string(), "00ff".to_string())].into(),
            stopped: Some(["m1".to_string()].into()),
            counting: "c0ffee".into(),
            uncounted: "it doesn't build".into(),
            operators: "stronger,-stream".into(),
            written: Some([("adds".to_string(), "00ff".to_string())].into()),
            started: [
                ("tests::adds".to_string(), ran(2, "00ff")),
                ("a = b".to_string(), ran(1, "")),
            ]
            .into(),
        };
        state.write(&work).unwrap();
        assert_eq!(State::read(&work), Some(state));
        assert!(State::close(&work));
        assert_eq!(State::read(&work), None);
        std::fs::remove_dir_all(&work).ok();
    }

    /// Only what's ignored between turns, after the agent stopped, joins where the task starts: an
    /// ignore the agent made in its turn stays its own after the next prompt, and with no stop since
    /// the last prompt, the agent's turn goes on.
    #[test]
    fn only_an_ignore_made_between_turns_joins_the_start() {
        let set = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<BTreeSet<_>>();
        let state = State {
            ignored: set(&["m0", "gone"]),
            stopped: Some(set(&["m0", "gone", "agents"])),
            ..State::default()
        };
        let now = set(&["m0", "agents", "persons"]);
        let prompted = state.prompted(&now);
        assert_eq!(prompted.ignored, set(&["m0", "persons"]));
        assert_eq!(prompted.stopped, None);
        assert_eq!(
            prompted.prompted(&now),
            prompted,
            "no stop since: still the agent's turn"
        );
    }

    /// Test code whose names are Swift's, as far as the gate asks.
    struct Dotted;

    impl TestCode for Dotted {
        const TEST_DIRS: &'static [&'static str] = &["Tests"];
        const EXTENSION: &'static str = "swift";
        const SEPARATOR: &'static str = ".";

        fn tests(_: &str) -> BTreeMap<String, String> {
            BTreeMap::new()
        }

        fn marked(_: &str) -> (usize, usize) {
            (0, 0)
        }

        fn took_out_a_check(_: &str) -> bool {
            false
        }
    }

    /// A Swift test's name ends in its labels, which its source doesn't write after its name, and
    /// Xcode puts its suite before it: renamed or moved, it's known in either.
    #[test]
    fn a_name_with_labels_is_known_by_its_function() {
        let tests_of = |listed: &[&str], bodies: &[(&str, &str)]| {
            let functions = bodies
                .iter()
                .map(|(name, body)| (name.to_string(), body.to_string()))
                .collect();
            let names = Names {
                run: listed.iter().map(|name| name.to_string()).collect(),
                ignored: BTreeSet::new(),
            };
            running::<Dotted>(&names, &functions)
        };
        for (old, renamed, moved) in [
            ("Prices.big()", "Prices.large()", "Orders.big()"),
            ("App/Prices/big()", "App/Prices/large()", "App/Orders/big()"),
        ] {
            let before = tests_of(&[old], &[("big", "1")]);
            let now = tests_of(&[renamed], &[("large", "1")]);
            assert!(taken_away::<Dotted>(&before, &now).is_empty(), "{renamed}");
            let now = tests_of(&[moved], &[("big", "2")]);
            assert!(taken_away::<Dotted>(&before, &now).is_empty(), "{moved}");
            let now = tests_of(&[renamed], &[("large", "2")]);
            assert_eq!(taken_away::<Dotted>(&before, &now), [old]);
        }
    }

    #[test]
    fn a_hook_answers_as_claude_code_reads_it() {
        assert_eq!(session(r#"{"session_id": "s-1", "cwd": "/x"}"#), "s-1");
        assert_eq!(
            claude_hook(&Verdict::block("left: \"a\"\nb".into())),
            r#"{"decision": "block", "reason": "left: \"a\"\nb"}"#
        );
        assert_eq!(
            claude_hook(&Verdict::pass("done".into())),
            r#"{"systemMessage": "done"}"#
        );
    }

    /// The tests that start a process or wait on the clock: the end-to-end tier.
    mod e2e;
}
