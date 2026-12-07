//! Every function of the workspace's targets, what each one calls and does, and which are tests.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use syn::{Attribute, ImplItem, Item, TraitItem};

use super::facts::{self, Banned, Call};
use super::modules::{self, Module};
use super::rules;
use super::workspace::{Kind, Package, END_TO_END};

/// One compiled unit's modules, and which package it belongs to.
pub struct Unit {
    pub package: usize,
    pub kind: Kind,
    pub modules: Vec<Module>,
}

/// A function, method or test, where it is, and what its body does.
pub struct Function {
    pub unit: usize,
    pub module: Vec<String>,
    /// The type an `impl`, or the trait, it's in is for.
    pub owner: Option<String>,
    /// The trait an `impl` it's in implements.
    pub implements: Option<String>,
    pub name: String,
    pub file: PathBuf,
    pub line: usize,
    pub test: bool,
    /// Takes `self`, so a method call can reach it.
    pub method: bool,
    /// In the end-to-end tier: `tests/e2e/`, a `mod e2e`, or a binary of its own.
    pub end_to_end: bool,
    /// Test code: in a `#[cfg(test)]` module, or a test crate.
    pub test_code: bool,
    pub calls: Vec<Call>,
    pub banned: Vec<Banned>,
    /// `#[ignore]`: `Some(None)` without a reason, `Some(Some(reason))` with one.
    pub ignored: Option<Option<String>>,
    /// The environment variables whose bless mode lets it write into the sources.
    pub blessed_by: BTreeSet<String>,
    /// The strings it writes.
    pub strings: BTreeSet<String>,
    /// The names in the type it returns, `Self` as its own type's.
    pub returns: BTreeSet<String>,
    /// The names it writes, and for a method, those its type's fields are declared with.
    pub mentions: BTreeSet<String>,
}

impl Function {
    /// How a report names it: `module::Type::name`.
    pub fn qualified(&self) -> String {
        let mut parts = self.module.clone();
        parts.extend(self.owner.clone());
        parts.push(self.name.clone());
        parts.join("::")
    }
}

/// Reads every target, and every function in it.
pub fn read(packages: &[Package]) -> Result<(Vec<Unit>, Vec<Function>), String> {
    let mut units = Vec::new();
    let mut functions = Vec::new();
    for (package, listed) in packages.iter().enumerate() {
        for target in &listed.targets {
            let end_to_end = target.kind == Kind::Test
                && (target.name == END_TO_END
                    || rules::OWN_BINARIES
                        .iter()
                        .any(|(own, _)| *own == format!("{}::{}", listed.name, target.name)));
            let modules = modules::read(&target.root)?;
            let unit = units.len();
            let harness_free_main = target.kind == Kind::Test && !has_tests(&modules);
            for (index, module) in modules.iter().enumerate() {
                let test_target = target.kind == Kind::Test;
                let end_to_end = end_to_end || module.path.iter().any(|name| name == END_TO_END);
                let scope = Scope {
                    unit,
                    module: index,
                    modules: &modules,
                    harness_free_main,
                    test_target,
                    end_to_end,
                };
                read_items(&scope, &module.items, &mut functions);
            }
            units.push(Unit {
                package,
                kind: target.kind,
                modules,
            });
        }
    }
    add_field_types(&units, &mut functions);
    apply_reviews(packages, &units, &mut functions);
    Ok((units, functions))
}

/// Marks this workspace's own helpers that wait or start processes where the walk can't see it,
/// and lets off the waits reviewed as never reached by a unit test's own thread.
fn apply_reviews(packages: &[Package], units: &[Unit], functions: &mut [Function]) {
    for function in functions.iter_mut() {
        let name = format!(
            "{}::{}",
            packages[units[function.unit].package].name,
            function.qualified()
        );
        if let Some((_, what)) = rules::OWN_HELPERS
            .iter()
            .find(|(helper, _)| *helper == name)
        {
            let line = function.line;
            function.banned.push(Banned {
                what: (*what).to_owned(),
                line,
            });
        }
        if rules::REVIEWED
            .iter()
            .any(|(reviewed, _)| *reviewed == name)
        {
            function.banned.clear();
        }
    }
}

/// Adds to each method the names its type's fields are declared with: `self.host.run()` names
/// no type, but the field `host: Box<dyn Host>` does.
fn add_field_types(units: &[Unit], functions: &mut [Function]) {
    let mut fields: BTreeMap<(usize, String), BTreeSet<String>> = BTreeMap::new();
    for (index, unit) in units.iter().enumerate() {
        for item in unit.modules.iter().flat_map(|module| &module.items) {
            let (name, tokens) = match item {
                Item::Struct(declared) => (
                    declared.ident.to_string(),
                    quote::ToTokens::to_token_stream(&declared.fields),
                ),
                Item::Enum(declared) => (
                    declared.ident.to_string(),
                    quote::ToTokens::to_token_stream(&declared.variants),
                ),
                _ => continue,
            };
            fields
                .entry((index, name))
                .or_default()
                .extend(facts::names_in(tokens));
        }
    }
    for function in functions.iter_mut() {
        let names = function
            .owner
            .as_ref()
            .and_then(|owner| fields.get(&(function.unit, owner.clone())));
        if let Some(names) = names {
            function.mentions.extend(names.iter().cloned());
        }
    }
}

/// Whether a test target has `#[test]` functions: one without is `harness = false`, and its
/// `main` is the test.
fn has_tests(modules: &[Module]) -> bool {
    modules
        .iter()
        .flat_map(|module| &module.items)
        .any(|item| match item {
            Item::Fn(function) => is_test(&function.attrs),
            _ => false,
        })
}

/// Whether an attribute makes a function a test: `#[test]`, `#[tokio::test]`, a property.
pub fn is_test(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        let last = attribute
            .path()
            .segments
            .last()
            .map(|segment| segment.ident.to_string());
        matches!(
            last.as_deref(),
            Some("test" | "property" | "rstest" | "test_case")
        )
    })
}

/// The names in the type a function returns, `Self` as `owner`.
fn returned(signature: &syn::Signature, owner: Option<&str>) -> BTreeSet<String> {
    let names = facts::names_in(quote::ToTokens::to_token_stream(&signature.output));
    names
        .into_iter()
        .map(|name| match (name.as_str(), owner) {
            ("Self", Some(owner)) => owner.to_owned(),
            _ => name,
        })
        .collect()
}

/// Whether a test is `#[ignore]`d, and why if it says.
fn ignored(attributes: &[Attribute]) -> Option<Option<String>> {
    let attribute = attributes
        .iter()
        .find(|attribute| attribute.path().is_ident("ignore"))?;
    Some(match &attribute.meta {
        syn::Meta::NameValue(pair) => match &pair.value {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(reason),
                ..
            }) => Some(reason.value()),
            _ => None,
        },
        _ => None,
    })
}

/// Whether a test runs on tokio's paused clock: `#[tokio::test(start_paused = true)]`.
fn paused_clock(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        let tokens = quote::ToTokens::to_token_stream(attribute).to_string();
        tokens.contains(rules::PAUSED_CLOCK.1)
    })
}

struct Scope<'a> {
    unit: usize,
    module: usize,
    modules: &'a [Module],
    harness_free_main: bool,
    test_target: bool,
    end_to_end: bool,
}

/// A function's body and what it's declared with: the type and trait it's a method of, its
/// signature and its attributes.
struct Declared<'a> {
    owner: Option<String>,
    implements: Option<String>,
    signature: &'a syn::Signature,
    attributes: &'a [Attribute],
    body: &'a syn::Block,
}

/// Each function an item declares: itself, or the methods of an `impl` or a trait.
fn declared(item: &Item) -> Vec<Declared<'_>> {
    match item {
        Item::Fn(function) => vec![Declared {
            owner: None,
            implements: None,
            signature: &function.sig,
            attributes: &function.attrs,
            body: &function.block,
        }],
        Item::Impl(block) => {
            let implements = block
                .trait_
                .as_ref()
                .and_then(|(_, path, _)| path.segments.last());
            let methods = block.items.iter().filter_map(|member| match member {
                ImplItem::Fn(method) => Some(method),
                _ => None,
            });
            methods
                .map(|method| Declared {
                    owner: type_name(&block.self_ty),
                    implements: implements.map(|segment| segment.ident.to_string()),
                    signature: &method.sig,
                    attributes: &method.attrs,
                    body: &method.block,
                })
                .collect()
        }
        Item::Trait(declared) => declared
            .items
            .iter()
            .filter_map(|member| match member {
                TraitItem::Fn(method) => Some((method, method.default.as_ref()?)),
                _ => None,
            })
            .map(|(method, body)| Declared {
                owner: Some(declared.ident.to_string()),
                implements: None,
                signature: &method.sig,
                attributes: &method.attrs,
                body,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn read_items(scope: &Scope, items: &[Item], functions: &mut Vec<Function>) {
    let module = &scope.modules[scope.module];
    let expand = |path: &[String]| super::paths::expand(scope.modules, scope.module, path);
    for function in items.iter().flat_map(declared) {
        let mut facts = facts::of(function.signature, function.body, &expand);
        if paused_clock(function.attributes) {
            facts
                .banned
                .retain(|banned| !banned.what.contains(rules::PAUSED_CLOCK.0));
        }
        let name = function.signature.ident.to_string();
        let returns = returned(function.signature, function.owner.as_deref());
        let main = scope.harness_free_main && module.path.is_empty() && name == "main";
        functions.push(Function {
            unit: scope.unit,
            module: module.path.clone(),
            owner: function.owner,
            implements: function.implements,
            mentions: facts.mentions,
            returns,
            test: is_test(function.attributes) || main,
            method: function.signature.receiver().is_some(),
            test_code: module.cfg_test || scope.test_target,
            end_to_end: scope.end_to_end,
            line: function.signature.ident.span().start().line,
            name,
            file: module.file.clone(),
            calls: facts.calls,
            banned: facts.banned,
            ignored: ignored(function.attributes),
            blessed_by: facts.blessed_by,
            strings: facts.strings,
        });
    }
}

/// The last name of a type an `impl` is for: `Host` for `impl Runner for fakes::Host<'_>`.
fn type_name(written: &syn::Type) -> Option<String> {
    match written {
        syn::Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string()),
        syn::Type::Reference(reference) => type_name(&reference.elem),
        _ => None,
    }
}
