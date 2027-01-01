use super::*;
use crate::doctor::{Check, Place};

fn at(text: &str) -> SystemTime {
    instant(text).unwrap()
}

fn clock() -> Clock {
    Clock {
        now: at("2027-01-01T20:00:00Z"),
        ahead: 0,
    }
}

fn file(path: &str, caught: usize, missed: usize) -> SourceFile {
    SourceFile {
        path: path.to_string(),
        caught,
        missed,
        not_covered: 0,
    }
}

fn config() -> Found {
    let says = "mutastic.yaml doesn't read, so every run stops";
    let mut found = Found::of(Check::ConfigUnreadable, says);
    found.place = Some(Place {
        file: "mutastic.yaml".to_string(),
        line: Some(4),
    });
    found.detail =
        vec!["exclude-test: isn't a section. There's one called exclude-tests:.".to_string()];
    found
}

fn weak() -> Found {
    let says = "Your tests run this code but miss 93 of the 374 changes made to it";
    let mut found = Found::of(Check::WeakTests, says);
    found.files = vec![
        file("src/price_table.rs", 55, 41),
        file("src/statement.rs", 36, 22),
        file("src/fees.rs", 17, 14),
        file("src/late.rs", 100, 9),
        file("src/other.rs", 73, 7),
    ];
    found.fixed_by(Fix {
        command: "mutastic next".to_string(),
        why: "the one most worth a test, and the test to write".to_string(),
        person: false,
    })
}

fn checkup(found: Vec<Found>) -> Checkup {
    Checkup {
        found,
        ..Checkup::default()
    }
}

fn needs_work() -> Checkup {
    Checkup {
        ran_at: Some(at("2026-12-30T16:04:11Z")),
        ..checkup(vec![config(), weak()])
    }
}

fn text(checkup: &Checkup) -> Text<'_> {
    Text {
        checkup,
        again: "mutastic doctor .".to_string(),
        clock: clock(),
    }
}

fn plain(checkup: &Checkup, width: usize) -> String {
    text(checkup).human(Style::default(), width)
}

#[test]
fn a_person_reads_each_finding_then_the_verdict_last() {
    assert_eq!(
        plain(&needs_work(), 100),
        " ✗ mutastic.yaml doesn't read, so every run stops  config-unreadable
     mutastic.yaml:4
     exclude-test: isn't a section. There's one called exclude-tests:.

 ! Your tests run this code but miss 93 of the 374 changes made to it  weak-tests
     price_table.rs    41 of   96 missed  ━━━━━━━━━━━━━━──────────
     statement.rs      22 of   58 missed  ━━━━━━━━━━━━━━━─────────
     fees.rs           14 of   31 missed  ━━━━━━━━━━━━━───────────
     and 16 more in 2 files
     fix  mutastic next   the one most worth a test, and the test to write

      From  the run on 30 December, 2 days ago
    Doctor  [FAIL] 1 broken · 1 to improve · 9 fine
"
    );
}

#[test]
fn a_narrow_terminal_loses_the_bars_and_wraps_the_rest() {
    let narrow = plain(&needs_work(), 60);
    for line in narrow.lines() {
        assert!(line.chars().count() <= 60 && !line.contains('━'), "{line}");
    }
    let said =
        " ! Your tests run this code but miss 93 of the 374 changes\n   made to it  weak-tests\n";
    assert!(narrow.contains(said), "{narrow}");
    let fix =
        "     fix  mutastic next\n          the one most worth a test, and the test to write\n";
    assert!(narrow.contains(fix), "{narrow}");
}

/// Each width is the last that holds the whole, then the first that doesn't.
#[test]
fn what_just_fits_stays_on_its_line() {
    let shown = checkup(vec![weak()]);
    let id = "made to it  weak-tests\n";
    assert!(plain(&shown, 81).contains(id));
    assert!(plain(&shown, 80).contains("made to it\n   weak-tests\n"));
    let fix = "mutastic next   the one";
    assert!(plain(&shown, 74).contains(fix));
    assert!(!plain(&shown, 73).contains(fix));
    assert!(plain(&shown, 66).contains("missed  ━"));
    assert!(!plain(&shown, 65).contains('━'));
}

/// A file's own count for a finding: of all its mutants for those no test reaches, and of those
/// tests reach for those missed.
#[test]
fn code_no_test_reaches_is_counted_of_it_all() {
    let mut found = Found::of(Check::UntestedCode, "No test reaches it");
    found.files = vec![SourceFile {
        not_covered: 5,
        ..file("src/csv.rs", 4, 3)
    }];
    let shown = checkup(vec![found]);
    let row = "     csv.rs     5 of   12 not covered  ━━━━━━━━━━━━━━──────────\n";
    assert!(plain(&shown, 100).contains(row));
    let evidence = "\n   evidence: src/csv.rs, 5 of 12 not covered\n";
    assert!(text(&shown).agent().contains(evidence));
}

#[test]
fn a_reason_wraps_under_its_start() {
    let shown = Checkup {
        skipped: vec![Skipped {
            check: "no-run".to_string(),
            reason: "one two three four five six".to_string(),
        }],
        ..Checkup::default()
    };
    let wrapped = "            one two three four five six\n";
    assert!(plain(&shown, 39).contains(wrapped));
    let wrapped = "            one two three four five\n            six\n";
    assert!(plain(&shown, 38).contains(wrapped));
}

#[test]
fn one_more_file_is_one_and_three_are_all() {
    let mut four = weak();
    four.files.truncate(4);
    assert!(plain(&checkup(vec![four.clone()]), 100).contains("and 9 more in 1 file\n"));
    four.files.truncate(3);
    assert!(!plain(&checkup(vec![four]), 100).contains(" more in "));
}

#[test]
fn an_edit_is_said_without_a_command_and_wrapped_under_its_start() {
    let found = Found::of(Check::AgentNotesUnread, "Unread").fixed_by(Fix {
        why: "add a line to it, two three four five six: @AGENTS.md".to_string(),
        ..Fix::default()
    });
    assert!(plain(&checkup(vec![found]), 40)
        .contains("     fix  add a line to it, two three\n          four five six: @AGENTS.md\n"));
}

#[test]
fn a_command_alone_and_a_file_to_open_are_lines() {
    let mut found =
        Found::of(Check::BaselineCaught, "Caught").fixed_by(Fix::run("mutastic run".to_string()));
    found.open = Some("target/mutastic/mutation.html".to_string());
    let shown = checkup(vec![found]);
    let lines = "     fix  mutastic run\n     open target/mutastic/mutation.html\n";
    assert!(plain(&shown, 100).contains(lines));
    let agent = text(&shown).agent();
    let lines = "\n   fix: `mutastic run`\n   read: target/mutastic/mutation.html\n";
    assert!(agent.contains(lines), "{agent}");
}

#[test]
fn nothing_to_say_is_two_rows() {
    let well = Checkup {
        ran_at: Some(at("2026-12-30T16:04:11Z")),
        ..Checkup::default()
    };
    assert_eq!(
        plain(&well, 100),
        "      From  the run on 30 December, 2 days ago\n    Doctor  [PASS] 11 fine\n"
    );
}

#[test]
fn what_is_skipped_and_what_waits_are_rows() {
    let mut shown = Checkup {
        skipped: vec![Skipped {
            check: "no-run".to_string(),
            reason: "CI runs it".to_string(),
        }],
        waiting: vec![Check::WeakTests],
        ..Checkup::default()
    };
    assert_eq!(
        plain(&shown, 100),
        "   Skipped  no-run
            CI runs it
   Waiting  1 check needs a run
    Doctor  [PASS] 9 fine
"
    );
    shown.waiting.push(Check::UntestedCode);
    let agent = text(&shown).agent();
    assert!(
        agent.contains("waiting: 2 checks need a run (weak-tests, untested-code)\n"),
        "{agent}"
    );
    assert!(agent.contains("\nskipped no-run: CI runs it\n"), "{agent}");
    let finished: Value = serde_json::from_str(&text(&shown).events("rust")).unwrap();
    assert_eq!(finished["waiting"], json!(["weak-tests", "untested-code"]));
    assert_eq!(
        finished["skipped"],
        json!([{"check": "no-run", "reason": "CI runs it"}])
    );
}

#[test]
fn colour_marks_what_s_broken_and_what_to_copy() {
    let style = Style {
        color: true,
        ..Style::default()
    };
    let shown = text(&needs_work()).human(style, 100);
    for (code, painted) in [
        (paint::RED, "✗"),
        (paint::AMBER, "!"),
        (paint::CYAN, "mutastic next"),
        (paint::RED, "1 broken"),
        (paint::GREEN, "9 fine"),
    ] {
        assert!(
            shown.contains(&paint::paint(true, code, painted)),
            "{painted}"
        );
    }
    assert!(shown.contains(&paint::label(true, style.labels, "FAIL", paint::RED_LABEL)));
}

#[test]
fn an_agent_reads_the_verdict_first_and_the_project_s_text_fenced() {
    let agent = text(&needs_work()).agent();
    let head = format!(
        "mutastic doctor: FAIL · 1 broken, 1 to improve, 9 fine\n\
         from: the run on 30 December, 2 days ago\nrules: {RULES}\n<<mutastic-data"
    );
    assert!(agent.starts_with(&head), "{agent}");
    let found = "
1. broken config-unreadable: mutastic.yaml doesn't read, so every run stops
   at mutastic.yaml:4
   evidence: exclude-test: isn't a section. There's one called exclude-tests:.
   done when: `mutastic doctor .` no longer lists config-unreadable

2. to improve weak-tests: Your tests run this code but miss 93 of the 374 changes made to it
   evidence: src/price_table.rs, 41 of 96 missed
   evidence: src/statement.rs, 22 of 58 missed
   evidence: src/fees.rs, 14 of 31 missed
   fix: `mutastic next` (the one most worth a test, and the test to write)
   done when: `mutastic doctor .` no longer lists weak-tests
";
    assert!(agent.contains(found), "{agent}");
}

#[test]
fn what_is_a_person_s_to_decide_is_asked_of_one() {
    let found = Found::of(Check::ProposalsWaiting, "1 proposed ignore waits").fixed_by(Fix {
        command: "mutastic ignore --accept m00000001".to_string(),
        why: "or --remove".to_string(),
        person: true,
    });
    let agent = text(&checkup(vec![found])).agent();
    let asked = "\n   ask a person to run: `mutastic ignore --accept m00000001` (or --remove)\n";
    assert!(agent.contains(asked), "{agent}");
    assert!(!agent.contains("fix: "));
}

#[test]
fn an_agent_with_nothing_to_do_reads_no_rules() {
    assert_eq!(
        text(&Checkup::default()).agent(),
        "mutastic doctor: PASS · 0 broken, 0 to improve, 11 fine\n"
    );
}

#[test]
fn the_events_are_one_a_finding_then_the_verdict() {
    let events = text(&needs_work()).events("rust");
    let lines: Vec<&str> = events.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(
        lines[0],
        "{\"schema\":\"mutastic.events/v1\",\"edition\":\"rust\",\"reason\":\"doctor-finding\",\
         \"check\":\"config-unreadable\",\"level\":\"broken\",\
         \"message\":\"mutastic.yaml doesn't read, so every run stops\",\
         \"location\":{\"file\":\"mutastic.yaml\",\"line\":4},\
         \"detail\":[\"exclude-test: isn't a section. There's one called exclude-tests:.\"]}"
    );
    let weak: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(weak["level"], "improve");
    assert_eq!((weak.get("detail"), weak.get("location")), (None, None));
    assert_eq!(weak["command"], "mutastic next");
    assert_eq!(
        weak["files"][0],
        json!({"file": "src/price_table.rs", "caught": 55, "missed": 41, "notCovered": 0})
    );
    assert_eq!(
        lines[2],
        "{\"schema\":\"mutastic.events/v1\",\"edition\":\"rust\",\"reason\":\"doctor-finished\",\
         \"passed\":false,\"broken\":1,\"improve\":1,\"fine\":9,\"waiting\":[],\"skipped\":[],\
         \"ranAt\":\"2026-12-30T16:04:11Z\"}"
    );
}

#[test]
fn the_run_s_day_is_said_with_how_long_ago() {
    for (ran, said) in [
        ("2027-01-01T01:00:00Z", "on 1 January, today"),
        ("2026-12-31T23:00:00Z", "on 31 December, yesterday"),
        ("2026-12-30T16:04:11Z", "on 30 December, 2 days ago"),
        ("2026-03-08T12:00:00Z", "on 8 March, 299 days ago"),
        ("2026-03-07T12:00:00Z", "on 7 March 2026, 300 days ago"),
    ] {
        assert_eq!(clock().when(at(ran)), said);
    }
}

/// The day is the wall clock's: the same moment is a day later east of here, or one earlier west.
#[test]
fn the_day_is_the_one_here() {
    let ran = at("2026-12-30T16:04:11Z");
    let here = |ahead| Clock { ahead, ..clock() }.when(ran);
    assert_eq!(here(9 * 3600), "on 31 December, 2 days ago");
    assert_eq!(here(-17 * 3600), "on 29 December, 3 days ago");
}

#[test]
fn a_zone_is_read_as_date_prints_it() {
    assert_eq!(ahead("+0000\n"), Some(0));
    assert_eq!(ahead("+0530"), Some(19_800));
    assert_eq!(ahead("-0330"), Some(-12_600));
    for other in [
        "", "+05", "+05:30", "0530", "+05x0", "+-530", "+00530", "UTC",
    ] {
        assert_eq!(ahead(other), None, "{other}");
    }
}

#[test]
fn a_time_is_read_as_it_s_written() {
    for written in [
        "1970-01-01T00:00:00Z",
        "1970-03-01T00:00:01Z",
        "2000-02-29T23:59:59Z",
        "2026-12-30T16:04:11Z",
        "2100-03-01T00:00:00Z",
    ] {
        assert_eq!(instant(written).map(utc).as_deref(), Some(written));
    }
    assert_eq!(
        instant("2001-09-09T01:46:40Z"),
        Some(UNIX_EPOCH + Duration::from_secs(1_000_000_000))
    );
    for other in [
        "",
        "soon",
        "1969-12-31T00:00:00Z",
        "0000-01-01T00:00:00Z",
        "2026",
        "2026-12",
        "2026-12-30T16",
        "2026-12-30T16:04",
        "2026-02-31T00:00:00Z",
        "2026-13-01T00:00:00Z",
        "2026-00-01T00:00:00Z",
        "2026-01-00T00:00:00Z",
        "2026-01-32T00:00:00Z",
        "2026-12-30T25:00:00Z",
        "2026-12-30",
        "2026-12-30T16:04:11+01:00",
    ] {
        assert_eq!(instant(other), None, "{other}");
    }
}

fn slow() -> Found {
    let secs = Duration::from_secs;
    let says = "5 of 640 tests take 91% of the test time, 3m02s of 3m20s";
    let mut found = Found::of(Check::SlowTests, says).fixed_by(Fix {
        why: "make them faster".to_string(),
        ..Fix::default()
    });
    found.slow = Some(Slow {
        tests: vec![
            ("statement_is_whole".to_string(), secs(100)),
            ("imports".to_string(), secs(48)),
            ("closes".to_string(), Duration::from_millis(4_200)),
            ("late".to_string(), secs(3)),
            ("later".to_string(), secs(2)),
        ],
        all: secs(200),
    });
    found.open = Some("https://example.com/#slow".to_string());
    found
}

#[test]
fn slow_tests_are_rows_with_their_share_of_the_time() {
    let shown = checkup(vec![slow()]);
    let wide = plain(&shown, 100);
    let rows = "\
\u{20}    statement_is_whole   1m40s  ━━━━━━━━━━━━────────────
     imports              48.0s  ━━━━━━──────────────────
     closes                4.2s  ━───────────────────────
     and 5.0s in 2 more
     fix  make them faster
     open https://example.com/#slow
";
    assert!(wide.contains(rows), "{wide}");
    let narrow = plain(&shown, 50);
    assert!(
        narrow.contains("     imports              48.0s\n"),
        "{narrow}"
    );
    let style = Style {
        color: true,
        ..Style::default()
    };
    let painted = text(&shown).human(style, 100);
    let bar = paint::paint(true, paint::AMBER, &glyphs::FILLED.repeat(12));
    assert!(painted.contains(&bar), "{painted}");
}

#[test]
fn slow_tests_are_evidence_for_an_agent_and_all_in_the_event() {
    let shown = checkup(vec![slow()]);
    let agent = text(&shown).agent();
    let evidence = "   evidence: statement_is_whole, 1m40s\n   evidence: imports, 48.0s\n   \
                    evidence: closes, 4.2s\n   fix: make them faster\n   read: https";
    assert!(agent.contains(evidence), "{agent}");
    let events = text(&shown).events("rust");
    let first: Value = serde_json::from_str(events.lines().next().unwrap()).unwrap();
    assert_eq!(first["tests"].as_array().unwrap().len(), 5);
    assert_eq!(
        first["tests"][2],
        json!({"test": "closes", "durationMs": 4200})
    );
    assert!(first["command"].is_null());
}
