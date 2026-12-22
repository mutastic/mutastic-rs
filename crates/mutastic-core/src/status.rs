//! A mutant's fate, as every edition names it: in the mutation-testing report schema, in the
//! events, and in what `verify` judges.

/// What became of a mutant when it ran, or why it didn't.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// A test failed with it in: caught.
    Killed,
    /// Every test that covers it passed with it in: missed.
    Survived,
    /// The tests ran past their time limit with it in, which counts as caught.
    Timeout,
    /// No test covers it, or only tests that fail without it: missed.
    NoCoverage,
    /// Skipped, not run: out of the score.
    Ignored,
    /// Crashed where the crash may be undefined behaviour, or where std's own debug check of an
    /// unsafe precondition stopped it: no test can be said to have caught it. Out of the score.
    RuntimeError,
    /// Every test that reaches it passed without running its code (decision 71): the tests never
    /// met it. Out of the score. This edition doesn't detect it yet (N101), but reads and counts
    /// it, as in another edition's share.
    NotReached,
}

/// Why a mutant is [`Status::NotReached`], and the way round it (decision 71).
pub const NOT_REACHED: &str =
    "its covering tests passed without running it, so they never met it: \
something kept for the whole test process can hold code from before the mutant was in. Replace \
what was kept in the tests' setup so each test meets the code under test";

/// Why a mutant is [`Status::NoCoverage`] when tests did reach it, but each fails on its own with
/// no mutant in, so it was left out and the mutant ran again without it: its `statusReason`. Not a
/// status of its own; the mutant gets a card that says what to do.
pub const ONLY_FAILING: &str = "covered only by a test that fails without the mutant";

impl Status {
    /// The mutation-testing report schema's name.
    pub fn schema_name(self) -> &'static str {
        match self {
            Status::Killed => "Killed",
            Status::Survived => "Survived",
            Status::Timeout => "Timeout",
            Status::NoCoverage => "NoCoverage",
            Status::Ignored => "Ignored",
            Status::RuntimeError => "RuntimeError",
            Status::NotReached => "NotReached",
        }
    }

    /// The events format's name for a count of this status in `run-finished`:
    /// `killed`, `noCoverage`.
    pub fn event_name(self) -> &'static str {
        match self {
            Status::Killed => "killed",
            Status::Survived => "survived",
            Status::Timeout => "timeout",
            Status::NoCoverage => "noCoverage",
            Status::Ignored => "ignored",
            Status::RuntimeError => "runtimeError",
            Status::NotReached => "notReached",
        }
    }

    /// The status a schema name stands for: `Killed` → [`Status::Killed`].
    pub fn from_schema_name(name: &str) -> Option<Status> {
        [
            Status::Killed,
            Status::Survived,
            Status::Timeout,
            Status::NoCoverage,
            Status::Ignored,
            Status::RuntimeError,
            Status::NotReached,
        ]
        .into_iter()
        .find(|status| status.schema_name() == name)
    }

    /// Whether the tests caught it: killed, or timed out.
    pub fn detected(self) -> bool {
        matches!(self, Status::Killed | Status::Timeout)
    }

    /// Whether a mutant asked for by id passes, as `verify` judges it: caught, skipped, or crashed
    /// where a crash proves nothing, which leaves nothing for a test to catch.
    pub fn settled(self) -> bool {
        self.detected() || matches!(self, Status::Ignored | Status::RuntimeError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another edition's `NotReached` reads back as itself, out of the score and not settled: its
    /// tests still have to meet it (decision 71).
    #[test]
    fn not_reached_reads_back_and_counts_neither_way() {
        assert_eq!(
            Status::from_schema_name("NotReached"),
            Some(Status::NotReached)
        );
        assert_eq!(Status::NotReached.event_name(), "notReached");
        assert!(!Status::NotReached.detected());
        assert!(!Status::NotReached.settled());
    }
}
