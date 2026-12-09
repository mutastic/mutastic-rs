//! What a run finds in a project's source, as every edition has it: each mutant, the change it
//! makes and how it's written in, the functions they're in, and the files. An edition's parser
//! finds them; what an edition knows of a function besides is its own
//! ([`Extension::Function`]).

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;

use crate::edition::Extension;

/// The boundary operator, by the id every edition gives it: a card for a line leads with its
/// mutant, whose edge is the most exact thing to test.
pub const BOUNDARY: &str = "mutastic/boundary";
/// The operators that change a condition, whose mutants have an edge (`suggest::edge`).
pub const COMPARISON: &str = "mutastic/comparison";
pub const OTHER_COMPARISON: &str = "mutastic/other-comparison";
pub const REMOVE_CONDITIONAL: &str = "mutastic/remove-conditional";

/// What a mutant changes, with what the card needs to say about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// The edge of a comparison moved: `<` to `<=`.
    Boundary { before: String, after: String },
    /// A comparison reversed: `<` to `>=`, `==` to `!=`.
    Reversed { before: String, after: String },
    /// A condition that always holds, or never does.
    Always { condition: String, truth: bool },
    /// `&&` and `||`.
    Connector { before: String, after: String },
    /// An arithmetic operator to another.
    Math { before: String, after: String },
    /// A returned value to another.
    Returns { value: String },
    /// A name or operator to its counterpart: `starts_with` to `ends_with`, `any` to `all`.
    Swapped { before: String, after: String },
    /// A statement removed: `v.push(x);`.
    Removed { statement: String },
    /// An expression to another: `xs.iter().filter(p).count()` to `xs.iter().count()`.
    Replaced { before: String, after: String },
    /// A comparison to the one that agrees with it at its edge and on one side: `<` to `!=`, which
    /// differs only where `a > b` (`differs`).
    Compared {
        before: String,
        after: String,
        differs: String,
    },
    /// A parameter given another value as the function starts.
    Parameter { name: String, value: String },
    /// A match arm that no longer matches: its values go to the next arm that does.
    ArmRemoved { pattern: String },
    /// A function's whole body replaced by a value, or by nothing (`value` empty).
    Body { value: String },
}

/// How the schema writes a mutant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    /// In place of an expression, inside parentheses.
    Expression,
    /// In place of a statement, or a block-like expression standing as one: no parentheses.
    Statement,
    /// Code added at the site's start, which is empty. `{n}` in it is the switch's number.
    Insert { text: String },
    /// In place of a function's whole body, which must stay a block.
    Body,
}

/// One mutant: a change at one site, behind its own switch.
#[derive(Clone, Debug)]
pub struct Mutant {
    /// The switch's number at run time, from 1.
    pub ordinal: u32,
    pub id: String,
    pub fingerprint: String,
    pub operator: &'static str,
    pub change: Change,
    /// The file, relative to the workspace root.
    pub file: PathBuf,
    /// Bytes of the site in the original file.
    pub site: Range<usize>,
    /// Bytes to put a caret under, in the original file.
    pub caret: Range<usize>,
    /// The code that replaces the site when this mutant is live.
    pub replacement: String,
    /// The two sides of a binary operator, as written (whitespace collapsed).
    pub operands: Vec<String>,
    pub line: usize,
    pub column: usize,
    /// Index into `Crate::functions`.
    pub function: usize,
    /// Why this mutant is near unsafe code, when it is: it runs isolated, and a crash isn't
    /// counted as caught.
    pub near_unsafe: Option<&'static str>,
    pub form: Form,
    /// The edit the card claims, when it isn't the change's own (an arm deleted, for an arm the
    /// schema guards).
    pub claimed: Option<(Range<usize>, String)>,
    /// Why it isn't run, by its kind (`equivalent: …`): it's made, so it keeps its id, but it's
    /// out of the score and needs no test.
    pub skipped: Option<String>,
    /// What it does, as keys a mutant that always does the same shares: a twin.
    pub twin_keys: Vec<String>,
}

impl Mutant {
    /// The change the card claims, as an edit to the original text: the bytes to replace and
    /// what with. A truth test writes this into the source and checks the mutant behaves the same.
    pub fn claim(&self) -> (Range<usize>, String) {
        if let Some(claimed) = &self.claimed {
            return claimed.clone();
        }
        match &self.change {
            Change::Boundary { after, .. }
            | Change::Reversed { after, .. }
            | Change::Connector { after, .. }
            | Change::Swapped { after, .. }
            | Change::Compared { after, .. }
            | Change::Math { after, .. } => (self.caret.clone(), after.clone()),
            Change::Always { truth, .. } if self.replacement == truth.to_string() => {
                (self.site.clone(), truth.to_string())
            }
            Change::Always { .. } => (self.site.clone(), self.replacement.clone()),
            Change::Returns { value } => (self.site.clone(), value.clone()),
            // A block written where an expression starts would be read as a statement.
            Change::Replaced { .. } if self.replacement.starts_with('{') => {
                (self.site.clone(), format!("({})", self.replacement))
            }
            Change::Body { value } => (self.site.clone(), format!("{{ {value} }}")),
            Change::Removed { .. }
            | Change::Replaced { .. }
            | Change::Parameter { .. }
            | Change::ArmRemoved { .. } => (self.site.clone(), self.replacement.clone()),
        }
    }
}

/// A function with mutants in it.
#[derive(Clone, Debug)]
pub struct Function<X: Extension = ()> {
    pub ordinal: u32,
    /// `discount`, for the cards.
    pub name: String,
    /// `pricing::Pricing::discount`.
    pub path: String,
    /// The module, `pricing`.
    pub module: String,
    pub file: PathBuf,
    /// The function's bytes in the original file.
    pub range: Range<usize>,
    /// Where a statement can go at the top of its body.
    pub body_open: usize,
    /// Its whole-number parameters, by name and type, for "inputs seen".
    pub numbers: Vec<(String, String)>,
    /// Whether code outside the crate can call it, and so give it any input: `pub`, or a method of
    /// a trait's impl. The inputs of any other come from the crate's own callers.
    pub public: bool,
    /// What the edition knows of it besides: the Rust edition's, how a test calls it.
    pub ext: X::Function,
}

/// A source file and what was found in it.
#[derive(Clone, Debug)]
pub struct File {
    pub path: PathBuf,
    pub text: String,
    /// Lines left unmutated because the parser couldn't vouch for them.
    pub unparsed: Vec<(usize, usize)>,
}

/// Everything found in one crate.
#[derive(Clone, Debug)]
pub struct Crate<X: Extension = ()> {
    pub files: Vec<File>,
    pub functions: Vec<Function<X>>,
    pub mutants: Vec<Mutant>,
    /// Mutants not made because they'd be in or around unsafe code.
    pub not_mutated_unsafe: usize,
    /// Mutants not made because this build doesn't have their code, by the `cfg` that's off
    /// (`cfg(windows)`).
    pub not_built: BTreeMap<String, usize>,
    /// Mutants not made because their code is const, worked out as the crate compiles, where a
    /// run can't switch it: by the item they're in (`LIMIT`, `next_id`).
    pub not_mutated_const: BTreeMap<String, usize>,
}

/// Nothing found, whatever the edition's extension: its types needn't be [`Default`].
impl<X: Extension> Default for Crate<X> {
    fn default() -> Self {
        Crate {
            files: Vec::new(),
            functions: Vec::new(),
            mutants: Vec::new(),
            not_mutated_unsafe: 0,
            not_built: BTreeMap::new(),
            not_mutated_const: BTreeMap::new(),
        }
    }
}

pub fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

/// The 1-based line holding `offset`.
pub fn line_of(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|&start| start <= offset)
}

/// How a twin's skip starts: `twin: same as mb2f8ae57`.
pub const SAME_AS: &str = "twin: same as ";

/// The id of the mutant `mutant` is the same as, which runs for it, when it's a twin.
pub fn partner_of(mutant: &Mutant) -> Option<&str> {
    mutant.skipped.as_deref()?.strip_prefix(SAME_AS)
}
