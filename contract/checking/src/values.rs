use std::collections::HashSet;

use contract_syntax::{Expr, TemplatePart};

/// The possible result expressions, before a value admission checks them:
/// choices become their two arms, ascriptions their value, and a `let`
/// read its initializer in the scope where it was declared. An option
/// match's binding shadows a `let` and resolves a `some(value)` subject
/// (through ascriptions, `let` bindings and other matches' bindings) in the
/// subject's scope; other subjects remain unknown here. Both arms of a match
/// are results even when its subject is statically `some` or `none`: an
/// admission checks an arm that cannot run, as the type checker does.
/// Conditions and unused initializers are not result values. Type checks
/// still check them, including every ascription's constraint.
/// Remaining names and computed expressions are opaque to literal checks;
/// a leaf must not be inferred in the caller's scope.
///
/// An initializer or resolved `some` payload is walked at most once per
/// scope and mode, however many arms or matches read it. Work is
/// O(source size × lexical depth), storage O(source size), and traversal
/// uses no Rust recursion or expression substitution.
/// @ref LLP 1172.013 E1, E6, §4 step 4.
pub fn value_leaves(value: &Expr) -> impl Iterator<Item = &Expr> {
    let mut walker = LeafWalker::new(value, false, false);
    std::iter::from_fn(move || walker.next_in_scope().map(|(leaf, _)| leaf))
}

/// The possible payload expressions an optional attribute may set: choices,
/// ascriptions, `let`s and option matches as [`value_leaves`] reads them, plus
/// one `some(value)` wrapper unwrapped and `none` omitted. A match whose
/// subject is statically `some` or `none` contributes only the arm that runs.
/// Only for attributes that admit `option<T>`.
pub fn optional_value_leaves(value: &Expr) -> impl Iterator<Item = &Expr> {
    let mut walker = LeafWalker::new(value, true, true);
    std::iter::from_fn(move || walker.next_in_scope().map(|(leaf, _)| leaf))
}

/// Whether every possible result of `value` is the empty string `""`, walking
/// choices, ascriptions, `let`s, option matches and templates whose parts are
/// all empty. A match whose subject is statically `some` or `none` contributes
/// only the arm that runs.
pub fn always_empty_text(value: &Expr) -> bool {
    all_text_parts(value, str::is_empty)
}

/// Whether every possible result of `value` is blank (empty or whitespace
/// only), walking the same expression forms as [`always_empty_text`].
pub fn always_blank_text(value: &Expr) -> bool {
    all_text_parts(value, |s| s.trim().is_empty())
}

fn all_text_parts(value: &Expr, pred: fn(&str) -> bool) -> bool {
    debug_assert!(pred(""));
    let mut walker = LeafWalker::new(value, false, true);
    let mut saw_part = false;
    while let Some((leaf, scope)) = walker.next_in_scope() {
        saw_part = true;
        match leaf {
            Expr::Str(s, _) if pred(s) => {}
            Expr::Template(parts, _) => {
                for part in parts {
                    match part {
                        TemplatePart::Text(t) if pred(t) => {}
                        TemplatePart::Expr(inner) => walker.push(inner, scope, false),
                        _ => return false,
                    }
                }
            }
            _ => return false,
        }
    }
    debug_assert!(saw_part);
    saw_part
}

struct Binding<'a> {
    name: &'a str,
    value: Option<&'a Expr>,
    value_scope: Option<usize>,
    outer: Option<usize>,
}

fn lookup<'a>(bindings: &[Binding<'a>], name: &str, mut scope: Option<usize>) -> Option<usize> {
    while let Some(index) = scope {
        if bindings[index].name == name {
            return Some(index);
        }
        let outer = bindings[index].outer;
        debug_assert!(outer.is_none_or(|o| o < index));
        scope = outer;
    }
    None
}

/// What an option match's subject is known to be.
enum Subject<'a> {
    /// `some(payload)`, the payload read in the scope given.
    Some(&'a Expr, Option<usize>),
    None,
    Unknown,
}

fn resolve_subject<'a>(
    bindings: &[Binding<'a>],
    mut expr: &'a Expr,
    mut scope: Option<usize>,
) -> Subject<'a> {
    loop {
        match expr {
            Expr::Typed(inner, ..) => expr = inner,
            Expr::Some(payload, _) => return Subject::Some(payload, scope),
            Expr::None(_) => return Subject::None,
            Expr::Ident(name, _) => {
                let Some(index) = lookup(bindings, name, scope) else {
                    return Subject::Unknown;
                };
                let binding = &bindings[index];
                let Some(value) = binding.value else {
                    return Subject::Unknown;
                };
                // Each name moves to a strictly outer scope, which bounds the loop.
                debug_assert!(binding.value_scope.is_none_or(|s| s < index));
                expr = value;
                scope = binding.value_scope;
            }
            _ => return Subject::Unknown,
        }
    }
}

struct LeafWalker<'a> {
    bindings: Vec<Binding<'a>>,
    pending: Vec<(&'a Expr, Option<usize>, bool)>,
    /// The initializers and `some` payloads already pushed, by address,
    /// scope and unwrap mode: two matches reading one `let`-bound option
    /// share its payload's walk.
    read: HashSet<(usize, Option<usize>, bool)>,
    /// Whether a match whose subject is statically `some` or `none` yields
    /// only the arm that runs.
    reachable_only: bool,
}

impl<'a> LeafWalker<'a> {
    fn new(value: &'a Expr, unwrap_option: bool, reachable_only: bool) -> Self {
        Self {
            bindings: Vec::new(),
            pending: vec![(value, None, unwrap_option)],
            read: HashSet::new(),
            reachable_only,
        }
    }

    fn push(&mut self, value: &'a Expr, scope: Option<usize>, unwrap: bool) {
        self.pending.push((value, scope, unwrap));
    }

    fn next_in_scope(&mut self) -> Option<(&'a Expr, Option<usize>)> {
        while let Some((value, scope, unwrap)) = self.pending.pop() {
            match value {
                Expr::Ternary(_, yes, no, _) => {
                    self.pending.push((no, scope, unwrap));
                    self.pending.push((yes, scope, unwrap));
                }
                Expr::Match {
                    subject,
                    var,
                    some,
                    none,
                    ..
                } => {
                    let subject = resolve_subject(&self.bindings, subject, scope);
                    let (runs_some, runs_none) = match subject {
                        Subject::Some(..) => (true, !self.reachable_only),
                        Subject::None => (!self.reachable_only, true),
                        Subject::Unknown => (true, true),
                    };
                    if runs_none {
                        self.pending.push((none, scope, unwrap));
                    }
                    if !runs_some {
                        continue;
                    }
                    let (payload, value_scope) = match subject {
                        Subject::Some(payload, payload_scope) => (Some(payload), payload_scope),
                        Subject::None | Subject::Unknown => (None, scope),
                    };
                    let inner = self.bindings.len();
                    debug_assert!(value_scope.is_none_or(|s| s < inner));
                    self.bindings.push(Binding {
                        name: var,
                        value: payload,
                        value_scope,
                        outer: scope,
                    });
                    self.pending.push((some, Some(inner), unwrap));
                }
                Expr::Some(inner, _) if unwrap => self.pending.push((inner, scope, false)),
                Expr::None(_) if unwrap => {}
                Expr::Typed(inner, ..) => self.pending.push((inner, scope, unwrap)),
                Expr::Let {
                    name, value, body, ..
                } => {
                    let inner = self.bindings.len();
                    debug_assert!(scope.is_none_or(|s| s < inner));
                    self.bindings.push(Binding {
                        name,
                        value: Some(value),
                        value_scope: scope,
                        outer: scope,
                    });
                    self.pending.push((body, Some(inner), unwrap));
                }
                Expr::Ident(name, _) => {
                    if let Some(index) = lookup(&self.bindings, name, scope) {
                        let binding = &self.bindings[index];
                        if let Some(initializer) = binding.value {
                            let at = binding.value_scope;
                            let key = (std::ptr::from_ref(initializer).addr(), at, unwrap);
                            if self.read.insert(key) {
                                self.pending.push((initializer, at, unwrap));
                            }
                            continue;
                        }
                    }
                    return Some((value, scope));
                }
                _ => return Some((value, scope)),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn value_choices_resolve_initializers_without_capturing_inner_names() {
        use contract_syntax::{Span, TypeExpr};
        let span = Span::point(1, 1);
        let name = || Expr::Ident("x".into(), span);
        let bind = |value, body| Expr::Let {
            name: "x".into(),
            value: Box::new(value),
            body: Box::new(body),
            span,
        };
        let matched = Expr::Match {
            subject: Box::new(Expr::Ident("option".into(), span)),
            var: "x".into(),
            some: Box::new(name()),
            none: Box::new(name()),
            span,
        };
        let typed = Expr::Typed(
            Box::new(matched),
            TypeExpr::Named("string".into(), span),
            span,
        );
        // The inner initializer reads the outer x; the some arm's x is
        // unknown, while the none arm reads that initializer.
        let value = bind(Expr::Str("outer".into(), span), bind(name(), typed));
        assert_eq!(
            value_leaves(&value).cloned().collect::<Vec<_>>(),
            [name(), Expr::Str("outer".into(), span),]
        );
        let unused = bind(
            Expr::Str("unused".into(), span),
            Expr::Str("result".into(), span),
        );
        assert_eq!(
            value_leaves(&unused).cloned().collect::<Vec<_>>(),
            [Expr::Str("result".into(), span)]
        );
    }

    #[test]
    fn some_payload_is_read_once_in_the_subject_scope() {
        use contract_syntax::Span;
        let span = Span::point(1, 1);
        let name = || Expr::Ident("x".into(), span);
        let leaf = Expr::Str("0 0 8px".into(), span);
        let fallback = Expr::Str("4px 4px".into(), span);
        let value = Expr::Let {
            name: "x".into(),
            value: Box::new(leaf.clone()),
            body: Box::new(Expr::Match {
                subject: Box::new(Expr::Some(Box::new(name()), span)),
                var: "x".into(),
                some: Box::new(Expr::Ternary(
                    Box::new(Expr::Bool(true, span)),
                    Box::new(name()),
                    Box::new(name()),
                    span,
                )),
                none: Box::new(fallback.clone()),
                span,
            }),
            span,
        };
        assert_eq!(
            value_leaves(&value).cloned().collect::<Vec<_>>(),
            [leaf, fallback]
        );
    }

    #[test]
    fn shared_choice_initializers_are_read_once() {
        use contract_syntax::Span;
        let span = Span::point(1, 1);
        let mut value = Expr::Ident("a11".into(), span);
        for depth in (0..12).rev() {
            let initializer = if depth == 0 {
                Expr::Str("leaf".into(), span)
            } else {
                let prior = Expr::Ident(format!("a{}", depth - 1), span);
                Expr::Ternary(
                    Box::new(Expr::Bool(true, span)),
                    Box::new(prior.clone()),
                    Box::new(prior),
                    span,
                )
            };
            value = Expr::Let {
                name: format!("a{depth}"),
                value: Box::new(initializer),
                body: Box::new(value),
                span,
            };
        }
        assert_eq!(
            value_leaves(&value).cloned().collect::<Vec<_>>(),
            [Expr::Str("leaf".into(), span)]
        );
    }

    #[test]
    fn optional_value_leaves_unwraps_one_some_and_resolves_match_bindings() {
        use contract_syntax::Span;
        let span = Span::point(1, 1);
        let b = Expr::Ident("b".into(), span);
        let f = Expr::Bool(false, span);

        let wrapped_match = Expr::Some(
            Box::new(Expr::Match {
                subject: Box::new(Expr::Some(Box::new(f.clone()), span)),
                var: "b".into(),
                some: Box::new(b.clone()),
                none: Box::new(Expr::Bool(true, span)),
                span,
            }),
            span,
        );
        assert_eq!(
            optional_value_leaves(&wrapped_match).collect::<Vec<_>>(),
            [&f]
        );

        let none_match = Expr::Match {
            subject: Box::new(Expr::None(span)),
            var: "b".into(),
            some: Box::new(Expr::Some(Box::new(b.clone()), span)),
            none: Box::new(Expr::None(span)),
            span,
        };
        assert_eq!(
            optional_value_leaves(&none_match).collect::<Vec<&Expr>>(),
            Vec::<&Expr>::new()
        );

        let outer_match = Expr::Match {
            subject: Box::new(Expr::Some(Box::new(f.clone()), span)),
            var: "b".into(),
            some: Box::new(Expr::Some(Box::new(b.clone()), span)),
            none: Box::new(Expr::None(span)),
            span,
        };
        assert_eq!(
            optional_value_leaves(&outer_match).collect::<Vec<_>>(),
            [&f]
        );

        let shadowed = Expr::Let {
            name: "b".into(),
            value: Box::new(f.clone()),
            body: Box::new(Expr::Some(
                Box::new(Expr::Match {
                    subject: Box::new(Expr::Ident("maybe".into(), span)),
                    var: "b".into(),
                    some: Box::new(b.clone()),
                    none: Box::new(f.clone()),
                    span,
                }),
                span,
            )),
            span,
        };
        assert_eq!(
            optional_value_leaves(&shadowed).collect::<Vec<_>>(),
            [&b, &f]
        );

        let some_f = Expr::Some(Box::new(f), span);
        let nested_some = Expr::Some(Box::new(some_f.clone()), span);
        assert_eq!(
            optional_value_leaves(&nested_some).collect::<Vec<_>>(),
            [&some_f]
        );
        assert_eq!(value_leaves(&some_f).collect::<Vec<_>>(), [&some_f]);
    }

    #[test]
    fn always_empty_and_blank_text_resolve_choices_matches_lets_and_templates() {
        use contract_syntax::{Span, TypeExpr};
        let span = Span::point(1, 1);
        let s = |v: &str| Expr::Str(v.into(), span);
        let id = |n: &str| Expr::Ident(n.into(), span);
        let opt_str = || TypeExpr::Option(Box::new(TypeExpr::Named("string".into(), span)), span);

        assert!(always_empty_text(&s("")));
        assert!(!always_empty_text(&s(" ")));
        assert!(always_blank_text(&s(" ")));
        assert!(!always_blank_text(&s("a")));

        // Forwarded component prop inside a choice: `open ? ("" as string) : ""`.
        let choice = Expr::Ternary(
            Box::new(id("open")),
            Box::new(Expr::Typed(
                Box::new(s("")),
                TypeExpr::Named("string".into(), span),
                span,
            )),
            Box::new(s("")),
            span,
        );
        assert!(always_empty_text(&choice));
        assert!(always_blank_text(&choice));

        // Option match over an ascribed `some("")`, interpolating the bound variable.
        let matched = Expr::Match {
            subject: Box::new(Expr::Typed(
                Box::new(Expr::Some(Box::new(s("")), span)),
                opt_str(),
                span,
            )),
            var: "v".into(),
            some: Box::new(Expr::Template(vec![TemplatePart::Expr(id("v"))], span)),
            none: Box::new(s("")),
            span,
        };
        assert!(always_empty_text(&matched));
        assert!(always_blank_text(&matched));

        // Blank match payload distinguishes `always_blank_text` from `always_empty_text`.
        let matched_blank = Expr::Match {
            subject: Box::new(Expr::Some(Box::new(s("  ")), span)),
            var: "v".into(),
            some: Box::new(Expr::Template(vec![TemplatePart::Expr(id("v"))], span)),
            none: Box::new(s("")),
            span,
        };
        assert!(!always_empty_text(&matched_blank));
        assert!(always_blank_text(&matched_blank));

        // A `let`-bound `some(x)` resolves `x` in its declaring scope, not the shadowing one.
        let captured = Expr::Let {
            name: "x".into(),
            value: Box::new(s("real")),
            body: Box::new(Expr::Let {
                name: "opt".into(),
                value: Box::new(Expr::Some(Box::new(id("x")), span)),
                body: Box::new(Expr::Let {
                    name: "x".into(),
                    value: Box::new(s("")),
                    body: Box::new(Expr::Match {
                        subject: Box::new(id("opt")),
                        var: "v".into(),
                        some: Box::new(id("v")),
                        none: Box::new(s("")),
                        span,
                    }),
                    span,
                }),
                span,
            }),
            span,
        };
        assert!(!always_empty_text(&captured));
        assert!(!always_blank_text(&captured));

        // Unknown match subject and non-string template part stay non-empty.
        let unknown_match = Expr::Match {
            subject: Box::new(id("maybe")),
            var: "v".into(),
            some: Box::new(id("v")),
            none: Box::new(s("")),
            span,
        };
        assert!(!always_empty_text(&unknown_match));
        assert!(!always_blank_text(&unknown_match));

        let num_template = Expr::Template(vec![TemplatePart::Expr(Expr::Number(0.0, span))], span);
        assert!(!always_empty_text(&num_template));
        assert!(!always_blank_text(&num_template));

        // Statically `none` or `some(...)` option subjects follow only the reachable arm.
        let match_none = Expr::Match {
            subject: Box::new(Expr::Typed(Box::new(Expr::None(span)), opt_str(), span)),
            var: "v".into(),
            some: Box::new(id("v")),
            none: Box::new(s("")),
            span,
        };
        assert!(always_empty_text(&match_none));
        assert!(always_blank_text(&match_none));

        let let_none = Expr::Let {
            name: "target".into(),
            value: Box::new(Expr::Typed(Box::new(Expr::None(span)), opt_str(), span)),
            body: Box::new(Expr::Match {
                subject: Box::new(id("target")),
                var: "v".into(),
                some: Box::new(id("v")),
                none: Box::new(s("")),
                span,
            }),
            span,
        };
        assert!(always_empty_text(&let_none));

        let match_some_empty_with_nonempty_none = Expr::Match {
            subject: Box::new(Expr::Some(Box::new(s("")), span)),
            var: "v".into(),
            some: Box::new(id("v")),
            none: Box::new(s("panel")),
            span,
        };
        assert!(always_empty_text(&match_some_empty_with_nonempty_none));

        let match_none_nonempty = Expr::Match {
            subject: Box::new(Expr::None(span)),
            var: "v".into(),
            some: Box::new(s("")),
            none: Box::new(s("panel")),
            span,
        };
        assert!(!always_empty_text(&match_none_nonempty));

        let match_some_none = Expr::Match {
            subject: Box::new(Expr::Some(Box::new(Expr::None(span)), span)),
            var: "t".into(),
            some: Box::new(Expr::Match {
                subject: Box::new(id("t")),
                var: "v".into(),
                some: Box::new(id("v")),
                none: Box::new(s("")),
                span,
            }),
            none: Box::new(s("panel")),
            span,
        };
        assert!(always_empty_text(&match_some_none));
    }

    #[test]
    fn shared_match_payloads_are_visited_once() {
        use contract_syntax::Span;
        let span = Span::point(1, 1);
        let match_opt = |opt: &str, var: &str| Expr::Match {
            subject: Box::new(Expr::Ident(opt.into(), span)),
            var: var.into(),
            some: Box::new(Expr::Ident(var.into(), span)),
            none: Box::new(Expr::Str(String::new(), span)),
            span,
        };
        let depth = 12;
        let mut value = match_opt(&format!("a{}", depth - 1), "v");
        for level in (0..depth).rev() {
            let payload = if level == 0 {
                Expr::Str("leaf".into(), span)
            } else {
                let prior = format!("a{}", level - 1);
                Expr::Ternary(
                    Box::new(Expr::Bool(true, span)),
                    Box::new(match_opt(&prior, "v")),
                    Box::new(match_opt(&prior, "w")),
                    span,
                )
            };
            value = Expr::Let {
                name: format!("a{level}"),
                value: Box::new(Expr::Some(Box::new(payload), span)),
                body: Box::new(value),
                span,
            };
        }
        let leaves: Vec<_> = value_leaves(&value).collect();
        let leaf_hits = leaves
            .iter()
            .filter(|e| matches!(e, Expr::Str(s, _) if s == "leaf"))
            .count();
        assert_eq!(leaf_hits, 1, "expected 1 visit to leaf, got {leaf_hits}");
        assert_eq!(leaves.len(), 2 * (depth - 1) + 2);

        // Two matches re-wrapping the same `let`-bound `some(true)` under
        // `optional_value_leaves` also visit its payload once.
        let opt_match = |var: &str| Expr::Match {
            subject: Box::new(Expr::Ident("opt".into(), span)),
            var: var.into(),
            some: Box::new(Expr::Some(Box::new(Expr::Ident(var.into(), span)), span)),
            none: Box::new(Expr::None(span)),
            span,
        };
        let shared_opt = Expr::Let {
            name: "opt".into(),
            value: Box::new(Expr::Some(Box::new(Expr::Bool(true, span)), span)),
            body: Box::new(Expr::Ternary(
                Box::new(Expr::Bool(true, span)),
                Box::new(opt_match("a")),
                Box::new(opt_match("b")),
                span,
            )),
            span,
        };
        assert_eq!(
            optional_value_leaves(&shared_opt)
                .cloned()
                .collect::<Vec<_>>(),
            [Expr::Bool(true, span)]
        );
    }
}
