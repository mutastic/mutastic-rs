use serde_json::json;

use super::*;
use crate::failure::Code;
use crate::record::Entry;

/// A project in a directory of its own, gone when the test ends.
struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A file, and how many of its mutants a run caught, missed and didn't cover.
type Counted = (&'static str, usize, usize, usize);

impl Project {
    fn new(label: &str) -> Project {
        let name = format!("mutastic-doctor-{label}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Project(dir)
    }

    fn write(&self, file: &str, text: &str) {
        let file = self.0.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// The record and the report a run of `files` leaves.
    fn ran(&self, threshold: u32, files: &[Counted]) {
        let mut statuses = Vec::new();
        for &(_, caught, missed, not_covered) in files {
            statuses.extend(vec![Status::Killed; caught]);
            statuses.extend(vec![Status::Survived; missed]);
            statuses.extend(vec![Status::NoCoverage; not_covered]);
        }
        let results = statuses.into_iter().enumerate().map(|(at, status)| {
            let caught_by = None;
            (format!("m{:08x}", at + 1), Entry { status, caught_by })
        });
        RunRecord::new("p".into(), &["o"], "c", "t", None, results.collect())
            .write(&self.0.join("work/last-run.tsv"))
            .unwrap();
        self.write("work/mutation.json", &report(threshold, files));
        self.timed(Duration::from_secs(60), &[]);
    }

    /// The times of the run [`Project::ran`] records: how long it took, and each of its tests, in
    /// milliseconds.
    fn timed(&self, took: Duration, tests: &[u64]) {
        let tests = tests.iter().enumerate();
        RunTimes {
            operators: "o".to_string(),
            code: "c".to_string(),
            took,
            tests: tests
                .map(|(at, ms)| (format!("t{at}"), Duration::from_millis(*ms)))
                .collect(),
        }
        .write(&self.0.join("work/run-times.tsv"))
        .unwrap();
    }

    /// What a run of tests that take `tests` milliseconds is said to be slow for.
    fn slow(&self, tests: &[u64]) -> Option<Found> {
        self.timed(Duration::from_secs(60), tests);
        let found = self.checkup().found;
        found
            .into_iter()
            .find(|found| found.check == Check::SlowTests)
    }

    fn with(&self, configuration: Result<Configuration, Failure>) -> Checkup {
        Looking {
            dir: self.0.to_str().unwrap(),
            configured: self.0.clone(),
            configuration,
            work: self.0.join("work"),
            project: "p".to_string(),
            version: "1.7.0",
            build_args: " -- --offline".to_string(),
            docs: "https://example.com/docs/",
            base: "origin/trunk",
        }
        .checkup()
    }

    fn checkup(&self) -> Checkup {
        self.with(Ok(Configuration::default()))
    }

    fn skipping(&self, check: &str) -> Checkup {
        self.with(Ok(Configuration {
            skipped_checks: vec![Skipped {
                check: check.to_string(),
                reason: "CI runs it".to_string(),
            }],
            ..Configuration::default()
        }))
    }

    /// A command on the project, as it's offered.
    fn on(&self, command: &str) -> String {
        format!("mutastic {command} {}", self.0.display())
    }

    fn shown(&self, file: &str) -> String {
        from_here(
            &file
                .split('/')
                .fold(self.0.clone(), |at, name| at.join(name)),
        )
    }
}

fn report(threshold: u32, files: &[Counted]) -> String {
    let mut by_path = serde_json::Map::new();
    for &(path, caught, missed, not_covered) in files {
        let mut mutants = vec![json!({"status": "Killed"}); caught];
        mutants.extend(vec![json!({"status": "Survived"}); missed]);
        mutants.extend(vec![json!({"status": "NoCoverage"}); not_covered]);
        by_path.insert(path.to_string(), json!({ "mutants": mutants }));
    }
    let run = json!({"threshold": threshold, "startedAt": "2026-12-30T16:04:11Z"});
    json!({"files": by_path, "mutastic": run}).to_string()
}

fn ids(checkup: &Checkup) -> Vec<&'static str> {
    checkup.found.iter().map(|found| found.check.id()).collect()
}

fn only(checkup: &Checkup, check: Check) -> Found {
    let found = checkup.found.iter().find(|found| found.check == check);
    found
        .unwrap_or_else(|| panic!("{} isn't in {:?}", check.id(), ids(checkup)))
        .clone()
}

fn command(found: &Found) -> &str {
    &found.fix.as_ref().unwrap().command
}

fn paths(found: &Found) -> Vec<&str> {
    found.files.iter().map(|file| file.path.as_str()).collect()
}

const NONE: [&str; 0] = [];

#[test]
fn a_project_never_run_says_so_and_its_other_checks_wait() {
    let project = Project::new("never");
    let checkup = project.checkup();
    assert_eq!(ids(&checkup), ["no-run"]);
    assert_eq!(checkup.waiting, Check::OF_A_RUN);
    assert_eq!(checkup.fine(), 5);
    assert_eq!((checkup.to_improve(), checkup.ran_at), (1, None));
    assert!(checkup.passes());
    let fix = only(&checkup, Check::NoRun).fix.unwrap();
    assert_eq!(fix.command, project.on("run") + " -- --offline");
    assert!(fix.why.contains("first: mutastic mutants --estimate "));
}

/// A package moved or copied with its build's output: the record is of the other place.
#[test]
fn another_project_s_record_is_no_run() {
    let project = Project::new("other");
    project.ran(80, &[("a.rs", 1, 9, 0)]);
    let file = project.0.join("work/last-run.tsv");
    let mut record = RunRecord::read(&file).unwrap();
    record.project = "q".to_string();
    record.write(&file).unwrap();
    assert_eq!(ids(&project.checkup()), ["no-run"]);
}

#[test]
fn a_run_at_its_threshold_is_fine() {
    let project = Project::new("fine");
    project.ran(80, &[("fees.rs", 80, 20, 0)]);
    let checkup = project.checkup();
    assert_eq!(ids(&checkup), NONE);
    assert_eq!(checkup.fine(), 11);
    assert_eq!(checkup.ran_at, text::instant("2026-12-30T16:04:11Z"));
}

#[test]
fn a_run_below_its_threshold_names_the_files_its_tests_miss() {
    let project = Project::new("weak");
    let files = [
        ("src/d.rs", 0, 5, 0),
        ("src/a.rs", 10, 5, 0),
        ("src/b.rs", 3, 9, 0),
        ("src/c.rs", 7, 0, 0),
    ];
    project.ran(80, &files);
    let weak = only(&project.checkup(), Check::WeakTests);
    let says = "Your tests run this code but miss 19 of the 39 changes made to it";
    assert_eq!(weak.says, says);
    assert_eq!(paths(&weak), ["src/b.rs", "src/a.rs", "src/d.rs"]);
    assert_eq!(command(&weak), project.on("next") + " -- --offline");
}

#[test]
fn the_threshold_is_the_run_s_own() {
    let project = Project::new("threshold");
    project.ran(60, &[("fees.rs", 70, 30, 0)]);
    assert_eq!(ids(&project.checkup()), NONE);
}

#[test]
fn code_no_test_reaches_is_said_apart() {
    let project = Project::new("untested");
    project.ran(80, &[("src/a.rs", 10, 5, 0), ("src/csv.rs", 0, 0, 5)]);
    let checkup = project.checkup();
    assert_eq!(ids(&checkup), ["weak-tests", "untested-code"]);
    let untested = only(&checkup, Check::UntestedCode);
    assert_eq!(untested.says, "No test reaches 5 of the 20 changes made");
    assert_eq!(paths(&untested), ["src/csv.rs"]);
    assert_eq!((untested.fix, untested.open), (None, None));

    project.write("work/mutation.html", "");
    let untested = only(&project.checkup(), Check::UntestedCode);
    assert_eq!(untested.open, Some(project.shown("work/mutation.html")));
}

#[test]
fn less_than_a_tenth_of_what_wasn_t_caught_is_not_why() {
    let project = Project::new("tenth");
    project.ran(80, &[("a.rs", 1, 91, 9)]);
    assert_eq!(ids(&project.checkup()), ["weak-tests"]);
    project.ran(80, &[("a.rs", 1, 90, 10)]);
    assert_eq!(ids(&project.checkup()), ["weak-tests", "untested-code"]);
    project.ran(80, &[("a.rs", 1, 9, 91)]);
    assert_eq!(ids(&project.checkup()), ["untested-code"]);
}

/// `run --since` writes mutation.json over the whole run's, and keeps no record: the counts are
/// still the record's, and no file is named from a report of some lines.
#[test]
fn a_report_of_another_run_names_no_files() {
    let project = Project::new("since");
    project.ran(80, &[("a.rs", 1, 9, 0)]);
    project.write("work/mutation.json", &report(5, &[("b.rs", 0, 1, 0)]));
    let checkup = project.checkup();
    let weak = only(&checkup, Check::WeakTests);
    assert!(weak.says.contains("miss 9 of the 10"));
    assert_eq!(paths(&weak), NONE);
    let recorded = modified(&project.0.join("work/last-run.tsv"));
    assert!(recorded.is_some() && checkup.ran_at == recorded);
}

#[test]
fn a_report_cut_short_is_no_report() {
    let project = Project::new("short");
    project.ran(80, &[("a.rs", 1, 9, 0)]);
    for text in ["", "{\"files\":{\"a.rs\":", "{\"files\": 3}", "[]"] {
        project.write("work/mutation.json", text);
        let weak = only(&project.checkup(), Check::WeakTests);
        assert_eq!(paths(&weak), NONE, "{text}");
    }
    std::fs::remove_file(project.0.join("work/mutation.json")).unwrap();
    assert_eq!(
        paths(&only(&project.checkup(), Check::WeakTests)),
        NONE,
        "no report"
    );
    assert_eq!(modified(&project.0.join("work/mutation.json")), None);
}

/// A mutant out of the score counts toward the report's size alone, and a part of another shape
/// is read as though it weren't there.
#[test]
fn each_file_s_mutants_are_counted_as_the_score_counts_them() {
    let project = Project::new("counts");
    let statuses = [
        "Killed",
        "Timeout",
        "Survived",
        "NoCoverage",
        "Ignored",
        "?",
    ];
    let mutants = statuses.map(|status| json!({ "status": status }));
    let files = json!({"a.rs": {"mutants": mutants}, "b.rs": 3, "c.rs": {"mutants": [7]}});
    project.write("mutation.json", &json!({ "files": files }).to_string());
    let read = Reported::read(&project.0.join("mutation.json")).unwrap();
    assert_eq!(
        (read.mutants, read.threshold, read.started_at),
        (7, 0.0, None)
    );
    let counted = |file: &SourceFile| (file.caught, file.missed, file.not_covered);
    let counts: Vec<_> = read.files.iter().map(counted).collect();
    assert_eq!(counts, [(2, 1, 1), (0, 0, 0), (0, 0, 0)]);
}

#[test]
fn a_configuration_that_doesn_t_read_is_broken_and_the_rest_is_still_checked() {
    let project = Project::new("config");
    let why = "exclude-test: isn't a section. There's one called exclude-tests:.";
    let failing = |message: &str| project.with(Err(Code::Config.with(message)));
    let checkup = failing(&format!("mutastic.yaml line 3: {why}"));
    assert_eq!(ids(&checkup), ["config-unreadable", "no-run"]);
    assert_eq!((checkup.broken(), checkup.to_improve()), (1, 1));
    assert!(!checkup.passes());
    let config = only(&checkup, Check::ConfigUnreadable);
    assert_eq!(config.detail, [why]);
    let place = config.place.unwrap().to_string();
    assert_eq!(place, project.shown("mutastic.yaml") + ":3");

    // One that names no line is said whole, of the file.
    for whole in ["a loop: a line extends b: c", "a line too long"] {
        let config = only(&failing(whole), Check::ConfigUnreadable);
        assert_eq!(config.detail, [whole]);
        let place = config.place.unwrap().to_string();
        assert_eq!(place, project.shown("mutastic.yaml"));
    }
}

#[test]
fn a_record_that_doesn_t_read_is_broken_once() {
    let project = Project::new("records");
    project.write(ignores::PROPOSALS, "proposals:\n  - id: m00000001\n");
    let records = only(&project.checkup(), Check::RecordsUnreadable);
    let says = ".mutastic/proposals.yaml doesn't read, so every run stops";
    assert_eq!(records.says, says);

    project.write(ignores::FILE, "ignores:\n  - id: m00000001\n");
    let checkup = project.checkup();
    assert_eq!(ids(&checkup), ["records-unreadable", "no-run"]);
    let records = only(&checkup, Check::RecordsUnreadable);
    let says = ".mutastic/ignores.yaml doesn't read, so every run stops";
    assert_eq!(records.says, says);
    assert!(records.place.unwrap().line.is_some());
}

#[test]
fn proposals_wait_for_a_person() {
    let project = Project::new("proposals");
    let proposed = "proposals:\n  - id: m00000001\n    reason: 'a'\n";
    project.write(ignores::PROPOSALS, proposed);
    let one = only(&project.checkup(), Check::ProposalsWaiting);
    let says = "1 proposed ignore waits for a person to accept or withdraw";
    assert_eq!(one.says, says);
    assert_eq!(command(&one), project.on("ignore --accept m00000001"));
    assert!(one.fix.unwrap().person);

    let more = format!("{proposed}  - id: m00000002\n    reason: 'b'\n");
    project.write(ignores::PROPOSALS, &more);
    let two = only(&project.checkup(), Check::ProposalsWaiting);
    assert!(two.says.starts_with("2 proposed ignores wait for"));

    // The file is anyone's to write: what isn't an id goes in no command.
    project.write(
        ignores::PROPOSALS,
        &proposed.replace("m00000001", "m1;reboot"),
    );
    let odd = only(&project.checkup(), Check::ProposalsWaiting);
    assert_eq!(command(&odd), project.on("ignore --accept <id>"));
}

#[test]
fn a_baseline_holding_what_s_caught_now_is_to_prune() {
    let project = Project::new("baseline");
    project.ran(10, &[("a.rs", 2, 1, 0)]); // m00000001 and 2 are caught, 3 is missed
    let held = "baseline:\n  - id: m00000003\n  - id: mffffffff\n";
    project.write(baseline::FILE, held);
    assert_eq!(ids(&project.checkup()), NONE);
    project.write(baseline::FILE, &format!("{held}  - id: m00000002\n"));
    let caught = only(&project.checkup(), Check::BaselineCaught);
    assert_eq!(caught.says, "1 of the baseline's mutants is caught now");
    let prune = project.on("baseline --prune") + " -- --offline";
    assert_eq!(command(&caught), prune);
}

#[test]
fn an_older_version_s_notes_are_to_replace() {
    let project = Project::new("old");
    let notes = format!("# Agents\n\n{}", init::notes("1.5.0"));
    project.write("AGENTS.md", &notes);
    project.write("CLAUDE.md", "@AGENTS.md\n");
    let old = only(&project.checkup(), Check::AgentNotesOld);
    let says = "AGENTS.md has mutastic 1.5.0's agent notes, and this is 1.7.0";
    assert_eq!(old.says, says);
    assert_eq!(old.place.as_ref().unwrap().line, Some(3));
    assert_eq!(command(&old), project.on("init --agents --write"));
    assert_eq!(old.detail, NONE);

    project.write("CLAUDE.md", &init::notes("1.4.0"));
    let both = only(&project.checkup(), Check::AgentNotesOld);
    assert_eq!(both.detail, [project.shown("CLAUDE.md") + " has 1.4.0's"]);

    std::fs::remove_file(project.0.join("AGENTS.md")).unwrap();
    let claude = only(&project.checkup(), Check::AgentNotesOld);
    let write = project.on("init --agents --write=CLAUDE.md");
    assert_eq!(command(&claude), write);
}

/// A package's agents read its repository's notes too, which `init` was run at the top for.
#[test]
fn the_repository_s_notes_are_read() {
    let top = Project::new("top");
    top.write(".git/HEAD", "");
    top.write("AGENTS.md", &init::notes("1.5.0"));
    top.write("crates/shop/notes.txt", "");
    let member = Project(top.0.join("crates/shop"));
    let old = only(&member.checkup(), Check::AgentNotesOld);
    let at = typed(&std::fs::canonicalize(&top.0).unwrap());
    let write = format!("mutastic init --agents --write {}", at.display());
    assert_eq!(command(&old), write);
}

#[test]
fn a_real_path_is_offered_as_it_s_typed() {
    let offered = |real: &str| typed(Path::new(real));
    assert_eq!(offered(r"\\?\C:\code\shop"), Path::new(r"C:\code\shop"));
    let share = r"\\?\UNC\files\shop";
    assert_eq!(offered(share), Path::new(share));
    assert_eq!(offered("/code/shop"), Path::new("/code/shop"));
}

#[test]
fn this_version_s_notes_that_claude_doesn_t_read_are_said() {
    let project = Project::new("unread");
    project.write("AGENTS.md", "# Ours\n");
    project.write("CLAUDE.md", "# Ours\n");
    assert_eq!(ids(&project.checkup()), ["no-run"]);
    project.write("AGENTS.md", &init::notes("1.7.0"));
    let checkup = project.checkup();
    assert_eq!(ids(&checkup), ["no-run", "agent-notes-unread"]);
    let unread = only(&checkup, Check::AgentNotesUnread).place.unwrap();
    assert_eq!(unread.to_string(), project.shown("CLAUDE.md"));
}

/// Claude Code's file is often a link to the other: one file, said once.
#[cfg(unix)]
#[test]
fn a_link_to_the_notes_is_the_same_notes() {
    let project = Project::new("link");
    project.write("AGENTS.md", &init::notes("1.5.0"));
    std::os::unix::fs::symlink("AGENTS.md", project.0.join("CLAUDE.md")).unwrap();
    let old = only(&project.checkup(), Check::AgentNotesOld);
    assert_eq!(old.detail, NONE);
}

#[test]
fn the_package_s_own_unread_notes_come_before_its_repository_s() {
    let top = Project::new("both");
    top.write(".git/HEAD", "");
    for dir in ["", "crates/shop/"] {
        top.write(&format!("{dir}AGENTS.md"), &init::notes("1.7.0"));
        top.write(&format!("{dir}CLAUDE.md"), "# Ours\n");
    }
    let member = Project(top.0.join("crates/shop"));
    let unread = only(&member.checkup(), Check::AgentNotesUnread);
    let place = unread.place.unwrap().to_string();
    assert_eq!(place, member.shown("CLAUDE.md"));
}

/// The names are in people's `mutastic.yaml` and scripts: one is never changed.
#[test]
fn each_check_keeps_its_name() {
    let names = [
        "config-unreadable",
        "records-unreadable",
        "no-run",
        "weak-tests",
        "untested-code",
        "slow-tests",
        "long-run",
        "baseline-caught",
        "proposals-waiting",
        "agent-notes-old",
        "agent-notes-unread",
    ];
    assert_eq!(
        Check::ALL
            .iter()
            .map(|check| check.id())
            .collect::<Vec<_>>(),
        names
    );
    assert_eq!(Check::skippable().collect::<Vec<_>>(), names[2..]);
}

#[test]
fn a_command_here_needs_no_directory() {
    assert_eq!(in_directory("run", Path::new(".")), "mutastic run");
}

#[test]
fn only_releases_are_compared() {
    for (one, other, older) in [
        ("1.5.0", "1.7.0", true),
        ("1.6.9", "1.10.0", true),
        ("1.7.0", "1.7.1", true),
        ("1.7.0", "1.7.0", false),
        ("2.0.0", "1.9.0", false),
        ("dev", "1.7.0", false),
        ("1.5.0", "dev", false),
        ("1.5", "1.7.0", false),
        ("1.+5.0", "1.7.0", false),
        ("1.5.0", "1.7.0-SNAPSHOT", false),
    ] {
        assert_eq!(older_than(one, other), older, "{one} {other}");
    }
}

#[test]
fn a_skipped_check_is_left_out_with_its_reason() {
    let checkup = Project::new("skipped").skipping("no-run");
    assert_eq!(ids(&checkup), NONE);
    assert_eq!(checkup.skipped[0].reason, "CI runs it");
    assert_eq!(checkup.fine(), 5);
}

#[test]
fn a_skipped_check_that_would_wait_doesn_t() {
    let waiting = Project::new("waiting").skipping("weak-tests").waiting;
    assert_eq!(waiting, Check::OF_A_RUN[1..]);
}

#[test]
fn a_few_tests_that_take_most_of_the_time_are_named() {
    let project = Project::new("slow");
    project.ran(80, &[("fees.rs", 10, 0, 0)]);
    // 36 quick ones, and four slow: 20 s of 22.
    let mut tests = vec![50; 36];
    tests.extend([4_000, 9_000, 4_000, 3_000]);
    let slow = project.slow(&tests).unwrap();
    let says = "4 of 40 tests take 91% of the test time, 20.0s of 21.8s";
    assert_eq!(slow.says, says);
    let named = slow.slow.unwrap();
    let names: Vec<&str> = named.tests.iter().map(|test| test.0.as_str()).collect();
    assert_eq!(names, ["t37", "t36", "t38", "t39"]);
    assert_eq!(named.all, Duration::from_millis(21_800));
    let page = "https://example.com/docs/troubleshooting/#a-few-slow-tests";
    assert_eq!(slow.open.as_deref(), Some(page));
    assert_eq!(slow.fix.unwrap().command, "");
}

#[test]
fn a_test_is_slow_beside_the_others_and_only_where_it_matters() {
    let project = Project::new("slowness");
    project.ran(80, &[("fees.rs", 10, 0, 0)]);
    let says = |tests: &[u64]| project.slow(tests).map(|found| found.says);
    let one = "1 of 3 tests takes 98% of the test time, 9.8s of 10.0s";
    assert_eq!(says(&[9_800, 100, 100]).as_deref(), Some(one));
    assert_eq!(says(&[9_799, 100, 100]), None, "ten seconds in all");
    assert_eq!(says(&[9_000, 9_000, 9_000]), None, "all alike");
    assert!(
        says(&[10_000, 1_000, 1_000]).is_some(),
        "ten times the rest"
    );
    assert_eq!(says(&[10_000, 1_001, 1_001]), None, "not ten times");
    // Each of 12 takes a second: half of it all, then a little less.
    let suite = |quick: u64| [vec![1_000; 12], vec![quick; 120]].concat();
    assert!(says(&suite(100)).is_some());
    assert_eq!(says(&suite(101)), None, "ten times 101 is over a second");
    let under_a_second = [vec![999; 12], vec![1; 120]].concat();
    assert_eq!(says(&under_a_second), None);
    let most = [vec![1_000; 11], vec![100; 120]].concat();
    assert_eq!(says(&most), None, "less than half");
    assert_eq!(says(&[]), None);
}

#[test]
fn a_full_run_too_long_for_each_change_has_a_place_to_go() {
    let project = Project::new("long");
    project.ran(80, &[("fees.rs", 10, 0, 0)]);
    let long = |seconds: u64| {
        project.timed(Duration::from_secs(seconds), &[]);
        let found = project.checkup().found;
        found.into_iter().next().map(|found| {
            assert_eq!(found.check, Check::LongRun);
            let fix = found.fix.unwrap();
            (found.says, fix.command, fix.why)
        })
    };
    assert_eq!(long(599), None);
    let (says, command, why) = long(600).unwrap();
    let ten = "The last full run took 10m, too long for every pull request";
    assert_eq!(says, ten);
    assert_eq!(
        command,
        project.on("run --since=origin/trunk") + " -- --offline"
    );
    assert_eq!(why, "on pull requests; the full run every night");
    assert!(long(3_599).unwrap().2.ends_with("every night"));
    let (says, _, why) = long(11_430).unwrap();
    assert!(says.contains(" took 3h10m, "), "{says}");
    assert!(why.ends_with("the full run once a week or before a release"));
    assert!(long(3_600).unwrap().2.ends_with("before a release"));
    assert!(long(3_660).unwrap().0.contains(" 1h01m,"));
}

/// Where no test is slow beside the others, a long run says so: nobody looks for one.
#[test]
fn a_long_run_with_no_slow_test_says_there_is_none() {
    let project = Project::new("even");
    project.ran(80, &[("fees.rs", 10, 0, 0)]);
    let detail = |tests: &[u64]| {
        project.timed(LONG_RUN, tests);
        only(&project.checkup(), Check::LongRun).detail
    };
    assert_eq!(
        detail(&[4_000, 3_000, 3_500]),
        ["no few tests are slow: all 3 take 10.5s, the longest 4.0s"]
    );
    assert_eq!(
        detail(&[700]),
        ["no test is slow: its only one takes 700ms"]
    );
    // Three seconds of tests, and every mutant they reach runs them again.
    assert!(detail(&[3_000, 10, 10]).is_empty(), "slow-tests names it");
    assert_eq!(ids(&project.checkup()), ["slow-tests", "long-run"]);
    project.timed(LONG_RUN - Duration::from_millis(1), &[3_000, 10, 10]);
    assert!(project.checkup().found.is_empty(), "too little to say");
    assert!(detail(&[]).is_empty());
}

/// Code no test reaches, in `report`'s functions: each its name, its file, its first line and how
/// many of its mutants no test reaches, and 10 more that are caught.
fn untested(threshold: u32, functions: &[(&str, &str, u64, usize)]) -> String {
    let project = Project::new("first");
    let all: usize = functions.iter().map(|function| function.3).sum();
    project.ran(threshold, &[("lib.rs", 10, 0, all)]);
    let mut files = json!({"lib.rs": {"mutants": vec![json!({"status": "Killed"}); 10]}});
    for (name, file, line, mutants) in functions {
        let mutant = |line| {
            json!({
                "status": "NoCoverage",
                "location": {"start": {"line": line}},
                "mutastic": {"method": name},
            })
        };
        // The first line last, as a file's mutants are in no order that matters.
        let mut of_it = vec![mutant(line + 1); mutants - 1];
        of_it.push(mutant(*line));
        let listed = &mut files[file]["mutants"];
        let mut before = listed.as_array().cloned().unwrap_or_default();
        before.extend(of_it);
        *listed = json!(before);
    }
    let run = json!({"threshold": threshold, "startedAt": "2026-12-30T16:04:11Z"});
    let report = json!({"files": files, "mutastic": run}).to_string();
    project.write("work/mutation.json", &report);
    let found = only(&project.checkup(), Check::UntestedCode);
    let fix = found.fix.unwrap();
    assert_eq!(fix.command, "");
    fix.why
}

/// A run lists every line no test reaches; doctor says which to test first.
#[test]
fn code_no_test_reaches_says_where_to_start() {
    let boxes = ("boxes()", "src/stock.rs", 10, 10);
    let item = ("item()", "src/import.rs", 14, 8);
    let worth = ("worth()", "src/import.rs", 27, 4);
    let reorder = ("reorder()", "src/stock.rs", 5, 8);
    let all = [worth, reorder, boxes, item];
    assert_eq!(
        untested(50, &all),
        "start with boxes() at src/stock.rs:10: catching its changes reaches the threshold of 50"
    );
    // As many: by file.
    assert_eq!(
        untested(70, &all),
        "start with boxes() at src/stock.rs:10, then item() at src/import.rs:14: catching their \
         changes reaches the threshold of 70"
    );
    assert_eq!(
        untested(80, &all),
        "start with boxes() at src/stock.rs:10, then item() at src/import.rs:14 and reorder() at \
         src/stock.rs:5: catching their changes reaches the threshold of 80"
    );
    assert_eq!(
        untested(95, &all),
        "start with boxes() at src/stock.rs:10, then item() at src/import.rs:14 and reorder() at \
         src/stock.rs:5: 26 of the 30 are there"
    );
}

/// A mutastic before 1.7.0 kept no times: what goes by them waits, and the rest is said.
#[test]
fn a_run_that_kept_no_times_leaves_what_needs_them_waiting() {
    let project = Project::new("untimed");
    project.ran(80, &[("fees.rs", 10, 0, 0)]);
    std::fs::remove_file(project.0.join("work/run-times.tsv")).unwrap();
    let checkup = project.checkup();
    assert_eq!(checkup.waiting, [Check::SlowTests, Check::LongRun]);
    assert_eq!(checkup.fine(), 9);
    assert_eq!(project.skipping("long-run").waiting, [Check::SlowTests]);
}
