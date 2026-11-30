//! A call statement to one of the crate's own functions whose body only writes output, as the Java
//! edition's `arid: only calls a method that only writes output` (contract decision 42).
//!
//! ```text
//! fn note(id: u32) { info!("saved {id}"); }
//! note(order.id);   // removed: arid, only calls a function that only writes output
//! ```
//!
//! A function qualifies when it returns nothing, isn't `async`, `unsafe` or `const`, isn't a trait's
//! method or in a trait's impl, and each statement of its body is an output macro, a `let` of a
//! value worked out with no side effect, a call of another such function with such values, or an
//! `if` on such a value around only those. A recursion never qualifies: it's a least fixpoint.
//!
//! It's decided from the source, so a function is known by where it's defined: a free function by
//! its name, and a type's inherent method or associated function by the type's name and its own.
//! Every function of the crate with that key must qualify, and a free function's or a type's name
//! must not be brought in by a `use` from outside the crate, which could name something else.
//!
//! A call is one when it's a statement whose every value is worked out with no side effect: no call
//! but a few of std's that only read, no assignment. It's by a path, `note(..)` in a file that
//! defines `note` or brings it in from the crate, `Self::note(..)`, `Order::note(..)` or
//! `crate::log::note(..)`; or on `self`, `self.note(..)`, inside an impl of a type with that
//! inherent method, which a method call reaches before any trait's.

use super::*;
use ra_ap_syntax::ast::{HasArgList, HasGenericArgs, HasGenericParams};

use super::operators::OUTPUT_MACROS;
use crate::arid::{ONLY_CALLS_AN_OUTPUT_FN, ONLY_FEEDS_AN_OUTPUT_FN};

/// Methods of std's that only read what they're called on.
const READS: &[&str] = &[
    "len",
    "is_empty",
    "display",
    "to_string",
    "as_str",
    "as_ref",
    "as_deref",
    "as_secs",
    "as_millis",
    "as_secs_f64",
    "elapsed",
    "is_some",
    "is_none",
    "is_ok",
    "is_err",
    "to_string_lossy",
    "file_name",
    "count",
    "iter",
    "keys",
    "values",
];

/// A function of the crate's: the type whose inherent impl it's in, or none for a free function,
/// and its name.
type Key = (Option<String>, String);

/// The crate's functions that only write output.
#[derive(Debug, Default)]
pub(super) struct OutputFns {
    qualifying: BTreeSet<Key>,
    /// The crate's modules, by name, so that `log::note(..)` is known for a path in the crate.
    modules: BTreeSet<String>,
}

impl OutputFns {
    pub(super) fn of(trees: &[&SourceFile]) -> OutputFns {
        let mut defined: BTreeMap<Key, Vec<ast::Fn>> = BTreeMap::new();
        let mut poisoned = BTreeSet::new();
        let mut imported = BTreeSet::new();
        let mut modules = BTreeSet::new();
        for tree in trees {
            for node in tree.syntax().descendants() {
                if let Some(module) = ast::Module::cast(node.clone()) {
                    modules.extend(module.name().map(|name| name.text().to_string()));
                } else if let Some(used) = ast::Use::cast(node.clone()) {
                    if let Some(tree) = used.use_tree() {
                        from_outside(&tree, &mut imported);
                    }
                } else if let Some(function) = ast::Fn::cast(node) {
                    let Some(key) = key_of(&function) else {
                        continue;
                    };
                    if !candidate(&function) {
                        poisoned.insert(key.clone());
                    }
                    defined.entry(key).or_default().push(function);
                }
            }
        }
        // A name a `use` brings in from outside the crate may be what a path names.
        imported.retain(|name| !modules.contains(name));
        for (owner, name) in defined.keys() {
            if imported.contains(owner.as_deref().unwrap_or(name)) {
                poisoned.insert((owner.clone(), name.clone()));
            }
        }
        let mut found = OutputFns {
            qualifying: BTreeSet::new(),
            modules,
        };
        loop {
            let before = found.qualifying.len();
            for (key, functions) in &defined {
                if found.qualifying.contains(key) || poisoned.contains(key) {
                    continue;
                }
                if functions.iter().all(|function| {
                    function
                        .body()
                        .is_some_and(|body| found.block_only_output(&body))
                }) {
                    found.qualifying.insert(key.clone());
                }
            }
            if found.qualifying.len() == before {
                break;
            }
        }
        found
    }

    /// Why the mutant at `node` is skipped, if it's of a call statement to a qualifying function or
    /// of a value only one is given.
    pub(super) fn reason(&self, node: &SyntaxNode) -> Option<&'static str> {
        if self.qualifying.is_empty() {
            return None;
        }
        let statement = node.ancestors().find_map(ast::ExprStmt::cast)?;
        statement.semicolon_token()?;
        let args = self.qualifying_call(&statement.expr()?)?;
        if statement.syntax() == node {
            return Some(ONLY_CALLS_AN_OUTPUT_FN);
        }
        args.syntax()
            .text_range()
            .contains_range(node.text_range())
            .then_some(ONLY_FEEDS_AN_OUTPUT_FN)
    }

    /// The call's arguments, when it's a call of a qualifying function with values worked out with
    /// no side effect.
    fn qualifying_call(&self, expr: &ast::Expr) -> Option<ast::ArgList> {
        let (key, args) = match expr {
            ast::Expr::CallExpr(call) => {
                let ast::Expr::PathExpr(path) = call.expr()? else {
                    return None;
                };
                (self.path_key(path.syntax())?, call.arg_list()?)
            }
            ast::Expr::MethodCallExpr(call) => {
                if call.generic_arg_list().is_some()
                    || plain(call.receiver()?.syntax()).trim() != "self"
                {
                    return None;
                }
                let owner = enclosing_type(call.syntax())?;
                (
                    (Some(owner), call.name_ref()?.text().to_string()),
                    call.arg_list()?,
                )
            }
            _ => return None,
        };
        (self.qualifying.contains(&key) && args.args().all(|arg| pure(&arg))).then_some(args)
    }

    /// The function a call's path names, when it's one of the crate's that could qualify.
    fn path_key(&self, path: &SyntaxNode) -> Option<Key> {
        let text = plain(path).replace(' ', "");
        if text.contains('<') {
            return None;
        }
        let segments: Vec<&str> = text.split("::").collect();
        let (name, before) = segments.split_last()?;
        let name = (*name).to_string();
        match before {
            [] => defined_or_used_here(path, &name).then_some((None, name)),
            ["Self"] => Some((Some(enclosing_type(path)?), name)),
            [first, .., owner] | [first @ owner] => {
                let typed = (Some((*owner).to_string()), name.clone());
                if self.qualifying.contains(&typed) {
                    Some(typed)
                } else {
                    let in_crate = matches!(*first, "crate" | "self" | "super")
                        || self.modules.contains(*first);
                    in_crate.then_some((None, name))
                }
            }
        }
    }

    /// Each statement only writes output, and at least one does.
    fn block_only_output(&self, block: &ast::BlockExpr) -> bool {
        if block.unsafe_token().is_some()
            || block.async_token().is_some()
            || block.label().is_some()
        {
            return false;
        }
        let Some(list) = block.stmt_list() else {
            return false;
        };
        let mut writes = false;
        for statement in list.statements() {
            let fine = match statement {
                ast::Stmt::ExprStmt(statement) => statement
                    .expr()
                    .is_some_and(|expr| self.writes_only(&expr, &mut writes)),
                ast::Stmt::LetStmt(binding) => {
                    binding.let_else().is_none()
                        && matches!(binding.pat(), Some(ast::Pat::IdentPat(ref p)) if p.mut_token().is_none() && p.ref_token().is_none())
                        && binding.initializer().is_some_and(|value| pure(&value))
                }
                ast::Stmt::Item(_) => false,
            };
            if !fine {
                return false;
            }
        }
        if let Some(tail) = list.tail_expr() {
            if !self.writes_only(&tail, &mut writes) {
                return false;
            }
        }
        writes
    }

    /// An output macro with plain values, a call of a qualifying function, or an `if` on a plain
    /// value around only those.
    fn writes_only(&self, expr: &ast::Expr, writes: &mut bool) -> bool {
        let fine = match expr {
            ast::Expr::MacroExpr(output) => output.macro_call().is_some_and(|call| {
                is_output(&call)
                    && call
                        .token_tree()
                        .is_some_and(|tree| plain_tokens(tree.syntax()))
            }),
            ast::Expr::IfExpr(choice) => {
                let condition_fine = choice.condition().is_some_and(|condition| {
                    !matches!(condition, ast::Expr::LetExpr(_)) && pure(&condition)
                });
                let then_fine = choice
                    .then_branch()
                    .is_some_and(|block| self.block_only_output(&block));
                let else_fine = match choice.else_branch() {
                    None => true,
                    Some(ast::ElseBranch::Block(block)) => self.block_only_output(&block),
                    Some(ast::ElseBranch::IfExpr(inner)) => {
                        self.writes_only(&ast::Expr::IfExpr(inner), writes)
                    }
                };
                condition_fine && then_fine && else_fine
            }
            other => self.qualifying_call(other).is_some(),
        };
        *writes |= fine;
        fine
    }
}

/// Where a function is, when a call could name it: free, or in a type's inherent impl. A trait's
/// method, or one in a trait's impl, has none: a call to one may go elsewhere.
fn key_of(function: &ast::Fn) -> Option<Key> {
    let name = function.name()?.text().to_string();
    for ancestor in function.syntax().ancestors().skip(1) {
        if ast::Trait::can_cast(ancestor.kind()) {
            return None;
        }
        if ast::Fn::can_cast(ancestor.kind()) {
            break;
        }
        if let Some(imp) = ast::Impl::cast(ancestor) {
            if imp.trait_().is_some() {
                return None;
            }
            return Some((Some(impl_type(&imp)?), name));
        }
    }
    Some((None, name))
}

/// The type of the impl `node` is in, inherent or a trait's, when it's a plain name.
fn enclosing_type(node: &SyntaxNode) -> Option<String> {
    let imp = node.ancestors().find_map(ast::Impl::cast)?;
    impl_type(&imp)
}

/// The type an impl is for, when it's a plain name with no generic parameters.
fn impl_type(imp: &ast::Impl) -> Option<String> {
    if imp.generic_param_list().is_some() || imp.unsafe_token().is_some() {
        return None;
    }
    let ty = plain(imp.self_ty()?.syntax());
    (!ty.is_empty() && ty.chars().all(|c| c.is_alphanumeric() || c == '_')).then_some(ty)
}

/// Whether the file `node` is in defines a free function `name`, or a `use` brings it in from the
/// crate: a path of one segment names what's in scope, which a `use` from outside could change.
fn defined_or_used_here(node: &SyntaxNode, name: &str) -> bool {
    let Some(file) = node.ancestors().last() else {
        return false;
    };
    file.descendants().any(|inner| {
        if let Some(function) = ast::Fn::cast(inner.clone()) {
            key_of(&function).is_some_and(|(owner, defined)| owner.is_none() && defined == name)
        } else if let Some(used) = ast::Use::cast(inner) {
            used.use_tree().is_some_and(|tree| brings_in(&tree, name))
        } else {
            false
        }
    })
}

/// Whether a `use` tree of the crate's own, `use crate::log::note`, brings in `name`.
fn brings_in(tree: &ast::UseTree, name: &str) -> bool {
    let first = tree
        .path()
        .map(|path| plain(path.syntax()).replace(' ', ""))
        .unwrap_or_default();
    let ours = ["crate", "self", "super"]
        .iter()
        .any(|root| first == *root || first.starts_with(&format!("{root}::")));
    ours && leaves(tree).iter().any(|leaf| leaf == name)
}

/// The names a `use` tree brings in.
fn leaves(tree: &ast::UseTree) -> Vec<String> {
    if let Some(list) = tree.use_tree_list() {
        return list.use_trees().flat_map(|inner| leaves(&inner)).collect();
    }
    let renamed = tree
        .rename()
        .and_then(|rename| rename.name())
        .map(|name| name.text().to_string());
    let last = tree
        .path()
        .and_then(|path| path.segment())
        .and_then(|segment| segment.name_ref())
        .map(|name| name.text().to_string());
    renamed.or(last).into_iter().collect()
}

/// The names a `use` tree brings in from outside the crate: a path not through `crate`, `self` or
/// `super`, and its first segment, `use log::{self, info}`'s `log`. A first segment that's one of
/// the crate's own modules is for the caller to take out, once it knows them.
fn from_outside(tree: &ast::UseTree, into: &mut BTreeSet<String>) {
    let path = tree
        .path()
        .map(|path| plain(path.syntax()).replace(' ', ""))
        .unwrap_or_default();
    let first = path
        .trim_start_matches("::")
        .split("::")
        .next()
        .unwrap_or("");
    if matches!(first, "crate" | "self" | "super") {
        return;
    }
    into.extend(leaves(tree));
    into.insert(first.to_string());
}

/// Returns nothing, has a body, and isn't async, unsafe or const.
fn candidate(function: &ast::Fn) -> bool {
    let unit = function.ret_type().is_none_or(|ret| {
        ret.ty()
            .is_some_and(|ty| matches!(plain(ty.syntax()).as_str(), "()"))
    });
    unit && function.async_token().is_none()
        && function.unsafe_token().is_none()
        && function.const_token().is_none()
        && function.body().is_some()
}

fn is_output(call: &ast::MacroCall) -> bool {
    call.path()
        .and_then(|path| path.segment())
        .is_some_and(|segment| {
            OUTPUT_MACROS.contains(&segment.syntax().text().to_string().as_str())
        })
}

/// A macro's tokens with no compound assignment, no block and no call but std's reads: the values
/// it formats, as written.
fn plain_tokens(tree: &SyntaxNode) -> bool {
    let tokens: Vec<_> = tree
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia())
        .collect();
    for (at, token) in tokens.iter().enumerate() {
        use SyntaxKind::*;
        match token.kind() {
            PLUSEQ | MINUSEQ | STAREQ | SLASHEQ | PERCENTEQ | AMPEQ | PIPEEQ | CARETEQ | SHLEQ
            | SHREQ | L_CURLY | MUT_KW | UNSAFE_KW | BANG => return false,
            L_PAREN if at > 0 && tokens[at - 1].kind() == IDENT => {
                let name = tokens[at - 1].text();
                let method = at > 1 && tokens[at - 2].kind() == DOT;
                if !(method && READS.contains(&name)) {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// A value worked out with no side effect: names, literals, fields, references, arithmetic and
/// comparisons, casts, and a few of std's reads.
fn pure(expr: &ast::Expr) -> bool {
    match expr {
        ast::Expr::Literal(_) | ast::Expr::PathExpr(_) => true,
        ast::Expr::FieldExpr(field) => field.expr().is_some_and(|inner| pure(&inner)),
        ast::Expr::RefExpr(reference) => {
            reference.mut_token().is_none() && reference.expr().is_some_and(|inner| pure(&inner))
        }
        ast::Expr::ParenExpr(paren) => paren.expr().is_some_and(|inner| pure(&inner)),
        ast::Expr::CastExpr(cast) => cast.expr().is_some_and(|inner| pure(&inner)),
        ast::Expr::PrefixExpr(prefix) => prefix.expr().is_some_and(|inner| pure(&inner)),
        ast::Expr::BinExpr(binary) => {
            !matches!(binary.op_kind(), Some(BinaryOp::Assignment { .. }) | None)
                && binary.lhs().is_some_and(|inner| pure(&inner))
                && binary.rhs().is_some_and(|inner| pure(&inner))
        }
        ast::Expr::IndexExpr(index) => {
            index.base().is_some_and(|inner| pure(&inner))
                && index.index().is_some_and(|inner| pure(&inner))
        }
        ast::Expr::TupleExpr(tuple) => tuple.fields().all(|inner| pure(&inner)),
        ast::Expr::MethodCallExpr(call) => {
            call.name_ref()
                .is_some_and(|name| READS.contains(&name.text().as_str()))
                && call.receiver().is_some_and(|inner| pure(&inner))
                && call
                    .arg_list()
                    .is_some_and(|list| list.args().all(|inner| pure(&inner)))
        }
        ast::Expr::MacroExpr(made) => made.macro_call().is_some_and(|call| {
            call.path()
                .and_then(|path| path.segment())
                .is_some_and(|segment| segment.syntax().text() == "format")
                && call
                    .token_tree()
                    .is_some_and(|tree| plain_tokens(tree.syntax()))
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Each function's mutants, `site -> replacement (why it's skipped)`.
    fn mutants(source: &str) -> BTreeMap<String, Vec<String>> {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("mutastic-output-fns-{}-{call}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), source).unwrap();
        let found = find_with(
            &dir,
            "sample",
            &[PathBuf::from("src/lib.rs")],
            ALL,
            UnsafeMode::Skip,
            &Cfg::unknown(),
        );
        std::fs::remove_dir_all(&dir).ok();
        let mut by_function: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for mutant in &found.mutants {
            let why = mutant
                .skipped
                .as_ref()
                .map(|why| format!(" ({why})"))
                .unwrap_or_default();
            let site = source[mutant.site.clone()].replace('\n', " ");
            by_function
                .entry(found.functions[mutant.function].path.clone())
                .or_default()
                .push(format!("{site} -> {}{why}", mutant.replacement));
        }
        by_function
    }

    /// The mutants of `function` that take a statement away, with why each is skipped.
    fn removed<'m>(found: &'m BTreeMap<String, Vec<String>>, function: &str) -> Vec<&'m str> {
        found
            .get(function)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter(|mutant| mutant.contains("; -> "))
            .map(String::as_str)
            .collect()
    }

    fn skipped_as(mutant: &str, reason: &str) -> bool {
        mutant.ends_with(&format!("({reason})"))
    }

    const SHOP: &str = r#"
pub struct Shop {
    count: u32,
    verbose: bool,
}

fn log_saved(id: u32) {
    println!("saved {id}");
}

fn line(text: &str) {
    print(text);
}

fn print(text: &str) {
    println!("{text}");
}

fn countdown(n: u32) {
    if n > 0 {
        println!("{n}");
        countdown(n - 1);
    }
}

impl Shop {
    fn trace(&self, id: u32) {
        if self.verbose {
            eprintln!("id {id}");
        }
    }

    fn note(id: u32) {
        let shown = id * 2;
        info!("noted {shown}");
    }

    fn log_and_count(&mut self, id: u32) {
        println!("counted {id}");
        self.count += 1;
    }

    fn bump(&mut self) -> u32 {
        self.count += 1;
        self.count
    }

    pub fn only_free(&self, id: u32) -> u32 {
        log_saved(id + 1);
        id
    }

    pub fn only_chain(&self, id: u32) -> u32 {
        line("chained");
        id
    }

    pub fn only_method(&self, id: u32) -> u32 {
        self.trace(id);
        id
    }

    pub fn only_associated(&self, id: u32) -> u32 {
        Self::note(id);
        Shop::note(id);
        id
    }

    pub fn kept_store(&mut self, id: u32) -> u32 {
        self.log_and_count(id);
        self.count
    }

    pub fn kept_recursion(&self, id: u32) -> u32 {
        countdown(id);
        id
    }

    pub fn kept_side_effect(&mut self, id: u32) -> u32 {
        log_saved(self.bump());
        id
    }
}
"#;

    #[test]
    fn a_call_of_a_function_that_only_writes_output_is_arid() {
        let found = mutants(SHOP);
        for (function, calls) in [
            ("only_free", 1),
            ("only_chain", 1),
            ("only_method", 1),
            ("only_associated", 2),
        ] {
            let removed = removed(&found, &format!("Shop::{function}"));
            assert_eq!(removed.len(), calls, "{function}: {found:#?}");
            assert!(
                removed
                    .iter()
                    .all(|mutant| skipped_as(mutant, ONLY_CALLS_AN_OUTPUT_FN)),
                "{function}: {found:#?}"
            );
        }
        assert!(
            found["Shop::only_free"]
                .iter()
                .any(|mutant| mutant.starts_with("id + 1 ->")
                    && skipped_as(mutant, ONLY_FEEDS_AN_OUTPUT_FN)),
            "a value only the call is given: {found:#?}"
        );
        assert!(
            !found["Shop::only_free"][0].contains("arid"),
            "the function's body replaced stays counted: {found:#?}"
        );
    }

    #[test]
    fn a_call_of_one_that_does_more_is_counted() {
        let found = mutants(SHOP);
        for function in ["kept_store", "kept_recursion", "kept_side_effect"] {
            let removed = removed(&found, &format!("Shop::{function}"));
            assert!(!removed.is_empty(), "{function}: {found:#?}");
            assert!(
                removed
                    .iter()
                    .all(|mutant| !mutant.contains("a function that only writes output")),
                "{function}: {found:#?}"
            );
        }
    }

    /// A name a `use` brings in from outside the crate may be what a call names, and a trait's
    /// method may be what `self.` reaches, so neither is skipped.
    #[test]
    fn a_name_from_outside_or_a_traits_method_is_counted() {
        let found = mutants(
            r#"
use other::report;

pub struct Job;

fn report(id: u32) {
    println!("{id}");
}

fn shout(id: u32) {
    println!("{id}");
}

pub trait Speak {
    fn speak(&self);
}

impl Speak for Job {
    fn speak(&self) {
        println!("job");
    }
}

impl Job {
    pub fn run(&self, id: u32) -> u32 {
        report(id);
        self.speak();
        shout(id);
        id
    }
}
"#,
        );
        let removed = removed(&found, "Job::run");
        assert_eq!(removed.len(), 3, "{found:#?}");
        let arid: Vec<&&str> = removed
            .iter()
            .filter(|mutant| mutant.contains("a function that only writes output"))
            .collect();
        assert_eq!(arid.len(), 1, "{found:#?}");
        assert!(arid[0].starts_with("shout(id);"), "{found:#?}");
    }
}
