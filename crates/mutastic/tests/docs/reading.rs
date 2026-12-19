//! What the docs' unit tests, `tests/docs.rs`, and their end-to-end ones, `tests/e2e/docs.rs`,
//! both read: the pages, their code blocks and anchors, and the workspace's Rust files and lint
//! tables.
#![allow(
    dead_code,
    reason = "each test crate that has this module uses only some of it"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "reads MUTASTIC_DOCS_WRITE, which writes the docs' copies again"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn docs() -> PathBuf {
    root().join("docs")
}

pub fn writing() -> bool {
    std::env::var_os("MUTASTIC_DOCS_WRITE").is_some()
}

pub fn pages() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "md") {
                out.push(path);
            }
        }
    }
    // The repository's own pages (the README, CONTRIBUTING and the rest), then the docs.
    let mut out: Vec<PathBuf> = std::fs::read_dir(root())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "md"))
        .collect();
    walk(&docs(), &mut out);
    out.sort();
    out
}

pub fn blocks(text: &str) -> Vec<Block> {
    let mut found = Vec::new();
    let mut marker = None;
    let mut offset = 0;
    let mut open: Option<(String, usize, Marker)> = None;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        match &open {
            None if trimmed.starts_with("```") => {
                let language = trimmed.trim_start_matches('`').to_string();
                open = Some((language, offset + line.len(), marker.take()));
            }
            None => {
                if let Some(comment) = trimmed
                    .strip_prefix("<!-- ")
                    .and_then(|rest| rest.strip_suffix(" -->"))
                {
                    if !comment.starts_with("wide: ") {
                        marker = comment
                            .split_once(": ")
                            .map(|(kind, value)| (kind.to_string(), value.to_string()));
                    }
                } else if !trimmed.is_empty() {
                    marker = None;
                }
            }
            Some((language, start, block_marker)) if trimmed == "```" => {
                found.push(Block {
                    marker: block_marker.clone(),
                    language: language.clone(),
                    text: *start..offset,
                });
                open = None;
            }
            Some(_) => {}
        }
        offset += line.len();
    }
    found
}

/// The lines of `text` without the indent they share.
pub fn dedent(lines: &[&str]) -> Vec<String> {
    let indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|line| line.get(indent..).unwrap_or("").to_string())
        .collect()
}

pub fn anchors(text: &str) -> BTreeSet<String> {
    let mut fenced = false;
    let mut found = BTreeSet::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced && line.starts_with('#') {
            found.insert(anchor(line.trim_start_matches('#')));
        }
    }
    found
}

/// The `[lints...]` tables of a manifest, each line of each kept as it is, in order.
pub fn lint_tables(manifest: &str) -> BTreeMap<String, Vec<String>> {
    let mut tables: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut table = None;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            table = line.contains("lints").then(|| line.to_string());
            if let Some(table) = &table {
                tables.entry(table.clone()).or_default();
            }
        } else if let (Some(table), false) = (&table, line.is_empty() || line.starts_with('#')) {
            tables.get_mut(table).unwrap().push(line.to_string());
        }
    }
    tables
}

/// Every Rust file under `dir`, `target/` left out.
pub fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() && !path.ends_with("target") {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    files
}

#[derive(Debug)]
pub struct Block {
    pub marker: Marker,
    pub language: String,
    /// Byte range of the block's text, between its fences.
    pub text: std::ops::Range<usize>,
}

/// GitHub's anchor for a heading: lowercase, spaces to `-`, other punctuation gone.
pub fn anchor(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// The operator families, each a page under `docs/operators/` with a file of its own in
/// `fixtures/operators/src/`, and the operators its run uses.
pub const FAMILIES: &[(&str, &str)] = &[
    ("conditions", "mutastic/boundary,mutastic/comparison,mutastic/other-comparison,mutastic/remove-conditional,mutastic/logical-connector"),
    ("arithmetic", "mutastic/math,mutastic/arithmetic-replacement,mutastic/other-arithmetic,mutastic/keep-operand,mutastic/remove-negation,mutastic/constant-value,mutastic/bitwise,library/unchecked-arithmetic,library/plain-division"),
    ("returns", "mutastic/return-value,mutastic/return-value(extended),mutastic/replace-body,mutastic/unwrap-try,mutastic/remove-throw"),
    ("calls", "mutastic/remove-void-call,mutastic/remove-discarded-call,mutastic/remove-assignment,mutastic/remove-field-write,mutastic/remove-struct-field"),
    ("arguments", "mutastic/omit-call,mutastic/swap-arguments,mutastic/drop-vararg,mutastic/null-parameter,mutastic/default-parameter,mutastic/boolean-constant"),
    ("library", "library/swap-string,library/swap-math,library/swap-index-of,library/reverse-ordering,library/swap-ends,mutastic/string-constant"),
    ("iterators", "stream/swap-match,stream/remove-stage,stream/remove-other-stage"),
    ("options", "optional/swap-present,optional/empty,optional/always-default,optional/no-default,optional/remove-filter"),
    ("control", "mutastic/remove-switch-arm,mutastic/swap-break"),
];

/// Fixtures the docs may quote: each is built by a run here, so what's quoted compiles.
pub const BUILT: &[&str] = &[
    "pricing",
    "checkout",
    "operators",
    "unsafety",
    "loops",
    "truth",
    "platforms",
    "const-code",
    "configured",
    "suggestions",
    "unreached",
    "ranking",
    "fastpath",
];

/// The blocks a page marks for checking, by the comment before them: `<!-- output: name -->`,
/// `<!-- from: path -->` or `<!-- added to: path -->`, and every Rust block. A `<!-- wide: why -->`
/// between the marker and the block is the docs site's width check's, and leaves the marker as it
/// is.
/// A block's marker: its kind (`output`, `from`, `added to`) and what it names.
pub type Marker = Option<(String, String)>;

/// The pages whose code is a test-first cycle on the pricing fixture, in the order they're worked:
/// the second starts where the first ends. The agent page adds no code of its own: it names the
/// first page's mutants, as an agent working that cycle meets them.
pub const CYCLES: &[&str] = &[
    "test-first.md",
    "test-first-refactor.md",
    "test-first-agent.md",
];

/// The coverage page, under `docs`, and the tests its steps change: the checkout fixture's, which
/// check too little until the page changes them.
pub const COVERAGE_PAGE: &str = "coverage-and-mutants.md";

pub const CHECKOUT_TESTS: &str = "fixtures/checkout/tests/checkout.rs";

/// The docs site's Rust section, published at the release the docs pin names, so a page added
/// since isn't live there yet: a page links to its copy here, which GitHub shows, and the site
/// maps that link to its own page. The section's front page is live at any pin, and the README
/// links it, as every edition's README links its docs.
pub const SITE_SECTION: &str = "https://docs.mutastic.io/rust/";
