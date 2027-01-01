//! Internal to mutastic, not for direct use: published only so `cargo install cargo-mutastic`
//! builds, with nothing in its API kept from one release to the next.
//!
//! What every edition of mutastic shares and no language's: the errors and their codes
//! ([`failure`]), the command line written back to copy ([`command_line`]), mutant ids ([`id`]),
//! the project's decisions not to test a mutant ([`ignores`]), the lines a change touched
//! ([`since`]), a mutant's fate ([`status`]), what a run found kept for the next to compare with
//! ([`record`], [`records`]), the tests watched since a run named them likely flaky
//! ([`watch`]), what the last `next` left uncaught ([`nextrun`]), the misses a project has taken as its baseline ([`baseline`]), and amounts and
//! times as mutastic writes them ([`amounts`], [`slept`]). And the run's model, which every reader
//! of a run takes: what a run finds ([`sites`]), the project ([`project`]), the lines `--at` asks
//! for ([`at`]) and the run's result ([`run`]); what a card says of a mutant ([`words`]); the
//! formats and report files ([`report`]); the run's progress ([`progress`]), a split run's
//! shares ([`shares`]), the temporary directories no other account can open ([`private`]), the gate that holds an agent's task ([`gate`], [`gate_budget`],
//! [`gate_count`]) and what `verify` says ([`verify`]); and the parts an edition plugs into a run,
//! as traits ([`parts`]), and the run made of them ([`engine`]), its time limits ([`limits`]), the
//! false-catch guard ([`guard`]) and the likely-flaky tests ([`likely`]); and the commands' bodies
//! ([`command`]). And `mutastic.yaml` ([`config`]), the commands' declarations ([`commands`])
//! and the command line read by them ([`cli`]), each edition's made through a trait.
//!
//! It knows no build tool, compiler or parser: where an edition's own words go in, such as the
//! source files' pathspecs for `--since` or the edition's name in an id, the edition gives them,
//! as an [`edition::Edition`] names them; and what an edition knows of a function, its project
//! or a run besides the model is its own, as an [`edition::Extension`] has it.
//! The Rust edition, `mutastic`, re-exports these modules, or wraps them with its own words; another
//! edition depends on this crate at a `vX.Y.Z` tag of mutastic-rs (ARCHITECTURE.md says how).

pub mod amounts;
pub mod at;
pub mod baseline;
pub mod cli;
pub mod command;
pub mod command_line;
pub mod commands;
pub mod config;
pub mod doctor;
pub mod edition;
pub mod engine;
pub mod failure;
pub mod gate;
pub mod gate_budget;
pub mod gate_count;
pub mod guard;
pub mod harness;
pub mod hints;
pub mod id;
pub mod ignores;
pub mod init;
pub mod likely;
pub mod limits;
pub mod nextrun;
pub mod order;
pub mod parts;
pub mod private;
pub mod progress;
pub mod project;
pub mod record;
pub mod records;
pub mod report;
pub mod run;
pub mod run_times;
pub mod shares;
pub mod since;
pub mod sites;
pub mod slept;
pub mod status;
pub mod suggest;
pub mod test_times;
pub mod twins;
pub mod verify;
pub mod watch;
pub mod words;
pub mod work_lock;
pub mod working_files;

use tastic_output::similar;
