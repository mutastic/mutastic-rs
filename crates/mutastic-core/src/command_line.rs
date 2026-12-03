//! The command line written back for a person to copy, as a shell takes it: the family's
//! (`tastic_cli::command_line`), with `mutastic` before the words.

pub use tastic_cli::command_line::shell;

/// `mutastic` and the words after it, with `args[at]` replaced by `with`, and the `taken` words
/// after it left out, as a shell takes them.
pub fn line(args: &[String], at: usize, with: &str, taken: usize) -> String {
    tastic_cli::command_line::line("mutastic", args, at, with, taken)
}
