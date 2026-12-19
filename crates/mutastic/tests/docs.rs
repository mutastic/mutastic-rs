//! The docs checked without running mutastic: each Rust example compiles, each link between pages
//! and to an operator's section resolves, each setting and variable read is documented and
//! declared, the commands' reference is the parser's declarations, and unsafe code stays in
//! tastic-terminal. What mutastic prints on the pages is checked by running it, in
//! `tests/e2e/docs.rs`.
#![allow(
    clippy::unwrap_used,
    reason = "a helper here asserts as the tests it serves do: a value that isn't there fails the test"
)]

use std::collections::BTreeSet;

#[path = "docs/reading.rs"]
mod reading;
use reading::*;

use mutastic::{engine, workspace};

#[test]
fn every_rust_example_is_compiled() {
    for page in pages() {
        let text = std::fs::read_to_string(&page).unwrap();
        for block in blocks(&text) {
            let body = &text[block.text.clone()];
            let place = format!("{} at byte {}", page.display(), block.text.start);
            match &block.marker {
                Some((kind, path)) if kind == "from" => {
                    let fixture = path
                        .strip_prefix("fixtures/")
                        .and_then(|rest| rest.split('/').next())
                        .unwrap_or_default();
                    assert!(
                        BUILT.contains(&fixture),
                        "{place}: quotes {path}, which no docs run builds"
                    );
                    let source = std::fs::read_to_string(root().join(path))
                        .unwrap_or_else(|_| panic!("{place}: no {path}"));
                    let file: Vec<&str> = source.lines().collect();
                    let quoted: Vec<&str> = body.lines().collect();
                    let want = dedent(&quoted);
                    let found = (0..file.len().saturating_sub(quoted.len()) + 1)
                        .any(|at| dedent(&file[at..at + quoted.len()]) == want);
                    assert!(found, "{place}: isn't in {path} word for word:\n{body}");
                }
                Some((kind, path)) if kind == "added to" || kind == "changed in" => {
                    let catching = kind == "added to"
                        && page.starts_with(docs().join("operators"))
                        && path.starts_with("fixtures/operators/src/");
                    let cycle = CYCLES.iter().any(|name| page == docs().join(name));
                    let started = kind == "added to" && page == docs().join("getting-started.md");
                    let covered = page == docs().join(COVERAGE_PAGE) && path == CHECKOUT_TESTS;
                    assert!(
                        path == "fixtures/pricing/src/lib.rs" && (started || cycle)
                            || catching
                            || covered,
                        "{place}: only the getting-started test, the test-first cycles' code, the \
                         coverage page's tests and the operators' tests that catch them are added \
                         and run"
                    );
                }
                _ => assert!(
                    block.language != "rust",
                    "{place}: a Rust block needs <!-- from: … -->, <!-- added to: … --> or \
                     <!-- changed in: … -->"
                ),
            }
        }
    }
}

/// Every link `explain`, a card and an event give to an operator's docs lands on its section: the
/// heading on its family's page, the family the operators fixture puts it in.
#[test]
fn every_operator_links_to_its_section_in_the_docs() {
    let page = format!("{}operators/", mutastic::commands::DOCS);
    let mut broken = Vec::new();
    for &operator in mutastic::sites::ALL {
        if operator == mutastic::sites::RETURN_VALUE_EXTENDED {
            continue;
        }
        let Some(url) = mutastic::operator_docs::url(operator) else {
            broken.push(format!("{operator}: no link"));
            continue;
        };
        let (family, fragment) = url
            .strip_prefix(&page)
            .and_then(|rest| rest.split_once("/#"))
            .unwrap();
        let text = std::fs::read_to_string(docs().join(format!("operators/{family}.md"))).unwrap();
        if !anchors(&text).contains(fragment) {
            broken.push(format!("{operator}: {url} (no such heading)"));
        }
        let listed = FAMILIES
            .iter()
            .find(|(_, operators)| operators.split(',').any(|listed| listed == operator));
        if listed.is_some_and(|(listed, _)| *listed != family) {
            broken.push(format!("{operator}: {url} (its fixture is in {listed:?})"));
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
fn every_link_between_pages_resolves() {
    let mut broken = Vec::new();
    for page in pages() {
        let text = std::fs::read_to_string(&page).unwrap();
        let mut rest = text.as_str();
        while let Some(at) = rest.find("](") {
            rest = &rest[at + 2..];
            let target = &rest[..rest.find(')').unwrap()];
            if target.starts_with(SITE_SECTION) && target != SITE_SECTION {
                broken.push(format!(
                    "{}: {target} (may not be live at the docs pin: link the page here)",
                    page.display()
                ));
                continue;
            }
            if target.starts_with("http") || target.starts_with("mailto:") {
                continue;
            }
            let (path, fragment) = target.split_once('#').unwrap_or((target, ""));
            let file = if path.is_empty() {
                page.clone()
            } else {
                page.parent().unwrap().join(path)
            };
            if !file.exists() {
                broken.push(format!("{}: {target}", page.display()));
                continue;
            }
            if !fragment.is_empty() && file.extension().is_some_and(|e| e == "md") {
                let linked = std::fs::read_to_string(&file).unwrap();
                if !anchors(&linked).contains(fragment) {
                    broken.push(format!("{}: {target} (no such heading)", page.display()));
                }
            }
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// Every setting the installer and the Java edition's fetch read is on their page.
#[test]
fn every_setting_read_is_documented() {
    let setting = regex::Regex::new(r"MUTASTIC_[A-Z_]+").unwrap();
    for (source, page) in [
        ("scripts/install.sh", "install.md"),
        ("scripts/install.ps1", "install.md"),
        ("crates/mutastic/src/java.rs", "editions.md"),
    ] {
        let read = std::fs::read_to_string(root().join(source)).unwrap();
        let shown = std::fs::read_to_string(docs().join(page)).unwrap();
        for name in setting.find_iter(&read) {
            assert!(
                shown.contains(&format!("`{}`", name.as_str())),
                "{source} reads {}, which {page} doesn't name",
                name.as_str()
            );
        }
    }
}

/// `docs/commands.json`, the docs site's command reference, and `docs/reference/commands.md`, the
/// repository's, are what the parser's declarations write, and every id their examples name is a
/// mutant of the pricing fixture.
#[test]
fn the_commands_reference_is_the_parsers_declarations() {
    let now = mutastic::commands::json();
    for (name, text) in [
        ("commands.json", &now),
        ("reference/commands.md", &mutastic::commands::markdown()),
    ] {
        let file = docs().join(name);
        let kept = std::fs::read_to_string(&file).unwrap_or_default();
        if kept != *text {
            assert!(
                writing(),
                "docs/{name} isn't what the CLI declares: just docs-output \
                 (MUTASTIC_DOCS_WRITE=1 cargo test --test docs)"
            );
            std::fs::write(&file, text).unwrap();
        }
    }
    let pricing = root().join("fixtures/pricing").display().to_string();
    let ids: BTreeSet<String> = engine::find_all(&workspace::read(&pricing).unwrap())
        .mutants
        .into_iter()
        .map(|m| m.id)
        .collect();
    let pattern = regex::Regex::new(r"\bm[0-9a-f]{8}\b").unwrap();
    for found in pattern.find_iter(&now) {
        assert!(
            ids.contains(found.as_str()),
            "{} isn't a mutant of fixtures/pricing",
            found.as_str()
        );
    }
}

/// Unsafe code lives in one crate, `tastic-terminal`, the audit boundary. The workspace forbids
/// it, which no `#[allow]` can undo, and every other member takes the workspace's lints. The
/// terminal crate copies them, unsafe code denied but for its `ffi` modules, with the lints an
/// audit asks for; and there, every `unsafe` block says why it's sound.
#[test]
fn unsafe_code_stays_in_tastic_terminal() {
    let workspace = lint_tables(&std::fs::read_to_string(root().join("Cargo.toml")).unwrap());
    let rust = &workspace["[workspace.lints.rust]"];
    assert!(rust.iter().any(|line| line == r#"unsafe_code = "forbid""#));
    let terminal = root().join("crates/tastic-terminal");
    let allow = regex::Regex::new(r"(?:allow|expect)\(\s*unsafe_code").unwrap();
    let on_ffi =
        regex::Regex::new(r#"#\[allow\(\s*unsafe_code,\s*reason = "[^"]+"\s*\)\]\s*mod ffi \{"#)
            .unwrap();
    for entry in std::fs::read_dir(root().join("crates")).unwrap() {
        let member = entry.unwrap().path();
        let manifest = std::fs::read_to_string(member.join("Cargo.toml")).unwrap();
        let tables = lint_tables(&manifest);
        let files = rust_files(&member);
        if member == terminal {
            let own = &tables["[lints.rust]"];
            assert!(own.iter().any(|line| line == r#"unsafe_code = "deny""#));
            assert!(own
                .iter()
                .any(|line| line == r#"unsafe_op_in_unsafe_fn = "deny""#));
            let clippy = &tables["[lints.clippy]"];
            for lint in [
                "undocumented_unsafe_blocks",
                "multiple_unsafe_ops_per_block",
                "missing_safety_doc",
            ] {
                assert!(
                    clippy.contains(&format!(r#"{lint} = "deny""#)),
                    "tastic-terminal doesn't deny {lint}"
                );
            }
            for line in &workspace["[workspace.lints.clippy]"] {
                assert!(
                    clippy.contains(line),
                    "tastic-terminal's lints don't have the workspace's `{line}`"
                );
            }
            for file in files {
                let text = std::fs::read_to_string(&file).unwrap();
                assert_eq!(
                    text.matches("unsafe {").count(),
                    text.matches("// SAFETY: ").count(),
                    "{}: an unsafe block without its reason",
                    file.display()
                );
                assert_eq!(
                    allow.find_iter(&text).count(),
                    on_ffi.find_iter(&text).count(),
                    "{}: unsafe code is allowed only on an `ffi` module",
                    file.display()
                );
            }
        } else {
            assert_eq!(
                tables.get("[lints]").map(Vec::as_slice),
                Some(&["workspace = true".to_string()][..]),
                "{} doesn't take the workspace's lints, which forbid unsafe code",
                member.display()
            );
            for file in files {
                let text = std::fs::read_to_string(&file).unwrap();
                assert!(
                    !allow.is_match(&text),
                    "{} allows unsafe code: it belongs in crates/tastic-terminal",
                    file.display()
                );
            }
        }
    }
}

/// Every variable of the environment the command reads is on the reference's environment page.
#[test]
fn every_variable_read_is_declared() {
    let read = regex::Regex::new(r#"env::var(?:_os)?\("(?<name>[A-Z_]+)"\)"#).unwrap();
    let declared: BTreeSet<&str> = mutastic::commands::ENVIRONMENT
        .iter()
        .map(|entry| entry.name.split('=').next().unwrap())
        .collect();
    for source in [
        "crates/mutastic/src/cli.rs",
        "crates/mutastic/src/java.rs",
        "crates/mutastic/src/workspace.rs",
        "crates/mutastic/src/progress.rs",
        "crates/tastic-terminal/src/lib.rs",
    ] {
        let text = std::fs::read_to_string(root().join(source)).unwrap();
        for found in read.captures_iter(&text) {
            let name = &found["name"];
            assert!(
                name == "HOME" || declared.contains(name),
                "{source} reads {name}, which commands::ENVIRONMENT doesn't declare"
            );
        }
    }
}

/// Each block a page marks `<!-- output: name -->` is its capture, `docs/output/<name>.ansi`,
/// without its colour: the site shows the capture itself, and GitHub the page's copy, so the two
/// read the same. `just docs-output` writes the captures, then the copies from them.
#[test]
fn every_output_block_is_its_capture() {
    let colour = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    let mut stale = Vec::new();
    for page in pages() {
        let text = std::fs::read_to_string(&page).unwrap();
        let mut written = text.clone();
        for block in blocks(&text).into_iter().rev() {
            let Some((kind, name)) = &block.marker else {
                continue;
            };
            if kind != "output" {
                continue;
            }
            let file = docs().join("output").join(format!("{name}.ansi"));
            let capture = std::fs::read_to_string(&file)
                .unwrap_or_else(|_| panic!("{}: no capture {}", page.display(), file.display()));
            let copy: String = colour
                .replace_all(&capture, "")
                .lines()
                .map(|line| format!("{}\n", line.trim_end()))
                .collect();
            let shown: String = text[block.text.clone()]
                .lines()
                .map(|line| format!("{}\n", line.trim_end()))
                .collect();
            if shown != copy {
                stale.push(format!("{}: {name}", page.display()));
                written.replace_range(block.text, &copy);
            }
        }
        if writing() && written != text {
            std::fs::write(&page, written).unwrap();
        }
    }
    assert!(
        writing() || stale.is_empty(),
        "a page's copy of its output isn't its capture: just docs-output \
         (MUTASTIC_DOCS_WRITE=1 cargo test --test docs)\n{}",
        stale.join("\n")
    );
}
