//! Finding a suggested test, as every edition finds one: by calling the function with candidate
//! inputs, first as it is and then with the mutant in, and keeping the first input where the two
//! answer differently. The candidates are the constants near the change and either side of each,
//! the values the tests passed, then a few small numbers, as the Java edition tries them.
//!
//! What's an edition's own: its integer literals and types ([`Numbers`]), how its probe runs, a
//! test its card writes, and its word for a call that fails ([`find`]'s `stopped`). The probe's
//! files are the same in each: [`find`] writes the candidates, one line each, and reads back a line
//! per candidate the probe reached, `r <value>` for an answer, `p` for a call that failed, and `x`
//! for one that answered twice differently.

use std::collections::BTreeMap;
use std::path::Path;

use crate::run::Suggestion;

/// The most candidates tried, so a function of many parameters is still tried quickly.
pub const CANDIDATES: usize = 400;

/// The variables a probe reads: where its candidates are, and where it writes its answers.
pub const PROBE: &str = "MUTASTIC_PROBE";
/// The variable naming the file a probe writes its answers to, a line for each candidate.
pub const PROBE_OUT: &str = "MUTASTIC_PROBE_OUT";
/// Set when the probe runs as the code is: it calls each candidate twice, and says `x` for one
/// that answers twice differently, which an assertion can't pin.
pub const PROBE_TWICE: &str = "MUTASTIC_PROBE_TWICE";

/// An edition's whole numbers: how its source writes one, and what each of its types holds.
pub trait Numbers {
    /// The value of an integer literal as written, `0x7`, `1_000`, `12u8`: none for anything else.
    fn literal(text: &str) -> Option<i128>;
    /// Whether `value` fits the integer type `ty`; any value fits a type the edition doesn't know.
    fn fits(value: i128, ty: &str) -> bool;
}

/// The inputs to try, each a value for every one of `types`: the constants near the change and
/// either side of each, the values the tests passed, then a few small numbers, the earlier first,
/// leaving out a value its type can't hold. Where a property test passed more values than a card
/// shows, the small numbers come before the values seen.
pub fn candidates<N: Numbers>(
    types: &[&str],
    constants: &[i128],
    inputs: &BTreeMap<String, Vec<i128>>,
) -> Vec<Vec<i128>> {
    let mut values: Vec<i128> = Vec::new();
    let near = constants
        .iter()
        .flat_map(|&constant| [constant, constant - 1, constant + 1]);
    let small = [0, 1, 2, 3, -1, 10];
    // A name a property test passed hundreds of values: the values are a generator's, and a test
    // named for one reads as noise, so the small numbers come before them.
    let generated = inputs
        .values()
        .any(|values| values.len() > crate::words::INPUTS_SHOWN);
    let seen: Vec<i128> = inputs.values().flatten().copied().collect();
    let (first, then) = if generated {
        (small.to_vec(), seen)
    } else {
        (seen, small.to_vec())
    };
    for value in near.chain(first).chain(then) {
        if !values.contains(&value) {
            values.push(value);
        }
    }
    let each: Vec<Vec<i128>> = types
        .iter()
        .map(|ty| {
            values
                .iter()
                .copied()
                .filter(|&value| N::fits(value, ty))
                .collect()
        })
        .collect();
    let mut out = Vec::new();
    combine(&each, &mut Vec::new(), &mut out);
    out
}

/// The inputs to try when a covering test makes the receiver with `made`: those values first, then
/// [`candidates`] for the call's own `types` after the receiver's.
pub fn candidates_made<N: Numbers>(
    types: &[&str],
    constants: &[i128],
    inputs: &BTreeMap<String, Vec<i128>>,
    made: &[i128],
) -> Vec<Vec<i128>> {
    let mut first: Vec<i128> = made.to_vec();
    first.extend(constants);
    let own = &types[made.len().min(types.len())..];
    candidates::<N>(own, &first, inputs)
        .into_iter()
        .map(|values| [made, values.as_slice()].concat())
        .collect()
}

/// Every way to pick one value per position, the earlier values first, up to [`CANDIDATES`].
fn combine(each: &[Vec<i128>], prefix: &mut Vec<i128>, out: &mut Vec<Vec<i128>>) {
    if out.len() >= CANDIDATES {
        return;
    }
    let Some(values) = each.get(prefix.len()) else {
        out.push(prefix.clone());
        return;
    };
    for &value in values {
        prefix.push(value);
        combine(each, prefix, out);
        prefix.pop();
        if out.len() >= CANDIDATES {
            return;
        }
    }
}

/// The integer literals on `line`, as written: the constants near a change.
pub fn constants<N: Numbers>(line: &str) -> Vec<i128> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .filter_map(N::literal)
        .collect()
}

/// The literal a condition compares a parameter with: `total` and 100 in `total >= 100`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    /// The parameter compared: `total`.
    pub parameter: String,
    /// The literal it's compared with: 100.
    pub value: i128,
}

/// The edge a condition's mutant compares, from its operator and operands; none for another
/// mutant, whose operands (`amount * 10`) have no edge.
pub fn edge<N: Numbers>(operator: &str, operands: &[String]) -> Option<Edge> {
    use crate::sites::{BOUNDARY, COMPARISON, OTHER_COMPARISON, REMOVE_CONDITIONAL};
    let condition =
        [BOUNDARY, COMPARISON, OTHER_COMPARISON, REMOVE_CONDITIONAL].contains(&operator);
    let [left, right] = operands else {
        return None;
    };
    let (parameter, value) = match (N::literal(left), N::literal(right)) {
        (None, Some(value)) => (left, value),
        (Some(value), None) => (right, value),
        _ => return None,
    };
    condition.then(|| Edge {
        parameter: parameter.clone(),
        value,
    })
}

/// Runs a probe on `candidates`, as the code is and with mutant `ordinal` in, and gives the first
/// input where they differ, `stopped` the edition's word for a call that failed, `panics`. Its
/// files go in `dir`, named for the mutant. `run` runs the probe on the candidates at its first
/// path, writing to its second, with the mutant it names in or none, and says whether it ran out of
/// time.
pub fn find(
    dir: &Path,
    ordinal: u32,
    candidates: &[Vec<i128>],
    stopped: &str,
    run: impl Fn(&Path, &Path, Option<u32>) -> bool,
) -> Option<Suggestion> {
    let found = probed(
        dir,
        &format!("{ordinal}"),
        ordinal,
        candidates,
        stopped,
        &run,
    )?;
    // Again, on the input found alone, as its probe's first: called again a millisecond apart, a
    // clock's answer shows. Two calls in a row read one tick, so an answer that's mostly the same
    // passed for a fixed one, and the card asserted the odd one (#312). Kept only when both runs
    // say the same again.
    let again = probed(
        dir,
        &format!("{ordinal}.again"),
        ordinal,
        std::slice::from_ref(&found.values),
        stopped,
        &run,
    )?;
    (again.today == found.today && again.mutated == found.mutated).then_some(found)
}

/// One probe of `candidates`, as the code is and with mutant `ordinal` in, its files named from
/// `name`: the first input where they differ, or none.
fn probed(
    dir: &Path,
    name: &str,
    ordinal: u32,
    candidates: &[Vec<i128>],
    stopped: &str,
    run: &impl Fn(&Path, &Path, Option<u32>) -> bool,
) -> Option<Suggestion> {
    let input = dir.join(format!("{name}.in"));
    let lines: Vec<String> = candidates
        .iter()
        .map(|values| {
            values
                .iter()
                .map(i128::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    std::fs::write(&input, lines.join("\n") + "\n").ok()?;
    let today_at = dir.join(format!("{name}.today"));
    run(&input, &today_at, None);
    let today = answers(&today_at);
    // A call that answered twice differently: the code can't be pinned by an assertion, and any
    // difference the mutant seemed to make could be chance.
    if today.iter().any(|line| line == "x") {
        return None;
    }
    let mutated_at = dir.join(format!("{name}.mutant"));
    let timed_out = run(&input, &mutated_at, Some(ordinal));
    first_difference(
        candidates,
        &today,
        &answers(&mutated_at),
        timed_out,
        stopped,
    )
}

/// The probe's answers at `path`, a line per candidate it reached. A line cut off by a time limit
/// has no end yet: it isn't counted.
fn answers(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let complete = text.rfind('\n').map_or("", |end| &text[..end]);
    complete.lines().map(str::to_string).collect()
}

/// The first candidate the code answers today, where the mutant answers otherwise: another value,
/// a failed call (`stopped`), or, where its run ran out of time, nothing.
fn first_difference(
    candidates: &[Vec<i128>],
    today: &[String],
    mutated: &[String],
    timed_out: bool,
    stopped: &str,
) -> Option<Suggestion> {
    for (index, values) in candidates.iter().enumerate() {
        let Some(value) = today.get(index).and_then(|line| line.strip_prefix("r ")) else {
            continue;
        };
        let with_mutant = match mutated.get(index).map(String::as_str) {
            Some("p") => stopped.to_string(),
            Some(line) => match line.strip_prefix("r ") {
                Some(other) if other != value => other.to_string(),
                _ => continue,
            },
            None if timed_out => "doesn't return".to_string(),
            None => return None,
        };
        return Some(Suggestion {
            values: values.clone(),
            today: value.to_string(),
            mutated: with_mutant,
            built_by: None,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Literals and types as Rust writes them, enough to test with.
    struct Rustish;

    impl Numbers for Rustish {
        fn literal(text: &str) -> Option<i128> {
            let text = text.trim_end_matches("u8").replace('_', "");
            match text.strip_prefix("0x") {
                Some(hex) => i128::from_str_radix(hex, 16).ok(),
                None => text.parse().ok(),
            }
        }

        fn fits(value: i128, ty: &str) -> bool {
            match ty {
                "i8" => i8::try_from(value).is_ok(),
                "u32" => u32::try_from(value).is_ok(),
                _ => true,
            }
        }
    }

    #[test]
    fn a_generator_s_values_come_after_the_small_numbers() {
        let many = BTreeMap::from([("a".to_string(), (-500..-400).collect::<Vec<i128>>())]);
        let found = candidates::<Rustish>(&["i64"], &[], &many);
        assert_eq!(found[..3], [vec![0], vec![1], vec![2]]);
        let few = BTreeMap::from([("a".to_string(), vec![-450, 7])]);
        assert_eq!(candidates::<Rustish>(&["i64"], &[], &few)[0], [-450]);
    }

    #[test]
    fn candidates_start_near_the_change_and_fit_their_types() {
        let inputs = BTreeMap::from([("total".to_string(), vec![50, 250])]);
        let found = candidates::<Rustish>(&["u32"], &[100], &inputs);
        let firsts: Vec<i128> = found.iter().map(|values| values[0]).collect();
        assert_eq!(firsts, [100, 99, 101, 50, 250, 0, 1, 2, 3, 10]);
        let pairs = candidates::<Rustish>(&["i8", "i8"], &[], &BTreeMap::new());
        assert_eq!(pairs[..3], [vec![0, 0], vec![0, 1], vec![0, 2]]);
        assert_eq!(pairs.len(), 36);
        assert_eq!(
            constants::<Rustish>("if days_late <= 0x7 && x > 12u8 {"),
            [7, 12]
        );
        let made = candidates_made::<Rustish>(&["u32", "u32"], &[100], &BTreeMap::new(), &[50]);
        assert_eq!(made[..2], [vec![50, 50], vec![50, 49]]);
    }

    #[test]
    fn a_conditions_edge_is_its_literal() {
        let operands = ["total".to_string(), "100".to_string()];
        assert_eq!(
            edge::<Rustish>(crate::sites::BOUNDARY, &operands),
            Some(Edge {
                parameter: "total".into(),
                value: 100,
            })
        );
        assert_eq!(edge::<Rustish>("mutastic/math", &operands), None);
    }

    #[test]
    fn the_first_input_answered_two_ways_is_kept() {
        let candidates = vec![vec![1], vec![7], vec![8]];
        let today: Vec<String> = ["r 0", "r 0", "r 2"].map(String::from).to_vec();
        let mutated: Vec<String> = ["r 0", "r 5"].map(String::from).to_vec();
        assert_eq!(
            first_difference(&candidates, &today, &mutated, false, "panics"),
            Some(Suggestion {
                values: vec![7],
                today: "0".into(),
                mutated: "5".into(),
                built_by: None,
            })
        );
        let stuck: Vec<String> = ["r 0"].map(String::from).to_vec();
        assert_eq!(
            first_difference(&candidates, &today, &stuck, true, "panics").map(|s| s.mutated),
            Some("doesn't return".into())
        );
        assert_eq!(
            first_difference(&candidates, &today, &stuck, false, "panics"),
            None
        );
        let failed: Vec<String> = ["p"].map(String::from).to_vec();
        assert_eq!(
            first_difference(&candidates, &today, &failed, false, "traps").map(|s| s.mutated),
            Some("traps".into())
        );
    }

    /// A probe that answers each line it's given with what `today` and `mutant` say on their
    /// n-th run: a clock, as a count, so the test can't itself be flaky.
    fn probe(
        today: &'static [&'static str],
        mutant: &'static [&'static str],
    ) -> impl Fn(&Path, &Path, Option<u32>) -> bool {
        let runs = std::cell::Cell::new((0, 0));
        move |input, output, active| {
            let (todays, mutants) = runs.get();
            let answer = match active {
                None => today[todays.min(today.len() - 1)],
                Some(_) => mutant[mutants.min(mutant.len() - 1)],
            };
            runs.set(match active {
                None => (todays + 1, mutants),
                Some(_) => (todays, mutants + 1),
            });
            let lines = std::fs::read_to_string(input).unwrap().lines().count();
            std::fs::write(output, format!("{answer}\n").repeat(lines)).unwrap();
            false
        }
    }

    fn found_by(name: &str, run: impl Fn(&Path, &Path, Option<u32>) -> bool) -> Option<Suggestion> {
        let dir = std::env::temp_dir()
            .join(format!("mutastic-suggest-{}", std::process::id()))
            .join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let found = find(&dir, 7, &[vec![5], vec![6]], "panics", run);
        std::fs::remove_dir_all(&dir).ok();
        found
    }

    /// A suggestion is kept only when its input answers the same again, as the code is and with
    /// the mutant in: an answer the clock gave once is no value to assert (#312).
    #[test]
    fn a_suggestion_is_kept_only_when_its_answers_repeat() {
        let steady = found_by("steady", probe(&["r 8"], &["r 5"])).unwrap();
        assert_eq!(
            (
                steady.values,
                steady.today.as_str(),
                steady.mutated.as_str()
            ),
            (vec![5], "8", "5")
        );
        assert_eq!(found_by("clock", probe(&["r 8", "r 5"], &["r 5"])), None);
        assert_eq!(found_by("drifts", probe(&["r 8", "r 7"], &["r 5"])), None);
        assert_eq!(
            found_by("same", probe(&["r 5"], &["r 5"])),
            None,
            "no difference"
        );
        assert_eq!(found_by("mutant", probe(&["r 8"], &["r 5", "r 9"])), None);
        // A failed call is the same answer each time it fails.
        let failing = found_by("failing", probe(&["r 8"], &["p"])).unwrap();
        assert_eq!(failing.mutated, "panics");
        // Varying the second time, said as such: still none.
        assert_eq!(found_by("varies", probe(&["r 8", "x"], &["r 5"])), None);
    }
}
