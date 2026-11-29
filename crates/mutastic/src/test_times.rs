//! What the tests take at each site, kept in `target/mutastic/test-times.tsv` beside
//! `last-run.tsv`, so `mutastic mutants --operators=…` can say what a set would add to a run before
//! it's run, as the Java edition says it.
//!
//! A whole run writes it, from its coverage pass; so does `mutastic mutants --estimate`, from a
//! coverage pass of every mutant's site. The file is one entry per line, tab-separated: `kind`
//! (`run` or `coverage pass`), `at` (UTC, to the second), `operators` (the ids, sorted), `code`
//! (the hash of the crate's source files), a `base` line for each mutant of that set, a `measured`
//! line for each site the pass measured, and `site <site> <ms>` with the summed time of the tests
//! that reach it, 0 for one no test reaches. A site no pass measured blocks an estimate; one with
//! 0 costs nothing.
//!
//! A mutant's cost is the engine's own expected cost for it: what the tests that reach its site
//! took, or nothing for one that's skipped, a twin, or reached by no test. It's "up to", as a
//! caught mutant stops at its first failing test.
//! The core's (`test_times`).

pub use mutastic_core::test_times::*;

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;
    use std::time::Duration;

    use crate::sites::Mutant;

    fn record() -> TestTimes {
        TestTimes {
            kind: Kind::Run,
            at: "2026-11-22T14:03:00Z".into(),
            operators: "boundary,math".into(),
            code: "c".into(),
            base: BTreeSet::from(["m1".to_string()]),
            sites: BTreeMap::from([
                ("src/lib.rs:10-20".to_string(), Duration::from_millis(2100)),
                ("src/lib.rs:30-40".to_string(), Duration::ZERO),
            ]),
        }
    }

    fn mutant(id: &str, site: std::ops::Range<usize>) -> Mutant {
        let found = crate::sites::find(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pricing"),
            "pricing",
            &[std::path::PathBuf::from("src/lib.rs")],
            crate::sites::DEFAULTS,
        );
        let mut mutant = found
            .mutants
            .into_iter()
            .next()
            .expect("the fixture's mutants");
        mutant.id = id.to_string();
        mutant.file = "src/lib.rs".into();
        mutant.site = site;
        mutant.skipped = None;
        mutant
    }

    fn now<'a>(mutants: &'a [Mutant]) -> Now<'a> {
        Now {
            code: "c",
            configured: "boundary,math",
            mutants,
        }
    }

    fn named(ids: &str) -> String {
        if ids == "boundary,math" {
            "defaults".into()
        } else {
            format!("{} operators", ids.split(',').count())
        }
    }

    #[test]
    fn a_record_reads_back_as_it_was_written() {
        let file = std::env::temp_dir().join(format!("mutastic-times-{}.tsv", std::process::id()));
        record().write(&file).unwrap();
        let read = TestTimes::read(&file);
        std::fs::write(&file, "kind\trun\nat\tyesterday\noperators\tx\ncode\tc\n").unwrap();
        let badly_dated = TestTimes::read(&file);
        std::fs::write(&file, "kind\trun\nsomething else\n").unwrap();
        let unreadable = TestTimes::read(&file);
        std::fs::remove_file(&file).ok();
        assert_eq!(read, Some(record()));
        assert_eq!(badly_dated, None);
        assert_eq!(unreadable, None);
    }

    #[test]
    fn a_time_reads_as_a_date_in_utc() {
        assert_eq!(
            when("2026-11-22T14:03:59Z").as_deref(),
            Some("22 Nov 2026 14:03 UTC")
        );
        assert_eq!(
            when("2027-01-05T09:00:00Z").as_deref(),
            Some("5 Jan 2027 09:00 UTC")
        );
        assert_eq!(when("2026-13-01T00:00:00Z"), None);
        assert_eq!(when("22 Nov"), None);
    }

    #[test]
    fn what_a_set_adds_is_the_time_of_the_sites_its_new_mutants_are_at() {
        let mutants = [
            mutant("m1", 10..20),
            mutant("m2", 10..20),
            mutant("m3", 30..40),
        ];
        assert_eq!(
            record().against(&now(&mutants), named),
            "estimate: 2 more mutants than defaults, up to 2.1s more of tests, from the run of \
             22 Nov 2026 14:03 UTC"
        );
        assert_eq!(
            record().against(&now(&mutants[..1]), named),
            "estimate: no more mutants than defaults, from the run of 22 Nov 2026 14:03 UTC"
        );
    }

    #[test]
    fn a_new_mutant_where_no_pass_measured_leaves_no_estimate_unless_it_is_skipped() {
        let mut mutants = [mutant("m2", 10..20), mutant("m3", 50..60)];
        assert_eq!(
            record().against(&now(&mutants), named),
            "no estimate: 1 of the 2 more mutants is in code the run of 22 Nov 2026 14:03 UTC \
             didn't measure; add --estimate to measure it all"
        );
        mutants[1].skipped = Some("twin: same as m2".into());
        assert!(record()
            .against(&now(&mutants), named)
            .starts_with("estimate: 2 more mutants than defaults, up to 2.1s more"));
    }

    #[test]
    fn a_record_of_other_code_or_operators_gives_no_estimate() {
        let mutants = [mutant("m2", 10..20)];
        let mut changed = now(&mutants);
        changed.code = "d";
        assert_eq!(
            record().against(&changed, named),
            "no estimate: the code has changed since the run of 22 Nov 2026 14:03 UTC"
        );
        let mut other = record();
        other.operators = "boundary".into();
        other.kind = Kind::CoveragePass;
        assert_eq!(
            other.against(&now(&mutants), named),
            "no estimate: the coverage pass of 22 Nov 2026 14:03 UTC was under 1 operators, not \
             this project's defaults"
        );
    }

    #[test]
    fn a_whole_set_costs_every_mutant_it_has() {
        let mutants = [mutant("m1", 10..20), mutant("m2", 10..20)];
        assert_eq!(
            record().whole_set("stronger", &mutants),
            "estimate: stronger, 2 mutants, up to 4.2s of tests, from the run of 22 Nov 2026 \
             14:03 UTC"
        );
    }
}
