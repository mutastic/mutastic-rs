//! How long the last full run took, and each of its tests, kept in `target/mutastic/run-times.tsv`
//! beside `last-run.tsv`, so `mutastic doctor` can say which tests are slow, and whether a full run
//! is too long to wait for (decision 88).
//!
//! The file is one entry per line, tab-separated: `operators` (the ids, sorted) and `code` (the
//! hash of the code that ran), as the run's record has them, `took <ms>`, then `test <ms> <name>`
//! for each test. Its times are of the run on record only when both are the record's: a mutastic
//! from before it was kept writes the record and leaves this file as it was.

use std::path::Path;
use std::time::Duration;

use crate::record::RunRecord;

/// The file's name, in the work directory.
pub const FILE: &str = "run-times.tsv";

/// A full run's times.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunTimes {
    /// The ids of the operators the run used, sorted and comma-joined, as its record has them.
    pub operators: String,
    /// The hash of the code and tests it ran, as its record has it.
    pub code: String,
    /// How long all of it took, less any time the machine slept.
    pub took: Duration,
    /// Each test, by the name a person knows it by, with how long it takes with no mutant in.
    pub tests: Vec<(String, Duration)>,
}

impl RunTimes {
    /// The times in `file` of the run `record` is of: none when there are none, they can't be
    /// read, or they're another run's.
    pub fn read(file: &Path, record: &RunRecord) -> Option<RunTimes> {
        let text = std::fs::read_to_string(file).ok()?;
        let (mut operators, mut code, mut took) = (None, None, None);
        let mut tests = Vec::new();
        let millis = |text: &str| Some(Duration::from_millis(text.parse().ok()?));
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>().as_slice() {
                ["operators", ids] => operators = Some(ids.to_string()),
                ["code", hash] => code = Some(hash.to_string()),
                ["took", ms] => took = Some(millis(ms)?),
                ["test", ms, name] => tests.push((name.to_string(), millis(ms)?)),
                _ => return None,
            }
        }
        let times = RunTimes {
            operators: operators?,
            code: code?,
            took: took?,
            tests,
        };
        (times.operators == record.operators && times.code == record.code).then_some(times)
    }

    /// Writes it to `file`, through a file beside it renamed into place, so a reader meanwhile
    /// never reads half of one.
    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        let partial = file.with_extension(format!("tsv.{}", std::process::id()));
        std::fs::write(&partial, self.lines())?;
        std::fs::rename(&partial, file)
    }

    fn lines(&self) -> String {
        let mut out = format!(
            "operators\t{}\ncode\t{}\ntook\t{}\n",
            self.operators,
            self.code,
            self.took.as_millis()
        );
        for (name, took) in &self.tests {
            // A name is a test framework's, and can hold anything: a line has three fields.
            let name = name.replace(['\t', '\n', '\r'], " ");
            out.push_str(&format!("test\t{}\t{name}\n", took.as_millis()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn record(operator: &str, code: &str) -> RunRecord {
        RunRecord::new(
            "p".into(),
            &[operator],
            code,
            "t",
            None,
            BTreeMap::default(),
        )
    }

    #[test]
    fn a_runs_times_are_read_back_for_its_record_alone() {
        let file = std::env::temp_dir().join(format!("mutastic-times-{}.tsv", std::process::id()));
        let times = RunTimes {
            operators: "o".into(),
            code: "c".into(),
            took: Duration::from_millis(61_005),
            tests: vec![
                ("adds".into(), Duration::from_millis(12)),
                ("a\tname\nin lines".into(), Duration::from_secs(3)),
            ],
        };
        times.write(&file).unwrap();
        let mut kept = times.clone();
        kept.tests[1].0 = "a name in lines".into();
        assert_eq!(RunTimes::read(&file, &record("o", "c")), Some(kept));
        assert_eq!(RunTimes::read(&file, &record("other", "c")), None);
        assert_eq!(RunTimes::read(&file, &record("o", "other")), None);

        for unreadable in [
            "operators\to\ncode\tc\n",
            "operators\to\ncode\tc\ntook\tlong\n",
            "operators\to\ncode\tc\ntook\t5\nwhat\n",
        ] {
            std::fs::write(&file, unreadable).unwrap();
            assert_eq!(
                RunTimes::read(&file, &record("o", "c")),
                None,
                "{unreadable}"
            );
        }
        std::fs::remove_file(&file).unwrap();
        assert_eq!(RunTimes::read(&file, &record("o", "c")), None);
    }
}
