//! The Tastic tools' shared internals, not for direct use: shared by
//! [mutastic](https://github.com/mutastic/mutastic-rs) and
//! [proptastic](https://github.com/proptastic/proptastic-rs), and published only so `cargo
//! install cargo-mutastic` builds. Its API may change in any release of either tool, with nothing
//! kept from one release to the next.
//!
//! The family's command line, for any tool: its commands, options, environment and exit codes
//! declared once ([`commands`]), with `--help` ([`help`]) and `commands.json` written from them;
//! a mistyped word answered with the one name close to it, in the line typed ([`mistyped`],
//! [`command_line`]); why a tool couldn't run, with a code of the tool's own and the line to copy
//! ([`failure`]); and which edition reads a directory, by its build files ([`routing`]).
//!
//! It knows no tool's commands, codes or words: each tool gives its own through
//! [`commands::Declaring`], and lists its own error codes. A tool's crates depend on it from git,
//! at a commit or tag of the repository it's in, as they do on the output kit, `tastic-output`.
//! `mutastic`'s `tests/layers.rs` holds it to depending on the kit alone, and to naming no tool.

pub mod command_line;
pub mod commands;
pub mod failure;
pub mod help;
pub mod mistyped;
pub mod routing;
