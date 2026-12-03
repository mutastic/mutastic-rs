//! The commands and options an edition takes, declared once, by the edition ([`Declaring`]): the
//! family's (`tastic_cli::commands`). Its parser accepts an option only as declared, and only on
//! the commands it names; its `--help` is written from them; and so is its `commands.json`, the
//! docs site's reference pages, in the Java edition's shape (`mutastic.commands/v1`), and its
//! `commands.md`.

pub use tastic_cli::commands::*;

/// The version of `commands.json`'s shape, the Java edition's, for the docs site to check: each
/// edition's [`Declaring::SCHEMA`].
pub const SCHEMA: &str = "mutastic.commands/v1";

/// What every edition's help says it does, after its name and version: each edition's
/// [`Declaring::TAGLINE`].
pub const TAGLINE: &str = "finds the changes your tests don't notice.";

/// What `commands.json` calls a command's taking a mutant's id first: each edition's
/// [`Declaring::TAKES_ID_KEY`].
pub const TAKES_ID_KEY: &str = "takesMutantId";

/// The options whose examples name no mutant on a command that takes one, `ignore --prune`, which
/// takes away every ignore that has lapsed: each edition's [`Declaring::WITHOUT_ID`].
pub const WITHOUT_ID: &[&str] = &["prune"];

/// Options whose own error says what an empty value needs, the shares' directory and a reason for
/// whoever reviews it: each edition's [`Declaring::SAY_WHAT_THEY_NEED`].
pub const SAY_WHAT_THEY_NEED: &[&str] = &["from-shards", "reason"];

/// What `--since main` was meant as, for the error that asks for its `=`: each edition's
/// [`Declaring::value_meant`].
pub fn value_meant(name: &str, value: &str) -> String {
    if name == "since" {
        format!("for the changes since {value}, ")
    } else {
        String::new()
    }
}
