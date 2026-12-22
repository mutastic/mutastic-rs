//! A boundary the test before it already decides, as the Java edition skips it: in
//! `a > 0 || a > 2`, `a > 2` made `a >= 2` differs only when `a` is 2, and there `a > 0` already
//! holds, so the `||` never asks `a > 2`. The same goes for an `&&` whose earlier test fails at the
//! edge: `a != 2 && a > 2`.
//!
//! The rule acts only on what the source proves. The changed comparison is the right of an `||` or
//! `&&`, and compares a whole number that can't change while the function runs (a parameter or a
//! `let`, not `mut`, or a field of one) with an integer literal. The left holds (for `||`) or fails
//! (for `&&`) whenever that number is the literal: it is, or has among its parts joined by the same
//! operator, a comparison of the same number with an integer literal that does so.

use super::guarded::{is_integer, unparenthesized, Proof, Structs};
use super::nonzero::untouched_by_macros;
use super::*;

/// Why the boundary `change` makes to the comparison at `node` is equivalent, if the test before it
/// decides the one value where it differs.
pub(super) fn decided_before(
    node: &SyntaxNode,
    change: &Change,
    module: &str,
    structs: &Structs,
) -> Option<String> {
    if !matches!(change, Change::Boundary { .. }) {
        return None;
    }
    let expr = ast::BinExpr::cast(node.clone())?;
    let Some(BinaryOp::CmpOp(CmpOp::Ord { .. })) = expr.op_kind() else {
        return None;
    };
    let (number, edge) = against_a_literal(&expr)?;
    let joined = joined_after(&expr)?;
    let is_or = match joined.op_kind()? {
        BinaryOp::LogicOp(LogicOp::Or) => true,
        BinaryOp::LogicOp(LogicOp::And) => false,
        _ => return None,
    };
    let name = plain(number.syntax());
    let decider = deciding(&joined.lhs()?, is_or, &name, edge)?;
    let function = expr.syntax().ancestors().find_map(ast::Fn::cast)?;
    let proved = Proof {
        function: &function,
        module,
        structs,
        allow_mut: false,
    };
    (untouched_by_macros(function.syntax()) && proved.whole_number(&number)).then(|| {
        format!(
            "equivalent: differs only when {name} is {edge}. That can't happen because the {} \
             before it already decides that value, so this test never sees it.",
            plain(decider.syntax())
        )
    })
}

/// The `||` or `&&` whose right `compared` is, parentheses aside.
fn joined_after(compared: &ast::BinExpr) -> Option<ast::BinExpr> {
    let mut operand = compared.syntax().clone();
    while let Some(paren) = operand
        .parent()
        .filter(|parent| ast::ParenExpr::can_cast(parent.kind()))
    {
        operand = paren;
    }
    let joined = ast::BinExpr::cast(operand.parent()?)?;
    (joined.rhs()?.syntax() == &operand).then_some(joined)
}

/// The side that isn't a literal, and the literal's value: `(a, 2)` for `a > 2` or `2 < a`.
fn against_a_literal(compared: &ast::BinExpr) -> Option<(ast::Expr, i128)> {
    let (lhs, rhs) = (
        unparenthesized(compared.lhs()?),
        unparenthesized(compared.rhs()?),
    );
    match (is_integer(&lhs), is_integer(&rhs)) {
        (false, true) => Some((lhs, integer_literal(&plain(rhs.syntax()))?.0)),
        (true, false) => Some((rhs, integer_literal(&plain(lhs.syntax()))?.0)),
        _ => None,
    }
}

/// The comparison in `condition` that makes it hold (`is_or`) or fail (`!is_or`) whenever `name`
/// is `edge`: `condition` itself, or one of its parts joined by the same operator.
fn deciding(condition: &ast::Expr, is_or: bool, name: &str, edge: i128) -> Option<ast::BinExpr> {
    let ast::Expr::BinExpr(both) = unparenthesized(condition.clone()) else {
        return None;
    };
    match both.op_kind()? {
        BinaryOp::LogicOp(LogicOp::Or) if is_or => deciding(&both.lhs()?, is_or, name, edge)
            .or_else(|| deciding(&both.rhs()?, is_or, name, edge)),
        BinaryOp::LogicOp(LogicOp::And) if !is_or => deciding(&both.lhs()?, is_or, name, edge)
            .or_else(|| deciding(&both.rhs()?, is_or, name, edge)),
        BinaryOp::CmpOp(_) => {
            let (number, value) = against_a_literal(&both)?;
            let number_on_the_left = !is_integer(&unparenthesized(both.lhs()?));
            let holds = holds_at(both.op_token()?.text(), edge, value, number_on_the_left)?;
            (plain(number.syntax()) == name && holds == is_or).then_some(both)
        }
        _ => None,
    }
}

/// Whether `number op value` (or `value op number`) holds where `number` is `edge`.
fn holds_at(op: &str, edge: i128, value: i128, number_on_the_left: bool) -> Option<bool> {
    let (left, right) = if number_on_the_left {
        (edge, value)
    } else {
        (value, edge)
    };
    Some(match op {
        "==" => left == right,
        "!=" => left != right,
        "<" => left < right,
        "<=" => left <= right,
        ">" => left > right,
        ">=" => left >= right,
        _ => return None,
    })
}
