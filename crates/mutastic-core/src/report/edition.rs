//! What the reports take from an edition ([`Reporting`]): what only it knows of its operators,
//! its build and its tests, and the words its language needs, where every edition's report says
//! the rest the same way. The Rust edition's are `mutastic`'s `report::Rust`.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::edition::{Edition, Extension};
use crate::project::Project;
use crate::run::{MutantResult, Suggestion};
use crate::sites::{Function, Mutant};
use crate::words::{Advice, Idioms};

/// What an edition gives its reports: the human, agent and `jsonl` formats, `mutation.json` and
/// its page, SARIF and GitHub's annotations.
pub trait Reporting: Edition + Extension + Sized + 'static {
    /// The edition's own version, as its reports name the tool that wrote them: `1.4.0`.
    const VERSION: &'static str;
    /// Where its docs are, ending in `/`: `https://docs.mutastic.io/rust/`.
    const DOCS: &'static str;
    /// Its source files' extension, `rs`: a test file of one is in `mutation.json` with its text.
    const SOURCE_EXTENSION: &'static str;
    /// What a run that found no tests says after the count: what the edition runs, and what to
    /// write.
    const NO_TESTS: &'static str;
    /// What the edition calls the code a mutant's id is made from, as `explain` says it: the Rust
    /// edition's `crate`, the Swift edition's `package`.
    const PACKAGE: &'static str = "crate";
    /// What a card says of a mutant in the shapes only the edition's language has.
    type Idioms: Idioms;
    /// One of the edition's arid rules: what it skips, and how to run it anyway.
    type Arid: AridRule + 'static;

    /// The docs' section for `operator`, when it has one; a rules file's operator has none.
    fn operator_url(operator: &str) -> Option<String>;
    /// What `operator` changes, in a few sentences: from a rules file's own explanation, or the
    /// docs' section; `None` when neither has it.
    fn explanation(operator: &str) -> Option<String>;
    /// The arid rule a skip's `reason` says skipped the mutant, if one of the edition's own did.
    fn arid_rule(reason: &str) -> Option<&'static Self::Arid>;
    /// What a timeout's `reason` says after `ceiling: `, when the tests ran for the most a
    /// mutant's tests may.
    fn at_ceiling(reason: Option<&str>) -> Option<&str>;
    /// The arguments given to the build tool, as a command mutastic offers ends with them: empty,
    /// or ` -- --features x`.
    fn build_args() -> String;
    /// The row of a table the test that caught `result` is, when it's one.
    fn caught_case(project: &Project<Self>, result: &MutantResult) -> Option<Case>;
    /// A test's display name as the edition's language writes it as a string literal, for
    /// ` ("…")` after the test (decision 83): `"big orders \u{202E}pay less"`, often by
    /// [`string_literal`].
    fn display_name_literal(name: &str) -> String;
    /// `run-started`'s `propertyTests`, for a project that uses a property-testing framework.
    fn property_tests(project: &Project<Self>) -> Option<Value>;
    /// Where each test is written, by the name a run shows it by: each file read once, however
    /// many tests it holds.
    fn test_places<'a>(project: &'a Project<Self>) -> Places<'a>;
    /// Where the statement a change at `range` of `text` is in starts and ends: what a card shows
    /// in its `-` and `+` lines.
    fn statement_extent(text: &str, range: &Range<usize>) -> Range<usize>;
    /// 2 for an operator whose mutant changes what the code decides or does when no test notices
    /// it, 1 for the rest, as the Java edition's `Finding.prior` ranks them.
    fn prior(operator: &str) -> u8;
    /// Whether `function` is where a program starts, which no test calls.
    fn is_main(function: &Function<Self>) -> bool;
    /// The project's own name for its code, as a function's path starts with it: `pricing`.
    fn crate_name(project: &Project<Self>) -> &str;
    /// The compiler a run built with, by its name and version.
    fn toolchain(run: &Self::Run) -> (&'static str, &str);
    /// What `run-started` says of a run's build besides the core's fields.
    fn run_fields(run: &Self::Run) -> Map<String, Value>;
    /// What a card says of `mutant`, in function `name`, given the inputs its tests passed and the
    /// function's [`inputs`](Reporting::inputs).
    fn advise(
        mutant: &Mutant,
        name: &str,
        seen: &BTreeMap<String, Vec<i128>>,
        inputs: &[String],
    ) -> Advice {
        crate::words::advise::<Self::Idioms>(mutant, name, seen, inputs)
    }

    /// The names of `function`'s parameters that are its inputs, as a card's fix may name them
    /// (decision 78): each the body neither assigns nor shadows. None by default, and a fix then
    /// says the comparison rather than an input.
    fn inputs(_function: &Function<Self>) -> Vec<String> {
        Vec::new()
    }

    /// The value a suggested call to `function` is at the edge of, when the source names it.
    fn named(
        function: &Function<Self>,
        operands: &[String],
        text: &str,
        values: &[i128],
        built_by: Option<&str>,
    ) -> Option<Named>;
    /// The test to paste for `suggestion`, a call to `function` that `mutant` answers otherwise;
    /// `id` names the mutant when the card has others, and `covered_by`, the tests that reach it,
    /// where it goes, as the Java edition puts it beside the first. `None` when a test can't call
    /// it.
    fn suggested_test(
        function: &Function<Self>,
        mutant: &Mutant,
        suggestion: &Suggestion,
        id: Option<&str>,
        named: Option<&Named>,
        covered_by: &[String],
    ) -> Option<SuggestedTest>;
    /// For a function no test reaches, the assertion to start its first test with.
    fn starting_point(function: &Function<Self>, suggestion: &Suggestion) -> Option<String>;
    /// The call a starting point asserts on.
    fn starting_call(function: &Function<Self>, suggestion: &Suggestion) -> Option<String>;
    /// The names a call to `function` passes its numbers by, when a test can call it.
    fn call_shape(function: &Function<Self>) -> Option<CallShape>;
}

/// Where each test is, by the name a run shows it by, as [`Reporting::test_places`] finds them.
pub type Places<'a> = Box<dyn Fn(&str) -> Option<Place> + 'a>;

/// One of an edition's arid rules, as a report names it.
pub trait AridRule {
    /// `debug-format`.
    fn id(&self) -> &'static str;
    /// What it skips, in a sentence, in the words of the contract.
    fn description(&self) -> &'static str;
    /// Its section in the docs.
    fn url(&self) -> String;
    /// The `mutastic.yaml` text that runs it in the function at `path`.
    fn bring_back(&self, path: &str) -> String;
}

/// One case of a table, as the events' `caughtCase` gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// The test the case is a row of, `rstest_tests::subtracts`: the test's name without its last
    /// segment.
    pub test: String,
    /// Its place among the test's rows, from 1: the number in its name.
    pub index: usize,
    /// The row as written, on one line: `#[case::at_the_edge(100, 10)]`.
    pub name: String,
}

/// `text` as a string literal, in Rust's and Swift's shape: in quotes, a quote and a backslash
/// escaped with a backslash, a line feed, tab, carriage return and NUL as `\n`, `\t`, `\r` and
/// `\0`, and every other character [`untrusted::hidden`](tastic_output::untrusted::hidden) shows
/// as an escape as `unicode` writes its code point. Cut first, as any value of the project's is.
pub fn string_literal(text: &str, unicode: impl Fn(u32) -> String) -> String {
    let mut shown = String::from('"');
    for c in tastic_output::untrusted::cut(text).chars() {
        match c {
            '"' => shown.push_str("\\\""),
            '\\' => shown.push_str("\\\\"),
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            '\r' => shown.push_str("\\r"),
            '\0' => shown.push_str("\\0"),
            c if tastic_output::untrusted::hidden(c) => shown.push_str(&unicode(c as u32)),
            c => shown.push(c),
        }
    }
    shown.push('"');
    shown
}

/// ` ("big orders pay less")`, a test's display name as a line says it after the test, as
/// `E`'s language writes it as a string literal (decision 83); empty for none, or a blank one.
pub fn said_display_name<E: Reporting>(display_name: Option<&str>) -> String {
    display_name
        .filter(|name| !name.trim().is_empty())
        .map(|name| format!(" ({})", E::display_name_literal(name)))
        .unwrap_or_default()
}

impl Case {
    /// ` (case #[case(30, 0, 30)])`, as a line says it after the test, its text shown as text.
    pub fn said(&self) -> String {
        format!(" (case {})", tastic_output::untrusted::value(&self.name))
    }
}

/// Where a test is: its file, relative to the workspace, and the line and column (1-based, the
/// column in characters) of its name, when the file declares it there. A test a macro writes has
/// no declaration to point at: its file is the one its module is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The test's file, relative to the workspace.
    pub file: PathBuf,
    /// The line and column of its name, when the file declares it there.
    pub at: Option<(usize, usize)>,
}

/// A suggested test as code to paste: where it goes, its name and lines, and what it calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestedTest {
    /// `mod rates::tests`, or where a new test module goes when there's none.
    pub place: String,
    /// The module's path, `rates::tests`.
    pub module: String,
    /// The test's name.
    pub name: String,
    /// The test, one line each, unindented.
    pub lines: Vec<String>,
    /// The call the test makes.
    pub call: String,
    /// What the call gives today.
    pub today: String,
    /// What it gives with the mutant in.
    pub mutated: String,
}

/// The value a suggested call is at the edge of, when the source names it, which the test uses
/// and is named after, as the Java edition names it: a `const` the comparison reads, passed its
/// value; or a field the receiver is made with, passed the value the function's argument is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// `FREE_FROM`, or `free_from`.
    pub name: String,
    /// What the test's comment says of it, `FREE_FROM = 100`; empty when nothing.
    pub note: String,
    /// The line the test declares the value in, when it passes it twice: `let free_from = 20;`.
    pub local: Option<String>,
    /// The call's values written otherwise, by index (the receiver's first), `{prefix}` where a
    /// path from the test module goes.
    pub arguments: BTreeMap<usize, String>,
    /// What the name is, and its value where it's known, for a card's evidence: `FREE_FROM
    /// (FREE_FROM = 100)`, `free_from = 50 (Delivery's field, from Delivery::new(50))`.
    pub meaning: String,
}

/// The names a call passes its numbers by: the function's parameters, and its receiver's, which
/// come first in what the probe found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallShape {
    /// The function's parameters' names, in order.
    pub parameters: Vec<String>,
    /// The receiver's type and the names it's made with.
    pub receiver: Option<(String, Vec<String>)>,
}

/// An edition with nothing of its own, for the core's tests: no docs, no rules, no suggestions.
#[cfg(test)]
pub(crate) struct Plain;

#[cfg(test)]
impl Edition for Plain {
    const NAME: &'static str = "plain";
    const ISSUES: &'static str = "https://example.com/issues";
    const TOOLS: &'static [&'static str] = &["mutastic ", "git "];
    const SOURCES: &'static [&'static str] = &[];
    const PATH_SEPARATOR: &'static str = "::";
    const BUILD_STEPS: &'static [&'static str] = &["check", "build"];
}

#[cfg(test)]
impl Extension for Plain {
    type Function = ();
    type Project = ();
    type Run = ();
}

#[cfg(test)]
impl AridRule for () {
    fn id(&self) -> &'static str {
        ""
    }

    fn description(&self) -> &'static str {
        ""
    }

    fn url(&self) -> String {
        String::new()
    }

    fn bring_back(&self, _: &str) -> String {
        String::new()
    }
}

#[cfg(test)]
pub(crate) struct NoIdioms;

#[cfg(test)]
impl Idioms for NoIdioms {
    const WHOLE_NUMBER_SUFFIXES: &'static [&'static str] = &[];

    fn advise(_: &Mutant, _: &str, _: &BTreeMap<String, Vec<i128>>) -> Option<Advice> {
        None
    }

    fn near_unsafe(near: &str) -> String {
        near.to_string()
    }
}

#[cfg(test)]
impl Reporting for Plain {
    const VERSION: &'static str = "0.0.0";
    const DOCS: &'static str = "https://example.com/docs/";
    const SOURCE_EXTENSION: &'static str = "txt";
    const NO_TESTS: &'static str = "write a test.";
    type Idioms = NoIdioms;
    type Arid = ();

    fn operator_url(_: &str) -> Option<String> {
        None
    }

    fn explanation(_: &str) -> Option<String> {
        None
    }

    fn arid_rule(_: &str) -> Option<&'static ()> {
        None
    }

    fn at_ceiling(_: Option<&str>) -> Option<&str> {
        None
    }

    fn build_args() -> String {
        String::new()
    }

    fn caught_case(_: &Project<Self>, _: &MutantResult) -> Option<Case> {
        None
    }

    fn display_name_literal(name: &str) -> String {
        string_literal(name, |code| format!("\\u{{{code:x}}}"))
    }

    fn property_tests(_: &Project<Self>) -> Option<Value> {
        None
    }

    fn test_places<'a>(_: &'a Project<Self>) -> Places<'a> {
        Box::new(|_| None)
    }

    fn statement_extent(_: &str, range: &Range<usize>) -> Range<usize> {
        range.clone()
    }

    fn prior(_: &str) -> u8 {
        1
    }

    fn is_main(_: &Function<Self>) -> bool {
        false
    }

    fn crate_name(project: &Project<Self>) -> &str {
        &project.package
    }

    fn toolchain(_: &()) -> (&'static str, &str) {
        ("compiler", "1.0")
    }

    fn run_fields(_: &()) -> Map<String, Value> {
        Map::new()
    }

    fn named(
        _: &Function<Self>,
        _: &[String],
        _: &str,
        _: &[i128],
        _: Option<&str>,
    ) -> Option<Named> {
        None
    }

    fn suggested_test(
        _: &Function<Self>,
        _: &Mutant,
        _: &Suggestion,
        _: Option<&str>,
        _: Option<&Named>,
        _: &[String],
    ) -> Option<SuggestedTest> {
        None
    }

    fn starting_point(_: &Function<Self>, _: &Suggestion) -> Option<String> {
        None
    }

    fn starting_call(_: &Function<Self>, _: &Suggestion) -> Option<String> {
        None
    }

    fn call_shape(_: &Function<Self>) -> Option<CallShape> {
        None
    }
}
