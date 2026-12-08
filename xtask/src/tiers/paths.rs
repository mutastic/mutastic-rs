//! A path as code writes it, expanded through the `use` items in scope to the path it names:
//! `Command::new` under `use std::process::Command` is `std::process::Command::new`.

use super::modules::Module;

/// How deep a chain of `use` items, `super`s and globs is followed before giving up.
const DEPTH: usize = 16;

/// Expands `path`, as written in module `at` of `modules`. A path into the target itself starts
/// with `crate`; one outside it keeps its crate's name; a local name is left as it is.
pub fn expand(modules: &[Module], at: usize, path: &[String]) -> Vec<String> {
    expand_within(modules, at, path, DEPTH).unwrap_or_else(|| path.to_vec())
}

fn expand_within(
    modules: &[Module],
    at: usize,
    path: &[String],
    depth: usize,
) -> Option<Vec<String>> {
    let depth = depth.checked_sub(1)?;
    let (first, rest) = path.split_first()?;
    let module = &modules[at];
    match first.as_str() {
        "crate" => Some(path.to_vec()),
        "self" => within(modules, &module.path, rest, depth),
        "super" => {
            let parent = &module.path[..module.path.len().saturating_sub(1)];
            within(modules, parent, rest, depth)
        }
        _ => {
            if let Some(imported) = module.imports.get(first) {
                let mut full = imported.clone();
                full.extend_from_slice(rest);
                return Some(match full.first().map(String::as_str) {
                    Some("crate" | "self" | "super") if full != path => {
                        expand_within(modules, at, &full, depth).unwrap_or(full)
                    }
                    _ => full,
                });
            }
            through_globs(modules, at, path, depth)
        }
    }
}

/// Expands `rest` as written in the module at `module_path`, or names it from the crate's root.
fn within(
    modules: &[Module],
    module_path: &[String],
    rest: &[String],
    depth: usize,
) -> Option<Vec<String>> {
    let absolute = || {
        let mut full = vec!["crate".to_owned()];
        full.extend_from_slice(module_path);
        full.extend_from_slice(rest);
        full
    };
    let Some(index) = modules.iter().position(|module| module.path == module_path) else {
        return Some(absolute());
    };
    let imported = rest
        .first()
        .is_some_and(|first| modules[index].imports.contains_key(first));
    if imported {
        expand_within(modules, index, rest, depth)
    } else {
        Some(absolute())
    }
}

/// A name a `use …::*` brings in: from a module of the target, through its own imports; from
/// outside, only where the glob and the name make a path the tiers ban.
fn through_globs(
    modules: &[Module],
    at: usize,
    path: &[String],
    depth: usize,
) -> Option<Vec<String>> {
    for glob in &modules[at].globs {
        let base = expand_within(modules, at, glob, depth).unwrap_or_else(|| glob.clone());
        if base.first().is_some_and(|first| first == "crate") {
            let found = modules.iter().position(|module| module.path == base[1..]);
            let named = found
                .filter(|index| *index != at)
                .and_then(|index| from_module(modules, index, &base, path, depth));
            if named.is_some() {
                return named;
            }
        } else if matches!(base.first().map(String::as_str), Some("std" | "tokio")) {
            let mut full = base;
            full.extend_from_slice(path);
            if super::facts::banned_reason(&full).is_some() {
                return Some(full);
            }
        }
    }
    None
}

/// A name as the module at `index`, whose path is `base`, has it: imported, or declared there.
fn from_module(
    modules: &[Module],
    index: usize,
    base: &[String],
    path: &[String],
    depth: usize,
) -> Option<Vec<String>> {
    if modules[index].imports.contains_key(&path[0]) {
        return expand_within(modules, index, path, depth);
    }
    defines(&modules[index], &path[0]).then(|| [base, path].concat())
}

/// Whether a module declares an item of that name itself.
fn defines(module: &Module, name: &str) -> bool {
    module.items.iter().any(|item| match item {
        syn::Item::Fn(function) => function.sig.ident == name,
        syn::Item::Struct(declared) => declared.ident == name,
        syn::Item::Enum(declared) => declared.ident == name,
        syn::Item::Trait(declared) => declared.ident == name,
        _ => false,
    })
}
