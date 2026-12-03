//! A command line an edition doesn't take, answered in the person's own words: the family's
//! (`tastic_cli::mistyped`), with mutastic's line to copy.

pub use tastic_cli::mistyped::*;

/// The line to copy, and a word as a shell takes it.
pub use crate::command_line::{line, shell};

/// Where the commands are listed, for a command mutastic doesn't have.
pub fn commands_usage() -> &'static str {
    "To see its commands:\n  mutastic --help"
}
