//! What a card says about a mutant: every edition's words, from `mutastic-core`'s
//! [`words`](mutastic_core::words), and the Rust edition's own where Rust has a shape of its own:
//! `?`, a thread nothing waits for, `drop`, a file removed, and a rules file's operator.

use std::collections::BTreeMap;

pub use mutastic_core::words::{plain, says_missed, Advice, Idioms, INPUTS_SHOWN};

use mutastic_core::words::inputs_seen;

use crate::sites::{Change, Mutant};

/// The advice for `mutant`, in function `name`, given the inputs its tests passed and the
/// function's parameters that are its inputs.
pub fn advise(
    mutant: &Mutant,
    name: &str,
    seen: &BTreeMap<String, Vec<i128>>,
    inputs: &[String],
) -> Advice {
    mutastic_core::words::advise::<Rust>(mutant, name, seen, inputs)
}

/// The Rust edition's words.
pub struct Rust;

impl Idioms for Rust {
    const WHOLE_NUMBER_SUFFIXES: &'static [&'static str] = &[
        "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
    ];

    fn advise(mutant: &Mutant, name: &str, seen: &BTreeMap<String, Vec<i128>>) -> Option<Advice> {
        if let Some(rule) = crate::callrules::find(mutant.operator) {
            return Some(rule_advice(rule, mutant, name, seen));
        }
        let method = format!("`{name}()`");
        Some(match &mutant.change {
            Change::Swapped { before, .. } if before == "?" => Advice {
                change: "`?` becomes `.unwrap()`".into(),
                caret: "? changed to .unwrap()".into(),
                headline: format!("no test makes this `?` return its error from {method}"),
                notes: inputs_seen(seen),
                help: format!(
                    "add a test where the expression before `?` fails, and assert that {method} returns the error"
                ),
            },
            Change::Removed { statement } if starts_a_thread(statement) => Advice {
                change: format!("`{statement}` is removed"),
                caret: "removed".into(),
                headline: format!(
                    "no test waits for the thread started in {method} and checks what it did"
                ),
                notes: inputs_seen(seen),
                help: "wait for the thread to finish (`join()` its handle, or wait on a channel its closure sends to), then assert what it did".into(),
            },
            Change::Removed { statement } if name == "drop" => Advice {
                change: format!("`{statement}` is removed"),
                caret: "removed".into(),
                headline: "no test checks what dropping a value does in `drop()`".into(),
                notes: inputs_seen(seen),
                help: format!("let one go out of scope (or `drop` it), then assert what `{statement}` changes: a counter, a sink or a file"),
            },
            Change::Removed { statement } if released(statement, &method).is_some() => {
                let (headline, help) = released(statement, &method).unwrap_or_default();
                Advice {
                    change: format!("`{statement}` is removed"),
                    caret: "removed".into(),
                    headline,
                    notes: inputs_seen(seen),
                    help,
                }
            }
            Change::Body { value } if value.is_empty() && name == "drop" => Advice {
                change: format!("{method} does nothing"),
                caret: "does nothing".into(),
                headline: "no test checks what dropping a value does: `drop()` can do nothing".into(),
                notes: inputs_seen(seen),
                help: "let one go out of scope (or `drop` it), then assert the counter, sink or file `drop()` should change".into(),
            },
            _ => return None,
        })
    }

    fn near_unsafe(near: &str) -> String {
        format!(
            "this code is near unsafe code ({near}): a change no test notices here can break what the unsafe code relies on, so check that code with Miri too"
        )
    }
}

/// A rules file's operator says its own words: `changed`, `headline` and `help`, with the method
/// called, what a rename calls instead, and the function the call is in filled in.
fn rule_advice(
    rule: &crate::callrules::CallRule,
    mutant: &Mutant,
    name: &str,
    seen: &BTreeMap<String, Vec<i128>>,
) -> Advice {
    let called = match &mutant.change {
        Change::Swapped { before, .. } => before.clone(),
        Change::Replaced { before, .. } => before
            .trim_start_matches('.')
            .split(['(', ':'])
            .next()
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    };
    let method = format!("`{name}()`");
    let changed = rule.fill(&rule.changed, &called, &method);
    Advice {
        change: changed.clone(),
        caret: plain(&changed),
        headline: rule.fill(&rule.headline, &called, &method),
        notes: inputs_seen(seen),
        help: rule.fill(&rule.help, &called, &method),
    }
}

/// Whether a statement starts a thread of the standard library's that nothing waits for here:
/// `thread::spawn(..)`, or a `thread::Builder`'s `spawn`. A scoped thread's `s.spawn(..)` isn't
/// one: its scope waits for it, so a test of the function only has to check what it did.
fn starts_a_thread(statement: &str) -> bool {
    let flat: String = statement.split_whitespace().collect();
    flat.contains("thread::spawn(")
        || (flat.contains("thread::Builder::new()") && flat.contains(".spawn("))
}

/// The headline and help for a statement that releases something, taken away: a `drop(x)`, which
/// the end of the scope does anyway, so its card says when that matters; or a file removed, which a
/// test can look for.
fn released(statement: &str, method: &str) -> Option<(String, String)> {
    let flat: String = statement.split_whitespace().collect();
    if let Some(dropped) = flat
        .strip_prefix("drop(")
        .and_then(|rest| rest.strip_suffix(");").or_else(|| rest.strip_suffix(')')))
    {
        return Some((
            format!("`{dropped}` is still dropped at the end of its scope, so this `drop` only lets it go sooner"),
            format!("if code after it in {method} takes the lock or waits on a thread that does, test that path with a timeout; if nothing does, the `drop` can go"),
        ));
    }
    let gone = if flat.contains("remove_file(") {
        "file"
    } else if flat.contains("remove_dir(") || flat.contains("remove_dir_all(") {
        "directory"
    } else {
        return None;
    };
    Some((
        format!("no test checks that the {gone} is gone after {method}"),
        format!("call {method}, then assert that the path no longer `exists()`"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_started_is_one_nothing_here_waits_for() {
        assert!(starts_a_thread("thread::spawn(move || work());"));
        assert!(starts_a_thread("let _ = std::thread::spawn(work);"));
        assert!(starts_a_thread(
            "let _ = thread::Builder::new()\n    .name(n)\n    .spawn(move || work());"
        ));
        assert!(!starts_a_thread("scope.spawn(|| work());"));
        assert!(!starts_a_thread(
            "thread::scope(|s| { s.spawn(|| work()); });"
        ));
        assert!(!starts_a_thread("tasks.spawn(work());"));
    }
}
