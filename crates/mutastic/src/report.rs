//! The formats and report files, as `mutastic-core`'s [`report`](mutastic_core::report) writes them
//! for every edition, with the Rust edition's own words where it takes an edition's
//! ([`Reporting`]): its operators' docs and arid rules, the arguments given to Cargo, rstest's
//! cases and the property tests' frameworks, where a test is written, the statement a change is
//! in, the suggested tests, and rustc.

use std::ops::Range; // shard check

use mutastic_core::edition::Edition as _; // shard check
use mutastic_core::run::Suggestion; // shard check
use serde_json::{json, Map, Value}; // shard check

use crate::engine::MutantResult; // shard check
use crate::failure::Failure; // shard check
use crate::rust_edition::Rust; // shard check
use crate::sites::{self, Function, UnsafeMode}; // shard check
use crate::workspace::Project; // shard check

pub use mutastic_core::report::*; // shard check

/// The events format's name for this edition, on every event.
pub const EDITION: &str = Rust::NAME; // shard check

/// The command for `ids` in the package at `dir`, by one of [`MUTANT_COMMANDS`], as
/// [`mutastic_core::report::mutant_command`] writes it.
pub fn mutant_command(verb: &str, ids: &str, dir: &str) -> String { // shard check
    mutastic_core::report::mutant_command::<Rust>(verb, ids, dir) // shard check
} // shard check

/// `mutastic next` for the package at `dir`, as [`mutastic_core::report::next_command`] writes it.
pub fn next_command(dir: &str) -> String { // shard check
    mutastic_core::report::next_command::<Rust>(dir) // shard check
} // shard check

/// A failed run's event, as [`mutastic_core::report::run_failed`] writes it.
pub fn run_failed(failure: &Failure, directory: &str, exit: u8) -> Value { // shard check
    mutastic_core::report::run_failed::<Rust>(failure, directory, exit) // shard check
} // shard check

/// What a timeout says, as [`mutastic_core::report::timed_out`] writes it.
pub fn timed_out(result: &MutantResult) -> String { // shard check
    mutastic_core::report::timed_out::<Rust>(result) // shard check
} // shard check

/// `run-started`, with what decides a Rust mutant's meaning: the build's settings, which mutastic
/// forces for overflow checks and debug assertions, and how unsafe code was treated.
pub fn run_started(
    package: &str, // shard check
    profile: &Value, // shard check
    unsafe_mode: UnsafeMode, // shard check
    share: Option<Value>, // shard check
    at: &[String], // shard check
    properties: Option<Value>, // shard check
) -> Value { // shard check
    mutastic_core::report::run_started::<Rust>(
        package, // shard check
        started(profile, unsafe_mode), // shard check
        share, // shard check
        at, // shard check
        properties, // shard check
    ) // shard check
} // shard check

/// `run-started`'s `profile` and `unsafe`. A run with nothing to build has no opt-level from Cargo:
/// what isn't known is left out.
pub fn started(profile: &Value, unsafe_mode: UnsafeMode) -> Map<String, Value> { // shard check
    let mut own = Map::new(); // shard check
    let mut settings = json!({ "name": "mutastic" }); // shard check
    for (key, setting) in [
        ("optLevel", "opt_level"), // shard check
        ("overflowChecks", "overflow_checks"), // shard check
        ("debugAssertions", "debug_assertions"), // shard check
    ] { // shard check
        if !profile[setting].is_null() { // shard check
            settings[key] = profile[setting].clone(); // shard check
        } // shard check
    } // shard check
    own.insert("profile".into(), settings); // shard check
    own.insert("unsafe".into(), json!(unsafe_mode.name())); // shard check
    own
} // shard check

impl AridRule for crate::arid::Rule { // shard check
    fn id(&self) -> &'static str { // shard check
        self.id
    } // shard check

    fn description(&self) -> &'static str { // shard check
        self.description
    } // shard check

    fn url(&self) -> String { // shard check
        crate::arid::Rule::url(self) // shard check
    } // shard check

    fn bring_back(&self, path: &str) -> String { // shard check
        crate::arid::Rule::bring_back(self, path) // shard check
    } // shard check
} // shard check

impl Reporting for Rust { // shard check
    const VERSION: &'static str = env!("CARGO_PKG_VERSION"); // shard check
    const DOCS: &'static str = crate::commands::DOCS; // shard check
    const SOURCE_EXTENSION: &'static str = "rs"; // shard check
    const NO_TESTS: &'static str =
        "mutastic runs what `cargo test` runs; write a #[test] that calls this code."; // shard check
    type Idioms = crate::words::Rust; // shard check
    type Arid = crate::arid::Rule; // shard check

    fn operator_url(operator: &str) -> Option<String> { // shard check
        crate::operator_docs::url(operator) // shard check
    } // shard check

    fn inputs(function: &Function) -> Vec<String> { // shard check
        function.ext.inputs.clone() // shard check
    } // shard check

    fn explanation(operator: &str) -> Option<String> { // shard check
        crate::callrules::find(operator) // shard check
            .map(|rule| rule.explanation.clone()) // shard check
            .or_else(|| crate::operator_docs::explanation(operator)) // shard check
    } // shard check

    fn arid_rule(reason: &str) -> Option<&'static crate::arid::Rule> { // shard check
        crate::arid::rule(reason) // shard check
    } // shard check

    fn at_ceiling(reason: Option<&str>) -> Option<&str> { // shard check
        crate::limits::at_ceiling(reason) // shard check
    } // shard check

    fn build_args() -> String { // shard check
        crate::build_args::ending() // shard check
    } // shard check

    fn caught_case(project: &Project, result: &MutantResult) -> Option<Case> { // shard check
        crate::cases::caught(project, result) // shard check
    } // shard check

    fn property_tests(project: &Project) -> Option<Value> { // shard check
        crate::properties::started(project) // shard check
    } // shard check

    fn test_places<'a>(project: &'a Project) -> Places<'a> { // shard check
        let places = crate::test_files::Places::new(project); // shard check
        Box::new(move |display| places.place(display)) // shard check
    } // shard check

    fn statement_extent(text: &str, range: &Range<usize>) -> Range<usize> { // shard check
        statement_extent(text, range) // shard check
    } // shard check

    fn prior(operator: &str) -> u8 { // shard check
        prior(operator) // shard check
    } // shard check

    fn is_main(function: &Function) -> bool { // shard check
        is_main(function) // shard check
    } // shard check

    fn crate_name(project: &Project) -> &str { // shard check
        &project.ext.crate_name
    } // shard check

    fn toolchain(run: &crate::rust_model::Run) -> (&'static str, &str) { // shard check
        ("rustc", &run.rustc) // shard check
    } // shard check

    fn run_fields(run: &crate::rust_model::Run) -> Map<String, Value> { // shard check
        started(&run.profile, run.unsafe_mode) // shard check
    } // shard check

    fn named(
        function: &Function, // shard check
        operands: &[String], // shard check
        text: &str, // shard check
        values: &[i128], // shard check
        built_by: Option<&str>, // shard check
    ) -> Option<Named> { // shard check
        let callable = function.ext.callable.as_ref()?; // shard check
        crate::suggest::named(callable, operands, text, values, built_by) // shard check
    } // shard check

    fn suggested_test(
        function: &Function, // shard check
        mutant: &sites::Mutant, // shard check
        suggestion: &Suggestion, // shard check
        id: Option<&str>, // shard check
        named: Option<&Named>, // shard check
        covered_by: &[String], // shard check
    ) -> Option<SuggestedTest> { // shard check
        let callable = function.ext.callable.as_ref()?; // shard check
        let edge = crate::suggest::edge(mutant.operator, &mutant.operands); // shard check
        Some(crate::suggest::test(
            callable, // shard check
            &mutant.file, // shard check
            suggestion, // shard check
            id, // shard check
            named, // shard check
            edge.as_ref(), // shard check
            covered_by, // shard check
        )) // shard check
    } // shard check

    fn starting_point(function: &Function, suggestion: &Suggestion) -> Option<String> { // shard check
        let callable = function.ext.callable.as_ref()?; // shard check
        Some(crate::suggest::starting_point(callable, suggestion)) // shard check
    } // shard check

    fn starting_call(function: &Function, suggestion: &Suggestion) -> Option<String> { // shard check
        let callable = function.ext.callable.as_ref()?; // shard check
        Some(crate::suggest::starting_call(callable, suggestion)) // shard check
    } // shard check

    fn call_shape(function: &Function) -> Option<CallShape> { // shard check
        let callable = function.ext.callable.as_ref()?; // shard check
        let names = |parameters: &[(String, String)]| -> Vec<String> { // shard check
            parameters.iter().map(|(name, _)| name.clone()).collect() // shard check
        }; // shard check
        Some(CallShape { // shard check
            parameters: names(&callable.parameters), // shard check
            receiver: callable
                .receiver
                .as_ref() // shard check
                .map(|receiver| (receiver.type_name.clone(), names(&receiver.parameters))), // shard check
        }) // shard check
    } // shard check
} // shard check

/// Where the statement a change is in starts and ends, from the syntax tree: the nearest
/// statement, match arm or block's last expression around it, or an `if` or `while` up to the
/// end of its condition, for a change in the condition.
fn statement_extent(text: &str, range: &Range<usize>) -> Range<usize> { // shard check
    use ra_ap_syntax::ast::{self, AstNode}; // shard check
    use ra_ap_syntax::{Edition, NodeOrToken, SourceFile, SyntaxKind, TextRange, TextSize}; // shard check
    let to_size = |at: usize| TextSize::from(u32::try_from(at).unwrap_or(u32::MAX)); // shard check
    let file = SourceFile::parse(text, Edition::CURRENT).tree(); // shard check
    let target = TextRange::new(to_size(range.start), to_size(range.end.max(range.start))); // shard check
    if file.syntax().text_range().end() < target.end() { // shard check
        return range.clone(); // shard check
    } // shard check
    let node = match file.syntax().covering_element(target) { // shard check
        NodeOrToken::Node(node) => node, // shard check
        NodeOrToken::Token(token) => match token.parent() { // shard check
            Some(parent) => parent, // shard check
            None => return range.clone(), // shard check
        }, // shard check
    }; // shard check
    let span = |from: TextSize, to: TextSize| usize::from(from)..usize::from(to); // shard check
    for ancestor in node.ancestors() { // shard check
        let Some(parent) = ancestor.parent() else { // shard check
            break; // shard check
        }; // shard check
        let condition = ast::IfExpr::cast(parent.clone()) // shard check
            .and_then(|found| found.condition()) // shard check
            .or_else(|| ast::WhileExpr::cast(parent.clone()).and_then(|found| found.condition())); // shard check
        if condition.is_some_and(|found| found.syntax() == &ancestor) { // shard check
            return span(parent.text_range().start(), ancestor.text_range().end()); // shard check
        } // shard check
        if ast::Stmt::can_cast(ancestor.kind()) // shard check
            || ancestor.kind() == SyntaxKind::MATCH_ARM
            || parent.kind() == SyntaxKind::STMT_LIST
        { // shard check
            return span(ancestor.text_range().start(), ancestor.text_range().end()); // shard check
        } // shard check
    } // shard check
    range.clone() // shard check
} // shard check

/// 2 for a condition or a removal, 1 for anything else, as the Java edition's `Finding.prior`: a
/// condition or a removal that goes unnoticed changes what the code decides or does, while
/// arithmetic and the rest are more often noise. Rust's own operators go with their Java family:
/// remove-struct-field with the removals; bitwise with arithmetic; reverse-ordering with the
/// library swaps; unwrap-try with remove-throw; default-parameter with null-parameter; swap-break
/// with remove-switch-arm.
fn prior(operator: &str) -> u8 { // shard check
    match operator { // shard check
        sites::BOUNDARY
        | sites::COMPARISON
        | sites::OTHER_COMPARISON
        | sites::REMOVE_CONDITIONAL
        | sites::LOGICAL_CONNECTOR
        | sites::RETURN_VALUE
        | sites::REMOVE_VOID_CALL
        | sites::REMOVE_DISCARDED_CALL
        | sites::REMOVE_ASSIGNMENT
        | sites::REMOVE_FIELD_WRITE
        | sites::REMOVE_STRUCT_FIELD => 2, // shard check
        _ => 1, // shard check
    } // shard check
} // shard check

/// Whether a function is a binary's `main`, where the process starts: `main` at the root of
/// `src/main.rs` or of a file under `src/bin/`.
fn is_main(f: &Function) -> bool { // shard check
    f.path == "main"
        && (f.file.file_name().is_some_and(|name| name == "main.rs") // shard check
            || f.file
                .parent() // shard check
                .and_then(|parent| parent.file_name()) // shard check
                .is_some_and(|name| name == "bin")) // shard check
} // shard check

#[cfg(test)]
mod tests {
    use super::*;

    /// The statement a card shows for `claimed` in `text`, as the parser finds it.
    fn statement(text: &str, claimed: &str) -> String {
        let at = text.find(claimed).unwrap();
        text[statement_extent(text, &(at..at + claimed.len()))].to_string()
    }

    #[test]
    fn a_statement_over_several_lines_shows_whole() {
        let text = "fn f(next: &[u8]) -> bool {\n    let thrown = (!next.is_empty() && next[0] == 1)\n        || next.len() > 3;\n    thrown\n}\n";
        assert_eq!(
            statement(text, "next.is_empty()"),
            "let thrown = (!next.is_empty() && next[0] == 1)\n        || next.len() > 3;"
        );
    }

    #[test]
    fn a_condition_shows_up_to_its_end_and_not_its_body() {
        let text =
            "fn f(a: u8, b: u8) {\n    if a > 1\n        && b > 2\n    {\n        g();\n    }\n}\n";
        assert_eq!(statement(text, ">"), "if a > 1\n        && b > 2");
    }
}
