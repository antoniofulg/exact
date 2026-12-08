//! Helpers for `class=` style-choice trees and pure constant-boolean folding.
//!
//! `class=` accepts a single style name (`class=Card`), `none`, or an arbitrary
//! nested ternary tree whose leaves are style names or `none` (up to
//! [`MAX_CLASS_LEAVES`] leaves). Style names are syntax, not value bindings, so
//! condition walking and substitution only touch ternary conditions.

use crate::{BinOp, Expr, Span, TemplatePart, UnOp};

/// Maximum number of style/`none` leaves allowed in one `class=` choice tree.
pub const MAX_CLASS_LEAVES: usize = 16;

/// One leaf of a `class=` choice tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassLeaf<'a> {
    /// A declared `style Name`.
    Style(&'a str, Span),
    /// An explicit `none` arm applying no class rows.
    None(Span),
}

/// Structural rejection for a `class=` expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassError {
    /// A leaf is neither a style identifier nor `none`.
    Invalid(Span),
    /// The choice tree has more than [`MAX_CLASS_LEAVES`] leaves.
    TooManyLeaves {
        /// Total leaf count found.
        count: usize,
        /// Configured cap ([`MAX_CLASS_LEAVES`]).
        limit: usize,
        /// Span of the `class=` expression.
        span: Span,
    },
}

/// Validate `expr` as a `class=` choice tree and return its leaves left to right.
pub fn leaves(expr: &Expr) -> Result<Vec<ClassLeaf<'_>>, ClassError> {
    fn walk<'a>(expr: &'a Expr, out: &mut Vec<ClassLeaf<'a>>) -> Result<(), ClassError> {
        match expr {
            Expr::Ident(name, span) => {
                out.push(ClassLeaf::Style(name, *span));
                Ok(())
            }
            Expr::None(span) => {
                out.push(ClassLeaf::None(*span));
                Ok(())
            }
            Expr::Ternary(_, yes, no, _) => {
                walk(yes, out)?;
                walk(no, out)
            }
            other => Err(ClassError::Invalid(other.span())),
        }
    }
    let mut out = Vec::new();
    walk(expr, &mut out)?;
    if out.len() > MAX_CLASS_LEAVES {
        return Err(ClassError::TooManyLeaves {
            count: out.len(),
            limit: MAX_CLASS_LEAVES,
            span: expr.span(),
        });
    }
    Ok(out)
}

/// Collect every style identifier leaf in `expr` left to right (lenient; ignores
/// `none` and malformed leaves).
pub fn style_names(expr: &Expr) -> Vec<(&str, Span)> {
    fn walk<'a>(expr: &'a Expr, out: &mut Vec<(&'a str, Span)>) {
        match expr {
            Expr::Ident(name, span) => out.push((name, *span)),
            Expr::Ternary(_, yes, no, _) => {
                walk(yes, out);
                walk(no, out);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(expr, &mut out);
    out
}

/// Visit every condition expression in a `class=` ternary tree in source order.
pub fn for_each_cond<'a>(expr: &'a Expr, f: &mut impl FnMut(&'a Expr)) {
    if let Expr::Ternary(cond, yes, no, _) = expr {
        f(cond);
        for_each_cond(yes, f);
        for_each_cond(no, f);
    }
}

/// Map every condition in a `class=` ternary tree while preserving style and
/// `none` leaves unchanged.
pub fn map_conds(expr: &Expr, f: &mut impl FnMut(&Expr) -> Expr) -> Expr {
    match expr {
        Expr::Ternary(cond, yes, no, span) => Expr::Ternary(
            Box::new(f(cond)),
            Box::new(map_conds(yes, f)),
            Box::new(map_conds(no, f)),
            *span,
        ),
        other => other.clone(),
    }
}

/// Fold any ternary in `expr` whose condition is a pure constant boolean.
pub fn fold_expr(expr: &Expr) -> Expr {
    match expr {
        Expr::Ternary(cond, yes, no, span) => {
            if let Some(b) = eval_const_bool(cond) {
                fold_expr(if b { yes } else { no })
            } else {
                Expr::Ternary(
                    cond.clone(),
                    Box::new(fold_expr(yes)),
                    Box::new(fold_expr(no)),
                    *span,
                )
            }
        }
        other => other.clone(),
    }
}

/// Recursion bound for constant evaluation: covers the parser's
/// `MAX_TREE_DEPTH` (100) plus `Expr::Typed` and inlining wrappers while
/// staying bounded against stack overflow.
pub const MAX_CONST_DEPTH: usize = 256;
const _: () = assert!(MAX_CONST_DEPTH >= crate::parser::MAX_TREE_DEPTH * 2);

/// Maximum byte length produced by constant string folding, preventing
/// exponential growth across chained `let` concatenations and staying within
/// the VM's value-byte limit.
const MAX_CONST_STR_LEN: usize = 4096;

/// Maximum `some(...)` nesting depth folded by constant evaluation, matching
/// the runner VM's `MAX_VALUE_DEPTH` (64) so folding never suppresses a
/// `ValueTooDeep` trap.
const MAX_CONST_OPTION_DEPTH: u32 = 64;

/// A constant scalar evaluated from a pure, trap-free literal expression.
#[derive(Debug, Clone, PartialEq)]
pub enum ConstScalar {
    /// A boolean literal.
    Bool(bool),
    /// A finite numeric literal.
    Number(f64),
    /// A string literal.
    Str(String),
    /// `none`.
    None,
    /// `some(payload)` whose payload is itself a pure constant scalar.
    Some(Box<ConstScalar>),
}

impl ConstScalar {
    fn option_depth(&self) -> u32 {
        match self {
            Self::Some(inner) => 1 + inner.option_depth(),
            _ => 0,
        }
    }

    fn str_bytes(&self) -> usize {
        match self {
            Self::Str(s) => s.len(),
            Self::Some(inner) => inner.str_bytes(),
            _ => 0,
        }
    }
}

fn lookup_scalar(
    env: &[(&str, ConstScalar)],
    outer: &dyn Fn(&str) -> Option<ConstScalar>,
    name: &str,
) -> Option<ConstScalar> {
    if let Some((_, v)) = env.iter().rev().find(|(k, _)| *k == name) {
        return Some(v.clone());
    }
    outer(name)
}

fn const_scalar_eq(a: &ConstScalar, b: &ConstScalar) -> Option<bool> {
    match (a, b) {
        (ConstScalar::Bool(x), ConstScalar::Bool(y)) => Some(x == y),
        (ConstScalar::Number(x), ConstScalar::Number(y)) => Some(x == y),
        (ConstScalar::Str(x), ConstScalar::Str(y)) => Some(x == y),
        (ConstScalar::None, ConstScalar::None) => Some(true),
        (ConstScalar::Some(x), ConstScalar::Some(y)) => const_scalar_eq(x, y),
        (ConstScalar::None, ConstScalar::Some(_)) | (ConstScalar::Some(_), ConstScalar::None) => {
            Some(false)
        }
        _ => None,
    }
}

/// Evaluate `expr` to a [`ConstScalar`] with outer bindings supplied by `outer`.
/// Only folds pure, trap-free operands so expression folding never discards a
/// subexpression that could trap at runtime.
pub fn eval_const_scalar_with(
    expr: &Expr,
    outer: &dyn Fn(&str) -> Option<ConstScalar>,
) -> Option<ConstScalar> {
    eval_const_scalar_in(expr, &[], outer, MAX_CONST_DEPTH)
}

fn eval_const_scalar_in(
    expr: &Expr,
    env: &[(&str, ConstScalar)],
    outer: &dyn Fn(&str) -> Option<ConstScalar>,
    depth: usize,
) -> Option<ConstScalar> {
    if depth == 0 {
        return None;
    }
    match expr {
        Expr::Typed(inner, _, _) => eval_const_scalar_in(inner, env, outer, depth - 1),
        Expr::Ident(name, _) => lookup_scalar(env, outer, name),
        Expr::Bool(b, _) => Some(ConstScalar::Bool(*b)),
        Expr::Number(n, _) if n.is_finite() => Some(ConstScalar::Number(*n)),
        Expr::Str(s, _) => Some(ConstScalar::Str(s.clone())),
        Expr::Template(parts, _) => {
            let mut s = String::new();
            for part in parts {
                match part {
                    TemplatePart::Text(t) => {
                        if s.len().saturating_add(t.len()) > MAX_CONST_STR_LEN {
                            return None;
                        }
                        s.push_str(t);
                    }
                    TemplatePart::Expr(inner) => {
                        match eval_const_scalar_in(inner, env, outer, depth - 1)? {
                            ConstScalar::Str(t) => {
                                if s.len().saturating_add(t.len()) > MAX_CONST_STR_LEN {
                                    return None;
                                }
                                s.push_str(&t);
                            }
                            _ => return None,
                        }
                    }
                }
            }
            Some(ConstScalar::Str(s))
        }
        Expr::None(_) => Some(ConstScalar::None),
        Expr::Some(inner, _) => {
            let payload = eval_const_scalar_in(inner, env, outer, depth - 1)?;
            (payload.option_depth() < MAX_CONST_OPTION_DEPTH
                && payload.str_bytes() <= MAX_CONST_STR_LEN)
                .then(|| ConstScalar::Some(Box::new(payload)))
        }
        Expr::Unary(UnOp::Neg, inner, _) => {
            match eval_const_scalar_in(inner, env, outer, depth - 1)? {
                ConstScalar::Number(n) => Some(ConstScalar::Number(-n)),
                _ => None,
            }
        }
        Expr::Unary(UnOp::Not, inner, _) => {
            eval_const_bool_in(inner, env, outer, depth - 1).map(|b| ConstScalar::Bool(!b))
        }
        Expr::Ternary(cond, yes, no, _) => {
            let b = eval_const_bool_in(cond, env, outer, depth - 1)?;
            eval_const_scalar_in(if b { yes } else { no }, env, outer, depth - 1)
        }
        Expr::Match {
            subject,
            var,
            some,
            none,
            ..
        } => match eval_const_scalar_in(subject, env, outer, depth - 1)? {
            ConstScalar::None => eval_const_scalar_in(none, env, outer, depth - 1),
            ConstScalar::Some(payload) => {
                let mut next = env.to_vec();
                next.push((var.as_str(), *payload));
                eval_const_scalar_in(some, &next, outer, depth - 1)
            }
            _ => None,
        },
        Expr::Let {
            name, value, body, ..
        } => {
            let bound = eval_const_scalar_in(value, env, outer, depth - 1)?;
            let mut next = env.to_vec();
            next.push((name.as_str(), bound));
            eval_const_scalar_in(body, &next, outer, depth - 1)
        }
        Expr::Binary(op, lhs, rhs, _) => match op {
            BinOp::Add => match (
                eval_const_scalar_in(lhs, env, outer, depth - 1)?,
                eval_const_scalar_in(rhs, env, outer, depth - 1)?,
            ) {
                (ConstScalar::Str(mut a), ConstScalar::Str(b))
                    if a.len().saturating_add(b.len()) <= MAX_CONST_STR_LEN =>
                {
                    a.push_str(&b);
                    Some(ConstScalar::Str(a))
                }
                (ConstScalar::Number(x), ConstScalar::Number(y)) if (x + y).is_finite() => {
                    Some(ConstScalar::Number(x + y))
                }
                _ => None,
            },
            BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                let (ConstScalar::Number(x), ConstScalar::Number(y)) = (
                    eval_const_scalar_in(lhs, env, outer, depth - 1)?,
                    eval_const_scalar_in(rhs, env, outer, depth - 1)?,
                ) else {
                    return None;
                };
                let n = match op {
                    BinOp::Sub => x - y,
                    BinOp::Mul => x * y,
                    BinOp::Div if y != 0.0 => x / y,
                    BinOp::Rem if y != 0.0 => x % y,
                    _ => return None,
                };
                n.is_finite().then_some(ConstScalar::Number(n))
            }
            BinOp::And
            | BinOp::Or
            | BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge => eval_const_bool_in(expr, env, outer, depth).map(ConstScalar::Bool),
        },
        _ => None,
    }
}

/// Evaluate `expr` to a constant boolean when it depends only on pure literal
/// scalars, boolean operators, comparisons, constant `let`/`match` bindings, and
/// constant ternaries. Returns `None` for any runtime value (free identifiers,
/// member accesses, calls).
pub fn eval_const_bool(expr: &Expr) -> Option<bool> {
    eval_const_bool_with(expr, &|_| None)
}

/// Like [`eval_const_bool`], reading outer bindings from `outer`.
pub fn eval_const_bool_with(
    expr: &Expr,
    outer: &dyn Fn(&str) -> Option<ConstScalar>,
) -> Option<bool> {
    eval_const_bool_in(expr, &[], outer, MAX_CONST_DEPTH)
}

fn eval_const_bool_in(
    expr: &Expr,
    env: &[(&str, ConstScalar)],
    outer: &dyn Fn(&str) -> Option<ConstScalar>,
    depth: usize,
) -> Option<bool> {
    if depth == 0 {
        return None;
    }
    match expr {
        Expr::Typed(inner, _, _) => eval_const_bool_in(inner, env, outer, depth - 1),
        Expr::Ident(name, _) => match lookup_scalar(env, outer, name) {
            Some(ConstScalar::Bool(b)) => Some(b),
            _ => None,
        },
        Expr::Bool(b, _) => Some(*b),
        Expr::Unary(UnOp::Not, inner, _) => {
            eval_const_bool_in(inner, env, outer, depth - 1).map(|b| !b)
        }
        Expr::Ternary(cond, yes, no, _) => {
            let b = eval_const_bool_in(cond, env, outer, depth - 1)?;
            eval_const_bool_in(if b { yes } else { no }, env, outer, depth - 1)
        }
        Expr::Match {
            subject,
            var,
            some,
            none,
            ..
        } => match eval_const_scalar_in(subject, env, outer, depth - 1)? {
            ConstScalar::None => eval_const_bool_in(none, env, outer, depth - 1),
            ConstScalar::Some(payload) => {
                let mut next = env.to_vec();
                next.push((var.as_str(), *payload));
                eval_const_bool_in(some, &next, outer, depth - 1)
            }
            _ => None,
        },
        Expr::Let {
            name, value, body, ..
        } => {
            let bound = eval_const_scalar_in(value, env, outer, depth - 1)?;
            let mut next = env.to_vec();
            next.push((name.as_str(), bound));
            eval_const_bool_in(body, &next, outer, depth - 1)
        }
        Expr::Binary(BinOp::And, lhs, rhs, _) => {
            match eval_const_bool_in(lhs, env, outer, depth - 1) {
                Some(false) => Some(false),
                Some(true) => eval_const_bool_in(rhs, env, outer, depth - 1),
                None => None,
            }
        }
        Expr::Binary(BinOp::Or, lhs, rhs, _) => {
            match eval_const_bool_in(lhs, env, outer, depth - 1) {
                Some(true) => Some(true),
                Some(false) => eval_const_bool_in(rhs, env, outer, depth - 1),
                None => None,
            }
        }
        Expr::Binary(op @ (BinOp::Eq | BinOp::Ne), lhs, rhs, _) => {
            let (a, b) = (
                eval_const_scalar_in(lhs, env, outer, depth - 1)?,
                eval_const_scalar_in(rhs, env, outer, depth - 1)?,
            );
            let same = const_scalar_eq(&a, &b)?;
            Some(if *op == BinOp::Eq { same } else { !same })
        }
        Expr::Binary(op @ (BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge), lhs, rhs, _) => {
            let (ConstScalar::Number(x), ConstScalar::Number(y)) = (
                eval_const_scalar_in(lhs, env, outer, depth - 1)?,
                eval_const_scalar_in(rhs, env, outer, depth - 1)?,
            ) else {
                return None;
            };
            Some(match op {
                BinOp::Lt => x < y,
                BinOp::Le => x <= y,
                BinOp::Gt => x > y,
                BinOp::Ge => x >= y,
                _ => unreachable!(),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp() -> Span {
        Span::point(1, 1)
    }

    #[test]
    fn const_bool_folds_literals_and_leaves_runtime_alone() {
        let eq = Expr::Binary(
            BinOp::Eq,
            Expr::Str("ghost".into(), sp()).into(),
            Expr::Str("ghost".into(), sp()).into(),
            sp(),
        );
        assert_eq!(eval_const_bool(&eq), Some(true));

        let ne = Expr::Binary(
            BinOp::Eq,
            Expr::Str("primary".into(), sp()).into(),
            Expr::Str("ghost".into(), sp()).into(),
            sp(),
        );
        assert_eq!(eval_const_bool(&ne), Some(false));

        let runtime = Expr::Binary(
            BinOp::Eq,
            Expr::Ident("variant".into(), sp()).into(),
            Expr::Str("ghost".into(), sp()).into(),
            sp(),
        );
        assert_eq!(eval_const_bool(&runtime), None);

        // Short-circuiting `&&` and `||`.
        let short_and = Expr::Binary(BinOp::And, ne.clone().into(), runtime.clone().into(), sp());
        assert_eq!(eval_const_bool(&short_and), Some(false));
        let short_or = Expr::Binary(BinOp::Or, eq.clone().into(), runtime.into(), sp());
        assert_eq!(eval_const_bool(&short_or), Some(true));

        // Non-constant `let` values and `some(...)` payloads must not be folded away,
        // because evaluating them at runtime can trap (e.g. `range(-1)` or a derive).
        let non_const_outer = Expr::Let {
            name: "a".into(),
            value: Expr::Ident("dyn_flag".into(), sp()).into(),
            body: Expr::Let {
                name: "b".into(),
                value: Expr::Bool(true, sp()).into(),
                body: Expr::Ident("b".into(), sp()).into(),
                span: sp(),
            }
            .into(),
            span: sp(),
        };
        assert_eq!(eval_const_bool(&non_const_outer), None);
        let shadowed = Expr::Let {
            name: "a".into(),
            value: Expr::Bool(true, sp()).into(),
            body: Expr::Let {
                name: "a".into(),
                value: Expr::Ident("dyn_flag".into(), sp()).into(),
                body: Expr::Ident("a".into(), sp()).into(),
                span: sp(),
            }
            .into(),
            span: sp(),
        };
        assert_eq!(eval_const_bool(&shadowed), None);

        // `match some(const)` folds, while `some(runtime)` never folds away its payload.
        let match_eq = Expr::Match {
            subject: Expr::Some(Expr::Str("unset".into(), sp()).into(), sp()).into(),
            var: "x".into(),
            some: Expr::Binary(
                BinOp::Eq,
                Expr::Ident("x".into(), sp()).into(),
                Expr::Str("unset".into(), sp()).into(),
                sp(),
            )
            .into(),
            none: Expr::Bool(false, sp()).into(),
            span: sp(),
        };
        assert_eq!(eval_const_bool(&match_eq), Some(true));
        let match_trapping = Expr::Match {
            subject: Expr::Some(
                Expr::Call("range".into(), vec![Expr::Ident("n".into(), sp())], sp()).into(),
                sp(),
            )
            .into(),
            var: "_".into(),
            some: Expr::Bool(true, sp()).into(),
            none: Expr::Bool(false, sp()).into(),
            span: sp(),
        };
        assert_eq!(eval_const_bool(&match_trapping), None);
        let some_ne_none = Expr::Binary(
            BinOp::Eq,
            Expr::Some(Expr::Ident("dyn_val".into(), sp()).into(), sp()).into(),
            Expr::None(sp()).into(),
            sp(),
        );
        assert_eq!(eval_const_bool(&some_ne_none), None);
        let pure_some_ne_none = Expr::Binary(
            BinOp::Eq,
            Expr::Some(Expr::Number(1.0, sp()).into(), sp()).into(),
            Expr::None(sp()).into(),
            sp(),
        );
        assert_eq!(eval_const_bool(&pure_some_ne_none), Some(false));
        let mut deep_some = Expr::Number(1.0, sp());
        for _ in 0..=MAX_CONST_OPTION_DEPTH {
            deep_some = Expr::Some(deep_some.into(), sp());
        }
        assert_eq!(eval_const_scalar_with(&deep_some, &|_| None), None);

        // Constant string concatenation and templates fold, while oversized
        // concatenations stay bounded and return `None`.
        let concat = Expr::Binary(
            BinOp::Add,
            Expr::Str("un".into(), sp()).into(),
            Expr::Str("set".into(), sp()).into(),
            sp(),
        );
        assert_eq!(
            eval_const_scalar_with(&concat, &|_| None),
            Some(ConstScalar::Str("unset".into()))
        );
        let concat_eq = Expr::Binary(
            BinOp::Eq,
            concat.into(),
            Expr::Str("unset".into(), sp()).into(),
            sp(),
        );
        assert_eq!(eval_const_bool(&concat_eq), Some(true));
        let templ = Expr::Template(
            vec![
                TemplatePart::Text("un".into()),
                TemplatePart::Expr(Expr::Str("set".into(), sp())),
            ],
            sp(),
        );
        assert_eq!(
            eval_const_scalar_with(&templ, &|_| None),
            Some(ConstScalar::Str("unset".into()))
        );
        let big = "a".repeat(MAX_CONST_STR_LEN);
        let oversized = Expr::Binary(
            BinOp::Add,
            Expr::Str(big, sp()).into(),
            Expr::Str("b".into(), sp()).into(),
            sp(),
        );
        assert_eq!(eval_const_scalar_with(&oversized, &|_| None), None);

        // Constant evaluation covers the parser's full `MAX_TREE_DEPTH` (100).
        let mut deep = Expr::Bool(true, sp());
        for _ in 1..crate::parser::MAX_TREE_DEPTH {
            deep = Expr::Binary(BinOp::And, deep.into(), Expr::Bool(true, sp()).into(), sp());
        }
        assert_eq!(eval_const_bool(&deep), Some(true));
    }
}
