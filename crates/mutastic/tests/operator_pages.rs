//! `explain`, SARIF's rules and a card's link quote each operator's section of its family's page,
//! `docs/operators/<family>.md`, built into the binary. The crate on crates.io can't reach outside
//! its own directory, so it builds from a copy in `operators/`; this holds each copy to its page,
//! and every page to a copy. After editing a page, or once `just docs-output` has written one:
//! `MUTASTIC_DOCS_WRITE=1 cargo test --test operator_pages` copies them again.

#![expect(
    clippy::disallowed_methods,
    reason = "MUTASTIC_DOCS_WRITE copies the pages, as the docs test writes them"
)]

use std::path::Path;

#[test]
fn the_crate_carries_each_operator_page_as_the_docs_have_it() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pages = crate_dir.join("../../docs/operators");
    let copies = crate_dir.join("operators");
    let writing = std::env::var_os("MUTASTIC_DOCS_WRITE").is_some();
    let names = |dir: &Path| {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".md"))
            .collect();
        names.sort();
        names
    };
    let mut wrong = Vec::new();
    for name in names(&pages) {
        let page = std::fs::read_to_string(pages.join(&name)).unwrap();
        let copy = std::fs::read_to_string(copies.join(&name)).ok();
        if copy.as_deref() != Some(page.as_str()) {
            if writing {
                std::fs::write(copies.join(&name), &page).unwrap();
            } else {
                wrong.push(format!("operators/{name} isn't docs/operators/{name}"));
            }
        }
    }
    for name in names(&copies) {
        if !pages.join(&name).exists() {
            if writing {
                std::fs::remove_file(copies.join(&name)).unwrap();
            } else {
                wrong.push(format!(
                    "operators/{name} has no page docs/operators/{name}"
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}\ncopy the pages again: MUTASTIC_DOCS_WRITE=1 cargo test --test operator_pages",
        wrong.join("\n")
    );
}
