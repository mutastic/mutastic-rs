//! `mutastic.yaml`, as `mutastic-core`'s [`config`](mutastic_core::config) reads it for every
//! edition, with the Rust edition's: patterns name Rust paths, `shop::Money::add`, with `::`
//! between their names and `crate::` at the top; the arid rules are Rust's; the operators and
//! their sets are `sites`' and the rules files'; and `filters:`, which names a compiled plugin's
//! filters, is an error, as the Rust edition has no compiled plugins yet.

use std::path::Path;

use mutastic_core::config::Configuring;

use crate::failure::Failure;
use crate::rust_edition::Rust;

pub use mutastic_core::config::{
    nearest, normalized, parse_ceiling, relative, value, without_comment, Configuration,
    ExcludedTest, Rule, FILE,
};

impl Configuring for Rust {
    const SEPARATOR: &'static str = "::";
    const ROOT: &'static str = "crate";
    const NO_FILTERS: &'static str =
        "filters come from compiled plugins, which the Rust edition doesn't have yet";

    fn arid_rule(reason: &str) -> Option<&'static str> {
        crate::arid::rule(reason).map(|rule| rule.id)
    }

    fn arid_ids() -> Vec<&'static str> {
        crate::arid::ids()
    }

    fn set(name: &str) -> Vec<&'static str> {
        use crate::sites;
        let set = match name {
            "defaults" => sites::DEFAULTS,
            "stronger" => sites::STRONGER,
            _ => sites::ALL,
        };
        let tier = if name == "all" { "extended" } else { name };
        set.iter()
            .copied()
            .chain(
                crate::callrules::loaded()
                    .iter()
                    .filter(|r| r.in_tier(tier))
                    .map(|r| r.id),
            )
            .collect()
    }

    fn operators() -> Vec<&'static str> {
        crate::sites::ALL
            .iter()
            .copied()
            .chain(crate::callrules::loaded().iter().map(|rule| rule.id))
            .collect()
    }
}

/// The configuration in `dir`, or none when it has no `mutastic.yaml`.
pub fn read(dir: &Path) -> Result<Configuration, Failure> {
    Configuration::read::<Rust>(dir)
}

/// Reads the file a line at a time, as `mutastic.yaml` in the directory it's read from.
pub fn parse(text: &str) -> Result<Configuration, String> {
    mutastic_core::config::parse::<Rust>(text)
}

/// The operators `entries` choose, as `--operators` and `operators:` read them.
pub fn resolve(entries: &[String], from: &str) -> Result<Vec<&'static str>, Failure> {
    mutastic_core::config::resolve::<Rust>(entries, from)
}

/// The operators `entries` choose, each said, in an error, to be from its own place in `from`.
pub fn resolve_from(entries: &[String], from: &[String]) -> Result<Vec<&'static str>, Failure> {
    mutastic_core::config::resolve_from::<Rust>(entries, from)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use mutastic_core::config::BUILD_SHAPE;

    use super::*;

    #[test]
    fn the_java_editions_shape_is_read_with_rust_paths() {
        let config = parse(
            "# the project's say\nrules:\n  - skip: shop::generated::**\n    reason: protobuf output\n\
             \x20 - mutate: 'shop::Money::fmt'\n    reason: shown to customers # why\n\
             plugins:\n  - rules/strings.yaml\noperators:\n  - stronger\n  - -stream/swap-match\n",
        )
        .unwrap();
        assert_eq!(config.rules.len(), 2);
        assert_eq!(
            config.rules[0].skip_reason(),
            "user: protobuf output (rule `skip: shop::generated::**`)"
        );
        assert!(config.rules[1].mutate);
        assert_eq!(config.plugins, [PathBuf::from("rules/strings.yaml")]);
        assert_eq!(config.operators, ["stronger", "-stream/swap-match"]);
    }

    /// An `output:` rule names the project's own output calls, with its reason.
    #[test]
    fn an_output_rule_names_the_projects_own_output_calls() {
        let config = parse(
            "rules:\n  - output: crate::audit::record\n    reason: the audit trail\n\
             \x20 - output: metrics::counter\n    reason: a metric\n",
        )
        .unwrap();
        assert_eq!(config.rules.len(), 2);
        assert!(config.rules.iter().all(|rule| rule.output && !rule.skips()));
        assert_eq!(config.rules[0].written(), "output: crate::audit::record");
        assert!(config.rules[0].names_call::<Rust>("audit::record"));
        assert!(config.rules[0].names_call::<Rust>("record"));
        assert!(config.rules[0].names_call::<Rust>("crate::audit::record"));
        assert!(!config.rules[0].names_call::<Rust>("audit::keep"));
        assert!(!config.rules[0].names_call::<Rust>("other::audit::record"));
        assert!(config.rules[1].names_call::<Rust>("counter"));
        assert_eq!(
            config.rules[1].output_reason("metrics::counter"),
            "arid: only calls metrics::counter (a metric)"
        );
    }

    #[test]
    fn what_it_doesnt_understand_is_an_error_that_names_the_line() {
        for (text, error) in [
            ("rule:\n", "mutastic.yaml line 1: rule: isn't a section. There's one called rules:."),
            ("colour:\n", "mutastic.yaml line 1: colour: isn't a section; the sections are extends:, rules:, plugins:, filters:, operators:, exclude-tests:, gate:, build:, timeout-ceiling: and doctor:"),
            ("operators: [stronger]\n", "mutastic.yaml line 1: operators: takes a list, an item a line under it:\n  operators:\n    - stronger"),
            ("rules:\n  - skp: a\n", "mutastic.yaml line 2: skp: isn't a rule. There's one called skip:."),
            ("extends: a.yaml\nextends: b.yaml\n", "mutastic.yaml line 2: a file extends one other file, once"),
            ("extends: ''\n", "mutastic.yaml line 1: `extends:` needs a path, such as ../mutastic.yaml"),
            ("extends: a.yaml\n  - x\n", "mutastic.yaml line 2: a list item needs a section above it"),
            ("rules:\n  - skip: a::**\n", "mutastic.yaml line 2: the rule `skip: a::**` needs a `reason:` under it"),
            ("rules:\n  - drop: a\n", "mutastic.yaml line 2: a rule is `- skip: <pattern>`, `- mutate: <pattern>` or `- output: <pattern>`, then `reason: …`"),
            ("rules:\n  - output: audit::record\n", "mutastic.yaml line 2: the rule `output: audit::record` needs a `reason:` under it"),
            ("rules:\n  - output: a\n    arid: [mutastic:output]\n    reason: r\n", "mutastic.yaml line 3: `arid:` goes on a `mutate:` rule: it says which arid skips to bring back, and an `output:` rule's calls are all skipped as `mutastic:output`"),
            ("operators:\n  stronger\n", "mutastic.yaml line 2: expected a list item, `- …`"),
            ("rules:\n  - mutate: a\n    arid: [mutastic:outptu]\n    reason: r\n", "mutastic.yaml line 3: mutastic:outptu isn't an arid rule. There's one called mutastic:output."),
            ("rules:\n  - mutate: a\n    arid: [sleeps]\n    reason: r\n", "mutastic.yaml line 3: sleeps isn't an arid rule; the rules are mutastic:debug-representations, mutastic:output, mutastic:messages, mutastic:capacity, mutastic:wait-times, mutastic:waits, mutastic:null-checks, mutastic:thread-names, mutastic:keep-alive, mutastic:stack-sizes and mutastic:c-results"),
            ("rules:\n  - skip: a\n    arid: [mutastic:output]\n    reason: r\n", "mutastic.yaml line 3: `arid:` goes on a `mutate:` rule: it says which arid skips to bring back, and a `skip:` rule skips everything it covers"),
            ("doctor:\n  - skip: no-run\n", "mutastic.yaml line 2: the check `no-run` needs a `reason:` under it: why it's skipped, which doctor shows"),
            ("doctor:\n  - skip: no-run\ngate:\n", "mutastic.yaml line 3: the check `no-run` needs a `reason:` under it: why it's skipped, which doctor shows"),
            ("doctor:\n  - skip: no-run\n    reason: ''\n", "mutastic.yaml line 3: the check `no-run` needs a `reason:` under it: why it's skipped, which doctor shows"),
            ("doctor:\n  - skip: no-run\n  - skip: weak-tests\n    reason: r\n", "mutastic.yaml line 3: the check `no-run` needs a `reason:` under it: why it's skipped, which doctor shows"),
            ("doctor:\n  - no-run\n", "mutastic.yaml line 2: a check doctor skips is `- skip: <check>`, then `reason: …`"),
            ("doctor:\n  - skip: ''\n", "mutastic.yaml line 2: a check doctor skips is `- skip: <check>`, then `reason: …`"),
            ("doctor:\n  - skip: no-run\n    reason: r\n    reason: s\n", "mutastic.yaml line 4: a check doctor skips is `- skip: <check>`, then `reason: …`"),
            ("doctor:\n  - skip: weak-test\n", "mutastic.yaml line 2: weak-test isn't a check. There's one called weak-tests."),
            ("doctor:\n  - skip: config-unreadable\n", "mutastic.yaml line 2: config-unreadable isn't a check doctor can skip; they are no-run, weak-tests, untested-code, slow-tests, long-run, baseline-caught, proposals-waiting, agent-notes-old and agent-notes-unread"),
            ("exclude-tests:\n  - test: tests::races\n", "mutastic.yaml line 2: the test `tests::races` needs a `reason:` under it: why it's left out, which the summary shows"),
            ("exclude-tests:\n  - test: a\n    reason: ''\noperators:\n  - stronger\n", "mutastic.yaml line 4: the test `a` needs a `reason:` under it: why it's left out, which the summary shows"),
            ("exclude-tests:\n  - test: a\n  - test: b\n    reason: r\n", "mutastic.yaml line 3: the test `a` needs a `reason:` under it: why it's left out, which the summary shows"),
            ("exclude-tests:\n  - test: a\n    reason: r\n    reason: s\n", "mutastic.yaml line 4: the test `a` has one `reason:`"),
            ("exclude-tests:\n  - tests::races\n", "mutastic.yaml line 2: a test to leave out is `- test: <name>`, then `reason: …`"),
            ("exclude-tests:\n  reason: r\n", "mutastic.yaml line 2: a test to leave out is `- test: <name>`, then `reason: …`"),
            ("exclude-tests: [a]\n", "mutastic.yaml line 1: exclude-tests: takes a list, an item a line under it:\n  exclude-tests:\n    - a"),
            ("exclude-test:\n", "mutastic.yaml line 1: exclude-test: isn't a section. There's one called exclude-tests:."),
            ("rules:\n  - mutate: a\n    arid: []\n    reason: r\n", "mutastic.yaml line 4: the rule `mutate: a` has an empty `arid:` list: name the rules to bring back, or leave `arid:` out to bring back every arid skip"),
            ("timeout-ceiling: 10\n", "mutastic.yaml line 1: `timeout-ceiling:` takes a time above 0 with its unit, such as 10m, 90s or 2h, not 10"),
            ("timeout-ceiling: 10m\ntimeout-ceiling: 5m\n", "mutastic.yaml line 2: a file sets `timeout-ceiling:` once"),
            ("timeout_ceiling: 10m\n", "mutastic.yaml line 1: timeout_ceiling: isn't a section. There's one called timeout-ceiling:."),
            ("exclude-tests:\n  - test: a\n    reason: |\n      two\n      lines\n", "mutastic.yaml line 3: a value is one line: fold a long one with `>-` and the lines under it"),
        ] {
            assert_eq!(parse(text).unwrap_err(), error);
        }
    }

    /// A long reason folds onto the lines under its key, as YAML's `>-` does, as in the Java
    /// edition's ConfigurationTest.
    #[test]
    fn a_long_reason_folds_onto_the_lines_under_it() {
        let config = parse(
            "exclude-tests:\n  - test: races\n    reason: >-\n      shares port 8080 with the payment stub,\n      which starts once per process\n\n\
             \x20 - test: pricing\n    reason: >\n      rounding changes next week\n\
             rules:\n  - skip: shop::telemetry\n    reason: >-\n      shown to no one\n",
        )
        .unwrap();
        let reasons: Vec<_> = config
            .exclude_tests
            .iter()
            .map(|left_out| (left_out.test.as_str(), left_out.reason.as_str()))
            .collect();
        assert_eq!(
            reasons,
            [
                (
                    "races",
                    "shares port 8080 with the payment stub, which starts once per process"
                ),
                ("pricing", "rounding changes next week"),
            ]
        );
    }

    /// A `mutate:` rule's `arid:` names the arid rules it brings back, on its line or under it,
    /// before or after its reason, as in the Java edition.
    #[test]
    fn a_mutate_rule_names_the_arid_rules_it_brings_back() {
        let config = parse(
            "rules:\n  - mutate: shop::log\n    arid: [mutastic:output, \"mutastic:null-checks\"]\n    reason: read\n\
             \x20 - mutate: shop::check\n    reason: checked\n    arid: mutastic:null-checks\n\
             \x20 - mutate: shop::both\n    arid:\n      - mutastic:output\n    reason: both\n\
             \x20 - mutate: shop::all\n    reason: all\n",
        )
        .unwrap();
        let arid: Vec<(&str, Vec<&str>)> = config
            .rules
            .iter()
            .map(|rule| {
                (
                    rule.target.as_str(),
                    rule.arid.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            arid,
            [
                ("shop::log", vec!["mutastic:output", "mutastic:null-checks"]),
                ("shop::check", vec!["mutastic:null-checks"]),
                ("shop::both", vec!["mutastic:output"]),
                ("shop::all", vec![]),
            ]
        );
    }

    /// `build:`'s `args:` are kept in order, each with its line; the nearer file's replace the one it
    /// extends's, and nothing else goes under `build:`.
    #[test]
    fn the_build_gets_its_arguments() {
        let read = parse("build:\n  args:\n    - --offline\n    - '--config=a=\"b\"'\n").unwrap();
        let args = read.build_args.unwrap();
        let words: Vec<&str> = args.iter().map(|(word, _)| word.as_str()).collect();
        assert_eq!(words, ["--offline", "--config=a=\"b\""]);
        assert!(args[1].1.ends_with("line 4"), "{}", args[1].1);
        assert_eq!(parse("rules:\n").unwrap().build_args, None);
        assert_eq!(parse("build:\n  args:\n").unwrap().build_args, Some(vec![]));
        for text in ["build: {}\n", "build:\n  - x\n", "build:\n  argz:\n"] {
            assert!(parse(text).unwrap_err().contains(BUILD_SHAPE), "{text}");
        }
    }

    /// `timeout-ceiling:` sets the most one mutant's tests may take, quoted or not, and a file's
    /// own is kept over the one it extends.
    #[test]
    fn timeout_ceiling_sets_the_most_a_mutants_tests_take() {
        let minutes = |m: u64| Some(std::time::Duration::from_secs(m * 60));
        assert_eq!(
            parse("timeout-ceiling: 30m\n").unwrap().timeout_ceiling,
            minutes(30)
        );
        assert_eq!(
            parse("operators:\n  - stronger\ntimeout-ceiling: '2h' # a long suite\n")
                .unwrap()
                .timeout_ceiling,
            minutes(120)
        );
        assert_eq!(
            parse("operators:\n  - stronger\n").unwrap().timeout_ceiling,
            None
        );
        let dir = written(
            "ceiling",
            &[
                ("mutastic.yaml", "timeout-ceiling: 30m\n"),
                (
                    "own/mutastic.yaml",
                    "extends: ../mutastic.yaml\ntimeout-ceiling: 5m\n",
                ),
                ("kept/mutastic.yaml", "extends: ../mutastic.yaml\n"),
            ],
        );
        let read = |package: &str| Configuration::read::<Rust>(&dir.join(package)).unwrap();
        assert_eq!(read("own").timeout_ceiling, minutes(5));
        assert_eq!(read("kept").timeout_ceiling, minutes(30));
    }

    /// A directory of its own for one test, with `files` written in it.
    fn written(label: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mutastic-config-{label}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        for (path, text) in files {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        dir
    }

    /// `doctor:` names checks `mutastic doctor` skips, each with the reason it shows: one named twice
    /// keeps the first, and a file's own comes before the one it extends.
    #[test]
    fn a_check_is_skipped_with_its_reason() {
        let top =
            "doctor:\n  - skip: no-run\n    reason: top\n  - skip: weak-tests\n    reason: top\n";
        let own = "extends: ../mutastic.yaml\ndoctor:\n  - skip: 'no-run'\n    reason: CI runs it # weekly\n\
                   \x20 - skip: no-run\n    reason: again\noperators:\n  - stronger\n";
        let files = [("mutastic.yaml", top), ("shop/mutastic.yaml", own)];
        let dir = written("skipped-checks", &files);
        let shop = Configuration::read::<Rust>(&dir.join("shop")).unwrap();
        let skipped: Vec<(&str, &str)> = shop
            .skipped_checks
            .iter()
            .map(|skipped| (skipped.check.as_str(), skipped.reason.as_str()))
            .collect();
        assert_eq!(skipped, [("no-run", "CI runs it"), ("weak-tests", "top")]);
        assert_eq!(shop.operators, ["stronger"]);
    }

    /// `exclude-tests:` leaves tests out of every run, each with the reason the summary shows.
    #[test]
    fn a_test_is_left_out_with_its_reason() {
        let config = parse(
            "exclude-tests:\n  - test: checkout::tests::pays_once\n    reason: shares port 8080 # #412\n\
             \x20 - test: 'tests'\n    reason: \"a race\"\n",
        )
        .unwrap();
        assert_eq!(
            config.exclude_tests,
            [
                ExcludedTest {
                    test: "checkout::tests::pays_once".into(),
                    reason: "shares port 8080".into(),
                },
                ExcludedTest {
                    test: "tests".into(),
                    reason: "a race".into(),
                },
            ]
        );
    }

    #[test]
    fn a_file_adds_what_it_extends_after_its_own() {
        let top =
            "rules:\n  - skip: shop::**\n    reason: top\n  - skip: a::**\n    reason: both\n\
                   plugins:\n  - rules/top.yaml\noperators:\n  - stronger\n\
                   exclude-tests:\n  - test: tests::races\n    reason: top's\n  - test: tests::ports\n    reason: top\n";
        let dir = written(
            "extends",
            &[
                ("mutastic.yaml", top),
                (
                    "shop/mutastic.yaml",
                    "extends: ../mutastic.yaml\nrules:\n  - skip: shop::legacy::**\n    reason: own\n\
                     \x20 - skip: a::**\n    reason: both\nplugins:\n  - rules/shop.yaml\n  - ../rules/top.yaml\n\
                     exclude-tests:\n  - test: tests::races\n    reason: shop's\n",
                ),
                (
                    "billing/mutastic.yaml",
                    "extends: ../mutastic.yaml\noperators:\n  - defaults\n",
                ),
            ],
        );
        let shop = Configuration::read::<Rust>(&dir.join("shop")).unwrap();
        let reasons: Vec<&str> = shop.rules.iter().map(|r| r.reason.as_str()).collect();
        assert_eq!(reasons, ["own", "both", "top"]);
        assert_eq!(
            shop.plugins,
            [dir.join("shop/rules/shop.yaml"), dir.join("rules/top.yaml")]
        );
        assert_eq!(shop.operators, ["stronger"]);
        let left_out: Vec<(&str, &str)> = shop
            .exclude_tests
            .iter()
            .map(|test| (test.test.as_str(), test.reason.as_str()))
            .collect();
        assert_eq!(
            left_out,
            [("tests::races", "shop's"), ("tests::ports", "top")],
            "the file's own reason is the one kept"
        );
        let billing = Configuration::read::<Rust>(&dir.join("billing")).unwrap();
        assert_eq!(billing.operators, ["defaults"]);
        assert_eq!(billing.rules.len(), 2);
        // Only what a file names applies: a package's file without extends: is all there is.
        std::fs::write(
            dir.join("billing/mutastic.yaml"),
            "operators:\n  - defaults\n",
        )
        .unwrap();
        assert!(Configuration::read::<Rust>(&dir.join("billing"))
            .unwrap()
            .rules
            .is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn extends_names_a_file_that_is_there_and_never_comes_round() {
        let dir = written(
            "extends-errors",
            &[
                ("missing/mutastic.yaml", "extends: ../top.yaml\n"),
                ("a/mutastic.yaml", "extends: ../mutastic.yaml\n"),
                ("mutastic.yaml", "extends: a/mutastic.yaml\n"),
                ("deep/mutastic.yaml", "extends: ../bad.yaml\n"),
                ("bad.yaml", "rules:\n  - skip: x::**\n"),
            ],
        );
        let error = |sub: &str| {
            Configuration::read::<Rust>(&dir.join(sub))
                .unwrap_err()
                .message
        };
        assert_eq!(
            error("missing"),
            "mutastic.yaml line 1: extends ../top.yaml, which isn't there"
        );
        assert_eq!(
            error("a"),
            "extends: goes round in a loop: mutastic.yaml extends ../mutastic.yaml extends mutastic.yaml"
        );
        // An error in the file extended names that file, from the first.
        assert_eq!(
            error("deep"),
            "../bad.yaml line 2: the rule `skip: x::**` needs a `reason:` under it"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_nearest_file_is_looked_for_up_to_the_repository_or_the_run() {
        let dir = written(
            "nearest",
            &[("mutastic.yaml", "rules:\n"), ("shop/src/lib.rs", "")],
        );
        let dir = std::fs::canonicalize(dir).unwrap();
        let shop = dir.join("shop");
        // Outside a repository, no higher than the run's directory.
        assert_eq!(nearest(&shop, &dir), Some(dir.clone()));
        assert_eq!(nearest(&shop, &shop), None);
        // In one, up to its top, however it's run.
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        assert_eq!(nearest(&shop, &shop), Some(dir.clone()));
        // The package's own file is nearer.
        std::fs::write(shop.join("mutastic.yaml"), "rules:\n").unwrap();
        assert_eq!(nearest(&shop, &dir), Some(shop.clone()));
        // Never above the repository's top.
        std::fs::remove_file(shop.join("mutastic.yaml")).unwrap();
        std::fs::create_dir_all(shop.join(".git")).unwrap();
        assert_eq!(nearest(&shop, &shop), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn paths_are_named_from_the_first_files_directory() {
        assert_eq!(
            relative(Path::new("/a/b"), Path::new("/a/mutastic.yaml")),
            Path::new("../mutastic.yaml")
        );
        assert_eq!(relative(Path::new("/a"), Path::new("/a")), Path::new(""));
        assert_eq!(normalized(Path::new("./a/b/../c")), Path::new("a/c"));
        assert_eq!(normalized(Path::new("../a")), Path::new("../a"));
    }

    #[test]
    fn patterns_match_paths_as_the_java_editions_match_classes() {
        let rule = |target: &str| Rule {
            target: target.into(),
            reason: "r".into(),
            ..Rule::default()
        };
        assert!(rule("shop::generated::**").covers::<Rust>("shop::generated::proto::Order::new"));
        assert!(rule("shop::*::Money").covers::<Rust>("shop::money::Money::add"));
        assert!(rule("shop::*").covers::<Rust>("shop::total"));
        assert!(!rule("shop::*").covers::<Rust>("shop::money::Money::add"));
        assert!(rule("shop::Money::fmt").covers::<Rust>("shop::Money::fmt"));
        assert!(!rule("shop::Money::fmt").covers::<Rust>("shop::Money::add"));
        assert!(!rule("shop::*::Money").covers::<Rust>("shop::a::b::Money::add"));
    }

    #[test]
    fn operators_are_chosen_as_the_java_edition_chooses_them() {
        let chosen = resolve(&["defaults".into(), "-mutastic/boundary".into()], "t").unwrap();
        assert!(!chosen.contains(&crate::sites::BOUNDARY));
        assert!(chosen.contains(&crate::sites::MATH));
        let stream = resolve(&["stream".into()], "t").unwrap();
        assert!(!stream.is_empty() && stream.iter().all(|id| id.starts_with("stream/")));
        let refused = resolve(&["nope".into()], "--operators")
            .unwrap_err()
            .message;
        assert!(
            refused.starts_with("--operators: nope isn't an operator mutastic has.\n"),
            "{refused}"
        );
        assert!(
            refused.contains("a set (defaults, stronger, extended or all), a namespace ("),
            "{refused}"
        );
        assert!(
            refused.ends_with("\n  mutastic mutants --operators=all"),
            "{refused}"
        );
        assert!(resolve(&["strong".into()], "--operators")
            .unwrap_err()
            .message
            .starts_with(
            "--operators: strong isn't an operator mutastic has. There's one called stronger.\n"
        ));
    }

    #[test]
    fn the_gate_chooses_its_own_operators() {
        let config =
            parse("operators:\n  - defaults\ngate:\n  operators:\n    - stronger\n    - -stream\n")
                .unwrap();
        assert_eq!(config.operators, ["defaults"]);
        assert_eq!(config.gate_operators, ["stronger", "-stream"]);
        assert_eq!(config.gate_operators_from[1], "mutastic.yaml line 6");
        for refused in [
            "gate: {operators: stronger}\n",
            "gate:\n  - stronger\n",
            "gate:\n  threshold:\n",
        ] {
            let error = parse(refused).unwrap_err();
            assert!(
                error.contains("gate: takes operators:, a list under it"),
                "{refused}: {error}"
            );
        }
    }

    #[test]
    fn an_operator_written_in_the_file_is_named_by_its_line() {
        let config = parse("operators:\n  - defaults\n  - mutastic/bondary\n").unwrap();
        let refused = resolve_from(&config.operators, &config.operators_from)
            .unwrap_err()
            .message;
        assert!(
            refused.starts_with(
                "mutastic.yaml line 3: mutastic/bondary isn't an operator mutastic has. There's \
                 one called mutastic/boundary.\n"
            ),
            "{refused}"
        );
    }

    #[test]
    fn a_plugin_is_named_by_its_line() {
        let config = parse("plugins:\n  - rules/a.yaml\n  - rules/b.yaml\n").unwrap();
        assert_eq!(
            config.plugins_from,
            ["mutastic.yaml line 2", "mutastic.yaml line 3"]
        );
        let refused = crate::callrules::read(&config.plugins[1], &config.plugins_from[1]);
        assert_eq!(
            refused.unwrap_err().message,
            "mutastic.yaml line 3: the plugin rules/b.yaml isn't there. A plugin's path is from \
             the directory of the file that names it."
        );
    }
}
