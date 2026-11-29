//! Arid sites the Java edition skips too, made so they're counted, kept by id, audited and brought
//! back by `mutate:`, and skipped:
//!
//! ```text
//! thread::sleep(pause);                                  // only waits
//! thread::sleep(Duration::from_millis(attempt * 100));  // only sets how long to wait
//! Vec::with_capacity(orders.len() * 2)                   // only sizes a collection
//! Err("amount must be positive")                         // only an error's message
//! order.expect("an order to ship")                       // only a failed check's message
//! impl fmt::Debug for Order { .. }                       // a debug representation
//! impl Hash for Order { .. }                             // any hash consistent with `Eq`
//! impl Visitor for OrderVisitor { fn expecting(..) }     // only an error's message
//! ```
//!
//! A time that goes anywhere but a sleep (a timeout, a deadline, a backoff kept in a variable)
//! stays counted: it decides whether the code gives up, which a test can see. So does a `Display`
//! impl, which is often what a person or a program reads.

use super::*;
use ra_ap_syntax::ast::HasArgList;

use crate::arid::{
    DEBUG, ERROR_MESSAGE, FAILED_CHECK_MESSAGE, HASH, ONLY_SIZES, ONLY_WAITS, WAIT_TIME,
};

/// The operators that change a number worked out, or given, by the code.
const NUMBERS: &[&str] = &[
    CONSTANT_VALUE,
    MATH,
    ARITHMETIC_REPLACEMENT,
    OTHER_ARITHMETIC,
    KEEP_OPERAND,
    REMOVE_NEGATION,
    BITWISE,
];

/// Calls whose number is only the room a collection starts with or makes.
const CAPACITY_CALLS: &[&str] = &[
    "with_capacity",
    "with_capacity_and_hasher",
    "reserve",
    "reserve_exact",
];

/// `Duration`'s constructors from a number.
const DURATIONS: &[&str] = &["from_secs", "from_millis", "from_micros", "from_nanos"];

/// Calls whose text only tells a person what went wrong.
const ERROR_CALLS: &[&str] = &["Err", "context", "with_context", "wrap_err"];

/// What makes a `String` (or a `Box<dyn Error>`) of a literal, and nothing else.
const TEXT_CONVERSIONS: &[&str] = &["into", "to_string", "to_owned"];

/// Why the mutant `operator` makes at `node` is arid, if it is.
pub(super) fn reason(operator: &str, node: &SyntaxNode) -> Option<String> {
    representation(node)
        .or_else(|| {
            (operator == REMOVE_VOID_CALL || operator == REMOVE_DISCARDED_CALL)
                .then(|| sleeps(node))
                .flatten()
        })
        .or_else(|| {
            (operator == STRING_CONSTANT)
                .then(|| message(node))
                .flatten()
        })
        .or_else(|| {
            NUMBERS
                .contains(&operator)
                .then(|| number(operator, node))
                .flatten()
        })
        .map(str::to_string)
}

/// Inside `impl Debug for T`'s `fmt`, or `impl Hash for T`'s `hash`; or serde's `Visitor::expecting`
/// or `Expected::fmt`, which only say what a failed deserialization expected, in its error.
fn representation(node: &SyntaxNode) -> Option<&'static str> {
    let function = node.ancestors().find_map(ast::Fn::cast)?;
    let name = function.name()?.text().to_string();
    let implementation = ast::Impl::cast(function.syntax().parent()?.parent()?)?;
    let tr = plain(implementation.trait_()?.syntax()).replace(' ', "");
    match (last_segment(&tr), name.as_str()) {
        ("Debug", "fmt") => Some(DEBUG),
        ("Hash", "hash") => Some(HASH),
        ("Visitor", "expecting") | ("Expected", "fmt") => Some(ERROR_MESSAGE),
        _ => None,
    }
}

/// `thread::sleep(d);` or `tokio::time::sleep(d).await;` removed.
fn sleeps(statement: &SyntaxNode) -> Option<&'static str> {
    let expr = ast::ExprStmt::cast(statement.clone())?.expr()?;
    let (call, awaited) = match expr {
        ast::Expr::AwaitExpr(awaited) => (awaited.expr()?, true),
        other => (other, false),
    };
    let ast::Expr::CallExpr(call) = call else {
        return None;
    };
    let path = plain(call.expr()?.syntax()).replace(' ', "");
    let sleep = last_segment(&path) == "sleep" && (awaited || path.ends_with("thread::sleep"));
    sleep.then_some(ONLY_WAITS)
}

/// A literal that only says what went wrong: an `Err`'s or a `context`'s, or an `expect`'s.
fn message(literal: &SyntaxNode) -> Option<&'static str> {
    let mut given = literal.clone();
    // `"..".into()`, `"..".to_string()`, `String::from("..")`: still only the text.
    loop {
        let parent = given.parent()?;
        if let Some(call) = ast::MethodCallExpr::cast(parent.clone()) {
            let converts = call.receiver().is_some_and(|r| r.syntax() == &given)
                && call
                    .arg_list()
                    .is_some_and(|list| list.args().next().is_none())
                && call
                    .name_ref()
                    .is_some_and(|name| TEXT_CONVERSIONS.contains(&name.text().as_str()));
            if !converts {
                return None;
            }
            given = parent;
            continue;
        }
        if ast::ArgList::can_cast(parent.kind()) {
            let call = parent.parent()?;
            let name = callee(&call)?;
            if name == "from" && conversion_from(&call) {
                given = call;
                continue;
            }
            return if ERROR_CALLS.contains(&name.as_str()) {
                Some(ERROR_MESSAGE)
            } else if name == "expect" {
                Some(FAILED_CHECK_MESSAGE)
            } else {
                None
            };
        }
        return None;
    }
}

/// `String::from(..)` or `Box::from(..)`.
fn conversion_from(call: &SyntaxNode) -> bool {
    let Some(ast::Expr::PathExpr(path)) = ast::CallExpr::cast(call.clone()).and_then(|c| c.expr())
    else {
        return false;
    };
    let path = plain(path.syntax()).replace(' ', "");
    path == "String::from" || path == "Box::from"
}

/// A number that only sizes a collection or says how long to sleep. A variable's first `0` or `1`
/// counts: a counter or a total that starts wrong is a wrong answer, which tests catch.
fn number(_operator: &str, node: &SyntaxNode) -> Option<&'static str> {
    if sizes(node) || local_used_once(node).is_some_and(|used| sizes(&used)) {
        return Some(ONLY_SIZES);
    }
    let (call, _) = taken_by(node)?;
    let name = callee(&call)?;
    if is_sleep(&call) {
        return Some(WAIT_TIME);
    }
    let duration = DURATIONS.contains(&name.as_str()) || is_duration_new(&call);
    if duration {
        let (outer, _) = taken_by(&call)?;
        return is_sleep(&outer).then_some(WAIT_TIME);
    }
    None
}

/// Whether `node`'s value goes into a call that only sizes a collection.
fn sizes(node: &SyntaxNode) -> bool {
    let Some((call, position)) = taken_by(node) else {
        return false;
    };
    callee(&call).is_some_and(|name| {
        CAPACITY_CALLS.contains(&name.as_str())
            && (name != "with_capacity_and_hasher" || position == 0)
    })
}

/// The call `node`'s value goes straight into as an argument, through what only works it out
/// (parentheses, a cast, arithmetic, a minus), and which argument it is.
fn taken_by(node: &SyntaxNode) -> Option<(SyntaxNode, usize)> {
    let value = worked_out(node);
    let parent = value.parent()?;
    let list = ast::ArgList::cast(parent.clone())?;
    let position = list.args().position(|arg| arg.syntax() == &value)?;
    Some((parent.parent()?, position))
}

/// The expression `node` is worked into by only parentheses, casts, arithmetic and a minus:
/// `node` itself, when it's in nothing else.
fn worked_out(node: &SyntaxNode) -> SyntaxNode {
    let mut value = node.clone();
    while let Some(parent) = value.parent() {
        let works_out = match parent.kind() {
            SyntaxKind::PAREN_EXPR | SyntaxKind::CAST_EXPR | SyntaxKind::PREFIX_EXPR => true,
            SyntaxKind::BIN_EXPR => ast::BinExpr::cast(parent.clone())
                .and_then(|b| b.op_kind())
                .is_some_and(|op| matches!(op, BinaryOp::ArithOp(_))),
            _ => false,
        };
        if !works_out {
            break;
        }
        value = parent;
    }
    value
}

/// Whether `text` has `word` in it as a whole identifier.
fn names_word(text: &str, word: &str) -> bool {
    let part_of_a_name = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(part_of_a_name) && !after.is_some_and(part_of_a_name)
    })
}

/// Where the local `let name = <node worked out>;` is used, when that's the one place: none when
/// it's used again, a later `let` names it again, or a macro mentions it, whose use can't be seen.
fn local_used_once(node: &SyntaxNode) -> Option<SyntaxNode> {
    let value = worked_out(node);
    let local = ast::LetStmt::cast(value.parent()?)?;
    if local.initializer()?.syntax() != &value {
        return None;
    }
    let ast::Pat::IdentPat(pattern) = local.pat()? else {
        return None;
    };
    let name = pattern.name()?.text().to_string();
    let mut used = None;
    for after in local
        .syntax()
        .siblings(ra_ap_syntax::Direction::Next)
        .skip(1)
    {
        for inner in after.descendants() {
            let names_it = match inner.kind() {
                // A method or a field of that name is another thing.
                SyntaxKind::NAME_REF => {
                    ast::NameRef::cast(inner.clone()).is_some_and(|r| r.text() == name.as_str())
                        && !inner.parent().is_some_and(|parent| {
                            matches!(
                                parent.kind(),
                                SyntaxKind::METHOD_CALL_EXPR | SyntaxKind::FIELD_EXPR
                            )
                        })
                }
                SyntaxKind::NAME => {
                    ast::Name::cast(inner.clone()).is_some_and(|n| n.text() == name.as_str())
                }
                // A macro's tokens, a format string's `{name}` among them.
                SyntaxKind::TOKEN_TREE => inner.children_with_tokens().any(|token| {
                    token
                        .as_token()
                        .is_some_and(|token| names_word(token.text(), &name))
                }),
                _ => false,
            };
            if !names_it {
                continue;
            }
            let path_use = ast::NameRef::cast(inner.clone())
                .and_then(|r| r.syntax().ancestors().find_map(ast::PathExpr::cast));
            match (used.is_none(), path_use) {
                (true, Some(path)) => used = Some(path.syntax().clone()),
                _ => return None,
            }
        }
    }
    used
}

/// `thread::sleep(..)`, `tokio::time::sleep(..)`, `sleep(..)`: a function called `sleep`.
fn is_sleep(call: &SyntaxNode) -> bool {
    ast::CallExpr::can_cast(call.kind()) && callee(call).is_some_and(|name| name == "sleep")
}

/// `Duration::new(secs, nanos)`.
fn is_duration_new(call: &SyntaxNode) -> bool {
    ast::CallExpr::cast(call.clone())
        .and_then(|c| c.expr())
        .is_some_and(|path| {
            plain(path.syntax())
                .replace(' ', "")
                .ends_with("Duration::new")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Each function's mutants, `site -> replacement (why it's skipped)`, operators by short name.
    fn mutants(source: &str) -> BTreeMap<String, Vec<String>> {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("mutastic-arid-sites-{}-{call}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), source).unwrap();
        let found = find(&dir, "sample", &[PathBuf::from("src/lib.rs")], ALL);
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

    #[test]
    fn a_pure_sleep_is_arid_and_a_timeout_is_counted() {
        let found = mutants(
            r#"
use std::thread;
use std::time::Duration;

pub fn pause(attempt: u64) {
    thread::sleep(Duration::from_millis(attempt * 100));
}

pub async fn later(pause: Duration) {
    tokio::time::sleep(pause).await;
}

pub fn timeout() -> Duration {
    let limit = Duration::from_secs(30);
    limit
}
"#,
        );
        assert_eq!(
            of(&found, "pause")[2..],
            [
                "thread::sleep(Duration::from_millis(attempt * 100)); ->  (arid: only waits)",
                "attempt * 100 -> (attempt) / (100) (arid: only sets how long to wait)",
                "attempt * 100 -> (attempt) + (100) (arid: only sets how long to wait)",
                "attempt * 100 -> (attempt) - (100) (arid: only sets how long to wait)",
                "attempt * 100 -> (attempt) % (100) (arid: only sets how long to wait)",
                "attempt * 100 -> attempt (arid: only sets how long to wait)",
                "100 -> 101 (arid: only sets how long to wait)",
                "100 -> 99 (arid: only sets how long to wait)",
                "100 -> 0 (arid: only sets how long to wait)",
                "100 -> 1 (arid: only sets how long to wait)",
            ],
            "{found:#?}"
        );
        assert_eq!(
            of(&found, "later")[2..],
            ["tokio::time::sleep(pause).await; ->  (arid: only waits)"],
            "{found:#?}"
        );
        assert!(
            of(&found, "timeout").iter().any(|m| m == "30 -> 0"),
            "a timeout's number is counted: {found:#?}"
        );
        assert!(
            of(&found, "timeout").iter().all(|m| !m.contains("arid")),
            "{found:#?}"
        );
    }

    /// A capacity worked out into a local first, anyhow's shape, is still only a capacity when the
    /// call is the local's one use. Used again, named again, or mentioned in a macro, whose use
    /// can't be told, it counts.
    #[test]
    fn a_capacity_through_a_local_used_once_is_arid() {
        let found = mutants(
            r#"
pub fn once(message: &str) -> String {
    let len = message.len() + 2;
    let mut text = String::with_capacity(len);
    text.push_str(message);
    text.push_str(&message.len().to_string());
    text
}

pub fn twice(message: &str) -> (String, usize) {
    let len = message.len() + 2;
    (String::with_capacity(len), len)
}

pub fn shadowed(message: &str) -> String {
    let len = message.len() + 2;
    let len = len * 3;
    String::with_capacity(len)
}

pub fn in_a_macro(message: &str) -> String {
    let len = message.len() + 2;
    let text = String::with_capacity(len);
    format!("{text}{len}")
}
"#,
        );
        let once = of(&found, "once");
        assert!(
            once.iter().any(|m| m.starts_with("message.len() + 2 -> ")
                && m.ends_with("(arid: only sizes a collection's first allocation)")),
            "{found:#?}"
        );
        for counted in ["twice", "shadowed", "in_a_macro"] {
            let mutants = of(&found, counted);
            assert!(
                mutants
                    .iter()
                    .any(|m| m.starts_with("message.len() + 2 -> ")),
                "{counted}: {found:#?}"
            );
            // The first local's: in `shadowed`, the second is used once, and only sizes.
            let mut first_local = mutants
                .iter()
                .filter(|m| m.starts_with("message.len() + 2 -> ") || m.starts_with("2 -> "));
            assert!(
                first_local.all(|m| !m.contains("arid")),
                "{counted}: {found:#?}"
            );
        }
    }

    #[test]
    fn a_capacity_is_arid_and_a_bound_is_counted() {
        let found = mutants(
            r#"
pub fn names(orders: &[u32]) -> Vec<String> {
    let mut names = Vec::with_capacity(orders.len() * 2);
    names.reserve(16);
    names
}

pub fn bound(orders: &[u32]) -> usize {
    orders.len() * 2
}
"#,
        );
        let names = of(&found, "names");
        assert!(
            names.iter().any(|m| m
                == "orders.len() * 2 -> (orders.len()) / (2) (arid: only sizes a collection's first allocation)"),
            "{found:#?}"
        );
        assert!(
            names
                .iter()
                .any(|m| m == "16 -> 17 (arid: only sizes a collection's first allocation)"),
            "{found:#?}"
        );
        assert!(
            of(&found, "bound").iter().all(|m| !m.contains("arid")),
            "{found:#?}"
        );
    }

    #[test]
    fn an_errors_text_is_arid_and_a_first_zero_or_one_counts() {
        let found = mutants(
            r#"
pub fn checked(order: Option<u32>, amount: i64) -> Result<u32, String> {
    let mut count = 0;
    let mut start = 2;
    if amount < 0 {
        return Err("amount must be positive".into());
    }
    count += 1;
    start += count;
    let shown = "an order";
    Ok(order.expect("an order to ship") + count + start + shown.len() as u32)
}
"#,
        );
        let checked = of(&found, "checked");
        for arid in [
            "\"amount must be positive\" -> \"\" (arid: only an error's message)",
            "\"an order to ship\" -> \"\" (arid: only a failed check's message)",
        ] {
            assert!(checked.iter().any(|m| m == arid), "{arid}: {found:#?}");
        }
        for counted in ["0 -> 1", "2 -> 3", "\"an order\" -> \"\""] {
            assert!(
                checked.iter().any(|m| m == counted),
                "{counted}: {found:#?}"
            );
        }
    }

    /// serde's `Visitor::expecting` and `Expected::fmt` only write what a failed deserialization
    /// expected into its error; the visitor's `visit_…` methods, and an `expecting` of a type's own,
    /// stay counted.
    #[test]
    fn what_a_deserializer_expected_is_only_an_errors_message() {
        let found = mutants(
            r#"
use std::fmt;
use serde::de::{self, Expected, Visitor};

pub struct Ids;

impl<'de> Visitor<'de> for Ids {
    type Value = u32;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        if true { formatter.write_str("an id") } else { formatter.write_str("a number") }
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<u32, E> {
        if value > 10 { Ok(1) } else { Ok(0) }
    }
}

pub struct Length(usize);

impl Expected for Length {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        if self.0 == 1 { formatter.write_str("1 element") } else { formatter.write_str("elements") }
    }
}

pub struct Form;

impl Form {
    pub fn expecting(&self, size: usize) -> bool {
        size > 2
    }
}
"#,
        );
        for arid in [
            "<Ids as Visitor<'de>>::expecting",
            "<Length as Expected>::fmt",
        ] {
            let mutants = of(&found, arid);
            assert!(!mutants.is_empty(), "{arid}: {found:#?}");
            assert!(
                mutants
                    .iter()
                    .all(|m| m.ends_with("(arid: only an error's message)")
                        || m.contains("(equivalent: ")),
                "{arid}: {found:#?}"
            );
        }
        for counted in ["<Ids as Visitor<'de>>::visit_u64", "Form::expecting"] {
            let mutants = of(&found, counted);
            assert!(!mutants.is_empty(), "{counted}: {found:#?}");
            assert!(
                mutants.iter().all(|m| !m.contains("arid")),
                "{counted}: {found:#?}"
            );
        }
    }

    #[test]
    fn a_debug_or_hash_impl_is_arid_and_display_is_counted() {
        let found = mutants(
            r#"
use std::fmt;
use std::hash::{Hash, Hasher};

pub struct Order { id: u32 }

impl fmt::Debug for Order {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.id > 0 { f.write_str("Order") } else { f.write_str("none") }
    }
}

impl fmt::Display for Order {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.id > 0 { f.write_str("Order") } else { f.write_str("none") }
    }
}

impl Hash for Order {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl Order {
    pub fn new(id: u32) -> Option<Self> {
        Some(Order { id })
    }
}
"#,
        );
        let debug = of(&found, "<Order as fmt::Debug>::fmt");
        assert!(!debug.is_empty(), "{found:#?}");
        assert!(
            debug.iter().all(
                |m| m.ends_with("(arid: `Debug::fmt` is a debug representation)")
                    || m.contains("(equivalent: ")
            ),
            "{found:#?}"
        );
        assert!(debug.iter().any(|m| m.contains("-> Ok(())")), "{found:#?}");
        let display = of(&found, "<Order as fmt::Display>::fmt");
        assert!(
            display.iter().any(|m| m.contains("-> Ok(())"))
                && display.iter().all(|m| !m.contains("arid")),
            "{found:#?}"
        );
        let hash = of(&found, "<Order as Hash>::hash");
        assert!(!hash.is_empty(), "{found:#?}");
        assert!(
            hash.iter().all(
                |m| m.ends_with("(arid: `Hash::hash` may give any value consistent with `Eq`)")
            ),
            "{found:#?}"
        );
        assert!(
            of(&found, "Order::new")
                .iter()
                .any(|m| m.ends_with("-> None")),
            "{found:#?}"
        );
    }
}
