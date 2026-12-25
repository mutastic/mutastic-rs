//! A condition the build decides: `cfg!(…)`. Every mutant is in one build, for one target with one
//! set of features, and with debug assertions on, as the test profile has them, whatever the
//! project's own profiles say. So `cfg!(target_os = "linux")` has one value in the whole run. A
//! mutant that forces the condition to the value it already has can't change what the tests see,
//! and is skipped as equivalent; the one that forces it the other way runs.
//!
//! The condition is taken wherever a mutant forces it: alone, under `!`, in parentheses, or as one
//! side of `&&`. A `cfg!` whose value isn't known (`cfg!(test)`, as the library is built both ways,
//! or a name rustc didn't print before the first build), a `cfg!` of another path, or a name one
//! was stored in, and the mutants run.

use super::*;
use crate::cfg::Truth;

/// Why a mutant is equivalent, when it forces a `cfg!(…)` to the value the build already gives it.
pub(super) fn decided_by_build(node: &SyntaxNode, change: &Change, cfg: &Cfg) -> Option<String> {
    let Change::Always { truth, .. } = change else {
        return None;
    };
    let expr = ast::Expr::cast(node.clone())?;
    let (predicate, on) = holds_in_build(&expr, cfg)?;
    if *truth != on {
        return None;
    }
    if predicate == "debug_assertions" {
        return Some(format!(
            "equivalent: differs only when debug assertions are off. That can't happen because \
             mutastic builds with them on, as the test profile does, so the condition is always \
             {on}."
        ));
    }
    Some(format!(
        "equivalent: differs only in another build. That can't happen because every mutant is in \
         this one, for its target and features, where the condition is always {on}."
    ))
}

/// The predicate of a condition that's a `cfg!(…)`, negated any number of times, in any
/// parentheses, and what the condition is in this build; none for anything else, or when the
/// build doesn't say.
fn holds_in_build(expr: &ast::Expr, cfg: &Cfg) -> Option<(String, bool)> {
    match expr {
        ast::Expr::ParenExpr(inner) => holds_in_build(&inner.expr()?, cfg),
        ast::Expr::PrefixExpr(prefix) if prefix.op_kind() == Some(ast::UnaryOp::Not) => {
            holds_in_build(&prefix.expr()?, cfg).map(|(predicate, on)| (predicate, !on))
        }
        ast::Expr::MacroExpr(call) => {
            let predicate = predicate(call)?;
            match cfg.holds(&predicate) {
                Truth::Yes => Some((predicate, true)),
                Truth::No => Some((predicate, false)),
                Truth::Unknown => None,
            }
        }
        _ => None,
    }
}

/// What std's `cfg!` is given, without its spaces and comments: a path of the one segment `cfg`.
fn predicate(call: &ast::MacroExpr) -> Option<String> {
    let call = call.macro_call()?;
    let path = call.path()?;
    if path.qualifier().is_some() || path.syntax().text() != "cfg" {
        return None;
    }
    let given: String = call
        .token_tree()?
        .syntax()
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia())
        .map(|token| token.text().to_string())
        .collect();
    let given = given.strip_prefix('(')?.strip_suffix(')')?;
    Some(given.strip_suffix(',').unwrap_or(given).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each function's skipped mutants, by replacement.
    fn skipped(source: &str) -> BTreeMap<String, Vec<String>> {
        let dir = std::env::temp_dir().join(format!("mutastic-profile-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), source).unwrap();
        let cfg = Cfg::built("unix\ntarget_os=\"macos\"\nfeature=\"std\"\n");
        let roots = [PathBuf::from("src/lib.rs")];
        let found = find_with(&dir, "sample", &roots, STRONGER, UnsafeMode::Skip, &cfg);
        std::fs::remove_dir_all(&dir).ok();
        let mut skipped: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for mutant in &found.mutants {
            if mutant.skipped.is_some() {
                skipped
                    .entry(found.functions[mutant.function].path.clone())
                    .or_default()
                    .push(mutant.replacement.clone());
            }
        }
        skipped
    }

    #[test]
    fn a_condition_the_build_decides_is_skipped_only_where_its_value_is_kept() {
        let source = "pub fn checked(x: i32) -> i32 { if cfg!(debug_assertions) { x + 1 } else { x } }\n\
             pub fn unchecked(x: i32) -> i32 { if !cfg!(debug_assertions) { x + 1 } else { x } }\n\
             pub fn wrapped(x: i32) -> i32 { if (cfg!( debug_assertions )) { x + 1 } else { x } }\n\
             pub fn combined(x: i32) -> i32 { if cfg!(all(debug_assertions, unix)) { x + 1 } else { x } }\n\
             pub fn here(x: i32) -> i32 { if cfg!(target_os = \"macos\",) { x + 1 } else { x } }\n\
             pub fn elsewhere(x: i32) -> i32 { if cfg!(/* not */ windows) { x + 1 } else { x } }\n\
             pub fn feature(x: i32) -> i32 { if cfg!(feature = \"simd\") { x + 1 } else { x } }\n\
             pub fn version(x: i32) -> i32 { if cfg!(version(\"1.80\")) { x + 1 } else { x } }\n\
             pub fn other(x: i32) -> i32 { if cfg!(test) { x + 1 } else { x } }\n\
             pub fn and_more(x: i32) -> i32 { if cfg!(debug_assertions) && x > 0 { x + 1 } else { x } }\n\
             pub fn own(x: i32) -> i32 { if my::cfg!(debug_assertions) { x + 1 } else { x } }\n";
        let skipped = skipped(source);
        assert_eq!(skipped.get("checked"), Some(&vec!["true".to_string()]));
        // Under `!`, the mutants change the `cfg!` itself, and forcing that true keeps it.
        assert_eq!(skipped.get("unchecked"), Some(&vec!["true".to_string()]));
        assert_eq!(skipped.get("wrapped"), Some(&vec!["true".to_string()]));
        // Forced to the value it has, as one side of `&&`, too: the rest of the condition is untouched.
        assert_eq!(skipped.get("and_more"), Some(&vec!["true".to_string()]));
        for (on, function) in [
            ("true", "combined"),
            ("true", "here"),
            ("false", "elsewhere"),
            ("false", "feature"),
        ] {
            assert_eq!(
                skipped.get(function),
                Some(&vec![on.to_string()]),
                "{function}"
            );
        }
        for kept in ["other", "own", "version"] {
            assert_eq!(skipped.get(kept), None, "{kept}: {skipped:?}");
        }
    }
}
