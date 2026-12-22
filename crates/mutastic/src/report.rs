//! The formats and report files, as `mutastic-core`'s [`report`](mutastic_core::report) writes them
//! for every edition, with the Rust edition's own words where it takes an edition's
//! ([`Reporting`]): its operators' docs and arid rules, the arguments given to Cargo, rstest's
//! cases and the property tests' frameworks, where a test is written, the statement a change is
//! in, the suggested tests, and rustc.

use std::ops::Range;

use mutastic_core::edition::Edition as _;
use mutastic_core::run::Suggestion;
use serde_json::{json, Map, Value};

use crate::engine::MutantResult;
use crate::failure::Failure;
use crate::rust_edition::Rust;
use crate::sites::{self, Function, UnsafeMode};
use crate::workspace::Project;

pub use mutastic_core::report::*;

/// The events format's name for this edition, on every event.
pub const EDITION: &str = Rust::NAME;

/// The command for `ids` in the package at `dir`, by one of [`MUTANT_COMMANDS`], as
/// [`mutastic_core::report::mutant_command`] writes it.
pub fn mutant_command(verb: &str, ids: &str, dir: &str) -> String {
    mutastic_core::report::mutant_command::<Rust>(verb, ids, dir)
}

/// `mutastic next` for the package at `dir`, as [`mutastic_core::report::next_command`] writes it.
pub fn next_command(dir: &str) -> String {
    mutastic_core::report::next_command::<Rust>(dir)
}

/// A failed run's event, as [`mutastic_core::report::run_failed`] writes it.
pub fn run_failed(failure: &Failure, directory: &str, exit: u8) -> Value {
    mutastic_core::report::run_failed::<Rust>(failure, directory, exit)
}

/// What a timeout says, as [`mutastic_core::report::timed_out`] writes it.
pub fn timed_out(result: &MutantResult) -> String {
    mutastic_core::report::timed_out::<Rust>(result)
}

/// `run-started`, with what decides a Rust mutant's meaning: the build's settings, which mutastic
/// forces for overflow checks and debug assertions, and how unsafe code was treated.
pub fn run_started(
    package: &str,
    profile: &Value,
    unsafe_mode: UnsafeMode,
    share: Option<Value>,
    at: &[String],
    properties: Option<Value>,
) -> Value {
    mutastic_core::report::run_started::<Rust>(
        package,
        started(profile, unsafe_mode),
        share,
        at,
        properties,
    )
}

/// `run-started`'s `profile` and `unsafe`. A run with nothing to build has no opt-level from Cargo:
/// what isn't known is left out.
pub fn started(profile: &Value, unsafe_mode: UnsafeMode) -> Map<String, Value> {
    let mut own = Map::new();
    let mut settings = json!({ "name": "mutastic" });
    for (key, setting) in [
        ("optLevel", "opt_level"),
        ("overflowChecks", "overflow_checks"),
        ("debugAssertions", "debug_assertions"),
    ] {
        if !profile[setting].is_null() {
            settings[key] = profile[setting].clone();
        }
    }
    own.insert("profile".into(), settings);
    own.insert("unsafe".into(), json!(unsafe_mode.name()));
    own
}

impl AridRule for crate::arid::Rule {
    fn id(&self) -> &'static str {
        self.id
    }

    fn description(&self) -> &'static str {
        self.description
    }

    fn url(&self) -> String {
        crate::arid::Rule::url(self)
    }

    fn bring_back(&self, path: &str) -> String {
        crate::arid::Rule::bring_back(self, path)
    }
}

impl Reporting for Rust {
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const DOCS: &'static str = crate::commands::DOCS;
    const SOURCE_EXTENSION: &'static str = "rs";
    const NO_TESTS: &'static str =
        "mutastic runs what `cargo test` runs; write a #[test] that calls this code.";
    type Idioms = crate::words::Rust;
    type Arid = crate::arid::Rule;

    fn operator_url(operator: &str) -> Option<String> {
        crate::operator_docs::url(operator)
    }

    fn inputs(function: &Function) -> Vec<String> {
        function.ext.inputs.clone()
    }

    fn explanation(operator: &str) -> Option<String> {
        crate::callrules::find(operator)
            .map(|rule| rule.explanation.clone())
            .or_else(|| crate::operator_docs::explanation(operator))
    }

    fn arid_rule(reason: &str) -> Option<&'static crate::arid::Rule> {
        crate::arid::rule(reason)
    }

    fn at_ceiling(reason: Option<&str>) -> Option<&str> {
        crate::limits::at_ceiling(reason)
    }

    fn build_args() -> String {
        crate::build_args::ending()
    }

    fn caught_case(project: &Project, result: &MutantResult) -> Option<Case> {
        crate::cases::caught(project, result)
    }

    /// libtest gives a test no display name, so this never shows; were one given, a Rust string
    /// literal, `"big orders \u{202e}pay less"`.
    fn display_name_literal(name: &str) -> String {
        mutastic_core::report::string_literal(name, |code| format!("\\u{{{code:x}}}"))
    }

    fn property_tests(project: &Project) -> Option<Value> {
        crate::properties::started(project)
    }

    fn test_places<'a>(project: &'a Project) -> Places<'a> {
        let places = crate::test_files::Places::new(project);
        Box::new(move |display| places.place(display))
    }

    fn statement_extent(text: &str, range: &Range<usize>) -> Range<usize> {
        statement_extent(text, range)
    }

    fn prior(operator: &str) -> u8 {
        prior(operator)
    }

    fn is_main(function: &Function) -> bool {
        is_main(function)
    }

    fn crate_name(project: &Project) -> &str {
        &project.ext.crate_name
    }

    fn toolchain(run: &crate::rust_model::Run) -> (&'static str, &str) {
        ("rustc", &run.rustc)
    }

    fn run_fields(run: &crate::rust_model::Run) -> Map<String, Value> {
        started(&run.profile, run.unsafe_mode)
    }

    fn named(
        function: &Function,
        operands: &[String],
        text: &str,
        values: &[i128],
        built_by: Option<&str>,
    ) -> Option<Named> {
        let callable = function.ext.callable.as_ref()?;
        crate::suggest::named(callable, operands, text, values, built_by)
    }

    fn suggested_test(
        function: &Function,
        mutant: &sites::Mutant,
        suggestion: &Suggestion,
        id: Option<&str>,
        named: Option<&Named>,
        covered_by: &[String],
    ) -> Option<SuggestedTest> {
        let callable = function.ext.callable.as_ref()?;
        let edge = crate::suggest::edge(mutant.operator, &mutant.operands);
        Some(crate::suggest::test(
            callable,
            &mutant.file,
            suggestion,
            id,
            named,
            edge.as_ref(),
            covered_by,
        ))
    }

    fn starting_point(function: &Function, suggestion: &Suggestion) -> Option<String> {
        let callable = function.ext.callable.as_ref()?;
        Some(crate::suggest::starting_point(callable, suggestion))
    }

    fn starting_call(function: &Function, suggestion: &Suggestion) -> Option<String> {
        let callable = function.ext.callable.as_ref()?;
        Some(crate::suggest::starting_call(callable, suggestion))
    }

    fn call_shape(function: &Function) -> Option<CallShape> {
        let callable = function.ext.callable.as_ref()?;
        let names = |parameters: &[(String, String)]| -> Vec<String> {
            parameters.iter().map(|(name, _)| name.clone()).collect()
        };
        Some(CallShape {
            parameters: names(&callable.parameters),
            receiver: callable
                .receiver
                .as_ref()
                .map(|receiver| (receiver.type_name.clone(), names(&receiver.parameters))),
        })
    }
}

/// Where the statement a change is in starts and ends, from the syntax tree: the nearest
/// statement, match arm or block's last expression around it, or an `if` or `while` up to the
/// end of its condition, for a change in the condition.
fn statement_extent(text: &str, range: &Range<usize>) -> Range<usize> {
    use ra_ap_syntax::ast::{self, AstNode};
    use ra_ap_syntax::{Edition, NodeOrToken, SourceFile, SyntaxKind, TextRange, TextSize};
    let to_size = |at: usize| TextSize::from(u32::try_from(at).unwrap_or(u32::MAX));
    let file = SourceFile::parse(text, Edition::CURRENT).tree();
    let target = TextRange::new(to_size(range.start), to_size(range.end.max(range.start)));
    if file.syntax().text_range().end() < target.end() {
        return range.clone();
    }
    let node = match file.syntax().covering_element(target) {
        NodeOrToken::Node(node) => node,
        NodeOrToken::Token(token) => match token.parent() {
            Some(parent) => parent,
            None => return range.clone(),
        },
    };
    let span = |from: TextSize, to: TextSize| usize::from(from)..usize::from(to);
    for ancestor in node.ancestors() {
        let Some(parent) = ancestor.parent() else {
            break;
        };
        let condition = ast::IfExpr::cast(parent.clone())
            .and_then(|found| found.condition())
            .or_else(|| ast::WhileExpr::cast(parent.clone()).and_then(|found| found.condition()));
        if condition.is_some_and(|found| found.syntax() == &ancestor) {
            return span(parent.text_range().start(), ancestor.text_range().end());
        }
        if ast::Stmt::can_cast(ancestor.kind())
            || ancestor.kind() == SyntaxKind::MATCH_ARM
            || parent.kind() == SyntaxKind::STMT_LIST
        {
            return span(ancestor.text_range().start(), ancestor.text_range().end());
        }
    }
    range.clone()
}

/// 2 for a condition or a removal, 1 for anything else, as the Java edition's `Finding.prior`: a
/// condition or a removal that goes unnoticed changes what the code decides or does, while
/// arithmetic and the rest are more often noise. Rust's own operators go with their Java family:
/// remove-struct-field with the removals; bitwise with arithmetic; reverse-ordering with the
/// library swaps; unwrap-try with remove-throw; default-parameter with null-parameter; swap-break
/// with remove-switch-arm.
fn prior(operator: &str) -> u8 {
    match operator {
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
        | sites::REMOVE_STRUCT_FIELD => 2,
        _ => 1,
    }
}

/// Whether a function is a binary's `main`, where the process starts: `main` at the root of
/// `src/main.rs` or of a file under `src/bin/`.
fn is_main(f: &Function) -> bool {
    f.path == "main"
        && (f.file.file_name().is_some_and(|name| name == "main.rs")
            || f.file
                .parent()
                .and_then(|parent| parent.file_name())
                .is_some_and(|name| name == "bin"))
}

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

    #[test]
    fn a_display_name_would_be_a_rust_string_literal() {
        use mutastic_core::report::Reporting;
        assert_eq!(
            Rust::display_name_literal("big \"orders\" \u{202e}pay less"),
            "\"big \\\"orders\\\" \\u{202e}pay less\""
        );
    }
}
