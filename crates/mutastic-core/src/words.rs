//! What a card says about a mutant: the change, the gap and the fix, in the Java edition's words,
//! as every edition says them. Where a language has a shape of its own, its edition says its own
//! words ([`Idioms`]).
//! Words are written with backticks around code, as the agent format and JSON show them; the
//! human format drops the backticks.

use std::collections::BTreeMap;

use crate::sites::{Change, Mutant};

/// An edition's own words for what its language alone has.
pub trait Idioms {
    /// The suffixes a whole number's literal can end in, as its type: Rust's `u32`. None when the
    /// language has none.
    const WHOLE_NUMBER_SUFFIXES: &'static [&'static str];

    /// The edition's advice for a mutant its language's shape has words of its own for, or `None`
    /// for every edition's.
    fn advise(mutant: &Mutant, name: &str, seen: &BTreeMap<String, Vec<i128>>) -> Option<Advice>;

    /// The note on a card for code near unsafe code, by why it is.
    fn near_unsafe(near: &str) -> String;
}

/// What a card says about a mutant: the change, the gap, notes and the fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advice {
    /// What the change is: "`>=` becomes `>`".
    pub change: String,
    /// Beside the caret: ">= changed to >".
    pub caret: String,
    /// The gap: "no test checks `discount()` at `total == 100`".
    pub headline: String,
    /// Notes for the card, such as the inputs its tests passed.
    pub notes: Vec<String>,
    /// The fix: "test `discount()` with `total = 100` and assert the result".
    pub help: String,
}

/// The advice for `mutant`, in function `name`, given the inputs its tests passed and the names of
/// the function's parameters that are its inputs (decision 78): the edition's own words where its
/// language has a shape of its own, else every edition's.
pub fn advise<I: Idioms>(
    mutant: &Mutant,
    name: &str,
    seen: &BTreeMap<String, Vec<i128>>,
    inputs: &[String],
) -> Advice {
    let mut advice = I::advise(mutant, name, seen)
        .unwrap_or_else(|| advise_change::<I>(mutant, name, seen, inputs));
    if let Some(near) = mutant.near_unsafe {
        advice.notes.push(I::near_unsafe(near));
    }
    advice
}

/// The two sides of the mutant's operator, when its site gave them.
fn operands(mutant: &Mutant) -> Option<(&str, &str)> {
    match mutant.operands.as_slice() {
        [left, right, ..] => Some((left, right)),
        _ => None,
    }
}

fn advise_change<I: Idioms>(
    mutant: &Mutant,
    name: &str,
    seen: &BTreeMap<String, Vec<i128>>,
    inputs: &[String],
) -> Advice {
    let method = format!("`{name}()`");
    match &mutant.change {
        Change::Boundary { before, after } => {
            boundary::<I>(&method, mutant, (before, after), seen, inputs)
        }
        Change::Always { condition, truth } => {
            let other = !truth;
            Advice {
                change: format!("{condition} is always {truth}"),
                caret: format!("now always {truth}"),
                headline: format!("no test needs {condition} to be {other} in {method}"),
                notes: inputs_seen(seen),
                help: format!(
                    "add a test where {condition} is {other}, and assert what {method} does then"
                ),
            }
        }
        Change::Reversed { before, after } => {
            let condition = match operands(mutant) {
                Some((left, right)) => format!("`{left} {before} {right}`"),
                None => format!("the `{before}` check"),
            };
            Advice {
                change: format!("`{before}` becomes `{after}`"),
                caret: format!("{before} changed to {after}"),
                headline: format!("{method} behaves the same with {condition} reversed"),
                notes: inputs_seen(seen),
                help: format!("assert the result on both sides of {condition}"),
            }
        }
        Change::Connector { before, after } => {
            let sides = match operands(mutant) {
                Some((left, right)) => format!("one of `{left}` and `{right}`"),
                None => format!("one side of `{before}`"),
            };
            Advice {
                change: format!("`{before}` becomes `{after}`"),
                caret: format!("{before} changed to {after}"),
                headline: format!("no test checks {method} with {sides} true and the other false"),
                notes: inputs_seen(seen),
                help: format!(
                    "add a test where {sides} is true and the other false, and assert what {method} does then"
                ),
            }
        }
        Change::Math { before, after } => {
            let differ = match operands(mutant) {
                Some((left, right)) => {
                    format!("`{left} {before} {right}` and `{left} {after} {right}` differ")
                }
                None => format!("`{before}` and `{after}` give different results"),
            };
            Advice {
                change: format!("`{before}` becomes `{after}`"),
                caret: format!("{before} changed to {after}"),
                headline: format!("tests pass even when `{before}` becomes `{after}` in {method}"),
                notes: inputs_seen(seen),
                help: format!("use inputs where {differ}, and assert the result"),
            }
        }
        Change::Returns { value } => returns(&method, value, seen),
        Change::Swapped { before, after } => Advice {
            change: format!("`{before}` becomes `{after}`"),
            caret: format!("{before} changed to {after}"),
            headline: format!("tests pass even when `{before}` becomes `{after}` in {method}"),
            notes: inputs_seen(seen),
            help: format!(
                "use inputs where `{before}` and `{after}` give different results, and assert what {method} does"
            ),
        },
        Change::Removed { statement } => Advice {
            change: format!("`{statement}` is removed"),
            caret: "removed".into(),
            headline: format!("no test checks what `{statement}` does in {method}"),
            notes: inputs_seen(seen),
            help: format!("assert what `{statement}` changes, in a test of {method}"),
        },
        Change::Compared {
            before,
            after,
            differs,
        } => {
            let (with, side) = match operands(mutant) {
                Some((left, right)) => {
                    let side = format!("`{left} {differs} {right}`");
                    (side.clone(), side)
                }
                None => (
                    format!("the `{differs}` check true"),
                    format!("the `{differs}` check is true"),
                ),
            };
            Advice {
                change: format!("`{before}` becomes `{after}`"),
                caret: format!("{before} changed to {after}"),
                headline: format!("no test checks {method} with {with}"),
                notes: inputs_seen(seen),
                help: format!("add a test where {side}, and assert what {method} does then"),
            }
        }
        Change::Parameter { name, value } => Advice {
            change: format!("`{name}` is `{value}` from the start of {method}"),
            caret: format!("now {value}"),
            headline: format!(
                "tests pass even when `{name}` is `{value}` from the start of {method}"
            ),
            notes: inputs_seen(seen),
            help: format!(
                "add a test where the `{name}` given changes what {method} does, and assert it"
            ),
        },
        Change::Body { value } if value.is_empty() => Advice {
            change: format!("{method} does nothing"),
            caret: "does nothing".into(),
            headline: format!("tests pass even when {method} does nothing"),
            notes: inputs_seen(seen),
            help: format!("add a test that checks what {method} does, and assert it"),
        },
        Change::Body { value } => Advice {
            change: format!("{method} only returns `{value}`"),
            caret: format!("only returns {value}"),
            headline: format!("tests pass even when {method} does nothing but return `{value}`"),
            notes: inputs_seen(seen),
            help: format!(
                "add a test where {method} returns something other than `{value}`, and assert it"
            ),
        },
        Change::ArmRemoved { pattern } => Advice {
            change: format!(
                "the arm for `{pattern}` is removed: its values go to the next arm that matches"
            ),
            caret: "arm removed".into(),
            headline: format!("tests pass even when {method} has no arm for `{pattern}`"),
            notes: inputs_seen(seen),
            help: format!(
                "add a test where {method} takes the `{pattern}` arm, and assert what it does there"
            ),
        },
        Change::Replaced { before, after } if after.is_empty() => Advice {
            change: format!("`{before}` is left out"),
            caret: "left out".into(),
            headline: format!("tests pass even without `{before}` in {method}"),
            notes: inputs_seen(seen),
            help: format!(
                "use inputs that `{before}` makes a difference to, and assert what {method} does"
            ),
        },
        Change::Replaced { before, after } => Advice {
            change: format!("`{before}` becomes `{after}`"),
            caret: format!("changed to {after}"),
            headline: format!("tests pass even when `{before}` becomes `{after}` in {method}"),
            notes: inputs_seen(seen),
            help: format!(
                "use inputs where `{before}` and `{after}` differ, and assert what {method} does"
            ),
        },
    }
}

fn boundary<I: Idioms>(
    method: &str,
    mutant: &Mutant,
    (before, after): (&str, &str),
    seen: &BTreeMap<String, Vec<i128>>,
    inputs: &[String],
) -> Advice {
    if before.starts_with("..") {
        return range_end(method, mutant, before, after, seen);
    }
    let comparison = Comparison::of::<I>(&mutant.operands);
    let headline = match &comparison {
        Some(found) => format!(
            "no test checks {method} at `{} == {}`",
            found.name, found.value
        ),
        None => format!("no test checks the boundary of `{before}` in {method}"),
    };
    let notes = comparison
        .as_ref()
        .and_then(|found| {
            let values = found.away_from_boundary::<I>(seen)?;
            Some(vec![
                format!("every test calls {method} away from the boundary"),
                format!("inputs seen: {} (none is {})", join(&values), found.value),
            ])
        })
        .unwrap_or_else(|| inputs_seen(seen));
    let help = match &comparison {
        Some(found) if is_input(&found.name, inputs) && is_constant::<I>(&found.value) => format!(
            "test {method} with `{} = {}` and assert the result",
            found.name, found.value
        ),
        Some(found) => format!(
            "add a test of {method} where `{}` equals `{}`, and assert the result",
            found.name, found.value
        ),
        None => format!(
            "add a test at the boundary value, where `{before}` and `{after}` disagree, and assert the result"
        ),
    };
    Advice {
        change: format!("`{before}` becomes `{after}`"),
        caret: format!("{before} changed to {after}"),
        headline,
        notes,
        help,
    }
}

/// `lo..hi` to `lo..=hi`, or back: whether the range's end is in it.
fn range_end(
    method: &str,
    mutant: &Mutant,
    before: &str,
    after: &str,
    seen: &BTreeMap<String, Vec<i128>>,
) -> Advice {
    let end = mutant.operands.get(1).cloned().unwrap_or_default();
    Advice {
        change: format!("`{before}` becomes `{after}`"),
        caret: format!("{before} changed to {after}"),
        headline: format!("no test checks {method} where the range's end, `{end}`, matters"),
        notes: inputs_seen(seen),
        help: format!(
            "add a test that reaches the range's end, `{end}`, and assert what {method} does there"
        ),
    }
}

/// The start of the note a missed return's card gives: a caught one's mustn't.
const RETURN_MISSED: &str = "tests reach this return, but none fails when it returns ";

/// Whether a note says the mutant was missed, which only a missed mutant's card can say.
pub fn says_missed(note: &str) -> bool {
    note.starts_with(RETURN_MISSED)
}

fn returns(method: &str, value: &str, seen: &BTreeMap<String, Vec<i128>>) -> Advice {
    let today = match value {
        "true" => Some("false".to_string()),
        "false" => Some("true".to_string()),
        _ if value.starts_with('1') => Some(format!("0{}", &value[1..])),
        _ => None,
    };
    let mut notes = vec![format!("{RETURN_MISSED}`{value}`")];
    notes.extend(inputs_seen(seen));
    let help = match (&today, value) {
        (Some(was), _) => format!("add a test where {method} returns `{was}` here, and assert it"),
        (None, "None") => format!("assert the value {method} returns on this path"),
        (None, _) if value.starts_with('0') => format!(
            "assert the value {method} returns on this path, with inputs where it isn't `{value}`"
        ),
        (None, _) => format!(
            "assert the value {method} returns on this path, with inputs where it isn't empty"
        ),
    };
    Advice {
        change: format!("returns `{value}` instead"),
        caret: format!("now returns {value}"),
        headline: match &today {
            Some(was) => format!("no test checks {method} returning `{was}` here"),
            None => format!("no test checks what {method} returns here"),
        },
        notes,
        help,
    }
}

/// "inputs seen: total = 50, 250".
pub fn inputs_seen(seen: &BTreeMap<String, Vec<i128>>) -> Vec<String> {
    if seen.is_empty() {
        return Vec::new();
    }
    let each: Vec<String> = seen
        .iter()
        .map(|(name, values)| format!("{name} = {}", join(values)))
        .collect();
    vec![format!("inputs seen: {}", each.join("; "))]
}

/// How many of a name's inputs a card shows: a property test passes hundreds, and a line of them
/// says no more than its ends and how many there were.
pub const INPUTS_SHOWN: usize = 10;

/// The values, in order, or past [`INPUTS_SHOWN`] the smallest and largest few and how many:
/// `-989, -974, -960, -959, -948, …, 884, 909, 948, 950 (64 values)`.
fn join(values: &[i128]) -> String {
    let said = |values: &[i128]| {
        values
            .iter()
            .map(i128::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    if values.len() <= INPUTS_SHOWN {
        return said(values);
    }
    let end = INPUTS_SHOWN / 2;
    format!(
        "{}, …, {} ({} values)",
        said(&values[..end]),
        said(&values[values.len() - end..]),
        values.len()
    )
}

/// A comparison of a name with a number: `total >= 100`, or `100 <= total`.
struct Comparison {
    name: String,
    value: String,
}

impl Comparison {
    fn of<I: Idioms>(operands: &[String]) -> Option<Comparison> {
        let [left, right] = operands else {
            return None;
        };
        if is_number::<I>(left) && !is_number::<I>(right) {
            return Some(Comparison {
                name: right.clone(),
                value: left.clone(),
            });
        }
        Some(Comparison {
            name: left.clone(),
            value: right.clone(),
        })
    }

    /// The inputs the tests passed for the name, when it's a parameter compared with a number and
    /// none of them is that number.
    fn away_from_boundary<I: Idioms>(
        &self,
        seen: &BTreeMap<String, Vec<i128>>,
    ) -> Option<Vec<i128>> {
        let values = seen.get(&self.name)?;
        let value: i128 = number::<I>(&self.value)?;
        (!values.is_empty() && !values.contains(&value)).then(|| values.clone())
    }
}

/// `-12`, `100`, `1_000`, and with a suffix the edition's literals take (`100u32`): a whole number,
/// as the source writes it.
fn number<I: Idioms>(text: &str) -> Option<i128> {
    let end = text
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let (digits, suffix) = text.split_at(end);
    if !suffix.is_empty() && !I::WHOLE_NUMBER_SUFFIXES.contains(&suffix) {
        return None;
    }
    digits.replace('_', "").parse().ok()
}

fn is_number<I: Idioms>(text: &str) -> bool {
    number::<I>(text).is_some()
}

/// Whether `side` is one of the function's inputs (decision 78): a parameter `inputs` names, or a
/// field reached from one by `.` alone, `order.total` or `pair.0`. A receiver's field isn't one.
fn is_input(side: &str, inputs: &[String]) -> bool {
    let mut parts = side.split('.');
    let root = parts.next().unwrap_or_default();
    inputs.iter().any(|input| input == root)
        && parts
            .all(|part| !part.is_empty() && part.chars().all(|c| c == '_' || c.is_alphanumeric()))
}

/// Whether `value` is a constant (decision 78): a number, `100`, `0.15` or `-1`, a character,
/// `'a'`, or a name whose last part is in capitals, `FREE_FROM`, `Pricing::FREE_FROM`, `u32::MAX`.
fn is_constant<I: Idioms>(value: &str) -> bool {
    let unsigned = value.strip_prefix('-').unwrap_or(value);
    if unsigned.starts_with(|c: char| c.is_ascii_digit()) {
        let digits = unsigned
            .trim_end_matches(char::is_alphabetic)
            .replace('_', "");
        return is_number::<I>(unsigned) || digits.parse::<f64>().is_ok();
    }
    if value.len() >= 3 && value.starts_with('\'') && value.ends_with('\'') {
        return true;
    }
    let last = value.rsplit(['.', ':']).next().unwrap_or_default();
    last.chars().any(|c| c.is_ascii_uppercase())
        && last
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Code without its backticks, for people at a terminal.
pub fn plain(text: &str) -> String {
    text.replace('`', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edition whose literals take a suffix, and with no words of its own.
    struct Suffixed;

    impl Idioms for Suffixed {
        const WHOLE_NUMBER_SUFFIXES: &'static [&'static str] = &["u32"];

        fn advise(_: &Mutant, _: &str, _: &BTreeMap<String, Vec<i128>>) -> Option<Advice> {
            None
        }

        fn near_unsafe(near: &str) -> String {
            near.to_string()
        }
    }

    #[test]
    fn numbers_are_read_as_the_source_writes_them() {
        assert_eq!(number::<Suffixed>("100"), Some(100));
        assert_eq!(number::<Suffixed>("-12"), Some(-12));
        assert_eq!(number::<Suffixed>("1_000u32"), Some(1000));
        assert_eq!(number::<Suffixed>("total"), None);
        assert_eq!(number::<Suffixed>("100.0"), None);
    }

    /// A mutant whose site gave no operands, as an edition's finder may make one.
    fn without_operands(change: Change) -> Mutant {
        Mutant {
            ordinal: 1,
            id: "m00000001".to_string(),
            fingerprint: String::new(),
            operator: "mutastic/test",
            change,
            file: "Sources/Toy/Toy.swift".into(),
            site: 0..1,
            caret: 0..1,
            replacement: String::new(),
            operands: Vec::new(),
            line: 1,
            column: 1,
            function: 0,
            near_unsafe: None,
            form: crate::sites::Form::Expression,
            claimed: None,
            skipped: None,
            twin_keys: Vec::new(),
        }
    }

    /// A boundary's fix in `f(order, limit)` comparing `left` with `right`.
    fn boundary_fix(left: &str, right: &str) -> String {
        let mut mutant = without_operands(Change::Boundary {
            before: ">".to_string(),
            after: ">=".to_string(),
        });
        mutant.operands = vec![left.to_string(), right.to_string()];
        let inputs = ["order".to_string(), "limit".to_string()];
        advise::<Suffixed>(&mutant, "f", &BTreeMap::new(), &inputs).help
    }

    /// Decision 78: `with `x = v`` only for an input and a constant, else the comparison.
    #[test]
    fn a_boundary_fix_names_an_input_only_where_the_side_is_one() {
        let named = |side: &str, value: &str| {
            format!("test `f()` with `{side} = {value}` and assert the result")
        };
        let compared = |side: &str, value: &str| {
            format!("add a test of `f()` where `{side}` equals `{value}`, and assert the result")
        };
        // A parameter, or a field reached from one, against a constant.
        assert_eq!(boundary_fix("limit", "100"), named("limit", "100"));
        assert_eq!(boundary_fix("100u32", "limit"), named("limit", "100u32"));
        assert_eq!(
            boundary_fix("order.total", "-1"),
            named("order.total", "-1")
        );
        assert_eq!(boundary_fix("order.0", "0.15"), named("order.0", "0.15"));
        assert_eq!(
            boundary_fix("limit", "FREE_FROM"),
            named("limit", "FREE_FROM")
        );
        assert_eq!(
            boundary_fix("limit", "u32::MAX"),
            named("limit", "u32::MAX")
        );
        assert_eq!(boundary_fix("limit", "'a'"), named("limit", "'a'"));
        // A local, the receiver's field, an expression, or two variables: the comparison.
        assert_eq!(boundary_fix("best", "0"), compared("best", "0"));
        assert_eq!(boundary_fix("self.limit", "0"), compared("self.limit", "0"));
        assert_eq!(
            boundary_fix("order.total()", "0"),
            compared("order.total()", "0")
        );
        assert_eq!(boundary_fix("limit + 1", "10"), compared("limit + 1", "10"));
        assert_eq!(boundary_fix("orders.len", "2"), compared("orders.len", "2"));
        assert_eq!(
            boundary_fix("order.total", "limit"),
            compared("order.total", "limit")
        );
        assert_eq!(boundary_fix("limit", "best"), compared("limit", "best"));
    }

    #[test]
    fn a_card_without_operands_names_the_operator() {
        let advice =
            |change| advise::<Suffixed>(&without_operands(change), "f", &BTreeMap::new(), &[]);
        let (before, after) = (">=".to_string(), "<".to_string());
        let reversed = advice(Change::Reversed {
            before: before.clone(),
            after: after.clone(),
        });
        assert_eq!(
            reversed.help,
            "assert the result on both sides of the `>=` check"
        );
        let connector = advice(Change::Connector {
            before: "&&".to_string(),
            after: "||".to_string(),
        });
        assert!(connector.headline.contains("one side of `&&` true"));
        let math = advice(Change::Math {
            before: "+".to_string(),
            after: "-".to_string(),
        });
        assert_eq!(
            math.help,
            "use inputs where `+` and `-` give different results, and assert the result"
        );
        let compared = advice(Change::Compared {
            before,
            after,
            differs: "!=".to_string(),
        });
        assert_eq!(
            compared.headline,
            "no test checks `f()` with the `!=` check true"
        );
    }
}
