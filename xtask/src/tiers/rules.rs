//! This workspace's own rules for the tiers: its helpers that make a test an integration test,
//! and the closed list of exceptions, each with its reason. An exception not written here fails.

/// This workspace's own functions that make a test an integration test, where the walk can't see
/// why, by the name `crate::module::Type::function`.
pub const OWN_HELPERS: &[(&str, &str)] = &[];

/// Waits the walk finds that a unit test's own thread never makes, each with why.
pub const REVIEWED: &[(&str, &str)] = &[(
    "mutastic_core::progress::Inner::tick",
    "the progress ticker's thread: it waits on its condvar for the next tick, as proptastic's \
     deadline thread does; a test's own thread never waits on it, and stopping the progress \
     wakes it at once",
)];

/// `tokio::time`'s waits are let off in a test that runs on tokio's paused clock,
/// `#[tokio::test(start_paused = true)]`: the clock moves itself on to the next timer, so nothing
/// waits on the wall clock.
pub const PAUSED_CLOCK: (&str, &str) = ("tokio::time", "start_paused = true");

/// Test crates of the end-to-end tier besides `tests/e2e/main.rs`, by `package::target`, each
/// with why it can't be a module of it.
pub const OWN_BINARIES: &[(&str, &str)] = &[];

/// Packages whose integration tests keep their names and places, each with why: the tiers'
/// commands run them by name (`cargo xtask tiers --skips`), and no unit test's name may have one
/// of theirs in it.
pub const NAMED_IN_PLACE: &[(&str, &str)] = &[];
