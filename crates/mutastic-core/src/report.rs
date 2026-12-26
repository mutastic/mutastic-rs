//! The formats: `full` cards for people, `concise` lines for logs, `agent` text for coding agents,
//! and `jsonl`, the `mutastic.events/v1` stream for tools; and the report files (`files`, `sarif`)
//! and GitHub's annotations (`github`). The words are the Java edition's, every edition's the same;
//! what only an edition knows, its operators, its build and its tests, it gives as [`Reporting`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::ops::Range;

use serde_json::{json, Value};

use tastic_output::untrusted::{self, shell_word};

use crate::amounts::duration;
use crate::failure::Failure;
use crate::ignores;
use crate::run::{MutantResult, Report, Suggestion};
use crate::sites::{self, Change, Crate, Mutant};
use crate::status::Status;
use crate::words::Advice;

pub mod audit;
#[cfg(test)]
mod display_names;
mod edition;
pub mod files;
pub mod github;
pub mod next;
mod only_failing;
pub mod operator_page;
pub mod sarif;

#[cfg(test)]
pub(crate) use edition::Plain;
pub use edition::{
    said_display_name, string_literal, AridRule, CallShape, Case, Named, Place, Places, Reporting,
    SuggestedTest,
};

/// The schema the `jsonl` events carry.
pub const SCHEMA: &str = "mutastic.events/v1";
/// The rule an agent works by: tests change, production code doesn't.
pub const RULE: &str =
    "add or change tests only; never change production code to make a mutant go away: tell the person";

/// The same, said to an agent the gate holds, as the Java edition says it: production code changed
/// to pass a test the spec asks for is the task, but code changed so a mutant can't exist hides
/// what the mutant found.
pub const NO_REWRITE: &str =
    "Never change production code to make a mutant go away: tell the person.";
/// What an agent is told to do with a mutant it shouldn't write a test for: propose ignoring it,
/// with the reason.
pub const DECLINE: &str = "if a mutant's case can't happen in practice, or the change is one no caller can see, don't contrive a test: propose ignoring it, for a person to accept, as the kind it is (equivalent, unreachable, telemetry, deprecated or accepted-risk), with the reason in two sentences: the one case where it differs, and why that can't happen";
/// With two or more mutants to write a test for, how an agent takes them: a task list, then one at
/// a time, each proved before the next. The Java edition and the HTML report's Copy as prompt say
/// the same; `verify` is the run's own `mutastic verify` for `<id>`.
pub fn tasks(verify: &str) -> String {
    format!(
        "first make a task list with one item per mutant, grouped by file; then take them one at a time: write its test, run `{verify}`, and mark it done before starting the next"
    )
}

/// The reason a proposal gives, as the Java edition's: the one case where the mutant differs, and
/// why that can't happen, for a person to check in place of a test.
pub const REASON: &str = "Differs only when <case>. That can't happen because <why>.";

/// How a result is shown, as `--format` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Whole cards, for people.
    Full,
    /// Each card's head, without its help, suggested test or commands.
    Brief,
    /// A line for each line with a missed mutant, for logs.
    Concise,
    /// The missed mutants of each file by function, a line each.
    Grouped,
    /// Text for coding agents.
    Agent,
    /// The `mutastic.events/v1` stream, for tools.
    Jsonl,
}

impl Format {
    /// The format `--format` names `name`: `None` for a name it doesn't take.
    pub fn parse(name: &str) -> Option<Format> {
        match name {
            "full" => Some(Format::Full),
            "brief" => Some(Format::Brief),
            "concise" => Some(Format::Concise),
            "grouped" => Some(Format::Grouped),
            "agent" => Some(Format::Agent),
            "jsonl" => Some(Format::Jsonl),
            _ => None,
        }
    }

    /// The name `--format` takes for it: `jsonl`.
    pub fn name(self) -> &'static str {
        match self {
            Format::Full => "full",
            Format::Brief => "brief",
            Format::Concise => "concise",
            Format::Grouped => "grouped",
            Format::Agent => "agent",
            Format::Jsonl => "jsonl",
        }
    }
}

/// ANSI colour, only where it's wanted: the Java edition's colours, code for code. Every colour has
/// a glyph or a word beside it, so the output reads the same without it. With it, whether file
/// locations are links a terminal can open, and the words a person reads for a mutant's fate.
#[derive(Clone, Copy, Debug, Default)]
pub struct Style {
    /// Whether colour is on.
    pub color: bool,
    /// Whether file locations are links a terminal can open.
    pub links: bool,
    /// The words a person reads for a mutant's fate.
    pub words: Vocabulary,
    /// How a label such as `MISSED` is drawn in colour.
    pub labels: Labels,
    /// `--each-mutant`: a card for every missed mutant, not one for the mutants of each line.
    pub each_mutant: bool,
}

/// How a label such as `MISSED` is drawn in colour (`MUTASTIC_PILLS`), as the Java edition draws
/// it: the output kit's.
pub use tastic_output::paint::Labels;

/// The words people read for a mutant's fate, as the Java edition has them. `plain` (caught, missed)
/// is the default, because "your tests missed this" needs no metaphor explained; `classic` (killed,
/// survived) is the literature's. Machine formats always use the standard statuses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vocabulary {
    /// Caught and missed: the default.
    #[default]
    Plain,
    /// Killed and survived.
    Classic,
}

impl Vocabulary {
    /// The vocabulary `--vocabulary` names `name`: `None` for a name it doesn't take.
    pub fn parse(name: &str) -> Option<Vocabulary> {
        match name {
            "plain" => Some(Vocabulary::Plain),
            "classic" => Some(Vocabulary::Classic),
            _ => None,
        }
    }

    /// `caught`, or `killed`.
    pub fn detected(self) -> &'static str {
        match self {
            Vocabulary::Plain => "caught",
            Vocabulary::Classic => "killed",
        }
    }

    /// `missed`, or `survived`.
    pub fn undetected(self) -> &'static str {
        match self {
            Vocabulary::Plain => "missed",
            Vocabulary::Classic => "survived",
        }
    }

    /// The heading over the missed mutants: `Missed`, or `Survivors`.
    pub fn heading(self) -> &'static str {
        match self {
            Vocabulary::Plain => "Missed",
            Vocabulary::Classic => "Survivors",
        }
    }

    /// `with misses`, or `with survivors`, of files.
    pub fn with_misses(self) -> &'static str {
        match self {
            Vocabulary::Plain => "with misses",
            Vocabulary::Classic => "with survivors",
        }
    }

    /// `Every mutant was caught.`, or `Every mutant was killed.`
    pub fn all_detected(self) -> &'static str {
        match self {
            Vocabulary::Plain => "Every mutant was caught.",
            Vocabulary::Classic => "Every mutant was killed.",
        }
    }

    /// `not covered`, or `no coverage`.
    pub fn not_covered(self) -> &'static str {
        match self {
            Vocabulary::Plain => "not covered",
            Vocabulary::Classic => "no coverage",
        }
    }
}

/// `file`'s `file://` URI, as the Java edition writes it: whole, with what a URI can't hold
/// percent-encoded, so a space or a `#` in a directory's name doesn't end the link early.
pub fn file_uri(file: &std::path::Path) -> String {
    let path = crate::project::slashed(file).replace('\\', "/");
    let path = if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    };
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// `text` with all but letters, digits and `-._~` percent-encoded: a file's name in a relative URL.
fn encoded(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `text` with each id in `ids` linked to its page in `pages`, which opens the HTML report on it.
/// A link already there is left as it is, its address and all.
fn link_ids(text: &str, pages: &std::path::Path, ids: &BTreeSet<&str>, style: Style) -> String {
    const OPEN: &str = "\x1b]8;;";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        // A link's opening or closing sequence, `ESC ] 8 ; ; address ESC \`, goes through whole.
        let (plain, escape) = match rest.find(OPEN) {
            Some(at) => {
                let end = rest[at..]
                    .find("\x1b\\")
                    .map_or(rest.len(), |close| at + close + 2);
                (&rest[..at], &rest[at..end])
            }
            None => (rest, ""),
        };
        out.push_str(&link_ids_in(plain, pages, ids, style));
        out.push_str(escape);
        rest = &rest[plain.len() + escape.len()..];
    }
    out
}

/// `m` and 8 hex digits, a word of its own, linked when it's one of `ids`.
fn link_ids_in(text: &str, pages: &std::path::Path, ids: &BTreeSet<&str>, style: Style) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    let mut at = 0;
    while at + 9 <= bytes.len() {
        let word = at == 0 || !bytes[at - 1].is_ascii_alphanumeric();
        let ends = bytes
            .get(at + 9)
            .is_none_or(|next| !next.is_ascii_alphanumeric());
        let id = &text.get(at..at + 9).unwrap_or_default();
        if word
            && ends
            && bytes[at] == b'm'
            && id
                .bytes()
                .skip(1)
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && ids.contains(id)
        {
            out.push_str(&text[from..at]);
            out.push_str(&style.link(&pages.join(format!("{id}.html")), id));
            at += 9;
            from = at;
        } else {
            at += 1;
        }
    }
    out.push_str(&text[from..]);
    out
}

/// Label backgrounds.
use tastic_output::paint::{self, CYAN_LABEL as CYAN, GREEN_LABEL as GREEN, RED_LABEL as RED};

impl Style {
    /// `text` linking to `file`, when links are on, as the Java edition writes them: the line
    /// number stays in the text, as whether terminals honour one in a `file:` URI varies.
    fn link(self, file: &std::path::Path, text: &str) -> String {
        self.link_url(&file_uri(file), text)
    }

    /// `text` linking to `url`, when links are on.
    fn link_url(self, url: &str, text: &str) -> String {
        tastic_output::paint::link(self.links, url, text)
    }

    fn paint(self, code: &str, text: &str) -> String {
        tastic_output::paint::paint(self.color, code, text)
    }
    fn red(self, text: &str) -> String {
        self.paint(paint::RED, text)
    }
    fn green(self, text: &str) -> String {
        self.paint(paint::GREEN, text)
    }
    fn amber(self, text: &str) -> String {
        self.paint(paint::AMBER, text)
    }
    fn blue(self, text: &str) -> String {
        self.paint(paint::BLUE, text)
    }
    fn dim(self, text: &str) -> String {
        self.paint(paint::DIM, text)
    }
    fn bold(self, text: &str) -> String {
        self.paint(paint::BOLD, text)
    }
    /// A label, `MISSED` on red: black bold text on a block of colour, `[MISSED]` without colour.
    /// With rounded ends the ends are drawn in the label's colour; with none, the words are.
    fn label(self, text: &str, background: &str) -> String {
        tastic_output::paint::label(self.color, self.labels, text, background)
    }
    /// Backticks mark code in the words; at a terminal code is bold instead.
    fn code(self, text: &str) -> String {
        text.split('`')
            .enumerate()
            .map(|(index, part)| {
                if index % 2 == 1 {
                    self.bold(part)
                } else {
                    part.to_string()
                }
            })
            .collect()
    }
}

/// One entry: a line's missed mutants, written about the first.
struct Entry<'a> {
    main: &'a MutantResult,
    also: Vec<&'a MutantResult>,
}

/// What the formats read of a run: its mutants, its package and its results.
struct View<'a, E: Reporting> {
    found: &'a Crate<E>,
    project: &'a crate::project::Project<E>,
    results: &'a [MutantResult],
    /// Whether what it gives of the project's text is shown: [`untrusted::value`]d, for a person's
    /// or an agent's reading. Events and report files keep it as it is.
    shown: bool,
    /// `--each-mutant`: every missed mutant is an entry of its own, and code no test reaches is
    /// counted by line, not by function.
    each: bool,
    /// The tests the run named likely flaky: a mutant only they reached says so.
    likely_flaky: &'a [crate::run::LikelyFlaky],
}

impl<'a, E: Reporting> View<'a, E> {
    /// ` ("big orders pay less")`, the name the code of the test that caught `result` gives it
    /// to be shown by, when it gives one (decision 83); then ` (case #[case(30, 0, 30)])`, the row
    /// the test is, when it's one; then `` with `xs = [0, 0]` ``, the input it failed on, when it's
    /// a property that names one.
    fn catch_said(&self, result: &MutantResult) -> String {
        let case = E::caught_case(self.project, result)
            .map(|case| case.said())
            .unwrap_or_default();
        said_display_name::<E>(result.killed_by_display_name.as_deref())
            + &case
            + &said_input(result.killed_input.as_deref())
    }

    fn of(report: &'a Report<E>, shown: bool) -> View<'a, E> {
        View {
            found: &report.found,
            project: &report.project,
            results: &report.results,
            shown,
            each: false,
            likely_flaky: &report.likely_flaky,
        }
    }

    /// The same view, with an entry for every missed mutant or one for each line's.
    fn one_to_a_mutant(self, each: bool) -> View<'a, E> {
        View { each, ..self }
    }

    fn mutant(&self, result: &MutantResult) -> &'a Mutant {
        &self.found.mutants[result.mutant]
    }

    fn advice(&self, result: &MutantResult) -> Advice {
        let mutant = self.mutant(result);
        let function = &self.found.functions[mutant.function];
        let name = &function.name;
        let mut advice = E::advise(mutant, name, &result.inputs, &E::inputs(function));
        if let Some(named) = self.named(result).filter(|named| !named.meaning.is_empty()) {
            named_notes(&mut advice.notes, &named, result);
        }
        if let Some(unpassed) = self.beyond_callers(result) {
            advice.notes.push(format!(
                "no caller of `{name}()` passed {unpassed}, which a test of it alone would need"
            ));
            advice.help = format!(
                "if a caller can pass {unpassed}, test that caller with it; if none can, the mutant \
                 can't happen: propose ignoring it as unreachable"
            );
        }
        if self.shown {
            // Its words quote the code (an operand, a name), so they're escaped as the code is.
            for text in [
                &mut advice.change,
                &mut advice.caret,
                &mut advice.headline,
                &mut advice.help,
            ]
            .into_iter()
            .chain(advice.notes.iter_mut())
            {
                *text = untrusted::escape(text);
            }
        }
        advice
    }

    /// The arguments of the suggested call no covering test gave, `days_late = -1`, when the
    /// function is the crate's own: only its callers give it inputs, and a test of it alone on one
    /// they never pass may test what can't happen. None for a function anyone can call, or a call
    /// the callers made.
    fn beyond_callers(&self, result: &MutantResult) -> Option<String> {
        let suggestion = result.suggestion.as_ref()?;
        let function = &self.found.functions[self.mutant(result).function];
        if function.public {
            return None;
        }
        let arguments = &suggestion.values[suggestion
            .values
            .len()
            .checked_sub(function.numbers.len())?..];
        let unpassed: Vec<String> = function
            .numbers
            .iter()
            .zip(arguments)
            .filter(|((name, _), value)| {
                !result
                    .inputs
                    .get(name)
                    .is_some_and(|seen| seen.contains(value))
            })
            .map(|((name, _), value)| format!("`{name} = {value}`"))
            .collect();
        (!unpassed.is_empty()).then(|| unpassed.join(" and "))
    }

    /// The value the suggested call is at, when the source names it.
    fn named(&self, result: &MutantResult) -> Option<Named> {
        let suggestion = result.suggestion.as_ref()?;
        let mutant = self.mutant(result);
        E::named(
            &self.found.functions[mutant.function],
            &mutant.operands,
            self.text(mutant),
            &suggestion.values,
            suggestion.built_by.as_deref(),
        )
    }

    fn text(&self, mutant: &Mutant) -> &'a str {
        self.found
            .files
            .iter()
            .find(|file| file.path == mutant.file)
            .map(|file| file.text.as_str())
            .unwrap_or_default()
    }

    fn file(&self, mutant: &Mutant) -> String {
        let file = mutant.file.display().to_string();
        if self.shown {
            untrusted::value(&file)
        } else {
            file
        }
    }

    /// A test's name, or another value of the project's, as this view gives it.
    fn value(&self, text: &str) -> String {
        if self.shown {
            untrusted::value(text)
        } else {
            text.to_string()
        }
    }

    fn id(&self, result: &MutantResult) -> &'a str {
        &self.mutant(result).id
    }

    /// Each of an entry's mutants in order, with its test: none when there's no suggestion, or
    /// when an earlier mutant's test is the same call, since pasting it twice wouldn't compile. On
    /// a card with others, each test's comment names the mutant it was found for.
    fn each_mutant<'e>(&self, entry: &Entry<'e>) -> Vec<(&'e MutantResult, Option<SuggestedTest>)> {
        let shared = !entry.also.is_empty();
        let mut names: Vec<String> = Vec::new();
        let mut each = Vec::new();
        for result in std::iter::once(entry.main).chain(entry.also.iter().copied()) {
            let test = self
                .suggested_test(result, shared)
                .filter(|test| !names.contains(&test.call));
            if let Some(test) = &test {
                names.push(test.call.clone());
            }
            each.push((result, test));
        }
        each
    }

    /// For a mutant no test reaches, the assertion to start its function's first test with, when
    /// the probe found one. Only for a function code outside the crate can call: the crate's own
    /// is given its inputs by its callers, and a test of it alone may test what can't happen.
    fn starting_point(&self, result: &MutantResult) -> Option<String> {
        let suggestion = result.suggestion.as_ref()?;
        let function = &self.found.functions[self.mutant(result).function];
        let point = E::starting_point(function, suggestion)?;
        (result.status == Status::NoCoverage && function.public).then(|| self.value(&point))
    }

    /// An assertion to start with for each call that reaches code no test does, in the order
    /// found, at most `limit`, as the Java edition lists them.
    fn starting_points(&self, limit: usize) -> Vec<String> {
        let mut points: Vec<String> = Vec::new();
        for point in self
            .results
            .iter()
            .filter_map(|result| self.starting_point(result))
        {
            if points.len() < limit && !points.contains(&point) {
                points.push(point);
            }
        }
        points
    }

    fn suggested_test(&self, result: &MutantResult, named: bool) -> Option<SuggestedTest> {
        if self.beyond_callers(result).is_some() {
            return None;
        }
        let suggestion = result.suggestion.as_ref()?;
        let mutant = self.mutant(result);
        let at = self.named(result);
        let test = E::suggested_test(
            &self.found.functions[mutant.function],
            mutant,
            suggestion,
            named.then_some(mutant.id.as_str()),
            at.as_ref(),
            &result.covered_by,
        )?;
        Some(if self.shown {
            SuggestedTest {
                place: untrusted::value(&test.place),
                lines: test
                    .lines
                    .iter()
                    .map(|line| untrusted::value(line))
                    .collect(),
                ..test
            }
        } else {
            test
        })
    }

    /// The missed mutants, a line's together, the line's most telling first.
    fn entries(&self) -> Vec<Entry<'a>> {
        self.entries_where(|_| true)
    }

    /// The missed mutants `kept` keeps, a line's together, the line's most telling first; with
    /// `--each-mutant`, each on its own, a line's in the order found.
    fn entries_where(&self, kept: impl Fn(&MutantResult) -> bool) -> Vec<Entry<'a>> {
        let mut by_line: BTreeMap<(String, usize), Vec<&'a MutantResult>> = BTreeMap::new();
        for result in self.results {
            if result.status == Status::Survived && kept(result) {
                let mutant = self.mutant(result);
                by_line
                    .entry((self.file(mutant), mutant.line))
                    .or_default()
                    .push(result);
            }
        }
        if self.each {
            return by_line
                .into_values()
                .flatten()
                .map(|main| Entry {
                    main,
                    also: Vec::new(),
                })
                .collect();
        }
        by_line
            .into_values()
            .map(|mut results| {
                // The lead, whose card it is: a boundary, whose edge is the most exact thing to
                // test, then the order found, as the Java edition's `Finding` leads.
                results.sort_by_key(|r| (self.mutant(r).operator != sites::BOUNDARY, r.mutant));
                let main = results.remove(0);
                Entry {
                    main,
                    also: results,
                }
            })
            .collect()
    }

    /// The lines of the statement the mutant changes, as written and as the mutant has them (none
    /// when it takes the statement out), without the indent they share and cut short around the
    /// change: what every card shows in its `-` and `+` lines.
    fn changed_lines(&self, mutant: &Mutant) -> Shown {
        let text = self.text(mutant);
        let (range, with) = mutant.claim();
        let extent = E::statement_extent(text, &range);
        let starts = sites::line_starts(text);
        let first = starts[sites::line_of(&starts, extent.start.min(range.start)) - 1];
        let end = extent.end.max(range.end);
        let last = text[end..].find('\n').map_or(text.len(), |at| end + at);
        let before: Vec<&str> = text[first..last].lines().collect();
        let mut changed = format!(
            "{}{with}{}",
            &text[first..range.start],
            &text[range.end..last]
        );
        if matches!(mutant.change, Change::Always { .. }) {
            changed = simplified(&changed);
        }
        let after: Vec<&str> = changed
            .lines()
            .enumerate()
            .filter(|(at, line)| {
                !line.trim().is_empty() || before.get(*at).is_some_and(|was| was.trim().is_empty())
            })
            .map(|(_, line)| line)
            .collect();
        Shown::new(&before, &after)
    }

    fn command(&self, verb: &str, ids: &str) -> String {
        mutant_command::<E>(verb, ids, &self.project.given)
    }

    /// Where an entry stands in the order a run ranks its misses.
    fn standing(&self, entry: &Entry) -> Standing {
        let mutant = self.mutant(entry.main);
        Standing {
            prior: std::iter::once(entry.main)
                .chain(entry.also.iter().copied())
                .map(|r| E::prior(self.mutant(r).operator))
                .max()
                .unwrap_or(1),
            covering: entry.main.covered_by.len(),
            file: self.file(mutant),
            line: mutant.line,
        }
    }
}

/// The commands offered with each missed mutant, by the verb [`mutant_command`] takes: what proves
/// a fix, what explains it, what ignores it or proposes ignoring it, and what runs it again.
pub const MUTANT_COMMANDS: &[&str] = &["verify", "explain", "ignore", "propose", "run"];

/// The command for `ids` (split by commas) in the package at `dir`, by one of
/// [`MUTANT_COMMANDS`]: `mutastic verify mb2f8ae57 fixtures/pricing`. Every command the output
/// offers for a mutant is written here, so a test can check each one parses. It's made of
/// mutastic's own words, ids (`m` and 8 hex digits: anything else is `<id>`, to fill in) and the
/// directory, quoted for a shell: never of text from the project or a report file.
pub fn mutant_command<E: Reporting>(verb: &str, ids: &str, dir: &str) -> String {
    let ids = ids
        .split(',')
        .map(|id| if untrusted::is_id(id) { id } else { "<id>" })
        .collect::<Vec<_>>()
        .join(",");
    let dir = format!("{}{}", shell_word(dir), E::build_args());
    match verb {
        "verify" => format!("mutastic verify {ids} {dir}"),
        "explain" => format!("mutastic explain {ids} {dir}"),
        "ignore" | "propose" => {
            let how = if verb == "propose" {
                format!(" --propose --as=<equivalent|unreachable|…> --reason=\"{REASON}\"")
            } else {
                " --reason=\"<why>\"".to_string()
            };
            match ids.split_once(',') {
                // One decision each: a card with several mutants names them all.
                Some(_) => format!(
                    "mutastic ignore <id>{how} {dir} for each of {}",
                    ids.replace(',', ", ")
                ),
                None => format!("mutastic ignore {ids}{how} {dir}"),
            }
        }
        _ => format!("mutastic run --only={ids} {dir}"),
    }
}

/// `mutastic next fixtures/pricing`: what `next` offers to run again, for the next item.
pub fn next_command<E: Reporting>(dir: &str) -> String {
    format!("mutastic next {}{}", shell_word(dir), E::build_args())
}

/// Where an entry stands in the order a run ranks its misses, as the Java edition's `Finding.ranked`
/// orders them and `mutastic next` queues them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    /// 2 for a condition or a removal, 1 for anything else: the best of the line's mutants.
    pub prior: u8,
    /// How many tests run the line: many run it and none checks it.
    pub covering: usize,
    /// Where it is in the code: its file and line.
    pub file: String,
    /// Where it is in the code: its line.
    pub line: usize,
}

impl Standing {
    /// The order: a condition or a removal first, then the line more tests run, then where it is
    /// in the code. Where there's a baseline, `next` puts the lines with a new miss before all of
    /// these (`new_first`).
    pub fn order(&self, other: &Standing) -> std::cmp::Ordering {
        other
            .prior
            .cmp(&self.prior)
            .then(other.covering.cmp(&self.covering))
            .then_with(|| (&self.file, self.line).cmp(&(&other.file, other.line)))
    }
}

/// What the name a card's call is at is, beside the inputs seen, as the Java edition says it:
/// `inputs seen: total = 20, 80, with free_from = 50 (Delivery's field, from Delivery::new(50))`
/// and `none has total == free_from` when the receiver is made as a covering test makes it, or
/// `the edge is FREE_FROM (FREE_FROM = 100)`.
fn named_notes(notes: &mut Vec<String>, named: &Named, result: &MutantResult) {
    let built = result
        .suggestion
        .as_ref()
        .is_some_and(|found| found.built_by.is_some());
    let seen = notes
        .iter()
        .position(|note| note.starts_with("inputs seen: "));
    match (built, seen) {
        (true, Some(at)) => {
            notes[at] = format!("{}, with {}", notes[at], named.meaning);
            let parameter = named.note.split(" == ").next().unwrap_or_default();
            let value = named
                .meaning
                .split(" = ")
                .nth(1)
                .and_then(|rest| rest.split(' ').next())
                .and_then(|value| value.parse::<i128>().ok());
            let inputs = result.inputs.get(parameter);
            if let (Some(value), Some(inputs)) = (value, inputs) {
                if !inputs.is_empty() && !inputs.contains(&value) {
                    notes.push(format!("none has {}", named.note));
                }
            }
        }
        _ => notes.push(format!("the edge is {}", named.meaning)),
    }
}

/// `entries` with those holding a new miss first, then those the baseline already has, each in the
/// order they were in: as the Java edition's `next` queues them, and `--fail-on-new` lists them.
fn new_first<'a, E: Reporting>(
    view: &View<'a, E>,
    entries: Vec<Entry<'a>>,
    baseline: &BTreeSet<String>,
) -> Vec<Entry<'a>> {
    let (legacy, new): (Vec<Entry<'a>>, Vec<Entry<'a>>) = entries
        .into_iter()
        .partition(|entry| is_legacy(view, entry, baseline));
    new.into_iter().chain(legacy).collect()
}

/// An entry the baseline knew of: every mutant on it was there already.
fn is_legacy<E: Reporting>(view: &View<E>, entry: &Entry, baseline: &BTreeSet<String>) -> bool {
    std::iter::once(entry.main)
        .chain(entry.also.iter().copied())
        .all(|result| baseline.contains(view.id(result)))
}

/// `entries`, those most worth a test first, as the Java edition's `Finding.ranked`: by the best
/// prior among an entry's mutants, then the one more tests reach (many tests run it and none checks
/// it), then where it is in the code ([`Standing::order`]).
fn ranked<'a, E: Reporting>(view: &View<'a, E>, entries: Vec<Entry<'a>>) -> Vec<Entry<'a>> {
    let mut standings: Vec<(Standing, Entry<'a>)> = entries
        .into_iter()
        .map(|entry| (view.standing(&entry), entry))
        .collect();
    standings.sort_by(|(a, _), (b, _)| a.order(b));
    standings.into_iter().map(|(_, entry)| entry).collect()
}

fn covered_by(result: &MutantResult) -> String {
    let count = result.covered_by.len();
    let covered = if count == 1 {
        format!(
            "covered by {} (its 1 covering test still passes)",
            untrusted::value(&result.covered_by[0])
        )
    } else {
        format!(
            "covered by {} (all {count} covering tests still pass)",
            covering(&result.covered_by)
        )
    };
    match &result.unconfirmed {
        Some(test) => format!("{covered}; {}", failed_once(test)),
        None => covered,
    }
}

/// The covering tests a card names: the first [`COVERING_SHOWN`], and how many more there are, as
/// the Java edition names them.
fn covering(tests: &[String]) -> String {
    let shown = names(&tests[..tests.len().min(COVERING_SHOWN)]);
    match tests.len().checked_sub(COVERING_SHOWN) {
        Some(more) if more > 0 => format!("{shown} and {more} more"),
        _ => shown,
    }
}

/// How many covering tests a card names before saying how many more there are.
const COVERING_SHOWN: usize = 3;

/// What a mutant's card says of the test whose catch of it didn't repeat (`--confirm-catches`), as
/// the Java edition says it.
fn failed_once(test: &str) -> String {
    format!("{} failed once, then passed: flaky", untrusted::value(test))
}

/// `catch of m1a2b3c4d` or `catches of m1a2b3c4d, m5e6f7a8b`.
fn catches_of(mutants: &[String]) -> String {
    format!(
        "{} of {}",
        if mutants.len() == 1 {
            "catch"
        } else {
            "catches"
        },
        names(mutants)
    )
}

/// What a mutant's card says of the test whose catch of it was false, as the Java edition says it.
fn false_catch(test: &str) -> String {
    format!(
        "{} failed against it, but fails on its own with no mutant in too: that catch doesn't count",
        untrusted::value(test)
    )
}

/// What's said of a not-covered mutant that only tests the run named likely flaky reached, in
/// place of "no test reaches it", as the Java edition says it: `only tests::lucky reached it, and
/// it's likely flaky: its catch didn't count`, or `…: it was left out` when it hadn't caught it;
/// for several, `only a and b reached it, and they're likely flaky: their catches didn't count`
/// (`…: they were left out`). Which tests reached it is each named test whose `rerun` has it; one
/// had caught it when the mutant is among its changed mutants, or names it as `flakyCatchBy` or
/// `falseCatchBy`. One that only tests failing on their own reached says so, and names them
/// (decision 80): `a::b fails even without the mutant, so nothing could catch the change`.
pub fn only_flaky(
    likely_flaky: &[crate::run::LikelyFlaky],
    id: &str,
    result: &MutantResult,
) -> Option<String> {
    if result.status != Status::NoCoverage {
        return None;
    }
    if let Some(said) = only_failing::said(result) {
        return Some(said);
    }
    let reached: Vec<&crate::run::LikelyFlaky> = likely_flaky
        .iter()
        .filter(|named| named.rerun.contains(id))
        .collect();
    if reached.is_empty() {
        return None;
    }
    let caught = reached.iter().any(|named| {
        named.mutants().contains(id)
            || result.flaky_catch_by.as_deref() == Some(named.test.as_str())
            || result.false_catch_by.as_deref() == Some(named.test.as_str())
    });
    let names: Vec<String> = reached
        .iter()
        .map(|named| untrusted::value(&named.test))
        .collect();
    let why = match (reached.len() == 1, caught) {
        (true, true) => "it's likely flaky: its catch didn't count",
        (true, false) => "it's likely flaky: it was left out",
        (false, true) => "they're likely flaky: their catches didn't count",
        (false, false) => "they're likely flaky: they were left out",
    };
    Some(format!(
        "only {} reached it, and {why}",
        names.join(" and ")
    ))
}

impl<E: Reporting> View<'_, E> {
    /// [`only_flaky`], for one of the view's results.
    fn only_flaky(&self, result: &MutantResult) -> Option<String> {
        only_flaky(self.likely_flaky, &self.mutant(result).id, result)
    }
}

/// What a mutant's card says of the likely flaky test whose catch of it didn't count, as the Java
/// edition says it.
fn flaky_catch(test: &str) -> String {
    format!(
        "{} failed against it, but it's likely flaky: that catch doesn't count",
        untrusted::value(test)
    )
}

/// `None of its catches count: 3 mutants it reached ran again without it, and the next runs
/// confirm each catch it makes 3 times.`, as the Java edition says it (decision 27).
fn none_count(named: &crate::run::LikelyFlaky) -> String {
    format!(
        "None of its catches count: {} it reached ran again without it, and the next runs confirm \
         each catch it makes {} times.",
        crate::amounts::count(named.rerun.len(), "mutant"),
        crate::watch::CONFIRMATIONS
    )
}

/// `tests::b fails after tests::a when run without the full suite, with no mutant in; 1 mutant it
/// failed against that way was judged on the full suite instead, and its other catches count`:
/// what's said of a test named order-dependent (decision 39), as every edition says it. Up to 3 of
/// the tests before it are named, then how many more.
pub fn order_dependent_line(named: &crate::run::OrderDependent) -> String {
    let shown: Vec<String> = named
        .after
        .iter()
        .take(3)
        .map(|test| untrusted::value(test).to_string())
        .collect();
    let more = named.after.len().saturating_sub(shown.len());
    let after = match (shown.split_last(), more) {
        (None, _) => String::new(),
        (Some((last, [])), 0) => format!("after {last} "),
        (Some((last, rest)), 0) => format!("after {} and {last} ", rest.join(", ")),
        (Some(_), more) => format!("after {} and {more} more ", shown.join(", ")),
    };
    let judged = if named.mutants.len() == 1 {
        "1 mutant it failed against that way was".to_string()
    } else {
        format!(
            "{} mutants it failed against that way were",
            named.mutants.len()
        )
    };
    format!(
        "{} fails {after}when run without the full suite, with no mutant in; {judged} judged on \
         the full suite instead, and its other catches count",
        untrusted::value(&named.test)
    )
}

/// `outbox::sends failed on its own after the mutants (with assertion) and passed in a clean copy
/// of the working directory, without outbox.txt: what earlier runs left there made it fail; its
/// catches don't count, as it may have failed for them with a mutant in too, and the 2 mutants it
/// reached ran again without it`: what's said of a test that failed only for the files earlier
/// runs left (decision 79), as every edition says it. Up to two files are named, then how many
/// more.
pub fn left_files_line(named: &crate::run::LeftFiles) -> String {
    let files: Vec<String> = named
        .files
        .iter()
        .map(|file| untrusted::value(file).to_string())
        .collect();
    let with = if named.failure.is_empty() {
        String::new()
    } else {
        format!(" (with {})", untrusted::value(&named.failure))
    };
    let without = if files.is_empty() {
        "what they left".to_string()
    } else {
        crate::working_files::named(&files)
    };
    let rerun = if named.rerun.len() == 1 {
        "the 1 mutant it reached ran again without it".to_string()
    } else {
        format!(
            "the {} mutants it reached ran again without it",
            named.rerun.len()
        )
    };
    format!(
        "{} failed on its own after the mutants{with} and passed in a clean copy of the working \
         directory, without {without}: what earlier runs left there made it fail; its catches \
         don't count, as it may have failed for them with a mutant in too, and {rerun}",
        untrusted::value(&named.test)
    )
}

/// The tests that failed only for the files earlier runs left, as `run-finished` and mutation.json
/// give them (decision 79).
pub fn left_files_json(named: &[crate::run::LeftFiles]) -> Value {
    json!(named
        .iter()
        .map(|named| json!({
            "test": named.test,
            "files": named.files,
            "failure": named.failure,
            "rerun": named.rerun,
        }))
        .collect::<Vec<_>>())
}

/// `tests::totals, likely flaky in an earlier run: each catch it made had to repeat 3 times; 1 of
/// 3 runs held`, and `…, so it's no longer watched` once it has held enough.
fn watched_line(watched: &crate::watch::Watched) -> String {
    format!(
        "{}, likely flaky in an earlier run: each catch it made had to repeat {} times; {} of {} \
         runs held{}",
        untrusted::value(&watched.test),
        crate::watch::CONFIRMATIONS,
        watched.held,
        crate::watch::NEEDED,
        if watched.released {
            ", so it's no longer watched"
        } else {
            ""
        }
    )
}

/// A line for each test that caught mutants and fails on its own, saying what to do: for `verify`
/// and the gate, as for a run.
pub fn failing_alone<E: Reporting>(report: &Report<E>) -> String {
    report
        .failing_alone()
        .into_iter()
        .map(failing_alone_line)
        .collect()
}

/// A test that caught mutants, then failed on its own with no mutant in, run again after them: it
/// passed among the others, so it counts on what something else sets up or leaves behind. The Java
/// edition's words. Never the way past it, leaving it out: that's the person's call, so the agent
/// tells them, or proposes it.
fn failing_alone_line(flaky: &crate::run::Flaky) -> String {
    format!(
        "flaky: {} passes among the others but fails on its own, with no mutant in (run again after the mutants, it failed): it counts on something another test or the run sets up or leaves behind. It's left out, so its catches don't count: the mutants it reached ran again without it, and the run can't pass until it passes on its own. Make it set up what it needs and clean up what it leaves. If it can't be made to pass on its own now, don't leave it out yourself: tell the person, or propose leaving it out under `exclude-tests:` in mutastic.yaml with its reason, for them to decide. Never remove, disable or loosen it to get a run through\n",
        untrusted::value(&flaky.test)
    )
}

/// Tests' names, or other values of the project's, as they're shown: each [`untrusted::value`]d,
/// with commas between.
fn names(names: &[String]) -> String {
    names
        .iter()
        .map(|name| untrusted::value(name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn percent(score: Option<f64>) -> String {
    score.map_or("none".into(), |s| format!("{s:.1}%"))
}

/// The `run-failed` event for `failure`, whose message mutastic prints after `mutastic: `, which
/// ended a command run on `directory`, as typed, with `exit` as its status.
pub fn run_failed<E: Reporting>(failure: &Failure, directory: &str, exit: u8) -> Value {
    let message = failure.message.as_str();
    // Windows canonicalizes to a verbatim path, `\\?\C:\…`, which no one types.
    let path = std::fs::canonicalize(directory).ok().map(|path| {
        let shown = crate::project::slashed(&path);
        shown
            .strip_prefix("//?/")
            .map_or_else(|| shown.clone(), str::to_string)
    });
    let help: Vec<Value> = crate::failure::help_among(message, E::TOOLS)
        .into_iter()
        .map(|command| {
            json!({
                "applicability": crate::failure::applicability(&command, message),
                "command": command,
            })
        })
        .collect();
    tastic_output::envelope::event(
        SCHEMA,
        E::NAME,
        "run-failed",
        json!({
            "code": failure.code.name(),
            "message": message.lines().next().unwrap_or_default(),
            "where": {"directory": directory, "path": path},
            "help": help,
            "exitCode": exit,
            "rendered": format!("mutastic: {message}\n"),
        }),
    )
}

/// The whole result in `format`.
pub fn render<E: Reporting>(report: &Report<E>, format: Format, style: Style) -> String {
    match format {
        Format::Full | Format::Brief | Format::Concise | Format::Grouped => {
            human(report, style, format)
        }
        Format::Agent => crate::hints::placed(&agent(report, style), &report.hints),
        Format::Jsonl => jsonl(report),
    }
}

/// `discount()`: a function as the cards name it.
fn method<E: Reporting>(found: &Crate<E>, mutant: &Mutant) -> String {
    format!(
        "{}()",
        untrusted::value(&found.functions[mutant.function].name)
    )
}

/// `Pricing::discount()`, or `discount()` for a free function: a function by its path in its
/// module, `impl` or `trait` included.
fn qualified<E: Reporting>(found: &Crate<E>, mutant: &Mutant) -> String {
    let function = &found.functions[mutant.function];
    let path = function
        .path
        .strip_prefix(&function.module)
        .and_then(|path| path.strip_prefix(E::PATH_SEPARATOR))
        .unwrap_or(&function.path);
    format!("{path}()")
}

/// A running mutant, for a worker's line: `src/lib.rs:26 discount() >= becomes >`, its change in
/// the words a miss line uses.
pub fn running<E: Reporting>(found: &Crate<E>, mutant: &Mutant, style: Style) -> String {
    let name = &found.functions[mutant.function].name;
    format!(
        "{}:{} {} {}",
        untrusted::value(&mutant.file.display().to_string()),
        mutant.line,
        style.bold(&method(found, mutant)),
        style.code(&untrusted::escape(
            &E::advise(mutant, name, &BTreeMap::new(), &[]).change
        ))
    )
}

/// One file's line, as its last mutant finishes: `✓` and its count when nothing was missed, `❯`
/// with each miss under it and each line no test reaches otherwise.
pub fn file_finished<E: Reporting>(
    project: &str,
    found: &Crate<E>,
    (results, took): (&[MutantResult], std::time::Duration),
    style: Style,
) -> String {
    let Some(first) = results.first() else {
        return String::new();
    };
    let missed: Vec<&MutantResult> = results
        .iter()
        .filter(|r| r.status == Status::Survived)
        .collect();
    let uncovered: Vec<&MutantResult> = results
        .iter()
        .filter(|r| r.status == Status::NoCoverage)
        .collect();
    let mut counts = vec![style.dim(&format!(
        "{} mutant{}",
        results.len(),
        if results.len() == 1 { "" } else { "s" }
    ))];
    if !missed.is_empty() {
        counts.push(style.red(&format!("{} {}", missed.len(), style.words.undetected())));
    }
    if !uncovered.is_empty() {
        counts.push(style.amber(&format!(
            "{} {}",
            uncovered.len(),
            style.words.not_covered()
        )));
    }
    let mut out = format!(
        " {} {} {} {}{}{} {}\n",
        if missed.is_empty() && uncovered.is_empty() {
            style.green("✓")
        } else {
            style.red("❯")
        },
        style.label(&untrusted::value(project), CYAN),
        untrusted::value(&found.mutants[first.mutant].file.display().to_string()),
        style.dim("("),
        counts.join(&style.dim(" | ")),
        style.dim(")"),
        style.dim(&duration(took))
    );
    for result in missed {
        let mutant = &found.mutants[result.mutant];
        let name = &found.functions[mutant.function].name;
        let _ = writeln!(
            out,
            "   {} {} {} {}",
            style.red("×"),
            method(found, mutant),
            style.dim(&format!(":{}", mutant.line)),
            style.code(&untrusted::escape(
                &E::advise(mutant, name, &result.inputs, &[]).change
            ))
        );
    }
    let mut by_line: Vec<((String, usize), usize)> = Vec::new();
    for result in uncovered {
        let mutant = &found.mutants[result.mutant];
        let place = (method(found, mutant), mutant.line);
        match by_line.iter_mut().find(|(seen, _)| *seen == place) {
            Some((_, count)) => *count += 1,
            None => by_line.push((place, 1)),
        }
    }
    for ((name, line), count) in by_line {
        let _ = writeln!(
            out,
            "   {} {name} {} {}",
            style.amber("○"),
            style.dim(&format!(":{line}")),
            style.dim(&format!(
                "no test reaches this line{}",
                if count > 1 {
                    format!(" ({count} mutants)")
                } else {
                    String::new()
                }
            ))
        );
    }
    out
}

fn human<E: Reporting>(report: &Report<E>, style: Style, format: Format) -> String {
    let view = View::of(report, true).one_to_a_mutant(style.each_mutant);
    let mut out = String::new();
    let entries = view.entries();
    if !entries.is_empty() {
        let _ = writeln!(
            out,
            "\n{}{}",
            style.red(&style.bold(&format!(" {} ", style.words.heading()))),
            style.dim(&"─".repeat(60))
        );
        if format == Format::Grouped {
            grouped(&mut out, &view, &entries, style);
        } else if matches!(format, Format::Full | Format::Brief) {
            let mut by_file: BTreeMap<String, Vec<&Entry>> = BTreeMap::new();
            for entry in &entries {
                by_file
                    .entry(view.file(view.mutant(entry.main)))
                    .or_default()
                    .push(entry);
            }
            for (file, entries) in by_file {
                let missed: usize = entries.iter().map(|e| 1 + e.also.len()).sum();
                let functions: std::collections::BTreeSet<usize> = entries
                    .iter()
                    .map(|e| view.mutant(e.main).function)
                    .collect();
                let _ = writeln!(
                    out,
                    "\n {} {}  {}",
                    style.blue("❯"),
                    style.bold(&style.link(&view.project.workspace.join(&file), &file)),
                    style.dim(&format!(
                        "{missed} {} in {} function{}",
                        style.words.undetected(),
                        functions.len(),
                        if functions.len() == 1 { "" } else { "s" }
                    ))
                );
                for entry in entries {
                    if format == Format::Brief {
                        brief_card(&mut out, &view, entry, style);
                    } else {
                        card(&mut out, &view, entry, style);
                    }
                }
            }
        } else {
            for entry in &entries {
                let mutant = view.mutant(entry.main);
                let _ = writeln!(
                    out,
                    " {} {} {} {}",
                    style.red("✗"),
                    style.link(
                        &view.project.workspace.join(&mutant.file),
                        &format!("{}:{}", view.file(mutant), mutant.line)
                    ),
                    style.code(&view.advice(entry.main).headline),
                    style.dim(&id_list(&view, entry))
                );
            }
        }
    }
    only_failing::human_cards(&mut out, &view, style);
    not_covered(&mut out, &view, or_only_flaky(report), style);
    warnings(&mut out, report, style);
    summary(&mut out, report, style);
    match &report.pages {
        // Each id opens the HTML report on its mutant.
        Some(pages) if style.links => link_ids(&out, pages, &files::paged(report), style),
        _ => out,
    }
}

/// The run's warnings, before the summary: each flaky test left out, as the Java edition shows them.
fn warnings<E: Reporting>(out: &mut String, report: &Report<E>, style: Style) {
    let unrelated = unrelated_catches(report);
    if report.flaky.is_empty()
        && report.likely_flaky.is_empty()
        && report.watched.is_empty()
        && report.order_dependent.is_empty()
        && report.left_files.is_empty()
        && unrelated.is_empty()
        && report.left_out.iter().all(|name| name.matched)
        && !none_reached(report)
    {
        return;
    }
    out.push('\n');
    for flaky in &report.flaky {
        if flaky.fails_alone {
            let _ = writeln!(
                out,
                " {} {} passes among the others but fails on its own, with no mutant in (run again after the mutants, it failed); its catches don't count, the mutants it reached ran again without it, and the run can't pass until it passes on its own",
                style.red("! flaky:"),
                untrusted::value(&flaky.test)
            );
            continue;
        }
        if let Some(stopped) = &flaky.stopped {
            let _ = writeln!(
                out,
                " {} {}",
                style.amber("! too slow:"),
                stopped_line(&flaky.test, stopped)
            );
            continue;
        }
        let _ = writeln!(
            out,
            " {} {} failed, then passed when run again; left out of this run{}",
            style.amber("! flaky:"),
            untrusted::value(&flaky.test),
            flaky_reason(flaky)
        );
    }
    for named in &report.likely_flaky {
        let changed = named.mutants_for(crate::run::Reason::Changed);
        if !changed.is_empty() {
            let _ = writeln!(
                out,
                " {} {}; with the code unchanged, whether it catches {} changed since the last run. {}",
                style.amber("! likely flaky:"),
                untrusted::value(&named.test),
                names(&changed),
                none_count(named)
            );
        }
        let unconfirmed = named.mutants_for(crate::run::Reason::NotRepeated);
        if !unconfirmed.is_empty() {
            let _ = writeln!(
                out,
                " {} {}; its {} didn't repeat when run again. {}",
                style.amber("! likely flaky:"),
                untrusted::value(&named.test),
                catches_of(&unconfirmed),
                none_count(named)
            );
        }
    }
    for named in &report.order_dependent {
        let _ = writeln!(
            out,
            " {} {}",
            style.amber("! order-dependent:"),
            order_dependent_line(named)
        );
    }
    for named in &report.left_files {
        let _ = writeln!(
            out,
            " {} {}",
            style.amber("! left files:"),
            left_files_line(named)
        );
    }
    for watched in &report.watched {
        let _ = writeln!(
            out,
            " {} {}",
            style.amber("! watched:"),
            watched_line(watched)
        );
    }
    for note in unrelated {
        let _ = writeln!(out, " {} {}", style.dim("note:"), note.said());
    }
    for none in unmatched(report) {
        let _ = writeln!(
            out,
            " {} {}",
            style.amber("! left out nothing:"),
            unmatched_line(none, report)
        );
    }
    if none_reached(report) {
        let _ = writeln!(out, " {} {}", style.amber("!"), none_reached_line(report));
    }
}

/// Whether the tests ran and reached none of the mutants the run scores: it has a score, and none
/// where tests reach (decision 43). A whole run whose coverage recorded nothing is refused before
/// it gets here; a part of one may rightly reach none of its code, so it's said, not refused.
pub fn none_reached<E: Reporting>(report: &Report<E>) -> bool {
    report.tests > 0 && report.score().is_some() && report.covered_score().is_none()
}

/// `no test reached any of the 102 mutants, …`: what every format says of a run
/// [`none_reached`] is true of, as the Java edition says it.
pub fn none_reached_line<E: Reporting>(report: &Report<E>) -> String {
    let mutants = report.count(Status::NoCoverage);
    format!(
        "no test reached any of the {mutants} mutant{}, so the score says nothing of the tests. If the tests do run this code, mutastic's coverage didn't record it: see nothing-covered.",
        if mutants == 1 { "" } else { "s" }
    )
}

/// The tests the run was told to leave out that name none of its tests (decision 28).
fn unmatched<E: Reporting>(report: &Report<E>) -> impl Iterator<Item = &crate::run::LeftOut> {
    report.left_out.iter().filter(|name| !name.matched)
}

/// `tests::big_order names no test of pricing. There's one called tests::big_orders.`: a test the
/// run was told to leave out that left out nothing, and the test it's close to, offered and never
/// acted on, as the Java edition says it.
pub fn unmatched_line<E: Reporting>(none: &crate::run::LeftOut, report: &Report<E>) -> String {
    left_out_nothing(none, &report.project.package)
}

/// [`unmatched_line`] of a run of `package` that has no report yet: one its red baseline stopped.
pub fn left_out_nothing(none: &crate::run::LeftOut, package: &str) -> String {
    format!(
        "{} names no test of {}.{}",
        untrusted::value(&none.test),
        untrusted::value(package),
        none.maybe
            .as_ref()
            .map(|close| format!(" There's one called {}.", untrusted::value(close)))
            .unwrap_or_default()
    )
}

/// Each line `verify` prints after the fates for a test it was told to leave out that left out
/// nothing.
pub fn unmatched_lines<E: Reporting>(report: &Report<E>) -> String {
    unmatched(report)
        .map(|none| {
            format!(
                "mutastic: left out nothing: {}\n",
                unmatched_line(none, report)
            )
        })
        .collect()
}

/// A test that caught mutants in several functions, each time failing the same way in its own
/// code: one that fails like that whatever changed may be failing for its own reasons, or may just
/// call a lot of code. A note, not a verdict, as in the Java edition.
struct UnrelatedCatches {
    test: String,
    /// What each catch failed with, as `caughtWith` says it.
    failure: String,
    mutants: Vec<String>,
    functions: usize,
}

impl UnrelatedCatches {
    /// The fewest functions before the catches are worth a note.
    const FUNCTIONS: usize = 3;

    /// `tests::totals caught 4 mutants in 3 different functions, each with a panic in the test
    /// itself`.
    fn said(&self) -> String {
        format!(
            "{} caught {} mutants in {} different functions, each with a {} in the test itself",
            untrusted::value(&self.test),
            self.mutants.len(),
            self.functions,
            untrusted::value(&self.failure)
        )
    }
}

/// Each test whose catches all failed alike in the test's own code, across
/// [`UnrelatedCatches::FUNCTIONS`] functions or more, by name.
fn unrelated_catches<E: Reporting>(report: &Report<E>) -> Vec<UnrelatedCatches> {
    let mut by_test: BTreeMap<&str, Vec<&MutantResult>> = BTreeMap::new();
    for result in &report.results {
        if result.status == Status::Killed && result.failure_origin.as_deref() == Some("test") {
            if let Some(test) = &result.killed_by {
                by_test.entry(test).or_default().push(result);
            }
        }
    }
    by_test
        .into_iter()
        .filter_map(|(test, catches)| {
            let failures: BTreeSet<&str> = catches
                .iter()
                .map(|result| result.killed_with.as_deref().unwrap_or("panic"))
                .collect();
            let functions: BTreeSet<usize> = catches
                .iter()
                .map(|result| report.found.mutants[result.mutant].function)
                .collect();
            (failures.len() == 1 && functions.len() >= UnrelatedCatches::FUNCTIONS).then(|| {
                UnrelatedCatches {
                    test: test.to_string(),
                    failure: failures.into_iter().next().unwrap_or("panic").to_string(),
                    mutants: catches
                        .iter()
                        .map(|result| report.found.mutants[result.mutant].id.clone())
                        .collect(),
                    functions: functions.len(),
                }
            })
        })
        .collect()
}

/// `run-finished`'s `likelyFlaky`: one entry for each test the run named, with every mutant it
/// changed, the signals that named it, and the mutants that ran again without it, as the Java
/// edition's `Suspects.json` writes them.
fn accused<E: Reporting>(report: &Report<E>) -> Vec<Value> {
    report
        .likely_flaky
        .iter()
        .map(|named| {
            json!({
                "test": named.test,
                "mutants": named.mutants(),
                "reasons": named.by_reason.keys().map(|reason| reason.name()).collect::<Vec<_>>(),
                "rerun": named.rerun,
            })
        })
        .collect()
}

/// `run-finished`'s `watched`: each test watched since an earlier run named it, as this run left
/// it.
/// The tests named order-dependent, as `run-finished` and mutation.json give them (decision 39).
pub fn order_dependent_json(named: &[crate::run::OrderDependent]) -> Value {
    json!(named
        .iter()
        .map(|named| json!({
            "test": named.test,
            "after": named.after,
            "mutants": named.mutants,
        }))
        .collect::<Vec<_>>())
}

fn watched_json<E: Reporting>(report: &Report<E>) -> Vec<Value> {
    report
        .watched
        .iter()
        .map(|watched| {
            let mut entry = json!({
                "test": watched.test,
                "held": watched.held,
                "needed": crate::watch::NEEDED,
                "confirmations": crate::watch::CONFIRMATIONS,
            });
            if watched.released {
                entry["released"] = json!(true);
            }
            entry
        })
        .collect()
}

/// A flaky test, as the events say what's known of it.
fn flaky_evidence(f: &crate::run::Flaky) -> Value {
    let mut evidence = json!({
        "test": f.test,
        "failure": [],
        "reaches": f.reaches,
        "reachesInTest": f.reaches_in_test,
    });
    // A flag: there only when true, as the schema says, so a reader checks for it.
    if f.fails_alone {
        evidence["failsAlone"] = json!(true);
    }
    if let Some(stopped) = &f.stopped {
        evidence["stopped"] = json!({
            "limitMs": stopped.limit.as_millis() as u64,
            "passedInMs": stopped.passed_in.as_millis() as u64,
        });
    }
    evidence["outside"] = json!(false);
    evidence
}

/// What's said of a test that never failed, but was stopped at the coverage pass's time limit, then
/// passed: how long it takes, and what brings it back. It isn't random, so it isn't called flaky.
fn stopped_line(test: &str, stopped: &crate::run::Stopped) -> String {
    format!(
        "{} was stopped after {}, the most a test gets, then passed in {} when run again; left out of this run. Make it faster",
        untrusted::value(test),
        crate::amounts::duration(stopped.limit),
        crate::amounts::duration(stopped.passed_in)
    )
}

/// `; it reaches SystemTime::now`: what it reaches that changes from run to run, its own code first.
fn flaky_reason(flaky: &crate::run::Flaky) -> String {
    if !flaky.reaches_in_test.is_empty() {
        format!("; its own code reaches {}", names(&flaky.reaches_in_test))
    } else if !flaky.reaches.is_empty() {
        format!("; it reaches {}", names(&flaky.reaches))
    } else {
        String::new()
    }
}

/// What to do about a flaky test, by what mutastic saw, in the Java edition's words: its own code
/// varies, the code it runs varies, or nothing is known. A test's failure in Rust is a panic,
/// never an exception from the network or a file, so the Java edition's advice for those has no
/// counterpart.
fn flaky_advice(flaky: &crate::run::Flaky) -> String {
    if !flaky.reaches_in_test.is_empty() {
        format!(
            "Its own code reaches {}, which answers differently every run, so it makes its own flakiness: making that the same every time is likely safe, and if it stands in for something real (a slow service), keep that checked by a test of its own.",
            names(&flaky.reaches_in_test)
        )
    } else if !flaky.reaches.is_empty() {
        format!(
            "The code it runs reaches {}, which answers differently every run: making that the same every time (a seed, a fixed clock, through the code's own seam) is likely safe, so long as the test still checks what it did.",
            names(&flaky.reaches)
        )
    } else {
        "mutastic can't tell why: leave it unless the cause is plain in the code, and say in your final message that it's flaky.".to_string()
    }
}

/// `, or only a flaky one does`, after "no test reaches these lines", when a flaky test was left out.
fn or_only_flaky<E: Reporting>(report: &Report<E>) -> &'static str {
    if report.flaky.is_empty() && report.likely_flaky.is_empty() {
        ""
    } else {
        ", or only a flaky one does"
    }
}

/// `┌─ src/lib.rs:26`, then the changed line between the lines either side, the change marked under
/// it; gives the gutter the rest of the card is indented by. With `docs`, the mark links to its
/// operator's section in the docs when links are on, as the Java edition's full card does.
/// The frame around a mutant's line, with a line of context each side unless `brief`, which shows
/// the mutated line alone, as the Java edition's brief card does.
fn frame<E: Reporting>(
    out: &mut String,
    view: &View<E>,
    mutant: &Mutant,
    advice: &Advice,
    docs: Option<&str>,
    brief: bool,
    style: Style,
) -> String {
    let text = view.text(mutant);
    let lines: Vec<&str> = text.lines().collect();
    let context = usize::from(!brief);
    let width = (mutant.line + context).to_string().len();
    let g = " ".repeat(width + 2);
    let bar = style.dim("│");
    let _ = writeln!(
        out,
        "{g}{} {}",
        style.dim("┌─"),
        style.link(
            &view.project.workspace.join(&mutant.file),
            &format!("{}:{}", view.file(mutant), mutant.line)
        )
    );
    let _ = writeln!(out, "{g}{bar}");
    let first = mutant.line.saturating_sub(context).max(1);
    for number in first..=(mutant.line + context).min(lines.len()) {
        let _ = writeln!(
            out,
            " {} {bar} {}",
            style.dim(&format!("{number:>width$}")),
            untrusted::value(lines[number - 1])
        );
        if number == mutant.line {
            let caret_width = text[mutant.caret.clone()]
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .count()
                .max(1);
            let marked = style.red(&format!("{} {}", "^".repeat(caret_width), advice.caret));
            let _ = writeln!(
                out,
                "{g}{bar} {}{}",
                " ".repeat(mutant.column - 1),
                docs.map_or_else(|| marked.clone(), |url| style.link_url(url, &marked))
            );
        }
    }
    let _ = writeln!(out, "{g}{bar}");
    g
}

/// `= mutant  - the statement` and `+ the statement as the mutant has it`; no `+` for a statement
/// the mutant takes out.
fn before_and_after(out: &mut String, g: &str, shown: &Shown, style: Style) {
    for (at, line) in shown.before.iter().enumerate() {
        let lead = if at == 0 {
            format!("{} mutant  ", style.dim("="))
        } else {
            "          ".to_string()
        };
        let _ = writeln!(out, "{g}{lead}{}{line}", style.red("- "));
    }
    for line in &shown.after {
        let _ = writeln!(out, "{g}          {}{line}", style.green("+ "));
    }
}

/// `= operator  mutastic/boundary · its place in the docs`, as text to copy in any terminal, as the
/// Java edition's card has it (decision 38); a rules file's operator has no place there, so only
/// its id.
fn operator_line(out: &mut String, g: &str, operator: &str, docs: Option<&str>, style: Style) {
    let place = docs.map(|url| format!(" · {url}")).unwrap_or_default();
    let _ = writeln!(out, "{g}{} operator  {operator}{place}", style.dim("="));
}

/// What a card shows of a mutant's change: its statement's lines as written, and as the mutant
/// has them, none when it takes the statement out.
struct Shown {
    before: Vec<String>,
    after: Vec<String>,
}

impl Shown {
    /// The most of a statement a card shows; a longer one is cut short, around its change.
    const MOST_LINES: usize = 6;

    fn new(before: &[&str], after: &[&str]) -> Shown {
        let indent = before
            .iter()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start().len())
            .min()
            .unwrap_or(0);
        let changed = before
            .iter()
            .zip(after)
            .take_while(|(was, now)| was == now)
            .count();
        Shown {
            before: cut(before, changed.min(before.len().saturating_sub(1)), indent),
            after: cut(after, changed.min(after.len().saturating_sub(1)), indent),
        }
    }
}

/// `lines` without `indent`, and only [`Shown::MOST_LINES`] of them, from just before `changed`,
/// with `…` for what's left out.
fn cut(lines: &[&str], changed: usize, indent: usize) -> Vec<String> {
    let from = changed
        .saturating_sub(1)
        .min(lines.len().saturating_sub(Shown::MOST_LINES));
    let to = lines.len().min(from + Shown::MOST_LINES);
    let mut shown = Vec::new();
    if from > 0 {
        shown.push("…".to_string());
    }
    for line in &lines[from..to] {
        let leading = line.len() - line.trim_start().len();
        shown.push(untrusted::value(line[leading.min(indent)..].trim_end()));
    }
    if to < lines.len() {
        shown.push("…".to_string());
    }
    shown
}

/// `!true` as `false` and `!false` as `true`, the rest as written: a condition forced to a value
/// reads as that value.
fn simplified(text: &str) -> String {
    let mut out = text.to_string();
    for (negated, value) in [
        ("!(true)", "false"),
        ("!(false)", "true"),
        ("!true", "false"),
        ("!false", "true"),
    ] {
        out = replace_words(&out, negated, value);
    }
    out
}

/// `text` with each `found` replaced where it isn't run on into a name: `!true` but not `!trueish`.
fn replace_words(text: &str, found: &str, with: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(found) {
        let after = &rest[at + found.len()..];
        let runs_on = after
            .chars()
            .next()
            .is_some_and(|next| next.is_alphanumeric() || next == '_');
        out.push_str(&rest[..at]);
        out.push_str(if runs_on { found } else { with });
        rest = after;
    }
    out.push_str(rest);
    out
}

fn id_list<E: Reporting>(view: &View<E>, entry: &Entry) -> String {
    std::iter::once(entry.main)
        .chain(entry.also.iter().copied())
        .map(|r| view.id(r).to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// The missed mutants of each file, by function, a line each: where, what, and the id, as the Java
/// edition's `grouped` shows them.
fn grouped<E: Reporting>(out: &mut String, view: &View<E>, entries: &[Entry], style: Style) {
    let mut by_file: BTreeMap<String, BTreeMap<usize, Vec<&MutantResult>>> = BTreeMap::new();
    for entry in entries {
        for result in std::iter::once(entry.main).chain(entry.also.iter().copied()) {
            let mutant = view.mutant(result);
            by_file
                .entry(view.file(mutant))
                .or_default()
                .entry(mutant.function)
                .or_default()
                .push(result);
        }
    }
    for (file, functions) in by_file {
        let linked = style.link(&view.project.workspace.join(&file), &file);
        let _ = writeln!(out, "\n {}", style.bold(&linked));
        for (function, mut results) in functions {
            results.sort_by_key(|result| {
                let mutant = view.mutant(result);
                (mutant.line, mutant.column, mutant.ordinal)
            });
            let name = untrusted::value(&view.found.functions[function].name);
            let _ = writeln!(
                out,
                "   {}() {}",
                name,
                style.red(&format!("{} {}", results.len(), style.words.undetected()))
            );
            for result in results {
                let mutant = view.mutant(result);
                let _ = writeln!(
                    out,
                    "     {}   {} {} {}",
                    style.dim(&format!("{}:{}", mutant.line, mutant.column)),
                    style.red("✗"),
                    style.code(&view.advice(result).headline),
                    style.dim(&mutant.id)
                );
            }
        }
    }
}

/// A card's head: where the mutant is and what's seen there, and how to see the whole card, as
/// the Java edition's `brief` shows it.
fn brief_card<E: Reporting>(out: &mut String, view: &View<E>, entry: &Entry, style: Style) {
    let result = entry.main;
    let mutant = view.mutant(result);
    let advice = view.advice(result);
    let _ = writeln!(
        out,
        "\n {} {}",
        style.label(
            &format!("✗ {}", style.words.undetected().to_uppercase()),
            RED
        ),
        style.code(&advice.headline)
    );
    let g = frame(out, view, mutant, &advice, None, true, style);
    let equals = style.dim("=");
    for (index, note) in advice.notes.iter().enumerate() {
        if index == 0 {
            let _ = writeln!(
                out,
                "{g}{equals} {}: {}",
                style.blue(&style.bold("note")),
                style.code(note)
            );
        } else {
            let _ = writeln!(out, "{g}        {}", style.dim(&style.code(note)));
        }
    }
    let ids = id_list(view, entry);
    let _ = writeln!(
        out,
        "{g}{equals} id: {ids} · {} {}",
        view.command("run", &ids),
        style.dim("--format=full for the whole card")
    );
}

fn card<E: Reporting>(out: &mut String, view: &View<E>, entry: &Entry, style: Style) {
    let result = entry.main;
    let mutant = view.mutant(result);
    let advice = view.advice(result);
    let shared = !entry.also.is_empty();
    let _ = writeln!(
        out,
        "\n {} {}{}",
        style.label(
            &format!("✗ {}", style.words.undetected().to_uppercase()),
            RED
        ),
        style.code(&advice.headline),
        if shared {
            style.dim(&format!(" · {}", mutant.id))
        } else {
            String::new()
        }
    );
    let docs = E::operator_url(mutant.operator);
    let g = frame(out, view, mutant, &advice, docs.as_deref(), false, style);
    let equals = style.dim("=");
    before_and_after(out, &g, &view.changed_lines(mutant), style);
    operator_line(out, &g, mutant.operator, docs.as_deref(), style);
    for other in &entry.also {
        let other_mutant = view.mutant(other);
        let _ = writeln!(
            out,
            "{g}{equals} also    {} {} {}",
            style.red("✗"),
            style.code(&view.advice(other).headline),
            style.dim(&format!("· {}", other_mutant.id))
        );
        let shown = view.changed_lines(other_mutant);
        if shown.after.is_empty() {
            let _ = writeln!(
                out,
                "{g}{equals} change  {}",
                style.code(&view.advice(other).change)
            );
        }
        for line in &shown.after {
            let _ = writeln!(out, "{g}          {}{line}", style.green("+ "));
        }
    }
    let mut notes: Vec<String> = advice.notes.clone();
    notes.push(covered_by(result));
    notes.extend(result.false_catch_by.as_deref().map(false_catch));
    notes.extend(result.flaky_catch_by.as_deref().map(flaky_catch));
    for (index, note) in notes.iter().enumerate() {
        if index == 0 {
            let _ = writeln!(
                out,
                "{g}{equals} {}: {}",
                style.blue(&style.bold("note")),
                style.code(note)
            );
        } else {
            let _ = writeln!(out, "{g}        {}", style.dim(&style.code(note)));
        }
    }
    help_and_tests(out, view, entry, &advice.help, &g, style);
    let ids = id_list(view, entry);
    let _ = writeln!(
        out,
        "\n{g}{} {} {}",
        style.dim("done when "),
        view.command("verify", &ids),
        style.dim("passes")
    );
    let _ = writeln!(
        out,
        "{g}{} {}",
        style.dim("reproduce "),
        view.command("run", &ids)
    );
    let _ = writeln!(
        out,
        "{g}{} {}",
        style.dim("or ignore "),
        view.command("ignore", &ids)
    );
}

/// `= help: the fix`, then each test to add. When the card has a test for more than one of its
/// mutants, each test comes after its own mutant's fix and id, as the Java edition gives them: the
/// lead's fix describes only the lead's test.
fn help_and_tests<E: Reporting>(
    out: &mut String,
    view: &View<E>,
    entry: &Entry,
    help: &str,
    g: &str,
    style: Style,
) {
    let each = view.each_mutant(entry);
    let own = each.iter().filter(|(_, test)| test.is_some()).count() > 1;
    let shown = if own {
        each_help(&each).to_string()
    } else {
        style.code(help)
    };
    let _ = writeln!(
        out,
        "{g}{} {}: {shown}",
        style.dim("="),
        style.green(&style.bold("help"))
    );
    for (result, test) in &each {
        if own {
            let fix = style.code(&view.advice(result).help);
            let id = style.dim(&format!(" · {}", view.id(result)));
            let _ = writeln!(out, "\n{g}        {fix}{id}");
        }
        if let Some(test) = test {
            if !own {
                let _ = writeln!(out);
            }
            let _ = writeln!(out, "{g}        // in {}", test.place);
            for line in &test.lines {
                let _ = writeln!(out, "{g}        {line}");
            }
            // After each test, as the Java edition says it: each pins what the code does now.
            let _ = writeln!(out, "{g}        {}", style.dim(CHECK_TODAY));
        }
    }
}

/// What `help:` says when each test has its own fix: one test each, if every mutant has one.
fn each_help(each: &[(&MutantResult, Option<SuggestedTest>)]) -> &'static str {
    if each.iter().all(|(_, test)| test.is_some()) {
        "one test for each mutant"
    } else {
        "for each mutant"
    }
}

/// Under a suggested test, as the Java edition says it: the value it asserts is what the code
/// does, which may not be what it should.
const CHECK_TODAY: &str =
    "check today's value is the one you intend: the test pins what the code does now";

/// How many assertions to start with the agent format lists, as the Java edition caps them.
const STARTING_POINTS_SHOWN: usize = 10;

/// How many functions the Not covered section lists, as the Java edition caps it.
const NOT_COVERED_SHOWN: usize = 50;

/// `Not covered (no test reaches these lines)`, then each function with mutants no test reaches:
/// `○ src/lib.rs:18-20 tier() (4 mutants)`, in the order found, as the Java edition shows them.
/// The functions with mutants no test reaches, in the order found: where (`src/lib.rs:18-20
/// tier()`) and how many mutants, as the Java edition counts them.
/// Each function with mutants no test reaches, `src/lib.rs:18-20 tier()`, with each of those
/// mutants' line and id, in the order found.
fn not_covered_places<E: Reporting>(view: &View<E>) -> Vec<NotCovered> {
    // A function out of the tests' reach is one thing to fix, a test that calls it: so by
    // function, or with `--each-mutant` by line, as the Java edition counts them.
    // A place is a function, with one of its lines when by line; a mutant there, its line and id.
    type Place = (usize, Option<usize>);
    let mut by_place: Vec<(Place, Vec<(usize, String)>)> = Vec::new();
    // One only failing tests reached has a card of its own: tests do reach it.
    for result in view.results {
        if result.status == Status::NoCoverage && !only_failing::is_only_failing(result) {
            let mutant = view.mutant(result);
            let found = (mutant.line, mutant.id.clone());
            let place = (mutant.function, view.each.then_some(mutant.line));
            match by_place.iter_mut().find(|(at, _)| *at == place) {
                Some((_, mutants)) => mutants.push(found),
                None => by_place.push((place, vec![found])),
            }
        }
    }
    // A function's lines in order, the functions as found.
    let found: Vec<usize> = by_place
        .iter()
        .map(|((function, _), _)| *function)
        .collect();
    by_place.sort_by_key(|((function, line), _)| (found.iter().position(|f| f == function), *line));
    by_place
        .into_iter()
        .map(|((function, _), mutants)| {
            let (from, to) = (
                mutants.iter().map(|(line, _)| *line).min().unwrap_or(0),
                mutants.iter().map(|(line, _)| *line).max().unwrap_or(0),
            );
            let f = &view.found.functions[function];
            let place = if from == to {
                from.to_string()
            } else {
                format!("{from}-{to}")
            };
            let mut lines: Vec<usize> = mutants.iter().map(|(line, _)| *line).collect();
            lines.dedup();
            NotCovered {
                place: format!(
                    "{}:{place} {}()",
                    view.value(&f.file.display().to_string()),
                    view.value(&f.name)
                ),
                advice: (E::is_main(f) && lines.len() > 1).then_some(ONLY_FROM_MAIN),
                mutants,
            }
        })
        .collect()
}

/// A function with mutants no test reaches: where, each mutant's line and id, and what to do
/// about it when there's more to say than to write a test.
struct NotCovered {
    place: String,
    mutants: Vec<(usize, String)>,
    advice: Option<&'static str>,
}

/// What to do about a `main` no test calls that does more than one line's work. A test can call
/// what `main` calls, and check it, where `main` itself reads the process's arguments, prints and
/// may exit. One that already only calls it has nothing left to move. The Java edition says the
/// same.
const ONLY_FROM_MAIN: &str =
    "reached only from `main()`: move what it does into `run(args, out)`, \
     which returns the exit code, test `run`, and leave `main()` a one-line call to it";

/// `Not covered (no test reaches these lines)`, then each function with mutants no test reaches:
/// `○ src/lib.rs:18-20 tier() (4 mutants)`, in the order found, as the Java edition shows them.
/// What's said of each of `mutants` that only likely flaky tests reached, each text once.
fn only_flaky_at<E: Reporting>(view: &View<E>, mutants: &[(usize, String)]) -> BTreeSet<String> {
    view.results
        .iter()
        .filter(|result| mutants.iter().any(|(_, id)| *id == view.mutant(result).id))
        .filter_map(|result| view.only_flaky(result))
        .collect()
}

fn not_covered<E: Reporting>(out: &mut String, view: &View<E>, or_only_flaky: &str, style: Style) {
    let places = not_covered_places(view);
    if places.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "\n{}{}",
        style.amber(&style.bold(" Not covered ")),
        style.dim(&format!("(no test reaches these lines{})", or_only_flaky))
    );
    for NotCovered {
        place,
        mutants,
        advice,
    } in places.iter().take(NOT_COVERED_SHOWN)
    {
        let count = mutants.len();
        let _ = writeln!(
            out,
            "   {} {place} {}",
            style.amber("○"),
            style.dim(&format!(
                "({count} mutant{})",
                if count == 1 { "" } else { "s" }
            ))
        );
        if let Some(advice) = advice {
            let _ = writeln!(out, "     {}", style.code(advice));
        }
        for said in only_flaky_at(view, mutants) {
            let _ = writeln!(out, "     {}", style.dim(&said));
        }
    }
    if places.len() > NOT_COVERED_SHOWN {
        let _ = writeln!(
            out,
            "{}",
            style.dim(&format!(
                "   … and {} more {}",
                places.len() - NOT_COVERED_SHOWN,
                if view.each { "lines" } else { "functions" }
            ))
        );
    }
    // As the Java edition: one assertion to start with, under the list.
    for assertion in view.starting_points(1) {
        let _ = writeln!(
            out,
            "     {} {}",
            style.dim("try:"),
            style.green(&assertion)
        );
    }
}

fn summary<E: Reporting>(out: &mut String, report: &Report<E>, style: Style) {
    let rows = rows(report, style);
    out.push('\n');
    // What to run next sits under the misses it's about (decision 74), and the score, with its
    // verdict, is the last line: the one the cursor lands under. A run of mutants asked for by id
    // ends on each one's fate instead, as its verdict.
    if !report.hints.is_empty() {
        for hint in &report.hints {
            let _ = writeln!(out, "{}", style.dim(&hint.human_line()));
        }
        out.push('\n');
    }
    write_rows(out, &rows, style);
    if report.only {
        out.push('\n');
        if !report.at.is_empty() {
            let named: Vec<String> = report
                .at
                .iter()
                .map(|lines| untrusted::value(&lines.named()))
                .collect();
            let _ = writeln!(
                out,
                " {}: {}",
                crate::at::listed(&named, "and"),
                counted(report, style.words)
            );
        }
        if report.results.is_empty() {
            let _ = writeln!(out, " {}", verdict(report, style));
        }
        for result in &report.results {
            let _ = writeln!(out, " {}", fate(&View::of(report, true), result, style));
        }
    }
}

/// `6 mutants, 5 caught, 1 missed`: how many a run of some mutants had, then how many had each
/// fate, in the run's words, the fates none had left out.
fn counted<E: Reporting>(report: &Report<E>, words: Vocabulary) -> String {
    let fates = [
        (
            report.count(Status::Killed) + report.count(Status::Timeout),
            words.detected(),
        ),
        (report.count(Status::Survived), words.undetected()),
        (report.count(Status::NoCoverage), words.not_covered()),
        (report.count(Status::Ignored), "skipped"),
        (report.count(Status::RuntimeError), "crashed"),
        (report.count(Status::NotReached), "not reached"),
    ];
    std::iter::once(crate::amounts::count(report.results.len(), "mutant"))
        .chain(
            fates
                .iter()
                .filter(|(count, _)| *count > 0)
                .map(|(count, fate)| format!("{count} {fate}")),
        )
        .collect::<Vec<_>>()
        .join(", ")
}

/// `[MISSED] mb2f8ae57 is still missed · done when mutastic verify mb2f8ae57 fixtures/pricing
/// passes`: one mutant's verdict, for a run that asked for it by id, as the Java edition gives it.
fn fate<E: Reporting>(view: &View<E>, result: &MutantResult, style: Style) -> String {
    let words = style.words;
    let id = &view.mutant(result).id;
    let detected = |text: String| {
        let label = style.label(&words.detected().to_uppercase(), GREEN);
        format!("{label} {}", style.green(&text))
    };
    let red = |label: &str, text: String| {
        let label = style.label(&label.to_uppercase(), RED);
        format!("{label} {}", style.red(&text))
    };
    let reason = untrusted::value(result.reason.as_deref().unwrap_or_default());
    match result.status {
        Status::Killed => detected(format!(
            "{id} is {} by {}{}",
            words.detected(),
            untrusted::value(result.killed_by.as_deref().unwrap_or("a test")),
            view.catch_said(result)
        )),
        Status::Timeout => detected(format!(
            "{id} is {}: {}",
            words.detected(),
            timed_out::<E>(result)
        )),
        Status::Survived => red(
            words.undetected(),
            format!(
                "{id} is still {} · done when {} passes",
                words.undetected(),
                view.command("verify", id)
            ),
        ),
        Status::NoCoverage => red(
            words.not_covered(),
            match view.only_flaky(result) {
                Some(said) => format!("{id}: {said}"),
                None => format!("{id}: no test reaches its line"),
            },
        ),
        Status::Ignored => format!("{} {id} is skipped: {reason}", style.label("SKIPPED", CYAN)),
        Status::RuntimeError => format!(
            "{} {id} crashes where a crash proves nothing ({reason}): it's left out of the score",
            style.label("CRASHED", CYAN)
        ),
        Status::NotReached => format!(
            "{} {id} isn't reached: {}",
            style.label("NOT REACHED", CYAN),
            crate::status::NOT_REACHED
        ),
    }
}

/// The summary's rows, label and value, in the order shown.
/// Each row, its label right-aligned and its value beside it; a value's later lines sit under its
/// first, in the values' column.
fn write_rows(out: &mut String, rows: &[(&str, String)], style: Style) {
    let width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
    let under = format!("\n{}", " ".repeat(width + 3));
    for (label, value) in rows {
        let value = value.replace('\n', &under);
        let _ = writeln!(out, " {}  {value}", style.dim(&format!("{label:>width$}")));
    }
}

/// The Duration row: the run's time and its phases, and under them, when the machine slept for
/// long enough during the run, how long: the time awake leaves it out, and the clock doesn't.
fn duration_row(
    took: std::time::Duration,
    phases: &str,
    slept: std::time::Duration,
    style: Style,
) -> String {
    let row = format!("{} {}", duration(took), style.dim(&format!("({phases})")));
    if slept.is_zero() {
        row
    } else {
        format!("{row}\n{}", crate::slept::line(slept))
    }
}

/// Each report file from where mutastic runs, linked to the file itself: a terminal guessing a link
/// from the text alone opened `/target/mutastic/mutation.html`. A path is the project's text, so
/// what can't be seen in it is [`untrusted::escape`]d; never cut, as it's a file to open.
fn reports_row(written: &[std::path::PathBuf], style: Style) -> String {
    let files: Vec<String> = written
        .iter()
        .map(|file| style.link(file, &untrusted::escape(&files::from_here(file))))
        .collect();
    files.join(&style.dim(" · "))
}

fn rows<E: Reporting>(report: &Report<E>, style: Style) -> Vec<(&'static str, String)> {
    let mut rows = vec![
        ("Files", files_row(report, style)),
        ("Mutants", mutants_row(report, style)),
    ];
    if let Some(scope) = &report.scope {
        rows.push((
            "Changed",
            format!(
                "{} line{} in {} file{} since {}",
                scope.lines,
                if scope.lines == 1 { "" } else { "s" },
                scope.files,
                if scope.files == 1 { "" } else { "s" },
                scope.since
            ),
        ));
    }
    if let Some(audit) = audit::AridAudit::of(report) {
        rows.push(("Arid audit", audit.row()));
    }
    if let Some(worst) = worst_at(report) {
        rows.push(("Worst at", worst));
    }
    if !report.flaky.is_empty() {
        let count = report.flaky.len();
        rows.push((
            "Flaky",
            format!("{count} test{} left out", if count == 1 { "" } else { "s" }),
        ));
    }
    let by_crash = report
        .results
        .iter()
        .filter(|r| {
            r.killed_with
                .as_deref()
                .is_some_and(|w| w.starts_with("crash"))
        })
        .count();
    if by_crash > 0 {
        rows.push((
            "Crashes",
            style.dim(&format!(
                "{by_crash} caught only because the test process crashed, not by a test's check"
            )),
        ));
    }
    let rounds = report.rounds;
    if report.built {
        rows.push((
            "Build",
            format!(
                "one build of every mutant, {rounds} round{} ({})",
                if rounds == 1 { "" } else { "s" },
                in_turn(E::BUILD_STEPS)
            ),
        ));
        rows.push(("Test runs", test_runs_row(report, style)));
    } else {
        rows.push(("Build", format!("nothing built: {NOTHING_TO_RUN}")));
    }
    if let Some(started) = &report.started_at {
        rows.push(("Start at", started.clone()));
    }
    rows.push((
        "Duration",
        duration_row(report.took, &phases(report), report.slept, style),
    ));
    rows.push((
        "Tests",
        if report.built {
            format!(
                "{} on {} {} · {} worker{}",
                report.tests,
                E::toolchain(&report.ext).0,
                E::toolchain(&report.ext).1,
                report.workers,
                if report.workers == 1 { "" } else { "s" }
            )
        } else {
            format!("none ran: {NOTHING_TO_RUN}")
        },
    ));
    if !report.written.is_empty() {
        rows.push(("Reports", reports_row(&report.written, style)));
    }
    // What the run left out, after the reports: each test left out on a line of its own, as the
    // Java edition names them, mutastic.yaml's with their reasons, then the code this edition
    // doesn't mutate.
    let tests = report.left_out.iter().map(|test| match &test.reason {
        Some(reason) => format!(
            "{}: {}",
            untrusted::value(&test.test),
            untrusted::value(reason)
        ),
        None => format!(
            "{}{}",
            untrusted::value(&test.test),
            style.dim(" (--exclude-tests)")
        ),
    });
    let code = not_mutated(report).into_iter().map(|line| style.dim(&line));
    for (index, line) in tests.chain(code).enumerate() {
        rows.push((if index == 0 { "Left out" } else { "" }, line));
    }
    // A run of mutants asked for by id has a fate for each, not a score.
    if !report.only {
        rows.push(("Score", score_row(report, style)));
    }
    rows
}

/// Why a run built nothing and ran no test, as the Java edition says it.
const NOTHING_TO_RUN: &str = "no mutant to run";

/// The run's time by phase, `setup 3.5s, build 9m41s, coverage 7m23s, mutants 34m12s, checking
/// 51.0s`: the build and checking where they were timed.
fn phases<E: Reporting>(report: &Report<E>) -> String {
    let mut parts = vec![format!(
        "setup {}",
        duration(report.setup.saturating_sub(report.build))
    )];
    if !report.built {
        return parts.join(", ");
    }
    if !report.build.is_zero() {
        parts.push(format!("build {}", duration(report.build)));
    }
    parts.push(format!("coverage {}", duration(report.coverage)));
    parts.push(format!("mutants {}", duration(report.mutants)));
    if let Some(checking) = report.checking {
        parts.push(format!("checking {}", duration(checking)));
    }
    if let Some(reporting) = report.reporting {
        parts.push(format!("reports {}", duration(reporting)));
    }
    parts.join(", ")
}

/// `1 clean | 1 with misses (2)`: the source files with mutants, by whether any was missed or not
/// covered, with the total only beside both counts: `0 clean | 1 with misses`, `3 clean`.
fn files_row<E: Reporting>(report: &Report<E>, style: Style) -> String {
    let mut by_file: BTreeMap<&std::path::Path, bool> = BTreeMap::new();
    for result in &report.results {
        let with_misses = matches!(result.status, Status::Survived | Status::NoCoverage);
        *by_file
            .entry(report.found.mutants[result.mutant].file.as_path())
            .or_default() |= with_misses;
    }
    let with_misses = by_file.values().filter(|&&misses| misses).count();
    let mut parts =
        vec![style.green(&style.bold(&format!("{} clean", by_file.len() - with_misses)))];
    if with_misses > 0 {
        parts.push(style.red(&style.bold(&format!("{with_misses} {}", style.words.with_misses()))));
    }
    let clean = by_file.len() - with_misses;
    let total = if clean > 0 && with_misses > 0 {
        style.dim(&format!(" ({})", by_file.len()))
    } else {
        String::new()
    };
    format!("{}{total}", parts.join(&style.dim(" | ")))
}

fn mutants_row<E: Reporting>(report: &Report<E>, style: Style) -> String {
    let caught = report.count(Status::Killed);
    let missed = report.count(Status::Survived);
    let timed_out = report.count(Status::Timeout);
    let not_covered = report.count(Status::NoCoverage);
    let skipped = report.count(Status::Ignored);
    let crashed = report.count(Status::RuntimeError);
    let words = style.words;
    let mut counts = vec![style.green(&format!(
        "✓ {}",
        style.bold(&format!("{caught} {}", words.detected()))
    ))];
    if missed > 0 {
        counts.push(style.red(&format!(
            "✗ {}",
            style.bold(&format!("{missed} {}", words.undetected()))
        )));
    }
    if timed_out > 0 {
        counts.push(style.amber(&format!("⏱ {timed_out} timed out")));
    }
    if not_covered > 0 {
        counts.push(style.amber(&format!("○ {not_covered} {}", words.not_covered())));
    }
    let not_reached = report.count(Status::NotReached);
    if not_reached > 0 {
        counts.push(style.amber(&format!("{not_reached} not reached")));
    }
    // Every count, then every mutant in brackets, as the Java edition's row ends.
    if skipped > 0 {
        counts.push(style.dim(&skipped_by_kind(report)));
    }
    if crashed > 0 {
        counts.push(style.dim(&format!("{crashed} crashed where a crash proves nothing")));
    }
    format!(
        "{}{}",
        counts.join(&style.dim(" · ")),
        style.dim(&format!(" ({})", report.results.len()))
    )
}

/// `2 skipped (1 equivalent, 1 ignored as unreachable)`: the kind is each reason's first word,
/// and an ignore's the sort it was given, as in the Java edition.
fn skipped_by_kind<E: Reporting>(report: &Report<E>) -> String {
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for result in &report.results {
        if result.status == Status::Ignored {
            *by_kind
                .entry(summary_kind(result.reason.as_deref().unwrap_or_default()))
                .or_default() += 1;
        }
    }
    let kinds: Vec<String> = by_kind
        .iter()
        .map(|(kind, count)| format!("{count} {kind}"))
        .collect();
    format!(
        "{} skipped ({})",
        report.count(Status::Ignored),
        kinds.join(", ")
    )
}

/// `equivalent` for `equivalent: …`; `ignored as unreachable` for `user: unreachable: … (ignored)`;
/// `ignored` for an ignore that doesn't say its sort.
fn summary_kind(reason: &str) -> String {
    let (kind, rest) = reason.split_once(':').unwrap_or(("other", ""));
    if !reason.ends_with("(ignored)") {
        return kind.to_string();
    }
    let given = rest.trim_start();
    ignores::KINDS
        .iter()
        .find(|sort| given.starts_with(&format!("{sort}:")))
        .map_or_else(
            || "ignored".to_string(),
            |sort| format!("ignored as {sort}"),
        )
}

/// Steps in the order they're taken, as a sentence says them: `check and build`.
fn in_turn(steps: &[&str]) -> String {
    match steps {
        [] => String::new(),
        [only] => only.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// `unviable` for `unviable: doesn't compile (…)`.
fn skip_kind(result: &MutantResult) -> &str {
    result
        .reason
        .as_deref()
        .and_then(|reason| reason.split_once(':'))
        .map_or("other", |(kind, _)| kind)
}

/// The three functions with the most missed mutants: where to start.
fn worst_at<E: Reporting>(report: &Report<E>) -> Option<String> {
    let mut by_function: Vec<(usize, usize)> = Vec::new();
    for result in &report.results {
        if result.status == Status::Survived {
            let function = report.found.mutants[result.mutant].function;
            match by_function.iter_mut().find(|(f, _)| *f == function) {
                Some((_, count)) => *count += 1,
                None => by_function.push((function, 1)),
            }
        }
    }
    // Stable: functions with as many misses stay in the order found.
    by_function.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    let crate_prefix = format!("{}::", E::crate_name(&report.project));
    let worst: Vec<String> = by_function
        .iter()
        .take(3)
        .map(|&(function, count)| {
            let path = &report.found.functions[function].path;
            format!(
                "{}() {count} ✗",
                path.strip_prefix(&crate_prefix).unwrap_or(path)
            )
        })
        .collect();
    (!worst.is_empty()).then(|| worst.join(" · "))
}

/// The tests run against mutants, and how many there would have been running every test on every
/// mutant.
fn test_runs_row<E: Reporting>(report: &Report<E>, style: Style) -> String {
    let ran = report
        .results
        .iter()
        .filter(|r| !matches!(r.status, Status::Ignored | Status::NoCoverage))
        .count();
    format!(
        "{}{}",
        report.test_runs,
        style.dim(&format!(
            " ({} without coverage selection)",
            ran * report.tests
        ))
    )
}

fn score_row<E: Reporting>(report: &Report<E>, style: Style) -> String {
    let Some(score) = report.score() else {
        return format!("{}  {}", style.bold("none"), verdict(report, style));
    };
    let score = percent(Some(score));
    let covered = if report.count(Status::NoCoverage) > 0 && report.covered_score().is_some() {
        style.dim(&format!(
            "  · {} where tests reach",
            percent(report.covered_score())
        ))
    } else {
        String::new()
    };
    format!(
        "{}  {}{}{covered}{}",
        if report.passed() {
            style.green(&style.bold(&score))
        } else {
            style.red(&style.bold(&score))
        },
        verdict(report, style),
        delta(report, style),
        tests_left_out(report, style)
    )
}

/// `  · 2 tests left out`, when the run left tests out: what only they reach can only count as
/// not covered, so the score can only fall, and a score over fewer tests says so where it's read.
fn tests_left_out<E: Reporting>(report: &Report<E>, style: Style) -> String {
    // A name that left out nothing isn't counted: its line says so.
    match report.left_out.iter().filter(|name| name.matched).count() {
        0 => String::new(),
        1 => style.dim("  · 1 test left out"),
        count => style.dim(&format!("  · {count} tests left out")),
    }
}

/// `  ▲ 2.0 vs last run (same code)`, when there was a last run to compare with, as the Java
/// edition writes it; or that it wasn't compared, as the last run used other operators.
fn delta<E: Reporting>(report: &Report<E>, style: Style) -> String {
    if let Some(not_compared) = report
        .comparison
        .as_ref()
        .and_then(|found| found.not_compared())
    {
        return style.dim(&format!("  · {not_compared}"));
    }
    let (Some(now), Some(found)) = (report.score(), &report.comparison) else {
        return String::new();
    };
    let Some(before) = found.previous_score else {
        return String::new();
    };
    let change = ((now - before) * 10.0).round() / 10.0;
    let sameness = style.dim(&format!(" ({})", found.sameness()));
    if change == 0.0 {
        return format!("{}{sameness}", style.dim("  = vs last run"));
    }
    let text = format!(
        "{} {:.1} vs last run",
        if change > 0.0 { "▲" } else { "▼" },
        change.abs()
    );
    let shown = if change > 0.0 {
        style.green(&text)
    } else {
        style.red(&text)
    };
    format!("  {shown}{sameness}")
}

/// PASS or FAIL, and why, on the Score line; with `--fail-on-new`, on the new misses.
fn verdict<E: Reporting>(report: &Report<E>, style: Style) -> String {
    let missed = report.count(Status::Survived);
    if report.score().is_some() && !report.failing_alone().is_empty() {
        format!(
            "{} {}",
            style.label("FAIL", RED),
            style.red(
                "A test that caught mutants fails on its own, with no mutant in, so its catches don't count: see the flaky tests above."
            )
        )
    } else if let Some(judged) = &report.fail_on_new {
        on_new_misses(report, judged, style)
    } else if report.score().is_none() {
        format!(
            "{} {}",
            style.label("PASS", GREEN),
            style.dim("Nothing to measure: no mutants to score.")
        )
    } else if let Some(none) = no_tests(report, style.words) {
        format!("{} {}", style.label("FAIL", RED), style.red(&none))
    } else if report.passed() {
        // Every mutant was caught only when none was missed and none is out of the tests' reach: a
        // mutant no test reaches wasn't caught either, so a pass with some says how many.
        let not_covered = report.count(Status::NoCoverage);
        let counted = if not_covered == 0 {
            format!("{missed} {}", style.words.undetected())
        } else {
            format!(
                "{missed} {}, {not_covered} {}",
                style.words.undetected(),
                style.words.not_covered()
            )
        };
        format!(
            "{} {}",
            style.label("PASS", GREEN),
            style.green(&if missed == 0 && not_covered == 0 {
                style.words.all_detected().to_string()
            } else if report.threshold <= 0.0 {
                // A threshold of 0 passes every run: there's nothing to be above.
                format!("{counted}, with no threshold to reach.")
            } else {
                format!("{counted}, above the threshold of {}.", report.threshold)
            })
        )
    } else {
        format!(
            "{} {}",
            style.label("FAIL", RED),
            style.red(&format!(
                "Below the threshold of {}: {missed} {}, {} {}.",
                report.threshold,
                style.words.undetected(),
                report.count(Status::NoCoverage),
                style.words.not_covered()
            ))
        )
    }
}

/// A run that found no tests to run: what to say in place of a score below the threshold, which
/// would read as tests that miss. `None` when it found some, or has nothing to score.
fn no_tests<E: Reporting>(report: &Report<E>, words: Vocabulary) -> Option<String> {
    if report.tests > 0 || report.score().is_none() || report.passed() {
        return None;
    }
    Some(format!(
        "Found no tests, so no mutant can be caught: {} {}. {}",
        report.count(Status::NoCoverage),
        words.not_covered(),
        E::NO_TESTS
    ))
}

/// With `--fail-on-new`: PASS while every mutant no test catches is in the baseline, else FAIL with
/// the new ones by id, as the Java edition says it. Either ends with those that timed out in the
/// baseline and are missed now, which don't fail it (decision 85).
fn on_new_misses<E: Reporting>(
    report: &Report<E>,
    judged: &crate::baseline::FailOnNew,
    style: Style,
) -> String {
    let added = judged.new_misses(report);
    let known = judged.in_baseline(report);
    let timeouts = judged.timeouts_said(report);
    if added.is_empty() && !judged.below_floor(report) {
        return format!(
            "{} {}",
            style.label("PASS", GREEN),
            style.green(&format!(
                "No new misses: {known} in the baseline{timeouts}."
            ))
        );
    }
    let failed = judged.failed(report, &added, known);
    let mut said = failed.chars();
    let capitalised: String = said
        .next()
        .map(|first| first.to_uppercase().chain(said).collect())
        .unwrap_or_default();
    format!(
        "{} {}",
        style.label("FAIL", RED),
        style.red(&format!("{capitalised}{timeouts}."))
    )
}

/// "not mutated: unsafe (3), …": the code left alone around unsafe, and how to include it; then
/// "not mutated: const (5), …", the const code no run can switch; then "not built here:
/// `cfg(windows)` (2)", the code this build doesn't have.
fn not_mutated<E: Reporting>(report: &Report<E>) -> Vec<String> {
    not_mutated_unsafe(report)
        .into_iter()
        .chain(not_mutated_const(&report.found.not_mutated_const))
        .chain(not_built(report))
        .collect()
}

/// How many items `not mutated: const` names before it counts the rest.
const CONST_ITEMS_NAMED: usize = 5;

/// "not mutated: const (5), in `next_id` (2), `BOX` (1), `LIMIT` (1) and 1 more; …": the mutants
/// const code would have, which aren't made, as a run can't switch code the compiler works out.
/// The items with the most first, then by name; past five, how many more. It quotes the project's names, so
/// an agent reads it inside the fence.
pub fn not_mutated_const(by_item: &BTreeMap<String, usize>) -> Option<String> {
    let total: usize = by_item.values().sum();
    if total == 0 {
        return None;
    }
    let mut items: Vec<(&String, &usize)> = by_item.iter().collect();
    items.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let named: Vec<String> = items
        .iter()
        .take(CONST_ITEMS_NAMED)
        .map(|(item, count)| format!("`{}` ({count})", untrusted::value(item)))
        .collect();
    let more = match items.len().saturating_sub(CONST_ITEMS_NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Some(format!(
        "not mutated: const ({total}), in {}{more}; {CONST_REASON}",
        named.join(", ")
    ))
}

/// Why const code has no mutants, as every format says it.
pub const CONST_REASON: &str =
    "const code is worked out when the crate compiles, so a run can't switch it";

/// "not mutated: unsafe (3), …", in mutastic's own words alone.
fn not_mutated_unsafe<E: Reporting>(report: &Report<E>) -> Option<String> {
    let count = report.found.not_mutated_unsafe;
    (count > 0).then(|| {
        format!(
            "not mutated: unsafe ({count}), in or around unsafe blocks; --unsafe=enclosing or --unsafe=all includes them"
        )
    })
}

/// "not built here: `cfg(windows)` (2)": it quotes the project's cfgs, whose values are free text
/// (`target_os = "…"`), so an agent reads it inside the fence.
fn not_built<E: Reporting>(report: &Report<E>) -> Option<String> {
    let by_cfg: Vec<String> = report
        .found
        .not_built
        .iter()
        .map(|(cfg, count)| format!("`{}` ({count})", untrusted::value(cfg)))
        .collect();
    (!by_cfg.is_empty()).then(|| format!("not built here: {}", by_cfg.join(", ")))
}

fn agent<E: Reporting>(report: &Report<E>, style: Style) -> String {
    let words = style.words;
    let view = View::of(report, true).one_to_a_mutant(style.each_mutant);
    if report.only && !report.results.is_empty() {
        return agent_fates(&view, words) + &agent_reports(report);
    }
    let mut out = String::new();
    let missed = report.count(Status::Survived);
    let not_covered = report.count(Status::NoCoverage);
    let skipped = report.count(Status::Ignored);
    let _ = writeln!(
        out,
        "mutastic: {} · score {} ({}{}) · {missed} {}, {not_covered} {}, {} {} of {}{}",
        agent_verdict(report),
        report
            .score()
            .map_or("none (no mutants to score)".into(), |s| format!("{s:.1}%")),
        match &report.fail_on_new {
            Some(judged) => judged
                .floor
                .map_or("threshold not applied".to_string(), |floor| {
                    format!("threshold {floor}")
                }),
            None => format!("threshold {}", report.threshold),
        },
        if not_covered == 0 || report.covered_score().is_none() {
            String::new()
        } else {
            format!("; {} where tests reach", percent(report.covered_score()))
        },
        words.undetected(),
        words.not_covered(),
        report.count(Status::Killed) + report.count(Status::Timeout),
        words.detected(),
        crate::amounts::count(report.results.len() - skipped, "mutant"),
        if skipped == 0 {
            String::new()
        } else {
            format!(" ({skipped} more skipped)")
        }
    );
    if let Some(none) = no_tests(report, words) {
        let _ = writeln!(out, "no tests: {}", none.replacen("Found", "found", 1));
    }
    for flaky in &report.flaky {
        if flaky.fails_alone {
            out.push_str(&failing_alone_line(flaky));
            continue;
        }
        if let Some(stopped) = &flaky.stopped {
            let _ = writeln!(
                out,
                "too slow: {}, or split it into tests that check the same between them. Its catches don't count until then. Never remove, disable or loosen it to get a run through",
                stopped_line(&flaky.test, stopped)
            );
            continue;
        }
        let _ = writeln!(
            out,
            "flaky: {} failed, then passed when run again; left out of this run, so its catches don't count. {} Never remove, disable or loosen it to get a run through",
            untrusted::value(&flaky.test),
            flaky_advice(flaky)
        );
    }
    for none in unmatched(report) {
        let _ = writeln!(out, "left out nothing: {}", unmatched_line(none, report));
    }
    if none_reached(report) {
        let _ = writeln!(out, "note: {}", none_reached_line(report));
    }
    if let Some(not_compared) = report
        .comparison
        .as_ref()
        .and_then(|found| found.not_compared())
    {
        let _ = writeln!(out, "vs last run: {not_compared}");
    } else if let Some(found) = &report.comparison {
        let _ = writeln!(
            out,
            "vs last run: {} → {} ({})",
            percent(found.previous_score),
            percent(report.score()),
            found.sameness()
        );
    }
    out.push_str(&agent_reports(report));
    for named in &report.likely_flaky {
        let changed = named.mutants_for(crate::run::Reason::Changed);
        if !changed.is_empty() {
            let _ = writeln!(
                out,
                "likely flaky: {}; with the code unchanged, whether it catches {} changed since the last run. Its catches can't be trusted until it's fixed. {}",
                untrusted::value(&named.test),
                names(&changed),
                none_count(named)
            );
        }
        let unconfirmed = named.mutants_for(crate::run::Reason::NotRepeated);
        if !unconfirmed.is_empty() {
            let _ = writeln!(
                out,
                "likely flaky: {}; its {} didn't repeat when run again, so the other covering tests decided. {}",
                untrusted::value(&named.test),
                catches_of(&unconfirmed),
                none_count(named)
            );
        }
    }
    for named in &report.order_dependent {
        let _ = writeln!(out, "order-dependent: {}", order_dependent_line(named));
    }
    for named in &report.left_files {
        let _ = writeln!(out, "left files: {}", left_files_line(named));
    }
    for watched in &report.watched {
        let _ = writeln!(out, "watched: {}", watched_line(watched));
    }
    for note in unrelated_catches(report) {
        let _ = writeln!(
            out,
            "note: {}; if it fails that way whatever changes, it may be flaky",
            note.said()
        );
    }
    // At 100% nothing is left for the rules to govern, so they're left out, as the contract's
    // decision 35 says.
    let gaps = report.count(Status::Survived) + report.count(Status::NoCoverage);
    if gaps > 0 {
        let _ = writeln!(
            out,
            "rules: {RULE}; a fix counts when `{}` passes",
            view.command("verify", "<id>")
        );
        let _ = writeln!(
            out,
            "decline: {DECLINE} (`{}`)",
            view.command("propose", "<id>")
        );
    }
    if gaps >= 2 {
        let _ = writeln!(out, "tasks: {}", tasks(&view.command("verify", "<id>")));
    }
    if let Some(line) = not_mutated_unsafe(report) {
        let _ = writeln!(out, "{line}");
    }
    let ranked = ranked(&view, view.entries());
    let entries = match &report.fail_on_new {
        Some(judged) => new_first(&view, ranked, &judged.known()),
        None => ranked,
    };
    // From here on, each line quotes the code or the test run: fenced, so none of it reads as
    // mutastic's own instructions.
    let mut quoted = String::new();
    for (index, entry) in entries.iter().take(10).enumerate() {
        let _ = write!(
            quoted,
            "\n{}. {}",
            index + 1,
            agent_entry(&view, entry, words)
        );
    }
    if entries.len() > 10 {
        let _ = writeln!(
            quoted,
            "\n…and {} more: run with --format=jsonl for them all",
            entries.len() - 10
        );
    }
    quoted.push_str(&only_failing::agent_cards(
        &view,
        entries.len().min(10) + 1,
        words,
    ));
    // As the Java edition's agent text: what no test reaches, after the misses.
    let places = not_covered_places(&view);
    if !places.is_empty() {
        let _ = writeln!(
            quoted,
            "\nnot covered (no test reaches these lines{}{}):",
            or_only_flaky(report),
            if entries.is_empty() {
                ""
            } else {
                if words == Vocabulary::Plain {
                    "; fix the missed mutants first"
                } else {
                    "; fix the survived mutants first"
                }
            }
        );
        for NotCovered {
            place,
            mutants,
            advice,
        } in places
        {
            let count = mutants.len();
            let _ = writeln!(
                quoted,
                "- {place} ({count} mutant{})",
                if count == 1 { "" } else { "s" }
            );
            if let Some(advice) = advice {
                let _ = writeln!(quoted, "  {advice}");
            }
            for said in only_flaky_at(&view, &mutants) {
                let _ = writeln!(quoted, "  {said}");
            }
            // An agent decides a line no test reaches can't be reached as it decides a missed
            // mutant's case can't happen: so each id, by line, with how to propose it.
            let mut lines: Vec<usize> = mutants.iter().map(|(line, _)| *line).collect();
            lines.sort_unstable();
            lines.dedup();
            for line in &lines {
                let ids: Vec<&str> = mutants
                    .iter()
                    .filter(|(at, _)| at == line)
                    .map(|(_, id)| id.as_str())
                    .collect();
                let _ = writeln!(
                    quoted,
                    "  or propose{}: {}",
                    if lines.len() == 1 {
                        String::new()
                    } else {
                        format!(" (line {line})")
                    },
                    view.command("propose", &ids.join(","))
                );
            }
        }
        // As the Java edition's: an assertion to start each function's first test with.
        for assertion in view.starting_points(STARTING_POINTS_SHOWN) {
            let _ = writeln!(quoted, "  start with: {assertion}");
        }
    }
    // The const code no run can switch, by its items, and the code this build doesn't have, by
    // its cfg: the project's text, so in the fence, which opens for them alone when nothing was
    // missed.
    let code: Vec<String> = not_mutated_const(&report.found.not_mutated_const)
        .into_iter()
        .chain(not_built(report))
        .collect();
    if !code.is_empty() {
        let _ = writeln!(quoted, "\n{}", code.join("\n"));
    }
    if !quoted.is_empty() {
        out.push_str(&untrusted::fence(&quoted));
    }
    out
}

/// `reports: target/mutastic/mutation.json · target/mutastic/mutation.html`: the files the run
/// wrote, as the summary's Reports row names them, each from where mutastic runs with what can't be
/// seen escaped, as the Java edition says it. An agent that isn't told of them runs again to get
/// one. Nothing when none was written (`--report=none`).
fn agent_reports<E: Reporting>(report: &Report<E>) -> String {
    if report.written.is_empty() {
        return String::new();
    }
    let files: Vec<String> = report
        .written
        .iter()
        .map(|file| untrusted::escape(&files::from_here(file)))
        .collect();
    format!("reports: {}\n", files.join(" · "))
}

/// A run of mutants asked for by id, for an agent: each one's fate is the verdict, not a score,
/// and a missed one has the rules and its entry, as the Java edition gives them.
fn agent_fates<E: Reporting>(view: &View<E>, words: Vocabulary) -> String {
    let fates: Vec<String> = view
        .results
        .iter()
        .map(|result| {
            let id = &view.mutant(result).id;
            let fate = match result.status {
                Status::Killed => format!(
                    "is {} by {}{}",
                    words.detected(),
                    untrusted::value(result.killed_by.as_deref().unwrap_or("a test")),
                    view.catch_said(result)
                ),
                Status::Timeout => format!("is {}: {}", words.detected(), timed_out::<E>(result)),
                Status::Survived => format!("is still {}", words.undetected()),
                Status::NoCoverage => match view.only_flaky(result) {
                    Some(said) => format!("isn't covered: {said}"),
                    None => "isn't reached by any test".to_string(),
                },
                Status::Ignored => format!(
                    "is skipped: {}",
                    untrusted::value(result.reason.as_deref().unwrap_or_default())
                ),
                Status::RuntimeError => format!(
                    "crashes where a crash proves nothing ({}): it's left out of the score",
                    untrusted::value(result.reason.as_deref().unwrap_or_default())
                ),
                Status::NotReached => format!("isn't reached: {}", crate::status::NOT_REACHED),
            };
            let mut out = format!("mutastic: {id} {fate}\n");
            if result.status == Status::Survived {
                let _ = writeln!(
                    out,
                    "rules: {RULE}; a fix counts when `{}` passes\n",
                    view.command("verify", id)
                );
                let entry = Entry {
                    main: result,
                    also: Vec::new(),
                };
                // The entry quotes the code and the test run: fenced, as the whole run's are.
                out.push_str(&untrusted::fence(&agent_entry(view, &entry, words)));
            }
            if only_failing::is_only_failing(result) {
                out.push_str(&untrusted::fence(&only_failing::agent_card(
                    view, result, words,
                )));
            }
            out
        })
        .collect();
    fates.join("\n")
}

/// `PASS` or `FAIL`; with `--fail-on-new`, the new misses that decided it.
fn agent_verdict<E: Reporting>(report: &Report<E>) -> String {
    if !report.failing_alone().is_empty() {
        return "FAIL (a test that caught mutants fails on its own, with no mutant in)".into();
    }
    match &report.fail_on_new {
        Some(judged) => judged.verdict(report),
        None if report.passed() => "PASS".into(),
        None => "FAIL".into(),
    }
}

fn agent_entry<E: Reporting>(view: &View<E>, entry: &Entry, words: Vocabulary) -> String {
    let result = entry.main;
    let mutant = view.mutant(result);
    let advice = view.advice(result);
    let ids = id_list(view, entry);
    let shown = view.changed_lines(mutant);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} {}: {}",
        words.undetected(),
        mutant.id,
        advice.headline
    );
    let _ = writeln!(out, "   at {}:{}", view.file(mutant), mutant.line);
    for line in &shown.before {
        let _ = writeln!(out, "   - {line}");
    }
    for line in &shown.after {
        let _ = writeln!(out, "   + {line}");
    }
    let _ = writeln!(out, "   operator: {}", mutant.operator);
    for other in &entry.also {
        let _ = writeln!(
            out,
            "   also {} {}: {}",
            words.undetected(),
            view.id(other),
            view.advice(other).headline
        );
        let other_shown = view.changed_lines(view.mutant(other));
        if other_shown.after.is_empty() {
            let _ = writeln!(out, "     change: {}", view.advice(other).change);
        }
        for line in &other_shown.after {
            let _ = writeln!(out, "     + {line}");
        }
    }
    let _ = writeln!(
        out,
        "   covered by: {}; all still pass with the change{}{}{}",
        covering(&result.covered_by),
        result
            .unconfirmed
            .as_deref()
            .map_or(String::new(), |test| format!(" ({})", failed_once(test))),
        result
            .false_catch_by
            .as_deref()
            .map_or(String::new(), |test| format!(" ({})", false_catch(test))),
        result
            .flaky_catch_by
            .as_deref()
            .map_or(String::new(), |test| format!(" ({})", flaky_catch(test)))
    );
    for note in &advice.notes {
        let _ = writeln!(out, "   evidence: {note}");
    }
    let each = view.each_mutant(entry);
    let own = each.iter().filter(|(_, test)| test.is_some()).count() > 1;
    let fix = if own {
        each_help(&each)
    } else {
        advice.help.as_str()
    };
    let _ = writeln!(out, "   fix: {fix}");
    for (result, test) in &each {
        if own {
            let help = &view.advice(result).help;
            let _ = writeln!(out, "   fix for {}: {help}", view.id(result));
        }
        if let Some(test) = test {
            let _ = writeln!(out, "   test to add in {}:", test.place);
            for line in &test.lines {
                let _ = writeln!(out, "     {line}");
            }
            let _ = writeln!(out, "     // {CHECK_TODAY}");
        }
    }
    let _ = writeln!(out, "   done when: {} passes", view.command("verify", &ids));
    let _ = writeln!(out, "   reproduce: {}", view.command("run", &ids));
    let _ = writeln!(out, "   or propose: {}", view.command("propose", &ids));
    out
}

/// `run-started`: the package, the rules for agents, and what decides a mutant's meaning, so runs
/// can be compared: the edition's `own` fields (the Rust edition's, the build's settings and how
/// unsafe code was treated), the share, the lines asked for and the property tests.
pub fn run_started<E: Reporting>(
    package: &str,
    own: serde_json::Map<String, Value>,
    share: Option<serde_json::Value>,
    at: &[String],
    properties: Option<serde_json::Value>,
) -> serde_json::Value {
    let mut fields = serde_json::Map::new();
    fields.insert("project".into(), json!(package));
    fields.insert("rule".into(), json!(RULE));
    fields.insert("decline".into(), json!(DECLINE));
    fields.extend(own);
    let mut started =
        tastic_output::envelope::event(SCHEMA, E::NAME, "run-started", Value::Object(fields));
    if let Some(share) = share {
        started["share"] = share;
    }
    if !at.is_empty() {
        started["at"] = json!(at);
    }
    // The property tests' frameworks, and the seed mutastic drew their cases from: a run with
    // another seed is a different run.
    if let Some(properties) = properties {
        started["propertyTests"] = properties;
    }
    started
}

/// With `--at`, the lines asked for, each `PATH:LINE` or `PATH:FROM-TO` from the workspace.
fn at_typed<E: Reporting>(report: &Report<E>) -> Vec<String> {
    report.at.iter().map(crate::at::Lines::typed).collect()
}

/// The `mutastic.events/v1` stream.
fn jsonl<E: Reporting>(report: &Report<E>) -> String {
    let view = View::of(report, false);
    let mut lines = Vec::new();
    // Streamed as the build finished, when the run's progress went out live.
    if !report.streamed {
        lines.push(run_started::<E>(
            &report.project.package,
            E::run_fields(&report.ext),
            report.share.as_ref().map(crate::run::Tag::json),
            &at_typed(report),
            E::property_tests(&report.project),
        ));
    }
    // A mutant run again without a test that fails on its own gives its first result here, and its
    // last in a `mutant-revised`, which replaces it, as the Java edition sends them. Each first
    // result went out live, as its mutant finished, when the run's progress did.
    for result in report.results.iter().filter(|_| !report.streamed) {
        let first = report.revised.get(&result.mutant).unwrap_or(result);
        lines.push(mutant_event(&view, first));
    }
    for result in &report.results {
        if report.revised.contains_key(&result.mutant) {
            let mut revised = mutant_event(&view, result);
            revised["reason"] = json!("mutant-revised");
            lines.push(revised);
        }
    }
    let mut finished = tastic_output::envelope::event(
        SCHEMA,
        E::NAME,
        "run-finished",
        json!({
            "toolchain": { "name": E::toolchain(&report.ext).0, "version": E::toolchain(&report.ext).1 },
            "mutants": report.results.len(),
        }),
    );
    for status in [
        Status::Killed,
        Status::Survived,
        Status::Timeout,
        Status::NoCoverage,
        Status::Ignored,
        Status::RuntimeError,
        Status::NotReached,
    ] {
        finished[status.event_name()] = json!(report.count(status));
    }
    finished["notMutated"] = json!({
        "unsafe": report.found.not_mutated_unsafe,
        "cfg": report.found.not_built.values().sum::<usize>(),
        "const": report.found.not_mutated_const.values().sum::<usize>(),
        "constIn": report
            .found
            .not_mutated_const
            .iter()
            .map(|(item, count)| json!({ "item": item, "mutants": count }))
            .collect::<Vec<_>>(),
    });
    finished["score"] = report.score().map_or(Value::Null, |s| json!(round1(s)));
    finished["threshold"] = if report.threshold.fract() == 0.0 {
        json!(report.threshold as i64)
    } else {
        json!(report.threshold)
    };
    finished["passed"] = json!(report.passed());
    if let Some(judged) = &report.fail_on_new {
        finished["failOnNew"] = json!(true);
        finished["newMisses"] = json!(judged.new_misses(report));
        finished["inBaseline"] = json!(judged.in_baseline(report));
    }
    // A run of the mutants on some lines: the lines asked for. One of mutants asked for by id: the
    // first one found, as the Java edition gives it.
    if !report.at.is_empty() {
        finished["at"] = json!(at_typed(report));
    } else if report.only {
        finished["only"] = report
            .results
            .first()
            .map_or(Value::Null, |result| json!(view.mutant(result).id));
    }
    finished["coveredScore"] = report
        .covered_score()
        .map_or(Value::Null, |s| json!(round1(s)));
    if none_reached(report) {
        finished["noTestReached"] = json!(true);
    }
    finished["tests"] = json!(report.tests);
    finished["workers"] = json!(report.workers);
    // A Rust worker is a thread, never stopped and started again: as many start as run.
    finished["workersStarted"] = json!(report.workers);
    finished["coverageMs"] = json!(report.coverage.as_millis() as u64);
    finished["flaky"] = json!(report.flaky.iter().map(|f| &f.test).collect::<Vec<_>>());
    // A Rust test fails with a panic, not a chain of exceptions, so `failure` is empty and
    // nothing came from outside the code.
    finished["flakyEvidence"] = json!(report.flaky.iter().map(flaky_evidence).collect::<Vec<_>>());
    // mutastic.yaml's with their reasons, then the command line's, with none.
    finished["testsLeftOut"] = json!(report
        .left_out
        .iter()
        .map(|test| {
            json!({
                "test": test.test,
                "reason": test.reason,
                "matched": test.matched,
                "maybe": test.maybe,
            })
        })
        .collect::<Vec<_>>());
    // Under other operators, nothing was compared: the event has no comparison, as with no last run.
    if let Some(found) = report
        .comparison
        .as_ref()
        .filter(|found| found.other_operators.is_none())
    {
        finished["previousScore"] = found
            .previous_score
            .map_or(Value::Null, |s| json!(round1(s)));
        finished["sameCodeAsLastRun"] = json!(found.same_code);
        finished["sameMutasticAsLastRun"] = json!(found.same_tool);
        finished["changedSinceLastRun"] = json!(found
            .flips
            .iter()
            .map(|flip| {
                let mut entry = json!({
                    "id": flip.id,
                    "before": flip.before.schema_name(),
                    "after": flip.after.schema_name(),
                });
                if let Some(test) = &flip.caught_by {
                    entry["caughtBy"] = json!(test);
                }
                entry
            })
            .collect::<Vec<_>>());
    }
    finished["likelyFlaky"] = json!(accused(report));
    if !report.watched.is_empty() {
        finished["watched"] = json!(watched_json(report));
    }
    if !report.order_dependent.is_empty() {
        finished["orderDependent"] = order_dependent_json(&report.order_dependent);
    }
    if !report.left_files.is_empty() {
        finished["leftFiles"] = left_files_json(&report.left_files);
    }
    finished["unrelatedCatches"] = json!(unrelated_catches(report)
        .into_iter()
        .map(|note| json!({
            "test": note.test,
            "failure": note.failure,
            "mutants": note.mutants,
        }))
        .collect::<Vec<_>>());
    if let Some(scope) = &report.scope {
        finished["scope"] = json!({
            "since": scope.since,
            "fileCount": scope.files,
            "lineCount": scope.lines,
        });
    }
    finished["reports"] = json!(report.reports);
    if let Some(audit) = audit::AridAudit::of(report) {
        finished["aridAudit"] = audit.event();
    }
    finished["staleIgnores"] = json!(report.stale_ignores);
    finished["hints"] = json!(report
        .hints
        .iter()
        .map(crate::hints::Hint::json)
        .collect::<Vec<_>>());
    finished["build"] = json!({
        "rounds": report.rounds,
        "unviable": report
            .results
            .iter()
            .filter(|r| r.status == Status::Ignored && skip_kind(r) == "unviable")
            .count(),
        // How long reading, finding and building took, before the coverage pass: what a run put
        // together from shares shows as its setup.
        "setupMs": report.setup.as_millis() as u64,
    });
    finished["durationMs"] = json!(report.took.as_millis() as u64);
    finished["sleptMs"] = json!(report.slept.as_millis() as u64);
    lines.push(finished);
    lines
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>()
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// A mutant's `mutant-finished`, as it finishes, for the live events: `found` holds the mutant,
/// and `project` is the package the run is of.
pub fn mutant_finished<E: Reporting>(
    found: &Crate<E>,
    project: &crate::project::Project<E>,
    result: &MutantResult,
) -> Value {
    let view = View {
        found,
        project,
        results: std::slice::from_ref(result),
        shown: false,
        each: false,
        likely_flaky: &[],
    };
    mutant_event(&view, result)
}

/// What a change swaps the token at its caret for, when it swaps one: `>` for `>=`.
fn token(change: &Change) -> Option<&str> {
    match change {
        Change::Boundary { after, .. }
        | Change::Reversed { after, .. }
        | Change::Connector { after, .. }
        | Change::Math { after, .. }
        | Change::Swapped { after, .. }
        | Change::Replaced { after, .. }
        | Change::Compared { after, .. } => Some(after),
        _ => None,
    }
}

/// Whether writing `token` over its range makes the source `claim` does, but for brackets.
fn same_but_brackets(
    text: &str,
    claim: &(Range<usize>, String),
    token: (&Range<usize>, &str),
) -> bool {
    let (span, with) = claim;
    let (caret, after) = token;
    let region = span.start.min(caret.start)..span.end.max(caret.end);
    let written = |range: &Range<usize>, by: &str| {
        let mut local = text[region.clone()].to_string();
        local.replace_range(range.start - region.start..range.end - region.start, by);
        local.replace(['(', ')'], "")
    };
    written(caret, after) == written(span, with)
}

fn mutant_event<E: Reporting>(view: &View<E>, result: &MutantResult) -> Value {
    let mutant = view.mutant(result);
    let function = &view.found.functions[mutant.function];
    let advice = view.advice(result);
    // `original` is the source the claim replaces and `replacement` what it writes there, so
    // writing `replacement` over `original` at `location` makes the mutant's source, as in the
    // Java edition: a token, a condition, a returned expression, a call taken out, a body.
    // A token swapped where the caret is stays that token, `>=` to `>`, as the Java edition
    // gives it, where it makes what the claim does but for the brackets the claim adds to keep
    // precedence; anything else is the claim's whole span.
    let text = view.text(mutant);
    let claim = mutant.claim();
    let (claimed, replacement) = match token(&mutant.change) {
        Some(after) if same_but_brackets(text, &claim, (&mutant.caret, after)) => {
            (mutant.caret.clone(), after.to_string())
        }
        _ => claim,
    };
    let at = files::position(text, claimed.start);
    let mut mutation = json!({
        "original": &text[claimed],
        "replacement": replacement,
    });
    mutation["description"] = json!(advice.change);
    // `applied` is the change as the engine makes it, and at what level: here, to the source, the
    // whole site before and after, which no other field has for every change.
    mutation["applied"] = json!({
        "level": "source",
        "text": format!("{} -> {}", sites_plain(&text[mutant.site.clone()]), mutant.replacement),
    });
    let mut event = tastic_output::envelope::event(
        SCHEMA,
        E::NAME,
        "mutant-finished",
        json!({
            "id": mutant.id,
            "fingerprint": mutant.fingerprint,
            "status": result.status.schema_name(),
            "operator": mutant.operator,
            "location": {
                "file": view.file(mutant),
                "line": at["line"],
                "column": at["column"],
                // The schema's names: the item that holds the function (`pricing::Pricing`), and
                // the function.
                "class": function.path.rsplit_once(E::PATH_SEPARATOR).map_or(E::crate_name(view.project), |(holder, _)| holder),
                "method": function.name,
            },
            "mutation": mutation,
        }),
    );
    if let (Some(docs), Some(fields)) = (E::operator_url(mutant.operator), event.as_object_mut()) {
        // Beside the operator it describes, as the Java edition writes it.
        let at = fields
            .keys()
            .position(|key| key == "operator")
            .map_or(fields.len(), |operator| operator + 1);
        fields.shift_insert(at, "docs".to_string(), json!(docs));
    }
    // A timeout's note is the cards' and the report's: the events say why only of the statuses
    // their schema names.
    if let Some(reason) = result
        .reason
        .as_ref()
        .filter(|_| result.status != Status::Timeout)
    {
        event["statusReason"] = json!(reason);
        if result.status == Status::Ignored {
            event["skipKind"] = json!(skip_kind(result));
            if let Some(rule) = E::arid_rule(reason) {
                event["skipRule"] = json!(rule.id());
            }
        }
    }
    if let Some(partner) = crate::sites::partner_of(mutant) {
        event["sameAs"] = json!(partner);
    }
    if let Some(near) = mutant.near_unsafe {
        event["nearUnsafe"] = json!(near);
    }
    event["coveredBy"] = json!(result.covered_by);
    if !result.covered_only_by.is_empty() {
        event["coveredOnlyBy"] = json!(result.covered_only_by);
    }
    if let Some(test) = &result.killed_by {
        event["caughtBy"] = json!(test);
    }
    if let Some(name) = &result.killed_by_display_name {
        event["caughtByDisplayName"] = json!(name);
    }
    if let Some(failure) = &result.killed_with {
        event["caughtWith"] = json!(failure);
    }
    if let Some(case) = E::caught_case(view.project, result) {
        event["caughtCase"] = json!({"test": case.test, "index": case.index, "name": case.name});
    }
    if let Some(input) = &result.killed_input {
        event["caughtInput"] = json!(input);
    }
    if !result.killed_by_all.is_empty() {
        event["caughtByAll"] = json!(result.killed_by_all);
    }
    if let Some(origin) = &result.failure_origin {
        event["failureOrigin"] = json!(origin);
    }
    if let Some(test) = &result.unconfirmed {
        event["unconfirmedCatchBy"] = json!(test);
    }
    if let Some(test) = &result.false_catch_by {
        event["falseCatchBy"] = json!(test);
    }
    if let Some(test) = &result.flaky_catch_by {
        event["flakyCatchBy"] = json!(test);
    }
    if let Some(inputs) = inputs(result) {
        event["inputs"] = inputs;
    }
    // In the Java edition's order: the suggestion with the inputs it came from, then the counts,
    // then what to do.
    let missed = result.status == Status::Survived;
    if let Some((test, found)) = missed.then(|| suggested(view, result)).flatten() {
        event["suggestedTest"] = test;
        if let Some(found) = found {
            event["suggestion"] = found;
        }
    }
    // A mutant no test reaches has no test to add, only the call its starting point was found
    // by, as the Java edition writes it: what a share's events need to say `try:` again.
    let function = &view.found.functions[mutant.function];
    if let (Some(_), Some(found)) = (view.starting_point(result), &result.suggestion) {
        if let Some(call) = E::starting_call(function, found) {
            event["suggestion"] = suggestion(view, result, found, &call);
        }
    }
    event["testsRun"] = json!(result.tests_run);
    event["durationMs"] = json!(result.took.as_millis() as u64);
    if let Some(limit) = result.limit.filter(|_| result.status == Status::Timeout) {
        event["limitMs"] = json!(limit.as_millis() as u64);
    }
    if missed {
        event["doneWhen"] = json!(format!("{} passes", view.command("verify", &mutant.id)));
        event["reproduce"] = json!(view.command("run", &mutant.id));
        event["ignore"] = json!(view.command("ignore", &mutant.id));
        event["propose"] = json!(view.command("propose", &mutant.id));
        let entry = Entry {
            main: result,
            also: Vec::new(),
        };
        // A machine format: the standard words, whatever the vocabulary.
        event["rendered"] = json!(agent_entry(view, &entry, Vocabulary::Plain));
    }
    if only_failing::is_only_failing(result) {
        event["rendered"] = json!(only_failing::agent_card(view, result, Vocabulary::Plain));
    }
    event
}

/// The whole numbers each parameter was called with, as the events and `mutation.json` give them:
/// `{"total": [50, 250]}`; `None` when none were seen.
fn inputs(result: &MutantResult) -> Option<Value> {
    (!result.inputs.is_empty()).then(|| {
        json!(result
            .inputs
            .iter()
            .map(|(name, values)| (
                name.clone(),
                json!(values.iter().map(|v| whole_number(*v)).collect::<Vec<_>>())
            ))
            .collect::<serde_json::Map<_, _>>())
    })
}

/// A missed mutant's `suggestedTest`, as its event and `mutation.json` give it, with the call it
/// was found by ([`suggestion`]) when that's known.
fn suggested<E: Reporting>(
    view: &View<E>,
    result: &MutantResult,
) -> Option<(Value, Option<Value>)> {
    let test = view.suggested_test(result, false)?;
    let shown = json!({
        "testClass": test.module,
        "name": test.name,
        "code": test.lines.join("\n"),
        "call": test.call,
        "today": test.today,
        "withMutant": test.mutated,
    });
    let found = result
        .suggestion
        .as_ref()
        .map(|found| suggestion(view, result, found, &test.call));
    Some((shown, found))
}

/// The call a suggested test was found by, whole, as the Java edition writes it: what a share's
/// events need for the card to be written again from them. The receiver's numbers come first in
/// what the probe found, then the function's own.
fn suggestion<E: Reporting>(
    view: &View<E>,
    result: &MutantResult,
    found: &Suggestion,
    call: &str,
) -> Value {
    let mutant = view.mutant(result);
    let shape = E::call_shape(&view.found.functions[mutant.function]);
    let receiver = shape.as_ref().and_then(|shape| shape.receiver.as_ref());
    let taken = receiver.map_or(0, |(_, parameters)| parameters.len());
    let (made, own) = found.values.split_at(taken.min(found.values.len()));
    let numbers =
        |values: &[i128]| -> Vec<Value> { values.iter().map(|v| whole_number(*v)).collect() };
    let mut value = json!({
        "call": call,
        "parameters": shape.as_ref().map_or_else(Vec::new, |shape| shape.parameters.clone()),
        "arguments": numbers(own),
        "receiver": receiver.map_or_else(Vec::new, |(type_name, parameters)| vec![json!({
            "type": type_name,
            "arguments": numbers(made),
            "parameters": parameters,
        })]),
        "today": found.today,
        "withMutant": found.mutated,
    });
    // The value the call is at the edge of, when the source names it: what the test is named for.
    if let Some(named) = view.named(result) {
        let mut said = json!({ "name": named.name, "note": named.note });
        if let Some(local) = &named.local {
            said["local"] = json!(local);
        }
        if !named.meaning.is_empty() {
            said["meaning"] = json!(named.meaning);
        }
        value["named"] = said;
    }
    if let Some(test) = &found.built_by {
        value["builtBy"] = json!(test);
    }
    value
}

/// Source text on one line, whitespace collapsed.
fn sites_plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How the last full run went for a mutant, from its `mutation.json`: its status, and the test
/// that caught it if one did.
pub struct LastRun {
    /// Its status, as `mutation.json` writes it.
    pub status: String,
    /// The test that caught it, if one did.
    pub caught_by: Option<String>,
    /// The name the catching test's code gives it to be shown by, when it gives one.
    pub caught_by_display_name: Option<String>,
}

/// The last full run's result for `id`, from the `mutation.json` it left in `target/mutastic`.
pub fn last_run(report_file: &std::path::Path, id: &str) -> Option<LastRun> {
    let text = std::fs::read_to_string(report_file).ok()?;
    let document: Value = serde_json::from_str(&text).ok()?;
    document["files"]
        .as_object()?
        .values()
        .flat_map(|file| file["mutants"].as_array().cloned().unwrap_or_default())
        .find(|mutant| mutant["id"] == id)
        .map(|mutant| LastRun {
            status: mutant["status"].as_str().unwrap_or_default().to_string(),
            caught_by: mutant["killedBy"][0].as_str().map(str::to_string),
            caught_by_display_name: mutant["mutastic"]["caughtByDisplayName"]
                .as_str()
                .map(str::to_string),
        })
}

/// The result `explain` shows: its mutant's, or for a twin that of the mutant it's the same as,
/// which ran for it.
fn explained_result<E: Reporting>(report: &Report<E>) -> Option<&MutantResult> {
    let first = report.results.first()?;
    let runs = crate::sites::partner_of(&report.found.mutants[first.mutant]);
    Some(
        runs.and_then(|id| {
            report
                .results
                .iter()
                .find(|result| report.found.mutants[result.mutant].id == id)
        })
        .unwrap_or(first),
    )
}

/// How a timed-out mutant's tests ran out of time: they stopped finishing in time, or ran for as
/// long as the ceiling lets one mutant's tests run ([`crate::limits`]).
pub fn timed_out<E: Reporting>(result: &MutantResult) -> String {
    match E::at_ceiling(result.reason.as_deref()) {
        Some(note) => format!("its tests {note}"),
        None => "its tests stopped finishing in time".to_string(),
    }
}

/// `explain`: one mutant in full whatever became of it, as the Java edition explains it: a miss
/// gets its card; anything else a card that says what happened instead, without help or a test to
/// add; then what the change is, its operator, its id, its site and how the last full run went.
pub fn explained<E: Reporting>(report: &Report<E>, last: Option<LastRun>, style: Style) -> String {
    let view = View::of(report, true);
    let mut out = String::new();
    let Some(result) = explained_result(report) else {
        return out;
    };
    if result.status == Status::Survived {
        card(
            &mut out,
            &view,
            &Entry {
                main: result,
                also: Vec::new(),
            },
            style,
        );
    } else {
        outcome_card(&mut out, &view, result, style);
    }
    about(&mut out, &view, result, last, style);
    out
}

fn outcome_card<E: Reporting>(
    out: &mut String,
    view: &View<E>,
    result: &MutantResult,
    style: Style,
) {
    let mutant = view.mutant(result);
    let advice = view.advice(result);
    let (label, outcome) = match result.status {
        Status::Killed => (
            style.label(
                &format!("✓ {}", style.words.detected().to_uppercase()),
                GREEN,
            ),
            format!(
                "caught by {}{}{}",
                untrusted::value(result.killed_by.as_deref().unwrap_or("a test")),
                view.catch_said(result),
                match result.killed_with.as_deref() {
                    Some(how) if how.starts_with("crash") => {
                        format!(", by a crash ({})", untrusted::value(how))
                    }
                    Some(how) if how.starts_with("exit: ") => format!(
                        ", by the process exiting with status {}",
                        untrusted::value(&how["exit: ".len()..])
                    ),
                    _ => String::new(),
                }
            ),
        ),
        Status::Timeout => (
            style.label(
                &format!("✓ {}", style.words.detected().to_uppercase()),
                GREEN,
            ),
            format!("{}, which counts as caught", timed_out::<E>(result)),
        ),
        Status::NoCoverage => (
            style.label("○ NOT COVERED", CYAN),
            if only_failing::is_only_failing(result) {
                crate::status::ONLY_FAILING.to_string()
            } else {
                view.only_flaky(result)
                    .unwrap_or_else(|| "no test reaches this line".to_string())
            },
        ),
        Status::RuntimeError => (
            style.label("SKIPPED", CYAN),
            format!(
                "crashed where a crash proves nothing: {}",
                untrusted::value(result.reason.as_deref().unwrap_or_default())
            ),
        ),
        Status::NotReached => (
            style.label("NOT REACHED", CYAN),
            crate::status::NOT_REACHED.to_string(),
        ),
        Status::Ignored | Status::Survived => (
            style.label("SKIPPED", CYAN),
            untrusted::value(result.reason.as_deref().unwrap_or_default()),
        ),
    };
    let _ = writeln!(out, "\n {label} {}", style.bold(&outcome));
    let docs = E::operator_url(mutant.operator);
    let g = frame(out, view, mutant, &advice, docs.as_deref(), false, style);
    before_and_after(out, &g, &view.changed_lines(mutant), style);
    operator_line(out, &g, mutant.operator, docs.as_deref(), style);
    // A note that says no test fails is a miss's, and this mutant wasn't missed.
    let mut notes: Vec<String> = advice
        .notes
        .iter()
        .filter(|note| !crate::words::says_missed(note))
        .cloned()
        .collect();
    if !result.covered_by.is_empty() {
        // Whether they still pass is a miss's to say: here, only which tests reach it.
        notes.push(format!("covered by {}", names(&result.covered_by)));
    }
    notes.extend(result.false_catch_by.as_deref().map(false_catch));
    notes.extend(result.flaky_catch_by.as_deref().map(flaky_catch));
    // Only failing tests reached it: what happened comes first, as its card has it.
    notes.splice(0..0, only_failing::said(result));
    for (index, note) in notes.iter().enumerate() {
        if index == 0 {
            let _ = writeln!(
                out,
                "{g}{} {}: {}",
                style.dim("="),
                style.blue(&style.bold("note")),
                style.code(note)
            );
        } else {
            let _ = writeln!(out, "{g}        {}", style.dim(&style.code(note)));
        }
    }
    if let Some(help) = only_failing::help(result) {
        let _ = writeln!(
            out,
            "{g}{} {}: {}",
            style.dim("="),
            style.green(&style.bold("help")),
            style.code(&help)
        );
    }
    let _ = writeln!(
        out,
        "\n{g}{} {}",
        style.dim("reproduce "),
        view.command("run", &mutant.id)
    );
}

/// What `About this mutant` says, a row at a time, in the words both the text and the
/// `mutant-explained` event give.
struct About<E: Reporting> {
    /// The code the change replaces, and what's put in its place.
    from: String,
    to: String,
    operator: String,
    operator_description: String,
    fingerprint: String,
    id: String,
    id_note: &'static str,
    function: String,
    site: String,
    /// Which site of its function it is, counting from 1 in source order.
    ordinal: usize,
    last: Option<LastRun>,
    last_words: String,
    /// The arid rule that skipped it, if one of mutastic's own did, and the `mutastic.yaml` text
    /// that runs it.
    arid: Option<(&'static E::Arid, String)>,
}

impl<E: Reporting> About<E> {
    fn of(view: &View<E>, result: &MutantResult, last: Option<LastRun>) -> About<E> {
        let mutant = view.mutant(result);
        let function = &view.found.functions[mutant.function];
        let text = view.text(mutant);
        let from = sites_plain(&text[mutant.site.clone()]);
        // What the operator does, as SARIF's rules and the docs say it, as the Java edition's
        // `explain` gives it; the change itself where neither has it.
        let operator_description =
            E::explanation(mutant.operator).unwrap_or_else(|| view.advice(result).change);
        // The function's sites in source order: a site with several mutants counts once.
        let sites: BTreeSet<usize> = view
            .found
            .mutants
            .iter()
            .filter(|other| other.function == mutant.function && other.file == mutant.file)
            .map(|other| other.site.start)
            .collect();
        let ordinal = sites.range(..mutant.site.start).count() + 1;
        About {
            site: format!(
                "`{from}` in {}, line {}, column {}: the function's site {ordinal}, counting from \
                 1 in source order",
                function.path, mutant.line, mutant.column
            ),
            ordinal,
            from,
            to: mutant.replacement.clone(),
            operator: mutant.operator.to_string(),
            operator_description,
            fingerprint: mutant.fingerprint.clone(),
            id: format!(
                "{}: `m` and the first 8 hex digits of its fingerprint, {}, a SHA-256 of the {}, function, operator, site and change",
                mutant.id,
                mutant.fingerprint,
                E::PACKAGE
            ),
            id_note: "no line number goes in, so the id stays the same when code above it moves",
            function: function.path.clone(),
            last_words: last_words::<E>(last.as_ref()),
            last,
            arid: result
                .reason
                .as_deref()
                .filter(|_| result.status == Status::Ignored)
                .and_then(E::arid_rule)
                .map(|rule| (rule, rule.bring_back(&function.path))),
        }
    }
}

impl<E: Reporting> About<E> {
    /// The same, its text of the project's (the code, names, what the last run says) as it's
    /// shown.
    fn shown(self) -> About<E> {
        let arid = self
            .arid
            .map(|(rule, _)| (rule, rule.bring_back(&untrusted::value(&self.function))));
        About {
            arid,
            from: untrusted::value(&self.from),
            to: untrusted::value(&self.to),
            operator_description: untrusted::escape(&self.operator_description),
            id: untrusted::escape(&self.id),
            function: untrusted::value(&self.function),
            site: untrusted::escape(&self.site),
            last_words: untrusted::escape(&self.last_words),
            ..self
        }
    }
}

/// What the last full run said of the mutant, in words.
fn last_words<E: Reporting>(last: Option<&LastRun>) -> String {
    match last {
        None => "none yet: `run` or `next` records one".to_string(),
        Some(run) => match run.status.as_str() {
            "Killed" => format!(
                "caught{}",
                run.caught_by
                    .as_ref()
                    .map(|test| format!(
                        " by {test}{}",
                        said_display_name::<E>(run.caught_by_display_name.as_deref())
                    ))
                    .unwrap_or_default()
            ),
            "Survived" => "missed: every covering test still passed".into(),
            "Timeout" => "caught: its tests ran out of time".into(),
            "NoCoverage" => "not covered: no test reached its line".into(),
            "RuntimeError" => "crashed where a crash proves nothing".into(),
            _ => "skipped".into(),
        },
    }
}

/// What the change replaces, in the text's words.
const CHANGE_NOTE: &str =
    "the code the switch puts in place of the original when this mutant is live";

/// The columns `explain`'s rows are wrapped at, their indent included, as in the Java edition.
const EXPLAIN_WIDTH: usize = 100;

/// Under the text after a row's label: `    = operator  `.
const EXPLAIN_INDENT: &str = "                ";

/// `About this mutant`: the change, the operator, the id, the site, and the last full run.
fn about<E: Reporting>(
    out: &mut String,
    view: &View<E>,
    result: &MutantResult,
    last: Option<LastRun>,
    style: Style,
) {
    let about = About::of(view, result, last).shown();
    let title = " About this mutant ";
    let _ = writeln!(
        out,
        "\n{}{}",
        style.bold(title),
        style.dim(&"─".repeat(66 - title.len()))
    );
    // Each row's text wrapped at 100 columns, its indent included, under the first line's text,
    // as the Java edition's `explain` writes it.
    let wrapped =
        |text: &str| tastic_output::layout::wrapped(text, EXPLAIN_WIDTH - EXPLAIN_INDENT.len());
    let row_styled = |out: &mut String,
                      label: &str,
                      first: String,
                      rest: Vec<String>,
                      shown: &dyn Fn(&str) -> String| {
        let first = wrapped(&first);
        let _ = writeln!(
            out,
            "    {} {}  {}",
            style.dim("="),
            style.blue(&style.bold(&format!("{label:<8}"))),
            shown(&first[0])
        );
        for line in &first[1..] {
            let _ = writeln!(out, "{EXPLAIN_INDENT}{}", shown(line));
        }
        for line in rest.iter().flat_map(|line| wrapped(line)) {
            let _ = writeln!(out, "{EXPLAIN_INDENT}{}", style.dim(&line));
        }
    };
    let row = |out: &mut String, label: &str, first: String, rest: Vec<String>| {
        row_styled(out, label, first, rest, &|line: &str| line.to_string());
    };
    row_styled(
        out,
        "change",
        format!("{} → {}", about.from, about.to),
        vec![CHANGE_NOTE.into()],
        &|line: &str| style.bold(line),
    );
    row(
        out,
        "operator",
        format!("{}: {}", about.operator, about.operator_description),
        // Its place in the docs is on the card, beside `= mutant` (decision 38).
        Vec::new(),
    );
    if let Some((rule, bring_back)) = &about.arid {
        row(
            out,
            "arid",
            format!("{}: {}", rule.id(), rule.description()),
            vec![
                format!("docs: {}", rule.url()),
                "to run it, add to mutastic.yaml:".into(),
            ],
        );
        // As it's to be copied: as it is.
        for line in bring_back.lines() {
            let _ = writeln!(out, "{}  {line}", " ".repeat(16));
        }
    }
    row(out, "id", about.id.clone(), vec![about.id_note.into()]);
    row(out, "site", about.site.clone(), Vec::new());
    row(out, "last run", about.last_words.clone(), Vec::new());
}

/// `explain --format=jsonl`: the events a run's `--format=jsonl` writes for the one mutant, then a
/// `mutant-explained` event with what `About this mutant` says, a field for each row, as the Java
/// edition writes it: `applied` is at the source level here, where Java's is at the bytecode.
pub fn explained_jsonl<E: Reporting>(report: &Report<E>, last: Option<LastRun>) -> String {
    let view = View::of(report, false);
    let mut out = jsonl(report);
    let Some(result) = explained_result(report) else {
        return out;
    };
    let about = About::of(&view, result, last);
    let mut event = tastic_output::envelope::event(
        SCHEMA,
        E::NAME,
        "mutant-explained",
        json!({
            "id": view.id(result),
            // As `mutation.applied` has it, at the source level, with what that level adds: the
            // Java edition's has the bytecode's.
            "applied": {
                "level": "source",
                "text": format!("{} -> {}", about.from, about.to),
                "original": about.from,
                "replacement": about.to,
                "description": CHANGE_NOTE,
            },
            "operator": { "id": about.operator, "description": about.operator_description },
            "fingerprint": about.fingerprint,
            "idDescription": about.id,
            "idNote": about.id_note,
            "site": { "ordinal": about.ordinal, "method": about.function, "description": about.site },
        }),
    );
    if let Some((rule, bring_back)) = &about.arid {
        event["arid"] = json!({
            "id": rule.id(),
            "description": rule.description(),
            "docs": rule.url(),
            "bringBack": bring_back,
        });
    }
    if let Some(last) = &about.last {
        let mut run = json!({ "status": last.status, "description": about.last_words });
        if let Some(caught_by) = &last.caught_by {
            run["caughtBy"] = json!(caught_by);
        }
        if let Some(name) = &last.caught_by_display_name {
            run["caughtByDisplayName"] = json!(name);
        }
        event["lastRun"] = run;
    }
    out.push_str(&event.to_string());
    out.push('\n');
    out
}

/// A whole number as JSON keeps it: within `i64`, or `u64` above it, as the events write inputs
/// and a suggestion's numbers. One beyond both, which only an `i128` or `u128` holds, is written
/// at the nearest end.
pub fn whole_number(value: i128) -> Value {
    match (i64::try_from(value), u64::try_from(value)) {
        (Ok(small), _) => json!(small),
        (_, Ok(large)) => json!(large),
        _ if value < 0 => json!(i64::MIN),
        _ => json!(u64::MAX),
    }
}

/// `` with `xs = [0, 0]` ``, as a line says the input after the test that caught a mutant, its
/// text shown as text; nothing when no input was named.
pub fn said_input(input: Option<&str>) -> String {
    input.map_or_else(String::new, |input| {
        format!(" with `{}`", untrusted::value(input))
    })
}

/// The first sentence of an explanation, for SARIF's `shortDescription`, as the Java edition cuts
/// it.
pub fn first_sentence(text: &str) -> &str {
    text.find(". ").map_or(text, |end| &text[..=end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Plain;

    /// A test the coverage pass stopped is called slow, with its times, and never flaky; the events
    /// say it only of one that was, and a merge of shares reads it back.
    #[test]
    fn a_test_stopped_at_the_limit_is_slow_not_flaky() {
        let stopped = crate::run::Stopped {
            limit: std::time::Duration::from_secs(300),
            passed_in: std::time::Duration::from_millis(270_400),
        };
        assert_eq!(
            stopped_line("search::climbs", &stopped),
            "search::climbs was stopped after 5m00s, the most a test gets, then passed in 4m30s \
             when run again; left out of this run. Make it faster"
        );
        let mut flaky = crate::run::Flaky {
            test: "search::climbs".to_string(),
            fails_alone: false,
            reaches: Vec::new(),
            reaches_in_test: Vec::new(),
            stopped: Some(stopped),
        };
        assert_eq!(
            flaky_evidence(&flaky),
            json!({
                "test": "search::climbs",
                "failure": [],
                "reaches": [],
                "reachesInTest": [],
                "stopped": {"limitMs": 300_000, "passedInMs": 270_400},
                "outside": false,
            })
        );
        flaky.stopped = None;
        flaky.fails_alone = true;
        let evidence = flaky_evidence(&flaky);
        assert_eq!(evidence["failsAlone"], true);
        assert_eq!(evidence.get("stopped"), None);
    }

    /// Const code's line counts its mutants, names the items with the most first, up to five, then
    /// how many more, with why none was made; nothing when there's none.
    #[test]
    fn const_code_is_counted_and_named_with_why() {
        let line = |items: &[(&str, usize)]| {
            not_mutated_const(
                &items
                    .iter()
                    .map(|(item, count)| (item.to_string(), *count))
                    .collect(),
            )
        };
        assert_eq!(line(&[]), None);
        assert_eq!(
            line(&[("LIMIT", 1)]).unwrap(),
            "not mutated: const (1), in `LIMIT` (1); const code is worked out when the crate \
             compiles, so a run can't switch it"
        );
        assert_eq!(
            line(&[
                ("a", 1),
                ("b", 3),
                ("c", 1),
                ("d", 2),
                ("e", 1),
                ("f", 1),
                ("g", 1)
            ])
            .unwrap(),
            "not mutated: const (10), in `b` (3), `d` (2), `a` (1), `c` (1), `e` (1) and 2 more; \
             const code is worked out when the crate compiles, so a run can't switch it"
        );
        assert!(line(&[("a\u{1b}[2J", 1)])
            .unwrap()
            .contains("`a\\x1b[2J` (1)"));
    }

    /// An order-dependent test's line names up to 3 of the tests before it, then how many more,
    /// and counts the mutants judged on the full suite (decision 39).
    /// A left-files line names up to two files and how many more, what the test failed with when
    /// the run said, and the mutants run again (decision 79).
    #[test]
    fn a_left_files_line_names_two_files_and_the_mutants_run_again() {
        let named = |files: &[&str], failure: &str, rerun: usize| crate::run::LeftFiles {
            test: "outbox::sends".to_string(),
            files: files.iter().map(|file| file.to_string()).collect(),
            failure: failure.to_string(),
            rerun: (0..rerun).map(|at| format!("m{at}")).collect(),
        };
        assert_eq!(
            left_files_line(&named(&["outbox.txt"], "panic", 1)),
            "outbox::sends failed on its own after the mutants (with panic) and passed in a clean \
             copy of the working directory, without outbox.txt: what earlier runs left there made \
             it fail; its catches don't count, as it may have failed for them with a mutant in \
             too, and the 1 mutant it reached ran again without it"
        );
        assert_eq!(
            left_files_line(&named(&["a.db", "b.db", "c.db", "d.db"], "", 3)),
            "outbox::sends failed on its own after the mutants and passed in a clean copy of the \
             working directory, without a.db, b.db and 2 more: what earlier runs left there made \
             it fail; its catches don't count, as it may have failed for them with a mutant in \
             too, and the 3 mutants it reached ran again without it"
        );
        assert_eq!(
            left_files_json(&[named(&["a.db"], "panic", 1)]),
            json!([{"test": "outbox::sends", "files": ["a.db"], "failure": "panic", "rerun": ["m0"]}])
        );
    }

    #[test]
    fn an_order_dependent_line_names_up_to_three_tests_before_it() {
        let line = |after: &[&str], mutants: usize| {
            order_dependent_line(&crate::run::OrderDependent {
                test: "t::b".to_string(),
                after: after.iter().map(|test| test.to_string()).collect(),
                mutants: (0..mutants).map(|m| format!("m{m}")).collect(),
            })
        };
        let rest = "when run without the full suite, with no mutant in;";
        assert_eq!(
            line(&["t::a"], 1),
            format!("t::b fails after t::a {rest} 1 mutant it failed against that way was judged on the full suite instead, and its other catches count")
        );
        assert!(line(&["a", "b"], 2).starts_with(&format!(
            "t::b fails after a and b {rest} 2 mutants it failed against that way were judged"
        )));
        assert!(line(&["a", "b", "c"], 1).starts_with("t::b fails after a, b and c when"));
        assert!(line(&["a", "b", "c", "d", "e"], 1)
            .starts_with("t::b fails after a, b, c and 2 more when"));
        assert!(line(&[], 1).starts_with(&format!("t::b fails {rest}")));
        assert!(line(&["a\x1b[2J"], 1).starts_with("t::b fails after a\\x1b[2J when"));
    }

    fn uncovered(mutant: usize) -> MutantResult {
        MutantResult {
            mutant,
            status: Status::NoCoverage,
            reason: None,
            covered_by: Vec::new(),
            killed_by: None,
            killed_by_display_name: None,
            killed_with: None,
            killed_input: None,
            killed_by_all: Vec::new(),
            unconfirmed: None,
            failure_origin: None,
            false_catch_by: None,
            flaky_catch_by: None,
            tests_run: 0,
            limit: None,
            took: std::time::Duration::ZERO,
            inputs: BTreeMap::new(),
            suggestion: None,
            by_assertion: false,
            covered_only_by: Vec::new(),
        }
    }

    fn named(test: &str, changed: &[&str], rerun: &[&str]) -> crate::run::LikelyFlaky {
        crate::run::LikelyFlaky {
            test: test.into(),
            by_reason: BTreeMap::from([(
                crate::run::Reason::NotRepeated,
                changed.iter().map(|id| id.to_string()).collect(),
            )]),
            rerun: rerun.iter().map(|id| id.to_string()).collect(),
        }
    }

    #[test]
    fn a_mutant_only_likely_flaky_tests_reached_says_which_and_why() {
        let one = [named("a::x\u{1b}[2J", &["m1"], &["m1", "m2"])];
        let two = [named("a::x", &[], &["m3"]), named("b::y", &["m3"], &["m3"])];
        let none = [named("b::y", &[], &["m4"]), named("a::x", &[], &["m4"])];

        assert_eq!(
            only_flaky(&one, "m1", &uncovered(0)).as_deref(),
            Some("only a::x\\x1b[2J reached it, and it's likely flaky: its catch didn't count")
        );
        assert_eq!(
            only_flaky(&one, "m2", &uncovered(0)).as_deref(),
            Some("only a::x\\x1b[2J reached it, and it's likely flaky: it was left out")
        );
        assert_eq!(
            only_flaky(&two, "m3", &uncovered(0)).as_deref(),
            Some("only a::x and b::y reached it, and they're likely flaky: their catches didn't count")
        );
        assert_eq!(
            only_flaky(&none, "m4", &uncovered(0)).as_deref(),
            Some("only b::y and a::x reached it, and they're likely flaky: they were left out")
        );
        let mut marked = uncovered(0);
        marked.flaky_catch_by = Some("b::y".into());
        assert_eq!(
            only_flaky(&none, "m4", &marked).as_deref(),
            Some("only b::y and a::x reached it, and they're likely flaky: their catches didn't count")
        );
        assert_eq!(only_flaky(&one, "m9", &uncovered(0)), None);
    }

    /// A failed run's event says its code, its first line, where it ran, and each command its
    /// message offers, with whether it runs as it is.
    #[test]
    fn a_failed_run_is_an_event_with_its_commands() {
        use crate::failure::Code;

        let bug =
            "internal error: index out of bounds, at src/engine.rs:12. That's a bug in mutastic";
        let event = run_failed::<Plain>(&Code::Internal.with(bug), ".", 2);
        assert_eq!(event["code"], "internal");
        assert_eq!(event["help"], json!([]));
        let guessed = "run has no option --formt. There's one called --format.\n  mutastic run --format=agent";
        let event = run_failed::<Plain>(&Code::UnknownOption.with(guessed), "no/such/dir", 2);
        assert_eq!(event["code"], "unknown-option");
        assert_eq!(
            event["message"],
            "run has no option --formt. There's one called --format."
        );
        assert_eq!(
            event["help"],
            json!([{"command": "mutastic run --format=agent", "applicability": "maybe"}])
        );
        assert_eq!(
            event["where"],
            json!({"directory": "no/such/dir", "path": null})
        );
        assert_eq!(event["rendered"], format!("mutastic: {guessed}\n"));
    }

    /// `MUTASTIC_PILLS` draws labels as the Java edition's `Style` does: square, rounded ends in
    /// the label's colour, or only the words in it.
    #[test]
    fn labels_are_drawn_as_the_pills_say() {
        let style = |labels| Style {
            color: true,
            labels,
            ..Style::default()
        };
        assert_eq!(
            style(Labels::Square).label("MISSED", "41"),
            "\x1b[41;30;1m MISSED \x1b[0m"
        );
        assert_eq!(
            style(Labels::Rounded).label("MISSED", "41"),
            "\x1b[31m\u{e0b6}\x1b[0m\x1b[41;30;1mMISSED\x1b[0m\x1b[31m\u{e0b4}\x1b[0m"
        );
        assert_eq!(
            style(Labels::Off).label("MISSED", "41"),
            "\x1b[1;31mMISSED\x1b[0m"
        );
        assert_eq!(Style::default().label("MISSED", "41"), "[MISSED]");
    }

    /// When the machine slept during the run, a line under Duration says how long, in the values'
    /// column. The Java edition's `HumanTextTest` is the same.
    #[test]
    fn the_duration_says_when_the_machine_slept() {
        use std::time::Duration;

        let style = Style::default();
        let phases = "setup 500ms, coverage 200ms, mutants 200ms";
        let rows = [
            (
                "Duration",
                duration_row(
                    Duration::from_millis(900),
                    phases,
                    Duration::from_secs(233),
                    style,
                ),
            ),
            ("Tests", "3 on a compiler 1.0 · 1 worker".to_string()),
        ];
        let mut out = String::new();
        write_rows(&mut out, &rows, style);

        assert_eq!(
            out,
            " Duration  900ms (setup 500ms, coverage 200ms, mutants 200ms)\n\
             \x20          The machine slept for 3m53s during the run, which Duration leaves out.\n\
             \x20   Tests  3 on a compiler 1.0 · 1 worker\n"
        );
        assert!(
            !duration_row(Duration::from_millis(900), phases, Duration::ZERO, style)
                .contains("slept")
        );
    }

    /// Each id the run has a page for is linked to it, as a word of its own; an id in a link's
    /// address, one in a longer word, and one with no page are left alone. The Java edition's
    /// `HumanTextTest` is the same.
    #[test]
    fn ids_link_to_their_pages() {
        let style = Style {
            links: true,
            ..Style::default()
        };
        let pages = std::path::Path::new("/work/target/mutastic/mutation-mutants");
        let ids: BTreeSet<&str> = ["m855c8e3c"].into_iter().collect();
        let text = "verify m855c8e3c · xm855c8e3c m0000000a \x1b]8;;file:///m855c8e3c\x1b\\a\x1b]8;;\x1b\\";

        assert_eq!(
            link_ids(text, pages, &ids, style),
            "verify \x1b]8;;file:///work/target/mutastic/mutation-mutants/m855c8e3c.html\x1b\\\
             m855c8e3c\x1b]8;;\x1b\\ · xm855c8e3c m0000000a \x1b]8;;file:///m855c8e3c\x1b\\a\
             \x1b]8;;\x1b\\"
        );
    }

    /// A report's path is the project's text: an ANSI escape in it is shown, not run, and the path
    /// is whole. The Java edition's `HumanTextTest` is the same.
    #[test]
    fn a_reports_path_shows_what_cant_be_seen() {
        let long = "x".repeat(untrusted::LONGEST);
        let file = std::path::PathBuf::from(format!("/work/a\x1b[2Jb/{long}.json"));
        let other = std::path::PathBuf::from("/work/target/mutastic/mutation.html");

        // Where the path starts depends on the platform (`/work` gains a drive on Windows): what's
        // held here is that what can't be seen is escaped, and that nothing is cut.
        let row = reports_row(&[file, other], Style::default());
        assert!(
            row.contains(&format!("/work/a\\x1b[2Jb/{long}.json · ")),
            "{row}"
        );
        assert!(
            row.ends_with("/work/target/mutastic/mutation.html"),
            "{row}"
        );
        assert!(!row.contains('\x1b'), "{row}");
    }

    #[test]
    fn an_ignore_is_counted_by_the_sort_it_was_given() {
        assert_eq!(
            summary_kind("equivalent: a `?` on a formatter"),
            "equivalent"
        );
        assert_eq!(
            summary_kind("user: unreachable: totals are tens (ignored)"),
            "ignored as unreachable"
        );
        assert_eq!(summary_kind("user: totals are tens (ignored)"), "ignored");
        assert_eq!(summary_kind(crate::parts::NONE_STARTED), "not run");
        assert_eq!(in_turn(&["check", "build"]), "check and build");
        assert_eq!(in_turn(&["build"]), "build");
        assert_eq!(
            in_turn(&["resolve", "build", "link"]),
            "resolve, build and link"
        );
        assert_eq!(
            summary_kind("user: protobuf output (rule `skip: shop::generated::**`)"),
            "user"
        );
    }

    #[test]
    fn a_forced_value_reads_as_itself_and_a_long_statement_is_cut() {
        assert_eq!(
            simplified("if !true && !(false) || !trueish {"),
            "if false && true || !trueish {"
        );
        let lines: Vec<String> = (1..=9).map(|n| format!("    {n},")).collect();
        let before: Vec<&str> = lines.iter().map(String::as_str).collect();
        let mut after = before.clone();
        after[8] = "    10,";
        let card = Shown::new(&before, &after);
        assert_eq!(card.after.first().map(String::as_str), Some("…"));
        assert_eq!(card.after.last().map(String::as_str), Some("10,"));
        assert_eq!(card.after.len(), Shown::MOST_LINES + 1);
    }
}
