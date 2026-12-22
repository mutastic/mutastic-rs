//! Suggested tests, found as the Java edition finds them: by calling the function with candidate
//! inputs, first as it is and then with the mutant in, and keeping the first input where the two
//! answer differently. The calls run in the function's probe, a test mutastic builds beside it in
//! its copy, so every value a suggested test writes is one the code really gave. A function that
//! answers one call two ways (a clock, a random number, shared state) gets no suggestion.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use crate::compile::Binary;
use crate::sites::callable::{Callable, TestModule};
use crate::testrun;

/// How long one probe's run may take: its calls together, as it is or with the mutant.
const PROBE_TIME: Duration = Duration::from_secs(3);

/// A suggested test, and the value its call is at, as the core's reports take them.
pub use mutastic_core::report::{Named, SuggestedTest};
pub use mutastic_core::run::Suggestion;
pub use mutastic_core::suggest::Edge;

/// Rust's whole numbers, for the core's candidates: literals as rustc reads them, suffixes and
/// all, and the integer types.
pub struct Rust;

impl mutastic_core::suggest::Numbers for Rust {
    fn literal(text: &str) -> Option<i128> {
        crate::sites::integer_literal(text).map(|(value, _)| value)
    }

    fn fits(value: i128, ty: &str) -> bool {
        crate::sites::fits(value, ty)
    }
}

/// The candidates for a call of `types`: see [`mutastic_core::suggest::candidates`].
pub fn candidates(
    types: &[&str],
    constants: &[i128],
    inputs: &BTreeMap<String, Vec<i128>>,
) -> Vec<Vec<i128>> {
    mutastic_core::suggest::candidates::<Rust>(types, constants, inputs)
}

/// The candidates when a test makes the receiver: see [`mutastic_core::suggest::candidates_made`].
pub fn candidates_made(
    types: &[&str],
    constants: &[i128],
    inputs: &BTreeMap<String, Vec<i128>>,
    made: &[i128],
) -> Vec<Vec<i128>> {
    mutastic_core::suggest::candidates_made::<Rust>(types, constants, inputs, made)
}

/// The integer literals on `line`.
pub fn constants(line: &str) -> Vec<i128> {
    mutastic_core::suggest::constants::<Rust>(line)
}

/// The edge a condition's mutant compares: see [`mutastic_core::suggest::edge`].
pub fn edge(operator: &str, operands: &[String]) -> Option<Edge> {
    mutastic_core::suggest::edge::<Rust>(operator, operands)
}

/// How a covering test makes the receiver a call needs, read from its source: `Delivery::new(50)`
/// or `Pair(1, 2)`, with whole numbers written out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    /// The test, as the run names it.
    pub test: String,
    /// The whole numbers it makes the receiver with, one for each of the receiver's parameters.
    pub values: Vec<i128>,
}

/// The first of `covered_by` whose function, in the test module beside `callable`, makes its
/// receiver with whole numbers alone.
pub fn built(callable: &Callable, covered_by: &[String]) -> Option<Built> {
    let receiver = callable.receiver.as_ref()?;
    let (opener, closer, fields) = match &receiver.made {
        crate::sites::callable::Made::New => (format!("{}::new(", receiver.type_name), ')', None),
        crate::sites::callable::Made::Tuple => (format!("{}(", receiver.type_name), ')', None),
        crate::sites::callable::Made::Fields(names) => {
            (format!("{} {{", receiver.type_name), '}', Some(names))
        }
        crate::sites::callable::Made::Unit => return None,
    };
    let tests = &callable.tests.as_ref()?.text;
    let arity = receiver.parameters.len();
    if arity == 0 {
        return None;
    }
    covered_by.iter().find_map(|test| {
        // A generated case, `adds::case_1`, is written as the function a segment before it names.
        let body = test.rsplit("::").find_map(|name| fn_body(tests, name))?;
        let values = first_made(body, &opener, closer, fields.map(Vec::as_slice), arity)?;
        Some(Built {
            test: test.clone(),
            values,
        })
    })
}

/// The body of `fn name(..) { .. }` in `text`.
fn fn_body<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    let at = text.find(&format!("fn {name}("))?;
    let open = at + text[at..].find('{')?;
    let mut depth = 0;
    for (index, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[open..open + index]);
                }
            }
            _ => {}
        }
    }
    None
}

/// The values of the first `opener ..closer` in `body` made of `arity` whole numbers alone: in
/// order, or for a struct literal, by `fields`, `Delivery { free_from: 20 }`.
fn first_made(
    body: &str,
    opener: &str,
    closer: char,
    fields: Option<&[String]>,
    arity: usize,
) -> Option<Vec<i128>> {
    let mut from = 0;
    while let Some(found) = body[from..].find(opener) {
        let at = from + found;
        let whole = !body[..at]
            .chars()
            .last()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let after = &body[at + opener.len()..];
        if let (true, Some(close)) = (whole, after.find(closer)) {
            let values = match fields {
                Some(names) => by_field(&after[..close], names),
                None => after[..close]
                    .split(',')
                    .map(|word| crate::sites::integer_literal(word).map(|(value, _)| value))
                    .collect(),
            };
            if let Some(values) = values.filter(|values| values.len() == arity) {
                return Some(values);
            }
        }
        from = at + opener.len();
    }
    None
}

/// `free_from: 20, days: 3` as each of `names`'s value, in their order.
fn by_field(text: &str, names: &[String]) -> Option<Vec<i128>> {
    let given: Vec<(&str, &str)> = text
        .split(',')
        .filter(|part| !part.trim().is_empty())
        .map(|part| part.split_once(':'))
        .collect::<Option<_>>()?;
    names
        .iter()
        .map(|name| {
            let (_, value) = given.iter().find(|(field, _)| field.trim() == name)?;
            crate::sites::integer_literal(value).map(|(value, _)| value)
        })
        .collect()
}

/// The values of the `const`s `line` names that `text` declares, `FREE_FROM` for `const FREE_FROM:
/// i32 = 100;`: constants near a change, as the Java edition finds the ones javac wrote in.
pub fn named_constants(line: &str, text: &str) -> Vec<i128> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|word| word.starts_with(|c: char| c.is_ascii_uppercase()))
        .filter(|word| {
            word.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        })
        .filter_map(|word| declared_value(text, word))
        .collect()
}

/// Where a probe runs: its binary, the directory, and its name.
pub struct Probe<'a> {
    /// The test binary the probe is in.
    pub binary: &'a Binary,
    /// The directory it runs in.
    pub cwd: &'a Path,
    /// The probe's test name: `rates::__mutastic_probe_3`.
    pub name: &'a str,
}

/// Runs the probe on `candidates`, as the code is and with mutant `ordinal` in, and gives the first
/// input where they differ, as the core finds it. Its files go in `dir`, named for the mutant.
pub fn find(
    probe: &Probe,
    dir: &Path,
    ordinal: u32,
    candidates: &[Vec<i128>],
) -> Option<Suggestion> {
    mutastic_core::suggest::find(
        dir,
        ordinal,
        candidates,
        "panics",
        |input, output, active| run(probe, input, output, active),
    )
}

/// Runs the probe on the candidates at `input`, writing its answers to `output`, with mutant
/// `active` in or none; whether it ran out of time.
fn run(probe: &Probe, input: &Path, output: &Path, active: Option<u32>) -> bool {
    use mutastic_core::suggest::{PROBE, PROBE_OUT, PROBE_TWICE};
    let _ = std::fs::remove_file(output);
    let mut env = vec![
        (PROBE, input.display().to_string()),
        (PROBE_OUT, output.display().to_string()),
    ];
    match active {
        Some(ordinal) => env.push(("MUTASTIC_ACTIVE", ordinal.to_string())),
        None => env.push((PROBE_TWICE, "1".into())),
    }
    testrun::run(probe.binary, probe.cwd, &[probe.name], &env, PROBE_TIME).timed_out
}

/// The test to paste for `suggestion`, in the module beside the function's tests (`file` is the
/// function's), written as its tests are; `id` names the mutant when the card has others. As the
/// Java edition puts it in the covering test's class, it goes in the module the first of
/// `covered_by` in the test module is in, `tests::taxes` for `tests::taxes::touches_tax`.
pub fn test(
    callable: &Callable,
    file: &Path,
    suggestion: &Suggestion,
    id: Option<&str>,
    named: Option<&Named>,
    edge: Option<&Edge>,
    covered_by: &[String],
) -> SuggestedTest {
    let mut prefix = prefix(callable).to_string();
    let (place, module, existing) = match &callable.tests {
        Some(tests) => {
            let mut module = joined(&callable.scope, &tests.name);
            if let Some((path, glob)) = covering_module(tests, &module, covered_by) {
                prefix = if glob {
                    String::new()
                } else {
                    "super::".repeat(path.split("::").count() + 1)
                };
                module = format!("{module}::{path}");
            }
            (format!("mod {module}"), module, tests.text.as_str())
        }
        None => {
            let inside = if callable.file_scope {
                file.display().to_string()
            } else {
                format!("mod {}", callable.scope)
            };
            (
                format!("a new #[cfg(test)] mod tests in {inside}"),
                joined(&callable.scope, "tests"),
                "",
            )
        }
    };
    let mut values: Vec<String> = suggestion.values.iter().map(i128::to_string).collect();
    if let Some(named) = named {
        for (&at, written) in &named.arguments {
            values[at] = written.replace("{prefix}", &prefix);
        }
    }
    let call = callable.call(&values, &prefix);
    let (made_as, call) = made_as_a_test(callable, suggestion, &values, &prefix, call);
    let name = match named {
        Some(named) => format!("{}_at_{}", callable.name, named.name.to_lowercase()),
        None => where_it_sits(callable, &suggestion.values, edge)
            .unwrap_or_else(|| name(callable, &suggestion.values)),
    };
    let name = free_name(&name, existing);
    let with = id.map_or("this mutant".to_string(), str::to_string);
    let note = named
        .filter(|named| !named.note.is_empty())
        .map_or(String::new(), |named| format!("{} · ", named.note));
    let outcomes = format!(
        "{note}today {} · with {with} {}",
        suggestion.today, suggestion.mutated
    );
    let assertion = assertion(&call, &suggestion.today);
    SuggestedTest {
        place,
        module,
        name: name.clone(),
        lines: [
            vec!["#[test]".to_string(), format!("fn {name}() {{")],
            named
                .and_then(|named| named.local.clone())
                .map(|local| format!("    {local}"))
                .into_iter()
                .chain(made_as.map(|line| format!("    {line}")))
                .collect(),
            vec![format!("    {assertion} // {outcomes}"), "}".to_string()],
        ]
        .concat(),
        call,
        today: suggestion.today.clone(),
        mutated: suggestion.mutated.clone(),
    }
}

/// The module inside `tests` (whose path is `module`) that the first of `covered_by` in it is in,
/// by its path from `tests`, and whether a call from there needs no path; none when that test is
/// in `tests` itself. A generated case, `taxes::adds::case_1`, is in the module a segment before
/// its function.
fn covering_module<'t>(
    tests: &'t TestModule,
    module: &str,
    covered_by: &[String],
) -> Option<(&'t str, bool)> {
    let within = covered_by
        .iter()
        .find_map(|test| test.strip_prefix(module)?.strip_prefix("::"))?;
    std::iter::successors(parent(within), |path| parent(path)).find_map(|path| {
        let (path, glob) = tests.nested.get_key_value(path)?;
        Some((path.as_str(), *glob))
    })
}

/// The module a path is in, `taxes` for `taxes::touches_tax`; none for a name alone.
fn parent(path: &str) -> Option<&str> {
    path.rsplit_once("::").map(|(parent, _)| parent)
}

/// What a test in the function's test module writes before the function's name: nothing where the
/// module imports its parent's items (`use super::*;`), else `super::`, which also holds in a test
/// module yet to be written, whatever it imports.
fn prefix(callable: &Callable) -> &'static str {
    match &callable.tests {
        Some(tests) if tests.glob => "",
        _ => "super::",
    }
}

/// `assert_eq!(late_fee(8), 7);`, or `assert!` for a `bool`: `today` is what the call gave.
fn assertion(call: &str, today: &str) -> String {
    match today {
        "true" => format!("assert!({call});"),
        "false" => format!("assert!(!{call});"),
        today => format!("assert_eq!({call}, {today});"),
    }
}

/// For a function no test reaches, the assertion to start its first test with, as it reads in the
/// test module beside it: the call the probe made, and what the code gave. As the Java edition's
/// starting point, it's found where one of the function's mutants answers otherwise, so the test
/// it starts catches that one too.
pub fn starting_point(callable: &Callable, suggestion: &Suggestion) -> String {
    assertion(&starting_call(callable, suggestion), &suggestion.today)
}

/// The call a starting point asserts on, `Pricing::new().loyalty_credit(0)`.
pub fn starting_call(callable: &Callable, suggestion: &Suggestion) -> String {
    let values: Vec<String> = suggestion.values.iter().map(i128::to_string).collect();
    callable.call(&values, prefix(callable))
}

/// A receiver made as a covering test makes it, declared as that test does, `let delivery =
/// Delivery::new(50); // as tests::small_orders builds it`, and the call on it; else the call as
/// it is.
fn made_as_a_test(
    callable: &Callable,
    suggestion: &Suggestion,
    values: &[String],
    prefix: &str,
    call: String,
) -> (Option<String>, String) {
    let (Some(test), Some(receiver)) = (&suggestion.built_by, &callable.receiver) else {
        return (None, call);
    };
    let made = receiver.make(
        &values[..receiver.parameters.len().min(values.len())],
        prefix,
    );
    let Some(rest) = call.strip_prefix(&made) else {
        return (None, call);
    };
    let local = snake(&receiver.type_name);
    (
        Some(format!("let {local} = {made}; // as {test} builds it")),
        format!("{local}{rest}"),
    )
}

/// `free_shipping` for `FreeShipping`.
fn snake(type_name: &str) -> String {
    let mut out = String::new();
    for (index, c) in type_name.chars().enumerate() {
        if c.is_ascii_uppercase() && index > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn joined(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.to_string()
    } else {
        format!("{scope}::{name}")
    }
}

/// The name of a call of one argument, said by where its value sits rather than the value, which
/// goes stale when the spec moves: zero or below, `fee_when_amount_is_zero`, first, since that's
/// the call's alone, so every mutant suggesting it names it the same; then the edge of the
/// literal the condition compares it with, or one either side, `loyalty_credit_at_the_total_edge`,
/// `…_just_below_the_total_edge`. As the Java edition names it. None otherwise.
fn where_it_sits(callable: &Callable, values: &[i128], edge: Option<&Edge>) -> Option<String> {
    let taken = callable
        .receiver
        .as_ref()
        .map_or(0, |receiver| receiver.parameters.len());
    let ([value], [(parameter, _)]) =
        (&values[taken.min(values.len())..], &callable.parameters[..])
    else {
        return None;
    };
    if taken > 0 {
        return None;
    }
    let name = &callable.name;
    if *value <= 0 {
        let class = if *value == 0 { "zero" } else { "negative" };
        return Some(format!("{name}_when_{parameter}_is_{class}"));
    }
    let edge = edge.filter(|edge| &edge.parameter == parameter)?;
    let side = match *value - edge.value {
        0 => "at",
        -1 => "just_below",
        1 => "just_above",
        _ => return None,
    };
    Some(format!("{name}_{side}_the_{parameter}_edge"))
}

/// `late_fee_with_days_late_7`; `size_result` with no arguments; and the receiver's arguments
/// too when it takes some, `open_on_with_day_5_for_window_5_and_10`. Every argument is in the
/// name, so two calls never share one, and one call (for two mutants) is one test.
fn name(callable: &Callable, values: &[i128]) -> String {
    let taken = callable
        .receiver
        .as_ref()
        .map_or(0, |receiver| receiver.parameters.len());
    let (made, own) = values.split_at(taken.min(values.len()));
    let mut name = callable.name.clone();
    if own.is_empty() {
        name.push_str("_result");
    } else {
        let arguments: Vec<String> = callable
            .parameters
            .iter()
            .zip(own)
            .map(|((parameter, _), value)| format!("{parameter}_{}", number(*value)))
            .collect();
        name.push_str(&format!("_with_{}", arguments.join("_and_")));
    }
    if let (Some(receiver), false) = (&callable.receiver, made.is_empty()) {
        let arguments: Vec<String> = receiver
            .parameters
            .iter()
            .zip(made)
            .map(|((parameter, _), value)| format!("{parameter}_{}", number(*value)))
            .collect();
        name.push_str(&format!("_for_{}", arguments.join("_and_")));
    }
    name
}

/// How a call says the value the comparison `operands` is at, if the source names it: a `const`
/// declared in `text`, the function's file, which every test module under it can name; or a field
/// of the receiver.
pub fn named(
    callable: &Callable,
    operands: &[String],
    text: &str,
    values: &[i128],
    built_by: Option<&str>,
) -> Option<Named> {
    let [left, right] = operands else {
        return None;
    };
    let taken = callable
        .receiver
        .as_ref()
        .map_or(0, |receiver| receiver.parameters.len());
    for (parameter, other) in [(left, right), (right, left)] {
        let Some(at) = callable
            .parameters
            .iter()
            .position(|(name, _)| name == parameter)
        else {
            continue;
        };
        let Some(&value) = values.get(taken + at) else {
            continue;
        };
        let found = match other.strip_prefix("self.") {
            Some(field) => tied(callable, field, values, taken + at, built_by),
            None => constant(callable, other, text, value, taken + at),
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// A field the receiver is made with the same value as the argument at `at`: one local, passed
/// to both.
fn tied(
    callable: &Callable,
    field: &str,
    values: &[i128],
    at: usize,
    built_by: Option<&str>,
) -> Option<Named> {
    let receiver = callable.receiver.as_ref()?;
    let made = receiver
        .parameters
        .iter()
        .position(|(name, _)| name == field)?;
    let parameter = callable.parameters.get(at - receiver.parameters.len())?;
    // One `let` passes as both only if they're one type: Rust doesn't widen.
    if values.get(made) != values.get(at) || receiver.parameters[made].1 != parameter.1 {
        return None;
    }
    let owner = &receiver.type_name;
    if built_by.is_some() {
        // Made as a covering test makes it: its value is the test's, said, not a local's.
        let taken = receiver.parameters.len();
        let made_as = receiver.make(
            &values[..taken]
                .iter()
                .map(i128::to_string)
                .collect::<Vec<_>>(),
            "",
        );
        return Some(Named {
            name: field.to_string(),
            note: format!("{} == {field}", parameter.0),
            local: None,
            arguments: BTreeMap::new(),
            meaning: format!("{field} = {} ({owner}'s field, from {made_as})", values[at]),
        });
    }
    Some(Named {
        name: field.to_string(),
        note: String::new(),
        local: Some(format!("let {field} = {};", values[at])),
        arguments: BTreeMap::from([(made, field.to_string()), (at, field.to_string())]),
        meaning: format!("{field} ({owner}'s field, set when it's made)"),
    })
}

/// A `const` of `value`, declared in `text`, that `written` names: `FREE_FROM`, `Self::FREE_FROM`
/// or `Pricing::FREE_FROM`.
fn constant(
    callable: &Callable,
    written: &str,
    text: &str,
    value: i128,
    at: usize,
) -> Option<Named> {
    let name = written.rsplit("::").next()?;
    let is_constant = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && name.starts_with(|c: char| c.is_ascii_uppercase());
    if !is_constant || declared_value(text, name)? != value {
        return None;
    }
    let path = match written.strip_prefix("Self::") {
        Some(rest) => {
            let owner = callable
                .receiver
                .as_ref()
                .map(|receiver| receiver.type_name.clone())
                .or_else(|| callable.owner.clone())?;
            format!("{{prefix}}{owner}::{rest}")
        }
        None if written.contains("::") => written.to_string(),
        None => format!("{{prefix}}{written}"),
    };
    let meaning = format!("{name} ({} = {value})", path.replace("{prefix}", ""));
    Some(Named {
        name: name.to_string(),
        note: format!("{name} = {value}"),
        local: None,
        arguments: BTreeMap::from([(at, path)]),
        meaning,
    })
}

/// The value `const NAME: T = value;` gives, when `text` declares it once, as a whole number.
fn declared_value(text: &str, name: &str) -> Option<i128> {
    let declaration = format!("const {name}:");
    let mut found = text.match_indices(&declaration);
    let (at, _) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let rest = &text[at + declaration.len()..];
    let value = rest[rest.find('=')? + 1..rest.find(';')?].trim();
    crate::sites::integer_literal(value).map(|(value, _)| value)
}

fn number(value: i128) -> String {
    if value < 0 {
        format!("minus_{}", value.unsigned_abs())
    } else {
        value.to_string()
    }
}

/// `name`, or `name_2`, `name_3`… if the test module already has a function called that.
fn free_name(name: &str, existing: &str) -> String {
    let taken = |candidate: &str| {
        existing.contains(&format!("fn {candidate}("))
            || existing.contains(&format!("fn {candidate} ("))
    };
    let mut free = name.to_string();
    let mut count = 2;
    while taken(&free) {
        free = format!("{name}_{count}");
        count += 1;
    }
    free
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::callable::{Made, Receiver, TestModule};

    fn late_fee() -> Callable {
        Callable {
            name: "late_fee".into(),
            receiver: None,
            owner: None,
            parameters: vec![("days_late".into(), "i64".into())],
            returns: "i64".into(),
            after: 0,
            cfgs: Vec::new(),
            scope: "rates".into(),
            file_scope: false,
            tests: Some(TestModule {
                name: "tests".into(),
                glob: true,
                text: "fn late_fee_with_days_late_7() {}".into(),
                nested: BTreeMap::new(),
            }),
        }
    }

    fn delivery() -> Callable {
        Callable {
            name: "is_free".into(),
            receiver: Some(Receiver {
                type_name: "Delivery".into(),
                made: Made::New,
                parameters: vec![("free_from".into(), "u32".into())],
            }),
            parameters: vec![("total".into(), "u32".into())],
            returns: "bool".into(),
            tests: Some(TestModule {
                name: "tests".into(),
                glob: true,
                text: "#[test]\nfn other() { let d = Delivery::new(70); }\n\
                       #[test]\nfn small_orders() {\n    let delivery = Delivery::new(50);\n    \
                       assert!(!delivery.is_free(20));\n}\n"
                    .into(),
                nested: BTreeMap::new(),
            }),
            ..late_fee()
        }
    }

    /// A covering test's own function says how it makes the receiver, with whole numbers alone.
    #[test]
    fn a_covering_test_makes_the_receiver() {
        let callable = delivery();
        assert_eq!(
            built(&callable, &["tests::small_orders".to_string()]),
            Some(Built {
                test: "tests::small_orders".into(),
                values: vec![50]
            })
        );
        assert_eq!(built(&callable, &["tests::gone".to_string()]), None);
        // A generated case, rstest's or test-case's, is written as its function.
        assert_eq!(
            built(&callable, &["tests::small_orders::case_1".to_string()]).map(|made| made.values),
            Some(vec![50])
        );
        let literal = Callable {
            receiver: Some(Receiver {
                type_name: "Delivery".into(),
                made: Made::Fields(vec!["free_from".into()]),
                parameters: vec![("free_from".into(), "u32".into())],
            }),
            tests: Some(TestModule {
                name: "tests".into(),
                glob: true,
                text: "fn big_orders() { let d = Delivery { free_from: 20 }; }".into(),
                nested: BTreeMap::new(),
            }),
            ..delivery()
        };
        assert_eq!(
            built(&literal, &["rates::tests::big_orders".to_string()]).map(|made| made.values),
            Some(vec![20])
        );
        assert_eq!(
            built(&late_fee(), &["tests::small_orders".to_string()]),
            None
        );
        let made = candidates_made(&["u32", "u32"], &[], &BTreeMap::new(), &[50]);
        assert_eq!(made[0], [50, 50]);
        assert!(made.iter().all(|values| values[0] == 50));
    }

    /// Made as a covering test makes it, the receiver is declared as that test does, and the value
    /// the call is at is the test's, said.
    #[test]
    fn a_receiver_made_as_a_test_makes_it_says_which_test() {
        let callable = delivery();
        let found = Suggestion {
            values: vec![50, 50],
            today: "true".into(),
            mutated: "false".into(),
            built_by: Some("tests::small_orders".into()),
        };
        let operands = ["total".to_string(), "self.free_from".to_string()];
        let named = named(
            &callable,
            &operands,
            "",
            &found.values,
            found.built_by.as_deref(),
        )
        .unwrap();
        assert_eq!(
            named.meaning,
            "free_from = 50 (Delivery's field, from Delivery::new(50))"
        );
        let written = test(
            &callable,
            Path::new("src/lib.rs"),
            &found,
            None,
            Some(&named),
            None,
            &[],
        );
        assert_eq!(
            written.lines,
            [
                "#[test]",
                "fn is_free_at_free_from() {",
                "    let delivery = Delivery::new(50); // as tests::small_orders builds it",
                "    assert!(delivery.is_free(50)); // total == free_from · today true · with this mutant false",
                "}"
            ]
        );
        let unbuilt = super::named(&callable, &operands, "", &found.values, None).unwrap();
        assert_eq!(
            unbuilt.meaning,
            "free_from (Delivery's field, set when it's made)"
        );
    }

    /// As the Java edition puts it in the covering test's class, a test goes in the module its
    /// first covering test is in: one nested in the test module is named, with the path a call
    /// needs from there, and one in the test module itself, or a generated case, keeps it.
    #[test]
    fn a_test_goes_in_the_covering_tests_own_module() {
        let found = Suggestion {
            values: vec![7],
            today: "0".into(),
            mutated: "5".into(),
            built_by: None,
        };
        let callable = Callable {
            tests: Some(TestModule {
                nested: BTreeMap::from([
                    ("taxes".to_string(), true),
                    ("taxes::vat".to_string(), false),
                ]),
                ..late_fee().tests.unwrap()
            }),
            ..late_fee()
        };
        let written_for = |covered_by: &[&str]| {
            let covered_by: Vec<String> = covered_by.iter().map(ToString::to_string).collect();
            test(
                &callable,
                Path::new("src/lib.rs"),
                &found,
                None,
                None,
                None,
                &covered_by,
            )
        };
        let nested = written_for(&["pricing::totals", "rates::tests::taxes::touches_tax"]);
        assert_eq!(nested.place, "mod rates::tests::taxes");
        assert_eq!(nested.module, "rates::tests::taxes");
        assert_eq!(
            nested.lines[2],
            "    assert_eq!(late_fee(7), 0); // today 0 · with this mutant 5"
        );
        let deeper = written_for(&["rates::tests::taxes::vat::by_rate"]);
        assert_eq!(deeper.place, "mod rates::tests::taxes::vat");
        assert_eq!(
            deeper.lines[2],
            "    assert_eq!(super::super::super::late_fee(7), 0); // today 0 · with this mutant 5"
        );
        let top = written_for(&[
            "rates::tests::late_fee_is_zero",
            "rates::tests::taxes::touches_tax",
        ]);
        assert_eq!(top.place, "mod rates::tests");
        assert_eq!(top.module, "rates::tests");
        let case = written_for(&["rates::tests::adds::case_1"]);
        assert_eq!(case.place, "mod rates::tests");
        assert_eq!(written_for(&[]).place, "mod rates::tests");
    }

    #[test]
    fn a_test_is_written_as_the_modules_tests_are() {
        let found = Suggestion {
            values: vec![7],
            today: "0".into(),
            mutated: "5".into(),
            built_by: None,
        };
        let written = test(
            &late_fee(),
            Path::new("src/lib.rs"),
            &found,
            None,
            None,
            None,
            &[],
        );
        assert_eq!(written.place, "mod rates::tests");
        assert_eq!(
            written.lines,
            [
                "#[test]",
                "fn late_fee_with_days_late_7_2() {",
                "    assert_eq!(late_fee(7), 0); // today 0 · with this mutant 5",
                "}"
            ]
        );
        let window = Callable {
            name: "open_on".into(),
            receiver: Some(Receiver {
                type_name: "OpenWindow".into(),
                made: Made::Fields(vec!["start".into(), "end".into()]),
                parameters: vec![("start".into(), "i32".into()), ("end".into(), "i64".into())],
            }),
            parameters: vec![("day".into(), "i32".into())],
            returns: "bool".into(),
            file_scope: true,
            scope: String::new(),
            tests: None,
            ..late_fee()
        };
        let open = Suggestion {
            values: vec![5, -1, 5],
            today: "false".into(),
            mutated: "true".into(),
            built_by: None,
        };
        let written = test(
            &window,
            Path::new("src/lib.rs"),
            &open,
            Some("m1234abcd"),
            None,
            None,
            &[],
        );
        assert_eq!(written.place, "a new #[cfg(test)] mod tests in src/lib.rs");
        assert_eq!(
            written.lines[1..3],
            [
                "fn open_on_with_day_5_for_start_5_and_end_minus_1() {",
                "    assert!(!super::OpenWindow { start: 5, end: -1 }.open_on(5)); // today false · with m1234abcd true"
            ]
        );
    }
}
