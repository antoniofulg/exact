//! `-exact-control-size` eligibility and devolved-field enforcement
//! (LLP 1069.011.001 D8, LLP 1104 D3, LLP 1139 D2/D6).

use crate::LowerError;
use contract_syntax::class::{
    eval_const_bool, eval_const_bool_with, eval_const_scalar_with, ConstScalar,
};
use contract_syntax::media::WidthQuery;
use contract_syntax::{Attr, Expr, Span};
use exact_kernel::StyleId;
use exact_plan::{BindingKind, BindingsRow};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Class-branch context for checking `-exact-control-size` and `-exact-corner-style`
/// against `appearance` on each reachable arm of a conditional `class=`.
pub(crate) struct ClassBranches<'a> {
    raw_attrs: &'a [Attr],
    class_spans: &'a BTreeSet<Span>,
    styles: &'a BTreeMap<String, Vec<Attr>>,
}

impl<'a> ClassBranches<'a> {
    pub(crate) fn new(
        raw_attrs: &'a [Attr],
        class_spans: &'a BTreeSet<Span>,
        styles: &'a BTreeMap<String, Vec<Attr>>,
    ) -> Self {
        Self {
            raw_attrs,
            class_spans,
            styles,
        }
    }
}

/// Run `check` over each reachable class branch of `expanded` in cascade order
/// (`sheet` + branch style rows + element's own rows + synthetic `added` rows).
/// Without a multi-arm `class=`, calls `check` once with `expanded`.
pub(crate) fn each_branch(
    expanded: &[Attr],
    branches: &ClassBranches<'_>,
    mut check: impl FnMut(&[&Attr]) -> Result<(), LowerError>,
) -> Result<(), LowerError> {
    let Some(class_attr) = branches.raw_attrs.iter().find(|a| a.name == "class") else {
        let all: Vec<&Attr> = expanded.iter().collect();
        return check(&all);
    };
    let folded = contract_syntax::class::fold_expr(&class_attr.value);
    if !matches!(folded, Expr::Ternary(..)) {
        let all: Vec<&Attr> = expanded.iter().collect();
        return check(&all);
    }
    let leaves = contract_syntax::class::leaves(&folded).expect("validated class tree");
    debug_assert!(leaves.len() <= contract_syntax::class::MAX_CLASS_LEAVES);
    let mut unique: Vec<Option<&str>> = Vec::with_capacity(leaves.len());
    for leaf in leaves {
        let key = match leaf {
            contract_syntax::class::ClassLeaf::Style(name, _) => Some(name),
            contract_syntax::class::ClassLeaf::None(_) => None,
        };
        if !unique.contains(&key) {
            unique.push(key);
        }
    }
    let own_sets = |name: &str| {
        branches
            .raw_attrs
            .iter()
            .any(|a| a.name != "class" && a.name == name)
    };
    let sheet_len = expanded.iter().take_while(|a| !a.written).count();
    let sheet = &expanded[..sheet_len];
    let tail: Vec<&Attr> = expanded[sheet_len..]
        .iter()
        .filter(|a| !(a.written && branches.class_spans.contains(&a.span)))
        .collect();
    let mut branch = Vec::with_capacity(expanded.len());
    for key in unique {
        branch.clear();
        branch.extend(sheet.iter());
        if let Some(name) = key {
            if let Some(style_attrs) = branches.styles.get(name) {
                branch.extend(style_attrs.iter().filter(|s| {
                    !own_sets(&s.name) && contract_syntax::media::media_of(&s.name).is_none()
                }));
            }
        }
        branch.extend(tail.iter().copied());
        check(&branch)?;
    }
    Ok(())
}

const MAX_STATIC_DEPTH: usize = contract_syntax::class::MAX_CONST_DEPTH;
/// Total static-analysis visit budget per attribute, bounding worst-case work
/// across chained `let` and multi-payload `match` expressions.
const MAX_STATIC_STEPS: usize = 2048;
/// Maximum concrete `some(payload)` arms tracked across branches of a `match`
/// subject before falling back conservatively to `SomePayloads::Unknown`.
const MAX_MATCH_PAYLOADS: usize = 16;

fn take_step(depth: usize, steps: &mut usize) -> bool {
    if depth == 0 || *steps == 0 {
        return false;
    }
    *steps -= 1;
    true
}

#[derive(Clone)]
enum BindingVal<'a> {
    Expr(&'a Expr, Env<'a>),
    Unknown,
}

struct EnvNode<'a> {
    name: &'a str,
    val: BindingVal<'a>,
    scalar: Option<ConstScalar>,
    parent: Env<'a>,
}

type Env<'a> = Option<Rc<EnvNode<'a>>>;

fn env_lookup<'a>(env: &Env<'a>, name: &str) -> Option<BindingVal<'a>> {
    let mut cur = env.as_deref();
    while let Some(node) = cur {
        if node.name == name {
            return Some(node.val.clone());
        }
        cur = node.parent.as_deref();
    }
    None
}

fn env_lookup_scalar(env: &Env<'_>, name: &str) -> Option<ConstScalar> {
    let mut cur = env.as_deref();
    while let Some(node) = cur {
        if node.name == name {
            return node.scalar.clone();
        }
        cur = node.parent.as_deref();
    }
    None
}

fn env_push_expr<'a>(
    parent: &Env<'a>,
    name: &'a str,
    value: &'a Expr,
    value_env: Env<'a>,
) -> Env<'a> {
    let scalar = eval_const_scalar_with(value, &|k| env_lookup_scalar(&value_env, k));
    Some(Rc::new(EnvNode {
        name,
        val: BindingVal::Expr(value, value_env),
        scalar,
        parent: parent.clone(),
    }))
}

fn env_push_scalar<'a>(parent: &Env<'a>, name: &'a str, scalar: ConstScalar) -> Env<'a> {
    Some(Rc::new(EnvNode {
        name,
        val: BindingVal::Unknown,
        scalar: Some(scalar),
        parent: parent.clone(),
    }))
}

fn env_push_unknown<'a>(parent: &Env<'a>, name: &'a str) -> Env<'a> {
    Some(Rc::new(EnvNode {
        name,
        val: BindingVal::Unknown,
        scalar: None,
        parent: parent.clone(),
    }))
}

fn eval_bool_in(cond: &Expr, env: &Env<'_>) -> Option<bool> {
    if env.is_none() {
        return eval_const_bool(cond);
    }
    eval_const_bool_with(cond, &|name| env_lookup_scalar(env, name))
}

fn eval_scalar_in(expr: &Expr, env: &Env<'_>) -> Option<ConstScalar> {
    if env.is_none() {
        return eval_const_scalar_with(expr, &|_| None);
    }
    eval_const_scalar_with(expr, &|name| env_lookup_scalar(env, name))
}

enum SomePayloads<'a> {
    None,
    Known(Vec<(&'a Expr, Env<'a>)>),
    Unknown,
}

struct MatchOutcomes<'a> {
    may_be_none: bool,
    somes: SomePayloads<'a>,
}

impl<'a> MatchOutcomes<'a> {
    fn empty() -> Self {
        Self {
            may_be_none: false,
            somes: SomePayloads::None,
        }
    }

    fn none_only() -> Self {
        Self {
            may_be_none: true,
            somes: SomePayloads::None,
        }
    }

    fn some_one(payload: &'a Expr, env: Env<'a>) -> Self {
        Self {
            may_be_none: false,
            somes: SomePayloads::Known(vec![(payload, env)]),
        }
    }

    fn unknown() -> Self {
        Self {
            may_be_none: true,
            somes: SomePayloads::Unknown,
        }
    }

    fn is_unknown(&self) -> bool {
        self.may_be_none && matches!(self.somes, SomePayloads::Unknown)
    }

    fn merge(self, other: Self) -> Self {
        let may_be_none = self.may_be_none || other.may_be_none;
        let somes = match (self.somes, other.somes) {
            (SomePayloads::Unknown, _) | (_, SomePayloads::Unknown) => SomePayloads::Unknown,
            (SomePayloads::None, x) | (x, SomePayloads::None) => x,
            (SomePayloads::Known(mut xs), SomePayloads::Known(ys)) => {
                if xs.len().saturating_add(ys.len()) <= MAX_MATCH_PAYLOADS {
                    xs.extend(ys);
                    SomePayloads::Known(xs)
                } else {
                    SomePayloads::Unknown
                }
            }
        };
        Self { may_be_none, somes }
    }
}

/// Resolve the reachable `none` and `some(payload)` outcomes of a `match`
/// subject, preserving bounded concrete `some` payloads across runtime
/// branches (such as `flag ? some("unset") : none`) and failing closed to
/// [`MatchOutcomes::unknown`] on unknown runtime options or budget exhaustion.
fn resolve_match_subject<'a>(
    subject: &'a Expr,
    env: &Env<'a>,
    depth: usize,
    steps: &mut usize,
) -> MatchOutcomes<'a> {
    if !take_step(depth, steps) {
        return MatchOutcomes::unknown();
    }
    match subject {
        Expr::None(_) => MatchOutcomes::none_only(),
        Expr::Some(payload, _) => MatchOutcomes::some_one(payload, env.clone()),
        Expr::Typed(inner, _, _) => resolve_match_subject(inner, env, depth - 1, steps),
        Expr::Ident(name, _) => match env_lookup(env, name) {
            Some(BindingVal::Expr(bound, bound_env)) => {
                resolve_match_subject(bound, &bound_env, depth - 1, steps)
            }
            Some(BindingVal::Unknown) | None => MatchOutcomes::unknown(),
        },
        Expr::Let {
            name, value, body, ..
        } => {
            let next = env_push_expr(env, name, value, env.clone());
            resolve_match_subject(body, &next, depth - 1, steps)
        }
        Expr::Ternary(cond, yes, no, _) => match eval_bool_in(cond, env) {
            Some(true) => resolve_match_subject(yes, env, depth - 1, steps),
            Some(false) => resolve_match_subject(no, env, depth - 1, steps),
            None => {
                let left = resolve_match_subject(yes, env, depth - 1, steps);
                if left.is_unknown() {
                    return left;
                }
                left.merge(resolve_match_subject(no, env, depth - 1, steps))
            }
        },
        Expr::Match {
            subject,
            var,
            some,
            none,
            ..
        } => {
            let inner = resolve_match_subject(subject, env, depth - 1, steps);
            let mut out = MatchOutcomes::empty();
            if inner.may_be_none {
                out = out.merge(resolve_match_subject(none, env, depth - 1, steps));
                if out.is_unknown() {
                    return out;
                }
            }
            match inner.somes {
                SomePayloads::None => {}
                SomePayloads::Unknown => {
                    let next = env_push_unknown(env, var);
                    out = out.merge(resolve_match_subject(some, &next, depth - 1, steps));
                }
                SomePayloads::Known(payloads) => {
                    for (payload, payload_env) in payloads {
                        let next = env_push_expr(env, var, payload, payload_env);
                        out = out.merge(resolve_match_subject(some, &next, depth - 1, steps));
                        if out.is_unknown() {
                            return out;
                        }
                    }
                }
            }
            debug_assert!(out.may_be_none || !matches!(out.somes, SomePayloads::None));
            out
        }
        _ => MatchOutcomes::unknown(),
    }
}

/// Whether `v` is an admitted `appearance` keyword that keeps an element on
/// its platform-native control (`"auto"`, `"textfield"` on a text field, or
/// an unset clear `""` / `"unset"`).
fn is_native_appearance_str(v: &str, text_field: bool) -> bool {
    v == "auto"
        || (text_field && v == "textfield")
        || exact_kernel::StyleValue::text_unsets(v, StyleId::Appearance)
}

/// Validate a concrete (literal or folded) `appearance` string against the
/// keywords admitted on the element, matching literal `values::style_value`
/// and `appearance="textfield"` enforcement (LLP 1116.007 D4).
fn validate_appearance_str(v: &str, text_field: bool, span: Span) -> Result<(), LowerError> {
    if exact_kernel::StyleValue::text_unsets(v, StyleId::Appearance) {
        return Ok(());
    }
    if v.trim().eq_ignore_ascii_case("inherit") {
        return Err(LowerError {
            id: "lower-attr-value",
            message: "`appearance=\"inherit\"`: `appearance` does not inherit, and exact2 inherits only the rows CSS inherits; write the value".into(),
            span,
        });
    }
    if v == "textfield" {
        if !text_field {
            return Err(LowerError {
                id: "lower-appearance",
                message: "`appearance=\"textfield\"` is for a text field (an `input`, a `textarea`): it drops a number input's stepper and changes nothing else. Write `\"auto\"` or `\"none\"` here".into(),
                span,
            });
        }
        return Ok(());
    }
    let mut probe = exact_kernel::StyleProps::default();
    if let Err(e) = probe.set_dynamic(
        StyleId::Appearance,
        &exact_kernel::StyleValue::Text(v.into()),
    ) {
        return Err(LowerError {
            id: "lower-attr-value",
            message: format!(
                "`appearance=\"{v}\"` is not a valid `appearance`: {}",
                crate::values::describe(&e)
            ),
            span,
        });
    }
    Ok(())
}

fn validate_appearance_expr<'a>(
    value: &'a Expr,
    text_field: bool,
    env: &Env<'a>,
    depth: usize,
    steps: &mut usize,
) -> Result<(), LowerError> {
    if !take_step(depth, steps) {
        return Ok(());
    }
    match value {
        Expr::None(_) => Ok(()),
        Expr::Str(v, span) => validate_appearance_str(v, text_field, *span),
        Expr::Binary(..) | Expr::Template(..) => match eval_scalar_in(value, env) {
            Some(ConstScalar::Str(v)) => validate_appearance_str(&v, text_field, value.span()),
            _ => Ok(()),
        },
        Expr::Ternary(_, yes, no, _) => {
            validate_appearance_expr(yes, text_field, env, depth - 1, steps)?;
            validate_appearance_expr(no, text_field, env, depth - 1, steps)
        }
        Expr::Match {
            subject,
            var,
            some: yes,
            none: no,
            ..
        } => {
            validate_appearance_expr(no, text_field, env, depth - 1, steps)?;
            let outcomes = resolve_match_subject(subject, env, depth - 1, steps);
            match outcomes.somes {
                SomePayloads::Known(payloads) => {
                    for (payload, payload_env) in payloads {
                        let next = env_push_expr(env, var, payload, payload_env);
                        validate_appearance_expr(yes, text_field, &next, depth - 1, steps)?;
                    }
                    Ok(())
                }
                SomePayloads::None | SomePayloads::Unknown => {
                    let next = env_push_unknown(env, var);
                    validate_appearance_expr(yes, text_field, &next, depth - 1, steps)
                }
            }
        }
        Expr::Let {
            name, value, body, ..
        } => {
            let next = env_push_expr(env, name, value, env.clone());
            validate_appearance_expr(body, text_field, &next, depth - 1, steps)
        }
        Expr::Ident(name, _) => match env_lookup(env, name) {
            Some(BindingVal::Expr(bound, bound_env)) => {
                validate_appearance_expr(bound, text_field, &bound_env, depth - 1, steps)
            }
            Some(BindingVal::Unknown) | None => Ok(()),
        },
        Expr::Typed(body, _, _) => {
            validate_appearance_expr(body, text_field, env, depth - 1, steps)
        }
        _ => Ok(()),
    }
}

/// Validate every literal and constant-folded `appearance` attribute in `attrs`
/// against the keywords admitted on this element (`text_field` admits
/// `"textfield"`; other elements admit `"auto"`, `"none"`, and unset clears).
pub(crate) fn validate_appearance_attrs<'a>(
    attrs: impl IntoIterator<Item = &'a Attr>,
    text_field: bool,
) -> Result<(), LowerError> {
    for a in attrs {
        if a.name == "appearance" {
            let mut steps = MAX_STATIC_STEPS;
            validate_appearance_expr(&a.value, text_field, &None, MAX_STATIC_DEPTH, &mut steps)?;
        }
    }
    Ok(())
}

/// Validate `appearance` across base and `@media` attributes on non-text-field
/// elements (`textfield` refused with `lower-appearance`, unknown keywords
/// with `lower-attr-value`).
pub(crate) fn validate_non_field_appearance(
    attrs: &[Attr],
    media: &[crate::media_rules::MediaBlock],
) -> Result<(), LowerError> {
    validate_appearance_attrs(
        attrs.iter().chain(media.iter().flat_map(|b| &b.attrs)),
        false,
    )
}

/// Whether an authored `appearance` expression can evaluate to a non-native
/// value (`"none"` or any value outside the element's admitted native keywords).
/// Folds pure constant conditions so unreachable arms do not reject a native
/// control, and fails closed on any non-literal expression (state, derive, prop)
/// so `-exact-control-size` requires a provably native appearance.
fn appearance_may_be_none(
    value: &Expr,
    text_field: bool,
    env: &Env<'_>,
    depth: usize,
    steps: &mut usize,
) -> bool {
    if !take_step(depth, steps) {
        return true;
    }
    match value {
        Expr::None(_) => false,
        Expr::Str(v, _) => !is_native_appearance_str(v, text_field),
        Expr::Binary(..) | Expr::Template(..) => match eval_scalar_in(value, env) {
            Some(ConstScalar::None) => false,
            Some(ConstScalar::Str(v)) => !is_native_appearance_str(&v, text_field),
            _ => true,
        },
        Expr::Ternary(cond, yes, no, _) => match eval_bool_in(cond, env) {
            Some(true) => appearance_may_be_none(yes, text_field, env, depth - 1, steps),
            Some(false) => appearance_may_be_none(no, text_field, env, depth - 1, steps),
            None => {
                appearance_may_be_none(yes, text_field, env, depth - 1, steps)
                    || appearance_may_be_none(no, text_field, env, depth - 1, steps)
            }
        },
        Expr::Match {
            subject,
            var,
            some: yes,
            none: no,
            ..
        } => {
            let outcomes = resolve_match_subject(subject, env, depth - 1, steps);
            if outcomes.may_be_none && appearance_may_be_none(no, text_field, env, depth - 1, steps)
            {
                return true;
            }
            match outcomes.somes {
                SomePayloads::None => false,
                SomePayloads::Unknown => {
                    let next = env_push_unknown(env, var);
                    appearance_may_be_none(yes, text_field, &next, depth - 1, steps)
                }
                SomePayloads::Known(payloads) => {
                    payloads.into_iter().any(|(payload, payload_env)| {
                        let next = env_push_expr(env, var, payload, payload_env);
                        appearance_may_be_none(yes, text_field, &next, depth - 1, steps)
                    })
                }
            }
        }
        Expr::Let {
            name, value, body, ..
        } => {
            let next = env_push_expr(env, name, value, env.clone());
            appearance_may_be_none(body, text_field, &next, depth - 1, steps)
        }
        Expr::Ident(name, _) => match env_lookup(env, name) {
            Some(BindingVal::Expr(bound, bound_env)) => {
                appearance_may_be_none(bound, text_field, &bound_env, depth - 1, steps)
            }
            Some(BindingVal::Unknown) | None => true,
        },
        Expr::Typed(body, _, _) => appearance_may_be_none(body, text_field, env, depth - 1, steps),
        _ => true,
    }
}

/// Whether `value` has a reachable absent (`none`) arm that leaves an earlier row active.
fn expr_may_be_absent(value: &Expr, env: &Env<'_>, depth: usize, steps: &mut usize) -> bool {
    if !take_step(depth, steps) {
        return true;
    }
    match value {
        Expr::None(_) => true,
        Expr::Str(..) | Expr::Number(..) | Expr::Bool(..) => false,
        Expr::Binary(..) | Expr::Template(..) => !matches!(
            eval_scalar_in(value, env),
            Some(ConstScalar::Str(_) | ConstScalar::Number(_) | ConstScalar::Bool(_))
        ),
        Expr::Ternary(cond, yes, no, _) => match eval_bool_in(cond, env) {
            Some(true) => expr_may_be_absent(yes, env, depth - 1, steps),
            Some(false) => expr_may_be_absent(no, env, depth - 1, steps),
            None => {
                expr_may_be_absent(yes, env, depth - 1, steps)
                    || expr_may_be_absent(no, env, depth - 1, steps)
            }
        },
        Expr::Match {
            subject,
            var,
            some: yes,
            none: no,
            ..
        } => {
            let outcomes = resolve_match_subject(subject, env, depth - 1, steps);
            if outcomes.may_be_none && expr_may_be_absent(no, env, depth - 1, steps) {
                return true;
            }
            match outcomes.somes {
                SomePayloads::None => false,
                SomePayloads::Unknown => {
                    let next = env_push_unknown(env, var);
                    expr_may_be_absent(yes, &next, depth - 1, steps)
                }
                SomePayloads::Known(payloads) => {
                    payloads.into_iter().any(|(payload, payload_env)| {
                        let next = env_push_expr(env, var, payload, payload_env);
                        expr_may_be_absent(yes, &next, depth - 1, steps)
                    })
                }
            }
        }
        Expr::Let {
            name, value, body, ..
        } => {
            let next = env_push_expr(env, name, value, env.clone());
            expr_may_be_absent(body, &next, depth - 1, steps)
        }
        Expr::Ident(name, _) => match env_lookup(env, name) {
            Some(BindingVal::Expr(bound, bound_env)) => {
                expr_may_be_absent(bound, &bound_env, depth - 1, steps)
            }
            Some(BindingVal::Unknown) | None => true,
        },
        Expr::Typed(body, _, _) => expr_may_be_absent(body, env, depth - 1, steps),
        _ => true,
    }
}

/// Whether the effective `appearance` across `attrs` (in cascade order) can be
/// non-native on this element (`text_field` admits `"textfield"` alongside `"auto"`).
pub(crate) fn appearance_may_be_none_in<'a>(
    attrs: impl IntoIterator<Item = &'a Attr>,
    text_field: bool,
) -> bool {
    let mut may_be_none = false;
    for a in attrs {
        if a.name == "appearance" {
            let mut steps = MAX_STATIC_STEPS;
            let own =
                appearance_may_be_none(&a.value, text_field, &None, MAX_STATIC_DEPTH, &mut steps);
            let mut absent_steps = MAX_STATIC_STEPS;
            may_be_none = own
                || (may_be_none
                    && expr_may_be_absent(&a.value, &None, MAX_STATIC_DEPTH, &mut absent_steps));
        }
    }
    may_be_none
}

/// Static reachability of a control-style value (`-exact-control-size` or
/// `-exact-corner-style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlRowState {
    /// Every reachable arm is `none` (absent); neither sets nor clears.
    AlwaysAbsent,
    /// No reachable arm sets an active value, and at least one clears (`"unset"` / `""`).
    ClearOnly,
    /// At least one reachable arm may evaluate to an active value.
    MaySet,
}

impl ControlRowState {
    fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::MaySet, _) | (_, Self::MaySet) => Self::MaySet,
            (Self::AlwaysAbsent, Self::AlwaysAbsent) => Self::AlwaysAbsent,
            _ => Self::ClearOnly,
        }
    }
}

fn str_control_row_state(v: &str) -> ControlRowState {
    let trimmed = v.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unset") {
        ControlRowState::ClearOnly
    } else {
        ControlRowState::MaySet
    }
}

pub(crate) fn control_row_state(value: &Expr) -> ControlRowState {
    let mut steps = MAX_STATIC_STEPS;
    control_row_state_in(value, &None, MAX_STATIC_DEPTH, &mut steps)
}

fn control_row_state_in(
    value: &Expr,
    env: &Env<'_>,
    depth: usize,
    steps: &mut usize,
) -> ControlRowState {
    if !take_step(depth, steps) {
        return ControlRowState::MaySet;
    }
    match value {
        Expr::None(_) => ControlRowState::AlwaysAbsent,
        Expr::Str(v, _) => str_control_row_state(v),
        Expr::Binary(..) | Expr::Template(..) => match eval_scalar_in(value, env) {
            Some(ConstScalar::None) => ControlRowState::AlwaysAbsent,
            Some(ConstScalar::Str(v)) => str_control_row_state(&v),
            _ => ControlRowState::MaySet,
        },
        Expr::Ternary(cond, yes, no, _) => {
            match eval_bool_in(cond, env) {
                Some(true) => control_row_state_in(yes, env, depth - 1, steps),
                Some(false) => control_row_state_in(no, env, depth - 1, steps),
                None => control_row_state_in(yes, env, depth - 1, steps)
                    .join(control_row_state_in(no, env, depth - 1, steps)),
            }
        }
        Expr::Match {
            subject,
            var,
            some: yes,
            none: no,
            ..
        } => {
            let outcomes = resolve_match_subject(subject, env, depth - 1, steps);
            let mut state = ControlRowState::AlwaysAbsent;
            if outcomes.may_be_none {
                state = state.join(control_row_state_in(no, env, depth - 1, steps));
                if state == ControlRowState::MaySet {
                    return state;
                }
            }
            match outcomes.somes {
                SomePayloads::None => {}
                SomePayloads::Unknown => {
                    let next = env_push_unknown(env, var);
                    state = state.join(control_row_state_in(yes, &next, depth - 1, steps));
                }
                SomePayloads::Known(payloads) => {
                    for (payload, payload_env) in payloads {
                        let next = env_push_expr(env, var, payload, payload_env);
                        state = state.join(control_row_state_in(yes, &next, depth - 1, steps));
                        if state == ControlRowState::MaySet {
                            return state;
                        }
                    }
                }
            }
            state
        }
        Expr::Let {
            name, value, body, ..
        } => {
            let next = env_push_expr(env, name, value, env.clone());
            control_row_state_in(body, &next, depth - 1, steps)
        }
        Expr::Ident(name, _) => match env_lookup(env, name) {
            Some(BindingVal::Expr(bound, bound_env)) => {
                control_row_state_in(bound, &bound_env, depth - 1, steps)
            }
            Some(BindingVal::Unknown) | None => ControlRowState::MaySet,
        },
        Expr::Typed(body, _, _) => control_row_state_in(body, env, depth - 1, steps),
        _ => ControlRowState::MaySet,
    }
}

/// Whether a written control-style value (`-exact-control-size` or `-exact-corner-style`)
/// has a reachable active (non-`none`, non-clear) value.
fn control_row_may_be_set(value: &Expr, env: &Env<'_>) -> bool {
    let mut steps = MAX_STATIC_STEPS;
    control_row_state_in(value, env, MAX_STATIC_DEPTH, &mut steps) == ControlRowState::MaySet
}

/// Static reachability and trap-freedom of one `-exact-control-size` binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ControlRowBinding {
    pub state: ControlRowState,
    /// True only when evaluating the binding cannot trap at runtime, so
    /// dropping an inactive or overridden binding preserves runtime semantics.
    pub trap_free: bool,
}

/// Analyze a `-exact-control-size` binding's reachability and whether it can be
/// safely pruned without suppressing a runtime trap.
pub(crate) fn control_row_binding(
    value: &Expr,
    scope: &contract_types::Scope,
) -> ControlRowBinding {
    ControlRowBinding {
        state: control_row_state(value),
        trap_free: expr_is_trap_free(value, scope),
    }
}

fn expr_is_trap_free(value: &Expr, scope: &contract_types::Scope) -> bool {
    let mut steps = MAX_STATIC_STEPS;
    expr_is_trap_free_in(value, &None, scope, MAX_STATIC_DEPTH, &mut steps)
}

fn expr_is_trap_free_in<'a>(
    value: &'a Expr,
    env: &Env<'a>,
    scope: &contract_types::Scope,
    depth: usize,
    steps: &mut usize,
) -> bool {
    if !take_step(depth, steps) {
        return false;
    }
    match value {
        Expr::Number(n, _) => n.is_finite(),
        Expr::Str(..) | Expr::Bool(..) | Expr::None(_) => true,
        Expr::Typed(inner, _, _) => expr_is_trap_free_in(inner, env, scope, depth - 1, steps),
        Expr::Ident(name, _) => {
            if env_lookup(env, name).is_some() {
                return true;
            }
            matches!(
                scope.lookup(name),
                Some((
                    contract_types::Ref::Slot(_)
                        | contract_types::Ref::Param(_)
                        | contract_types::Ref::Item(_)
                        | contract_types::Ref::Index(_)
                        | contract_types::Ref::Bound(_)
                        | contract_types::Ref::Local(_),
                    _,
                ))
            )
        }
        Expr::Some(..) => eval_scalar_in(value, env).is_some(),
        Expr::Unary(_, inner, _) => expr_is_trap_free_in(inner, env, scope, depth - 1, steps),
        Expr::Binary(op, lhs, rhs, _) => match op {
            contract_syntax::BinOp::And => match eval_bool_in(lhs, env) {
                Some(false) => true,
                Some(true) => expr_is_trap_free_in(rhs, env, scope, depth - 1, steps),
                None => {
                    expr_is_trap_free_in(lhs, env, scope, depth - 1, steps)
                        && expr_is_trap_free_in(rhs, env, scope, depth - 1, steps)
                }
            },
            contract_syntax::BinOp::Or => match eval_bool_in(lhs, env) {
                Some(true) => true,
                Some(false) => expr_is_trap_free_in(rhs, env, scope, depth - 1, steps),
                None => {
                    expr_is_trap_free_in(lhs, env, scope, depth - 1, steps)
                        && expr_is_trap_free_in(rhs, env, scope, depth - 1, steps)
                }
            },
            // String `+` (`Concat`) can trap with `StringTooLong`; admit only
            // when folded to a bounded constant scalar.
            contract_syntax::BinOp::Add => eval_scalar_in(value, env).is_some(),
            contract_syntax::BinOp::Sub
            | contract_syntax::BinOp::Mul
            | contract_syntax::BinOp::Div
            | contract_syntax::BinOp::Rem
            | contract_syntax::BinOp::Eq
            | contract_syntax::BinOp::Ne
            | contract_syntax::BinOp::Lt
            | contract_syntax::BinOp::Le
            | contract_syntax::BinOp::Gt
            | contract_syntax::BinOp::Ge => {
                expr_is_trap_free_in(lhs, env, scope, depth - 1, steps)
                    && expr_is_trap_free_in(rhs, env, scope, depth - 1, steps)
            }
        },
        Expr::Template(..) => eval_scalar_in(value, env).is_some(),
        Expr::Ternary(cond, yes, no, _) => match eval_bool_in(cond, env) {
            Some(true) => expr_is_trap_free_in(yes, env, scope, depth - 1, steps),
            Some(false) => expr_is_trap_free_in(no, env, scope, depth - 1, steps),
            None => {
                expr_is_trap_free_in(cond, env, scope, depth - 1, steps)
                    && expr_is_trap_free_in(yes, env, scope, depth - 1, steps)
                    && expr_is_trap_free_in(no, env, scope, depth - 1, steps)
            }
        },
        Expr::Match {
            subject,
            var,
            some: yes,
            none: no,
            ..
        } => {
            if !expr_is_trap_free_in(subject, env, scope, depth - 1, steps) {
                return false;
            }
            let outcomes = resolve_match_subject(subject, env, depth - 1, steps);
            if outcomes.may_be_none && !expr_is_trap_free_in(no, env, scope, depth - 1, steps) {
                return false;
            }
            match outcomes.somes {
                SomePayloads::None => true,
                SomePayloads::Unknown => {
                    let next = env_push_unknown(env, var);
                    expr_is_trap_free_in(yes, &next, scope, depth - 1, steps)
                }
                SomePayloads::Known(payloads) => {
                    payloads.into_iter().all(|(payload, payload_env)| {
                        let next = env_push_expr(env, var, payload, payload_env);
                        expr_is_trap_free_in(yes, &next, scope, depth - 1, steps)
                    })
                }
            }
        }
        Expr::Let {
            name, value, body, ..
        } => {
            if !expr_is_trap_free_in(value, env, scope, depth - 1, steps) {
                return false;
            }
            let next = env_push_expr(env, name, value, env.clone());
            expr_is_trap_free_in(body, &next, scope, depth - 1, steps)
        }
        _ => false,
    }
}

/// Drop statically inactive, trap-free `-exact-control-size` base bindings
/// (standalone `"unset"`, `""`, or `none`) while preserving clears that can
/// override an earlier active size binding on the same node (such as a
/// conditional clear over a grouped-list switch's implied size) and any
/// binding whose expression may trap at runtime.
pub(crate) fn prune_inactive_control_size<O>(
    bindings: &mut Vec<BindingsRow>,
    origins: &mut Option<Vec<O>>,
    states: &mut Vec<Option<ControlRowBinding>>,
) {
    debug_assert_eq!(bindings.len(), states.len());
    if let Some(o) = origins.as_ref() {
        debug_assert_eq!(bindings.len(), o.len());
    }
    let mut has_active = false;
    let mut keep = Vec::with_capacity(bindings.len());
    for (b, &state) in bindings.iter().zip(states.iter()) {
        if b.kind != BindingKind::Style || b.id != StyleId::ControlSize as u16 {
            keep.push(true);
            continue;
        }
        match state {
            Some(ControlRowBinding {
                state: ControlRowState::MaySet,
                ..
            })
            | None => {
                has_active = true;
                keep.push(true);
            }
            Some(ControlRowBinding {
                state: ControlRowState::ClearOnly,
                trap_free,
            }) => keep.push(has_active || !trap_free),
            Some(ControlRowBinding {
                state: ControlRowState::AlwaysAbsent,
                trap_free,
            }) => keep.push(!trap_free),
        }
    }
    if keep.iter().all(|&k| k) {
        return;
    }
    let mut i = 0;
    bindings.retain(|_| {
        let k = keep[i];
        i += 1;
        k
    });
    let mut i = 0;
    states.retain(|_| {
        let k = keep[i];
        i += 1;
        k
    });
    if let Some(o) = origins {
        let mut i = 0;
        o.retain(|_| {
            let k = keep[i];
            i += 1;
            k
        });
    }
}

/// One lowered `@media` block with per-binding `-exact-control-size` reachability.
pub(crate) struct MediaControlBlock {
    pub query: WidthQuery,
    pub bindings: Vec<BindingsRow>,
    pub states: Vec<Option<ControlRowBinding>>,
}

/// Canonicalize `-exact-control-size` across base and `@media` blocks by
/// evaluating the cascade over every viewport-width equivalence class
/// (`media_rules::media_widths`):
/// - Within each `@media` block, only its last non-absent declaration can apply.
/// - Base or a `@media` `MaySet` binding survives only if it wins at some
///   viewport width `w >= 0` (or may trap at runtime).
/// - A `@media` `ClearOnly` binding survives only if it wins at some width
///   where a surviving earlier active binding (base or an earlier kept `MaySet`
///   block) also matches (or may trap at runtime).
pub(crate) fn prune_media_control_size<O>(
    base_bindings: &mut Vec<BindingsRow>,
    base_origins: &mut Option<Vec<O>>,
    base_states: &[Option<ControlRowBinding>],
    blocks: &mut [MediaControlBlock],
) {
    debug_assert_eq!(base_bindings.len(), base_states.len());
    if let Some(o) = base_origins.as_ref() {
        debug_assert_eq!(base_bindings.len(), o.len());
    }
    let is_cs =
        |b: &BindingsRow| b.kind == BindingKind::Style && b.id == StyleId::ControlSize as u16;
    if !blocks.iter().any(|b| b.bindings.iter().any(is_cs)) {
        return;
    }

    let entries: Vec<Option<(usize, ControlRowState)>> = blocks
        .iter()
        .map(|block| {
            debug_assert_eq!(block.bindings.len(), block.states.len());
            block
                .bindings
                .iter()
                .zip(&block.states)
                .enumerate()
                .rev()
                .find(|(_, (b, state))| {
                    is_cs(b)
                        && !matches!(
                            state,
                            Some(ControlRowBinding {
                                state: ControlRowState::AlwaysAbsent,
                                ..
                            })
                        )
                })
                .map(|(idx, (_, state))| (idx, state.map_or(ControlRowState::MaySet, |s| s.state)))
        })
        .collect();

    let base_active = base_bindings
        .iter()
        .zip(base_states)
        .any(|(b, state)| is_cs(b) && state.is_none_or(|s| s.state == ControlRowState::MaySet));
    let widths = crate::media_rules::media_widths(
        blocks
            .iter()
            .zip(&entries)
            .filter_map(|(b, e)| e.map(|_| b.query)),
    );

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Winner {
        None,
        Base,
        MediaSet(usize),
        MediaClear(usize),
    }

    let mut winners = Vec::with_capacity(widths.len());
    let mut keep_base = false;
    let mut keep_set = vec![false; blocks.len()];
    for &w in &widths {
        let mut cur = if base_active {
            Winner::Base
        } else {
            Winner::None
        };
        for (k, (block, entry)) in blocks.iter().zip(&entries).enumerate() {
            if !block.query.matches(w) {
                continue;
            }
            match entry {
                Some((_, ControlRowState::MaySet)) => cur = Winner::MediaSet(k),
                Some((_, ControlRowState::ClearOnly)) => cur = Winner::MediaClear(k),
                Some((_, ControlRowState::AlwaysAbsent)) => unreachable!(),
                None => {}
            }
        }
        match cur {
            Winner::Base => keep_base = true,
            Winner::MediaSet(k) => keep_set[k] = true,
            Winner::None | Winner::MediaClear(_) => {}
        }
        winners.push(cur);
    }

    let mut keep_clear = vec![false; blocks.len()];
    for (&w, &winner) in widths.iter().zip(&winners) {
        let Winner::MediaClear(win_k) = winner else {
            continue;
        };
        let overrides_active =
            keep_base || (0..win_k).any(|j| keep_set[j] && blocks[j].query.matches(w));
        if overrides_active {
            keep_clear[win_k] = true;
        }
    }

    if base_active && !keep_base {
        let keep: Vec<bool> = base_bindings
            .iter()
            .zip(base_states)
            .map(|(b, state)| !is_cs(b) || state.is_some_and(|s| !s.trap_free))
            .collect();
        let mut i = 0;
        base_bindings.retain(|_| {
            let k = keep[i];
            i += 1;
            k
        });
        if let Some(o) = base_origins {
            let mut i = 0;
            o.retain(|_| {
                let k = keep[i];
                i += 1;
                k
            });
        }
    }

    for (k, (block, entry)) in blocks.iter_mut().zip(&entries).enumerate() {
        let keep_idx = match entry {
            Some((idx, ControlRowState::MaySet)) if keep_set[k] => Some(*idx),
            Some((idx, ControlRowState::ClearOnly)) if keep_clear[k] => Some(*idx),
            _ => None,
        };
        let mut i = 0;
        block.bindings.retain(|b| {
            let idx = i;
            i += 1;
            !is_cs(b) || keep_idx == Some(idx) || block.states[idx].is_some_and(|s| !s.trap_free)
        });
    }
}

/// The last written declaration of `name` that remains effectively active across
/// `attrs` in cascade order, returning `None` when no declaration sets an active
/// value or a later guaranteed clear (`"unset"` / `""`) cancels earlier ones.
pub(crate) fn effective_control_row<'a>(
    attrs: impl IntoIterator<Item = &'a Attr>,
    name: &str,
) -> Option<&'a Attr> {
    let mut active = None;
    for a in attrs {
        if a.written && a.name == name {
            if control_row_may_be_set(&a.value, &None) {
                active = Some(a);
            } else {
                let mut steps = MAX_STATIC_STEPS;
                if !expr_may_be_absent(&a.value, &None, MAX_STATIC_DEPTH, &mut steps) {
                    active = None;
                }
            }
        }
    }
    active
}

/// Resolved HTML `input` type classification shared by field appearance
/// (`fields.rs`), control-size eligibility (`controls/size.rs`), and
/// devolved-field / `@media` checks (`media_rules.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolvedInputType {
    /// Absent `type`, a text-field literal, or a runtime choice whose reachable
    /// arms are all text-field literals (native `TextInput`).
    TextField,
    /// A single resolved non-text control type that admits `-exact-control-size`
    /// (`checkbox`, `radio`, `file`, `range`, `date`, `time`, `datetime-local`, `color`).
    OtherAdmitted,
    /// A resolved bare/unsupported type (`week`, `month`, `hidden`, or a runtime
    /// choice mixing a non-text type).
    Unsupported,
    /// Depends on an unresolved expression (e.g. a component prop before substitution).
    Deferred,
}

fn classify_input_type_str(kind: &str, span: Span, in_choice: bool) -> ResolvedInputType {
    if crate::fields::is_text_type(kind) {
        ResolvedInputType::TextField
    } else if !in_choice {
        let probe = Attr {
            name: "type".into(),
            value: Expr::Str(kind.to_owned(), span),
            span,
            written: true,
        };
        if kind.eq_ignore_ascii_case("color")
            || contract_syntax::input_control("input", std::slice::from_ref(&probe)).is_some()
        {
            ResolvedInputType::OtherAdmitted
        } else {
            ResolvedInputType::Unsupported
        }
    } else {
        ResolvedInputType::Unsupported
    }
}

fn resolve_input_type_expr(
    value: &Expr,
    in_choice: bool,
    env: &Env<'_>,
    depth: usize,
    steps: &mut usize,
) -> ResolvedInputType {
    if !take_step(depth, steps) {
        return ResolvedInputType::Deferred;
    }
    match value {
        Expr::Str(kind, span) => classify_input_type_str(kind, *span, in_choice),
        Expr::Binary(..) | Expr::Template(..) => match eval_scalar_in(value, env) {
            Some(ConstScalar::Str(kind)) => classify_input_type_str(&kind, value.span(), in_choice),
            _ => ResolvedInputType::Deferred,
        },
        Expr::Ternary(cond, a, b, _) => match eval_bool_in(cond, env) {
            Some(true) => resolve_input_type_expr(a, in_choice, env, depth - 1, steps),
            Some(false) => resolve_input_type_expr(b, in_choice, env, depth - 1, steps),
            None => match (
                resolve_input_type_expr(a, true, env, depth - 1, steps),
                resolve_input_type_expr(b, true, env, depth - 1, steps),
            ) {
                (ResolvedInputType::TextField, ResolvedInputType::TextField) => {
                    ResolvedInputType::TextField
                }
                (ResolvedInputType::Unsupported, _) | (_, ResolvedInputType::Unsupported) => {
                    ResolvedInputType::Unsupported
                }
                _ => ResolvedInputType::Deferred,
            },
        },
        Expr::Match {
            subject,
            var,
            some: yes,
            none: no,
            ..
        } => match eval_scalar_in(subject, env) {
            Some(ConstScalar::None) => {
                resolve_input_type_expr(no, in_choice, env, depth - 1, steps)
            }
            Some(ConstScalar::Some(payload)) => {
                let next = env_push_scalar(env, var, *payload);
                resolve_input_type_expr(yes, in_choice, &next, depth - 1, steps)
            }
            _ => {
                let next = env_push_unknown(env, var);
                match (
                    resolve_input_type_expr(yes, true, &next, depth - 1, steps),
                    resolve_input_type_expr(no, true, env, depth - 1, steps),
                ) {
                    (ResolvedInputType::TextField, ResolvedInputType::TextField) => {
                        ResolvedInputType::TextField
                    }
                    (ResolvedInputType::Unsupported, _) | (_, ResolvedInputType::Unsupported) => {
                        ResolvedInputType::Unsupported
                    }
                    _ => ResolvedInputType::Deferred,
                }
            }
        },
        Expr::Let {
            name, value, body, ..
        } => {
            let next = env_push_expr(env, name, value, env.clone());
            resolve_input_type_expr(body, in_choice, &next, depth - 1, steps)
        }
        Expr::Ident(name, _) => match env_lookup(env, name) {
            Some(BindingVal::Expr(bound, bound_env)) => {
                resolve_input_type_expr(bound, in_choice, &bound_env, depth - 1, steps)
            }
            Some(BindingVal::Unknown) | None => match env_lookup_scalar(env, name) {
                Some(ConstScalar::Str(kind)) => {
                    classify_input_type_str(&kind, value.span(), in_choice)
                }
                _ => ResolvedInputType::Deferred,
            },
        },
        Expr::Typed(body, _, _) => resolve_input_type_expr(body, in_choice, env, depth - 1, steps),
        _ => ResolvedInputType::Deferred,
    }
}

/// Resolve an `input`'s merged `type` attribute once, folding pure constant
/// conditions, for both field appearance and `-exact-control-size` eligibility.
pub(crate) fn resolve_input_type<'a>(
    attrs: impl IntoIterator<Item = &'a Attr>,
) -> ResolvedInputType {
    match attrs.into_iter().filter(|a| a.name == "type").last() {
        None => ResolvedInputType::TextField,
        Some(a) => {
            let mut steps = MAX_STATIC_STEPS;
            resolve_input_type_expr(&a.value, false, &None, MAX_STATIC_DEPTH, &mut steps)
        }
    }
}

/// Fold pure, trap-free constant conditions in an `input`'s `type` expression
/// after `check_control` validates the authored expression, so unreachable
/// branches (such as `type=(true ? "text" : "color")`) are not emitted into
/// the plan while any potentially trapping operand stays evaluated at runtime.
pub(crate) fn fold_input_type_expr(value: &Expr) -> Expr {
    let mut steps = MAX_STATIC_STEPS;
    fold_input_type_in(value, &None, MAX_STATIC_DEPTH, &mut steps)
}

fn fold_input_type_in<'a>(value: &'a Expr, env: &Env<'a>, depth: usize, steps: &mut usize) -> Expr {
    if !take_step(depth, steps) {
        return value.clone();
    }
    match value {
        Expr::Str(kind, span) => Expr::Str(kind.to_ascii_lowercase(), *span),
        Expr::Binary(..) | Expr::Template(..) => match eval_scalar_in(value, env) {
            Some(ConstScalar::Str(kind)) => Expr::Str(kind.to_ascii_lowercase(), value.span()),
            _ => value.clone(),
        },
        Expr::Ternary(cond, yes, no, span) => match eval_bool_in(cond, env) {
            Some(true) => fold_input_type_in(yes, env, depth - 1, steps),
            Some(false) => fold_input_type_in(no, env, depth - 1, steps),
            None => Expr::Ternary(
                cond.clone(),
                Box::new(fold_input_type_in(yes, env, depth - 1, steps)),
                Box::new(fold_input_type_in(no, env, depth - 1, steps)),
                *span,
            ),
        },
        Expr::Match {
            subject,
            var,
            some: yes,
            none: no,
            span,
        } => match eval_scalar_in(subject, env) {
            Some(ConstScalar::None) => fold_input_type_in(no, env, depth - 1, steps),
            Some(ConstScalar::Some(payload)) => {
                let next = env_push_scalar(env, var, *payload);
                fold_input_type_in(yes, &next, depth - 1, steps)
            }
            _ => {
                let next = env_push_unknown(env, var);
                Expr::Match {
                    subject: subject.clone(),
                    var: var.clone(),
                    some: Box::new(fold_input_type_in(yes, &next, depth - 1, steps)),
                    none: Box::new(fold_input_type_in(no, env, depth - 1, steps)),
                    span: *span,
                }
            }
        },
        Expr::Let {
            name,
            value: bound_val,
            body,
            span,
        } => {
            let next = env_push_expr(env, name, bound_val, env.clone());
            let pure_val = env_lookup_scalar(&next, name).is_some();
            let folded = fold_input_type_in(body, &next, depth - 1, steps);
            if pure_val && matches!(folded, Expr::Str(..)) {
                folded
            } else {
                Expr::Let {
                    name: name.clone(),
                    value: bound_val.clone(),
                    body: Box::new(folded),
                    span: *span,
                }
            }
        }
        Expr::Ident(name, span) => match env_lookup_scalar(env, name) {
            Some(ConstScalar::Str(kind)) => Expr::Str(kind.to_ascii_lowercase(), *span),
            _ => value.clone(),
        },
        Expr::Typed(inner, ty, span) => {
            let folded = fold_input_type_in(inner, env, depth - 1, steps);
            if matches!(folded, Expr::Str(..)) {
                folded
            } else {
                Expr::Typed(Box::new(folded), ty.clone(), *span)
            }
        }
        other => other.clone(),
    }
}

/// Static eligibility of a control tag and its `type`/`role` attributes for
/// `-exact-control-size`. `Deferred` means an `input`'s `type` depends on a
/// non-literal expression (e.g. a component prop before substitution) and must
/// be checked once instance lowering resolves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlSizeSupport {
    Admitted,
    Refused,
    Deferred,
}

/// Whether `tag` (with its HTML `type` / `role` attributes) is a control kind
/// that supports `-exact-control-size` when native (LLP 1069.011.001 D8,
/// LLP 1104 D3, LLP 1139 D2/D6). Checks native control tags before the
/// segmented-container role exception so `textarea`, `progress`, and unsupported
/// `input` types cannot bypass refusal with `role="tablist"` or `"radiogroup"`.
pub(crate) fn tag_control_size_support<'a>(
    tag: &str,
    attrs: impl IntoIterator<Item = &'a Attr> + Clone,
    native_button: bool,
) -> ControlSizeSupport {
    let admitted = match tag {
        "button" => native_button,
        "select" => true,
        "input" => {
            return match resolve_input_type(attrs) {
                ResolvedInputType::TextField | ResolvedInputType::OtherAdmitted => {
                    ControlSizeSupport::Admitted
                }
                ResolvedInputType::Unsupported => ControlSizeSupport::Refused,
                ResolvedInputType::Deferred => ControlSizeSupport::Deferred,
            };
        }
        "textarea" | "progress" => false,
        _ => attrs
            .into_iter()
            .filter(|a| a.name == "role")
            .last()
            .is_some_and(
                |a| matches!(&a.value, Expr::Str(v, _) if v == "tablist" || v == "radiogroup"),
            ),
    };
    if admitted {
        ControlSizeSupport::Admitted
    } else {
        ControlSizeSupport::Refused
    }
}

/// Whether `tag` (with its resolved `type` / `role` attributes) admits
/// `-exact-control-size` when native. Treats unresolved `Deferred` types as false.
pub(crate) fn tag_admits_control_size<'a>(
    tag: &str,
    attrs: impl IntoIterator<Item = &'a Attr> + Clone,
    native_button: bool,
) -> bool {
    tag_control_size_support(tag, attrs, native_button) == ControlSizeSupport::Admitted
}

/// Whether `tag` with merged `attrs` admits `-exact-control-size` (LLP 1069.011.001 D8,
/// LLP 1104 D3, LLP 1139 D2/D6): an eligible control kind with a provably native
/// appearance. Devolved text fields are enforced from `field_appearance` in `nodes.rs`.
pub(crate) fn admits_control_size<'a>(
    tag: &str,
    attrs: impl IntoIterator<Item = &'a Attr> + Clone,
    native_button: bool,
) -> bool {
    let text_field =
        tag == "textarea" || (tag == "input" && crate::fields::is_text_input(attrs.clone()));
    !appearance_may_be_none_in(attrs.clone(), text_field)
        && tag_admits_control_size(tag, attrs, native_button)
}

pub(crate) fn button_style_attr_error(name: &str, span: Span) -> LowerError {
    let owners = match name {
        "-exact-control-size" => "a native button (`button appearance=\"auto\"`), a native `select` or single-line `input`, or a segmented control (`role=\"tablist\"` or `role=\"radiogroup\"`)",
        _ => "a native button: `button appearance=\"auto\"`",
    };
    LowerError {
        id: "lower-button-style-attr",
        message: format!("`{name}` belongs to {owners}"),
        span,
    }
}

/// Refuse written `-exact-control-size` on a text `input` that `field_appearance`
/// devolved to a bare box (including via folded `:disabled`/`:checked` paint rows).
pub(crate) fn check_devolved_control_size(
    tag: &str,
    attrs: &[Attr],
    media: &[crate::media_rules::MediaBlock],
    native_font: Option<bool>,
) -> Result<(), LowerError> {
    if tag == "input" && crate::fields::is_text_input(attrs) && native_font == Some(false) {
        if let Some(a) = attrs
            .iter()
            .chain(media.iter().flat_map(|b| &b.attrs))
            .find(|a| a.written && a.name == "-exact-control-size")
        {
            return Err(button_style_attr_error(&a.name, a.span));
        }
    }
    Ok(())
}
