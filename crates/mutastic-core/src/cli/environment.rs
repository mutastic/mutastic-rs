//! The variables that stand in for an option, `MUTASTIC_FORMAT` for `--format`, checked before
//! anything runs. A variable is set once and forgotten, so one with a value an edition doesn't take
//! is refused, as the Java edition refuses it, rather than quietly read as the default (decision
//! 5): the mistake would otherwise hide for as long as the variable stays set.

use super::mistyped::listed;
use crate::commands::{self, Declaring};
use crate::failure::{Code, Failure};
use crate::report::Labels;

/// Each variable that stands in for an option, and the option, whose choices it takes.
const STAND_INS: &[(&str, &str)] = &[
    ("MUTASTIC_FORMAT", "format"),
    ("MUTASTIC_VOCABULARY", "vocabulary"),
    ("MUTASTIC_PROGRESS", "progress"),
];

/// How labels are drawn, read wherever there's colour.
const PILLS: &str = "MUTASTIC_PILLS";

/// Seconds a log may go without a progress line, read wherever progress is shown.
const HEARTBEAT: &str = "MUTASTIC_HEARTBEAT";

/// Refuses a value `command` would read and doesn't take: a stand-in's, for an option the command
/// takes and the line doesn't give (`given`), `MUTASTIC_HEARTBEAT`'s, where progress is shown, and
/// the gate's budget and wait, for `gate check`.
/// `variable` reads one; set to nothing, it's unset.
pub fn check<D: Declaring>(
    command: &str,
    given: impl Fn(&str) -> bool,
    variable: impl Fn(&str) -> Option<String>,
) -> Result<(), Failure> {
    let taken = |name: &str| commands::option::<D>(name).filter(|o| o.commands.contains(&command));
    let set = |name: &str| variable(name).filter(|value| !value.is_empty());
    for (name, option) in STAND_INS {
        let Some(option) = taken(option).filter(|option| !given(option.name)) else {
            continue;
        };
        if let Some(value) = set(name).filter(|value| !option.choices.contains(&value.as_str())) {
            return Err(Code::Environment.with(format!(
                "{name}: {value} isn't one of {}",
                listed(option.choices)
            )));
        }
    }
    if let Some(value) = set(PILLS).filter(|value| Labels::parse(value).is_none()) {
        return Err(Code::Environment.with(format!(
            "{PILLS}: {value} isn't one of {}",
            listed(Labels::CHOICES)
        )));
    }
    if command == "gate check" {
        for name in [crate::gate_budget::BUDGET, crate::gate_budget::COUNT_WAIT] {
            crate::gate_budget::seconds(name, set(name).as_deref())?;
        }
    }
    if taken("progress").is_some() {
        if let Some(value) =
            set(HEARTBEAT).filter(|value| crate::progress::seconds(value).is_none())
        {
            return Err(Code::Environment.with(format!(
                "{HEARTBEAT}: {value} isn't a number of seconds above 0"
            )));
        }
    }
    Ok(())
}
