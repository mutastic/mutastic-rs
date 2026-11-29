//! A check of a C call's result that only stops the program when the call failed:
//!
//! ```text
//! let rc = unsafe { libc::pthread_mutex_init(lock, ptr::null()) };
//! if rc != 0 { panic!("pthread_mutex_init failed: {rc}"); }
//! ```
//!
//! No test can make the C library fail there, so a test can't tell the check from one made always
//! true or always false, or from one with its comparison changed: the mutants of its comparison are
//! arid. The check is an `if` with no `else` whose body only panics (`panic!`, `unreachable!`,
//! `todo!`, `unimplemented!`, `process::abort()`), and whose condition compares a C call's result
//! with a constant: a whole number, negative too, or a name in capitals (`libc::EINTR`). The result
//! is the call itself, or a name the statement just before the `if` sets to the call, by `let` or
//! by assignment. A C call, from syntax alone: a path through `libc::`, a name `use libc::…` brings
//! in, or a function the file declares in an `extern` block. The body that stops the program runs
//! only when the call failed, so its mutants (the `panic!` removed) are skipped too. The call's
//! arguments, and the statement that makes the call, stay counted: they decide what the C library
//! does. A function holding an `unsafe` block is mutated only with `--unsafe=enclosing` or `all`, so
//! that's where the rule skips anything.
//!
//! `assert!(rc == 0)` and `assert_eq!(rc, 0)` need no rule: mutastic leaves a macro's arguments
//! alone, so they have no mutants.

use super::*;
use ra_ap_syntax::Direction;

/// What a check of a C call's result skips: the comparison, its constant, and the body that
/// stops the program.
pub(super) struct CCheck {
    comparison: TextRange,
    constant: TextRange,
    body: TextRange,
}

impl CCheck {
    /// Whether the mutant at `site` is the comparison's, or is in its constant or the body.
    pub(super) fn skips(&self, site: TextRange) -> bool {
        site == self.comparison
            || self.constant.contains_range(site)
            || self.body.contains_range(site)
    }
}

/// What to skip, when `expr` only checks a C call's result.
pub(super) fn c_check(expr: &ast::IfExpr) -> Option<CCheck> {
    let body = expr.then_branch()?;
    if expr.else_branch().is_some() || !only_fails(&body) {
        return None;
    }
    let ast::Expr::BinExpr(comparison) = unparenthesized(expr.condition()?) else {
        return None;
    };
    if !matches!(comparison.op_kind(), Some(BinaryOp::CmpOp(_))) {
        return None;
    }
    let (lhs, rhs) = (comparison.lhs()?, comparison.rhs()?);
    let (result, constant) = if is_constant(&rhs) {
        (lhs, rhs)
    } else if is_constant(&lhs) {
        (rhs, lhs)
    } else {
        return None;
    };
    let names = CNames::of(expr.syntax());
    let called = is_c_call(&result, &names) || set_just_before(expr, &result, &names);
    called.then(|| CCheck {
        comparison: comparison.syntax().text_range(),
        constant: constant.syntax().text_range(),
        body: body.syntax().text_range(),
    })
}

/// A body of one or more statements that each only panic or abort.
fn only_fails(block: &ast::BlockExpr) -> bool {
    let Some(list) = block.stmt_list() else {
        return false;
    };
    let mut count = 0;
    for statement in list.statements() {
        let ast::Stmt::ExprStmt(statement) = statement else {
            return false;
        };
        if !statement.expr().is_some_and(|expr| fails(&expr)) {
            return false;
        }
        count += 1;
    }
    match list.tail_expr() {
        Some(tail) => fails(&tail),
        None => count > 0,
    }
}

/// `panic!(…)` and the macros like it, or `process::abort()`.
fn fails(expr: &ast::Expr) -> bool {
    match expr {
        ast::Expr::MacroExpr(call) => diverges(call),
        ast::Expr::CallExpr(call) => call.expr().is_some_and(|callee| {
            let text = plain(callee.syntax()).replace(' ', "");
            matches!(
                text.as_str(),
                "abort" | "process::abort" | "std::process::abort"
            )
        }),
        _ => false,
    }
}

fn unparenthesized(mut expr: ast::Expr) -> ast::Expr {
    while let ast::Expr::ParenExpr(paren) = &expr {
        match paren.expr() {
            Some(inner) => expr = inner,
            None => break,
        }
    }
    expr
}

/// A whole number, negative too, or a name in capitals, alone or at the end of a path.
fn is_constant(expr: &ast::Expr) -> bool {
    match unparenthesized(expr.clone()) {
        ast::Expr::Literal(literal) => {
            integer_literal(&literal.syntax().text().to_string()).is_some()
        }
        ast::Expr::PrefixExpr(prefix) if prefix.op_kind() == Some(ast::UnaryOp::Neg) => {
            prefix.expr().is_some_and(|inner| is_constant(&inner))
        }
        ast::Expr::PathExpr(path) => path
            .path()
            .and_then(|path| path.segment())
            .and_then(|segment| segment.name_ref())
            .is_some_and(|name| capitals(name.text().as_str())),
        _ => false,
    }
}

/// `EINTR`, `MAP_FAILED`: a constant's name, by Rust's convention.
fn capitals(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// The C functions a file can call by name: those `use libc::…` brings in, and those its
/// `extern` blocks declare.
struct CNames(Vec<String>);

impl CNames {
    fn of(node: &SyntaxNode) -> CNames {
        let mut names = Vec::new();
        let Some(root) = node.ancestors().last() else {
            return CNames(names);
        };
        for item in root.descendants() {
            if let Some(block) = ast::ExternBlock::cast(item.clone()) {
                for declared in block
                    .extern_item_list()
                    .into_iter()
                    .flat_map(|list| list.extern_items())
                {
                    if let ast::ExternItem::Fn(function) = declared {
                        if let Some(name) = function.name() {
                            names.push(name.text().to_string());
                        }
                    }
                }
            } else if let Some(used) = ast::Use::cast(item) {
                if let Some(tree) = used.use_tree() {
                    from_libc(&tree, false, &mut names);
                }
            }
        }
        CNames(names)
    }

    fn has(&self, name: &str) -> bool {
        self.0.iter().any(|each| each == name)
    }
}

/// The names a `use` tree brings in from `libc`: `use libc::{self, strerror_r}`.
fn from_libc(tree: &ast::UseTree, under: bool, names: &mut Vec<String>) {
    let path = tree
        .path()
        .map(|path| plain(path.syntax()).replace(' ', ""));
    let under = under
        || path.as_deref().is_some_and(|path| {
            path == "libc" || path.starts_with("libc::") || path.starts_with("::libc")
        });
    if let Some(list) = tree.use_tree_list() {
        for inner in list.use_trees() {
            from_libc(&inner, under, names);
        }
        return;
    }
    if !under {
        return;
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
    if let Some(name) = renamed.or(last).filter(|name| name != "self") {
        names.push(name);
    }
}

/// A call of a C function, alone or as an `unsafe` block's only expression: `libc::close(fd)`,
/// `unsafe { strerror_r(…) }`.
fn is_c_call(expr: &ast::Expr, names: &CNames) -> bool {
    match unparenthesized(expr.clone()) {
        ast::Expr::BlockExpr(block) if block.unsafe_token().is_some() => block
            .stmt_list()
            .filter(|list| list.statements().next().is_none())
            .and_then(|list| list.tail_expr())
            .is_some_and(|tail| is_c_call(&tail, names)),
        ast::Expr::CallExpr(call) => {
            let Some(ast::Expr::PathExpr(callee)) = call.expr() else {
                return false;
            };
            let Some(path) = callee.path() else {
                return false;
            };
            let text = plain(path.syntax()).replace(' ', "");
            if text.starts_with("libc::") || text.starts_with("::libc::") {
                return true;
            }
            path.qualifier().is_none()
                && path
                    .segment()
                    .and_then(|segment| segment.name_ref())
                    .is_some_and(|name| names.has(name.text().as_str()))
        }
        _ => false,
    }
}

/// `result` is a name the statement just before the `if` sets to a C call: `let rc = …;` or
/// `rc = …;`.
fn set_just_before(expr: &ast::IfExpr, result: &ast::Expr, names: &CNames) -> bool {
    let ast::Expr::PathExpr(path) = unparenthesized(result.clone()) else {
        return false;
    };
    let Some(name) = path
        .path()
        .filter(|path| path.qualifier().is_none())
        .and_then(|path| path.segment())
        .and_then(|segment| segment.name_ref())
        .map(|name| name.text().to_string())
    else {
        return false;
    };
    // The `if` as a statement of a block, or as its tail.
    let statement = expr
        .syntax()
        .parent()
        .filter(|parent| ast::ExprStmt::can_cast(parent.kind()))
        .unwrap_or_else(|| expr.syntax().clone());
    let Some(before) = statement
        .siblings(Direction::Prev)
        .skip(1)
        .find_map(ast::Stmt::cast)
    else {
        return false;
    };
    match before {
        ast::Stmt::LetStmt(binding) => {
            let binds = matches!(binding.pat(), Some(ast::Pat::IdentPat(ident))
                if ident.name().is_some_and(|bound| bound.text() == name.as_str()));
            binds
                && binding
                    .initializer()
                    .is_some_and(|value| is_c_call(&value, names))
        }
        ast::Stmt::ExprStmt(statement) => match statement.expr() {
            Some(ast::Expr::BinExpr(assignment))
                if matches!(
                    assignment.op_kind(),
                    Some(BinaryOp::Assignment { op: None })
                ) =>
            {
                assignment
                    .lhs()
                    .is_some_and(|target| plain(target.syntax()) == name)
                    && assignment
                        .rhs()
                        .is_some_and(|value| is_c_call(&value, names))
            }
            _ => false,
        },
        ast::Stmt::Item(_) => false,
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
            std::env::temp_dir().join(format!("mutastic-c-results-{}-{call}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), source).unwrap();
        // A function with an  block is mutated only when asked,
        // at least, and so is its check.
        let found = find_with(
            &dir,
            "sample",
            &[PathBuf::from("src/lib.rs")],
            ALL,
            UnsafeMode::Enclosing,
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

    fn of<'m>(found: &'m BTreeMap<String, Vec<String>>, function: &str) -> &'m [String] {
        found.get(function).map_or(&[], Vec::as_slice)
    }

    fn arid(mutants: &[String]) -> Vec<&str> {
        mutants
            .iter()
            .filter(|m| m.ends_with(&format!("({C_RESULT})")))
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn a_check_that_only_stops_on_a_c_failure_is_arid() {
        let found = mutants(
            r#"
use libc::{self, pthread_mutex_unlock};

extern "C" {
    fn gethostname(name: *mut u8, len: usize) -> i32;
}

pub fn lock(lock: *mut libc::pthread_mutex_t) {
    if unsafe { libc::pthread_mutex_lock(lock) } != 0 {
        panic!("lock failed");
    }
}

pub fn unlock(lock: *mut libc::pthread_mutex_t) {
    let rc = unsafe { pthread_mutex_unlock(lock) };
    if rc != 0 {
        unreachable!("unlock failed: {rc}");
    }
}

pub fn host(buf: &mut [u8]) {
    let rc;
    rc = unsafe { gethostname(buf.as_mut_ptr(), buf.len() - 1) };
    if rc < 0 {
        std::process::abort();
    }
}

pub fn closed(fd: i32) {
    if (unsafe { libc::close(fd) }) == -1 {
        panic!("close failed");
    }
}

pub fn args(buf: &mut [u8], len: usize) {
    let size = len - 1;
    let rc = unsafe { gethostname(buf.as_mut_ptr(), size) };
    if rc != 0 {
        panic!("gethostname failed");
    }
}
"#,
        );
        assert_eq!(
            of(&found, "lock")[1..],
            [
                "unsafe { libc::pthread_mutex_lock(lock) } != 0 -> true",
                "unsafe { libc::pthread_mutex_lock(lock) } != 0 -> false",
                "unsafe { libc::pthread_mutex_lock(lock) } != 0 -> (unsafe { libc::pthread_mutex_lock(lock) }) == (0)",
                "unsafe { libc::pthread_mutex_lock(lock) } != 0 -> (unsafe { libc::pthread_mutex_lock(lock) }) < (0)",
                "unsafe { libc::pthread_mutex_lock(lock) } != 0 -> (unsafe { libc::pthread_mutex_lock(lock) }) > (0)",
                "unsafe { libc::pthread_mutex_lock(lock) } != 0 -> (unsafe { libc::pthread_mutex_lock(lock) }) <= (0)",
                "unsafe { libc::pthread_mutex_lock(lock) } != 0 -> (unsafe { libc::pthread_mutex_lock(lock) }) >= (0)",
                "0 -> 1",
                "panic!(\"lock failed\"); -> ",
            ]
            .map(|mutant| format!("{mutant} ({C_RESULT})")),
            "{found:#?}"
        );
        assert!(
            !of(&found, "lock")[0].contains("arid"),
            "the function's body replaced stays counted: {found:#?}"
        );
        for function in ["unlock", "host", "closed"] {
            let all = of(&found, function);
            let compared = all
                .iter()
                .filter(|m| m.contains(" 0 ->") || m.contains(" -1 ->"));
            let mut compared = compared.peekable();
            assert!(compared.peek().is_some(), "{function}: {found:#?}");
            assert!(
                compared.all(|m| m.ends_with(&format!("({C_RESULT})"))),
                "{function}, every mutant of its comparison: {found:#?}"
            );
        }
        assert!(
            of(&found, "args")
                .iter()
                .any(|m| m.starts_with("len - 1 ->") && !m.contains("arid")),
            "what the call is given stays counted: {found:#?}"
        );
    }

    #[test]
    fn a_check_that_does_more_than_stop_is_counted() {
        let found = mutants(
            r#"
pub fn retried(fd: i32) -> i32 {
    let rc = unsafe { libc::close(fd) };
    if rc != 0 {
        return rc;
    }
    0
}

pub fn either(fd: i32) {
    if unsafe { libc::close(fd) } != 0 {
        panic!("close failed");
    } else {
        println!("closed");
    }
}

pub fn not_c(rc: i32) {
    if rc != 0 {
        panic!("bad");
    }
}

pub fn not_constant(fd: i32, want: i32) {
    if unsafe { libc::close(fd) } != want {
        panic!("close failed");
    }
}

pub fn later(fd: i32) {
    let rc = unsafe { libc::close(fd) };
    let other = rc + 1;
    if rc != 0 {
        panic!("{other}");
    }
}

pub fn rust_call(fd: i32) {
    if checked(fd) != 0 {
        panic!("bad");
    }
}

fn checked(fd: i32) -> i32 {
    fd
}
"#,
        );
        for function in [
            "retried",
            "either",
            "not_c",
            "not_constant",
            "later",
            "rust_call",
        ] {
            let all = of(&found, function);
            assert!(!all.is_empty(), "{function} has mutants: {found:#?}");
            assert!(arid(all).is_empty(), "{function}: {found:#?}");
        }
    }
}
