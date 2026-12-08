//! Component use expansion has its own frame, separate from each view site.

use super::*;
use sha2::{Digest, Sha256};

/// The component's names that a read takes as a value: its states, derives,
/// resources, mutations, and props and injects that are not actions.
fn value_names(c: &Component) -> BTreeSet<String> {
    c.states
        .iter()
        .chain(&c.derives)
        .map(|b| b.name.clone())
        .chain(c.resources.iter().map(|r| r.name.clone()))
        .chain(c.mutations.iter().map(|m| m.name.clone()))
        .chain(
            c.props
                .iter()
                .chain(&c.injects)
                .filter(|p| !p.ty.as_ref().is_some_and(is_action))
                .map(|p| p.name.clone()),
        )
        .collect()
}

/// Refuse a use of `name`, which `ctx.path` holds at `at`.
#[cold]
fn refuse_recursion(ctx: &mut Ctx<'_>, name: &str, at: usize, span: crate::Span) {
    let via = match &ctx.path[at + 1..] {
        [] => String::new(),
        names => format!(
            " (through {})",
            names
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    ctx.refuse(
        "syntax-inline-depth",
        format!("component `{name}` uses itself{via}: a component cannot recurse (LLP 1017.002); draw a tree's levels as rows of a `for` over its flattened list"),
        span,
    );
}

/// A component use, ready to inline: what [`prepare_use`] made of it.
struct Prepared {
    /// The callee's view, renamed apart for this use.
    view: Vec<Node>,
    /// What the callee's names read at this use.
    subst: BTreeMap<String, Expr>,
    value_only: BTreeSet<String>,
    fill: Option<Rc<Fill>>,
    instance: u32,
    /// The callee's `provide` bindings, in this use's scope.
    provides: Vec<Binding>,
}

/// Inline a component use. The stack holds this frame once for each use
/// being expanded, under every view site below it, so all the work done
/// before the callee's view is inlined is in [`prepare_use`], whose frame
/// (13 KiB in a debug build) is gone by then.
#[inline(never)]
pub(super) fn inline_use(
    node: &Node,
    subst: &mut Subst<'_, Expr>,
    ctx: &mut Ctx<'_>,
) -> Result<Vec<Node>, SyntaxError> {
    let Node::Use { name, .. } = node else {
        unreachable!("inline_use only receives uses")
    };
    let Some(prepared) = prepare_use(node, subst, ctx) else {
        return Ok(Vec::new());
    };
    let outer_fill = std::mem::replace(&mut ctx.fill, prepared.fill);
    let outer_instance = std::mem::replace(&mut ctx.instance, prepared.instance);
    let outer_group = ctx.group.take();
    // The child's `provide` section covers its whole view, after
    // the fill took the use site's (LLP 1035.005.000 D9).
    let outer_provides = ctx.provides.len();
    ctx.provides.extend(prepared.provides);
    ctx.depth += 1;
    ctx.path.push(name.clone());
    let records = ctx.records;
    let mut child = Subst::new(&prepared.subst, records).with_value_only(&prepared.value_only);
    let body = inline_nodes(&prepared.view, &mut child, ctx, None);
    ctx.path.pop();
    ctx.depth -= 1;
    ctx.provides.truncate(outer_provides);
    ctx.fill = outer_fill;
    ctx.instance = outer_instance;
    ctx.group = outer_group;
    body
}

/// Check a use, lift the callee's declarations into the root, and rename
/// its view apart: `None` when the use is refused.
#[inline(never)]
fn prepare_use(node: &Node, subst: &mut Subst<'_, Expr>, ctx: &mut Ctx<'_>) -> Option<Prepared> {
    let Node::Use {
        name,
        args,
        children,
        span,
    } = node
    else {
        unreachable!("prepare_use only receives uses")
    };
    if ctx.depth > 32 {
        ctx.refuse(
            "syntax-inline-depth",
            format!("component `{name}` nests too deeply (a cycle?)"),
            *span,
        );
        return None;
    }
    let Some(c) = ctx.file.components.iter().find(|c| &c.name == name) else {
        let message = ctx.file.unknown_component_message(name);
        ctx.refuse("syntax-unknown-component", message, *span);
        return None;
    };
    // A use of a component already being inlined above it never ends; with
    // two such uses, expansion doubled for 32 levels before the depth bound.
    if let Some(at) = ctx.path.iter().position(|c| c == name) {
        refuse_recursion(ctx, name, at, *span);
        return None;
    }
    // Renaming walks the child's authored tree while the caller's inline
    // frames remain live. Refuse an over-deep expansion before that walk.
    if exceeds_site_budget(&c.view, ctx.file, ctx.discarded_slots, ctx.site_depth) {
        ctx.refuse(
            "syntax-inline-depth",
            "inlined views nest more than 256 sites deep",
            *span,
        );
        return None;
    }
    let mut child_subst: BTreeMap<String, Expr> = BTreeMap::new();
    if c.props
        .iter()
        .any(|p| !args.iter().any(|a| a.name == p.name))
    {
        ctx.refuse("syntax-missing-prop", c.missing_props_message(args), *span);
    }
    for p in &c.props {
        let Some(a) = args
            .iter()
            .find(|a| a.name == p.name)
            .filter(|a| !ctx.refused_bindings.contains(&a.span))
        else {
            child_subst.insert(p.name.clone(), absent(*span));
            continue;
        };
        // The argument is an expression in the parent's scope: substitute the parent's own substitutions first.
        let value = subst_expr(&a.value, subst);
        // A `none` or `[]` in it is typed by the prop's declaration,
        // not left `?` for the child's reads to trip on.
        let value = match &p.ty {
            Some(ty)
                if untyped_leaf(&value)
                    || ty.contains_enum()
                    || (ctx.typed_props && !is_action(ty)) =>
            {
                let span = value.span();
                Expr::Typed(Box::new(value), ty.clone(), span)
            }
            _ => value,
        };
        child_subst.insert(p.name.clone(), value);
    }
    for p in &c.injects {
        let Some(binding) = ctx.provides.iter().rev().find(|b| b.name == p.name) else {
            let missing: Vec<_> = c
                .injects
                .iter()
                .filter(|inject| !ctx.provides.iter().any(|b| b.name == inject.name))
                .collect();
            let names = missing
                .iter()
                .map(|p| format!("`{}`", p.name))
                .collect::<Vec<_>>()
                .join(", ");
            let bindings = missing
                .iter()
                .map(|p| format!("`{} = …`", p.name))
                .collect::<Vec<_>>()
                .join(", ");
            let them = if missing.len() == 1 { "it" } else { "them" };
            let message = format!(
                "`{name}` injects {names}, and no component above this use provides {them}: \
                             in this component or one that uses it, write a `provide` section with \
                             {bindings} indented under it"
            );
            ctx.refuse("syntax-missing-provide", message, *span);
            child_subst.insert(p.name.clone(), absent(*span));
            continue;
        };
        if ctx.refused_bindings.contains(&binding.span) && !p.ty.as_ref().is_some_and(is_action) {
            child_subst.insert(p.name.clone(), absent(*span));
            continue;
        }
        let e = &binding.expr;
        let e = match &p.ty {
            Some(ty) if ctx.typed_props && !is_action(ty) => {
                Expr::Typed(Box::new(e.clone()), ty.clone(), e.span())
            }
            _ => e.clone(),
        };
        child_subst.insert(p.name.clone(), e);
    }
    // Only lexical binders use the expansion counter. A member can survive a
    // replacement, so its name must follow the use that owns it.
    *ctx.counter += 1;
    let n = *ctx.counter;
    let owner = ctx.arms.last().copied().unwrap_or(Owner::Instance);
    let instance = if ctx.capture_sites {
        // A group is a sibling of the uses in its fill, so sharing through it
        // reaches the same ancestors and the group besides.
        debug_assert!(ctx
            .group
            .is_none_or(|g| ctx.instances[g as usize].parent == Some(ctx.instance)));
        let instance = ctx.instances.len() as u32;
        ctx.instances.push(Instance {
            component: name.clone(),
            parent: Some(ctx.instance),
            span: *span,
            group: ctx.group,
        });
        instance
    } else {
        0
    };
    for prop in c
        .props
        .iter()
        .chain(&c.injects)
        .filter(|p| !p.ty.as_ref().is_some_and(is_action))
    {
        let expr = &child_subst[&prop.name];
        if computed(expr) {
            ctx.thunks.push(Thunk {
                name: format!("@argument:{}#{n}", prop.name),
                expr: expr.clone(),
                owner,
                instance,
                span: prop.span,
            });
        }
    }
    let namespace = format!("{:x}", Sha256::digest(ctx.place.as_bytes()));
    let lifted = |member: &str| format!("{member}#{namespace}");
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for st in &c.states {
        names.insert(st.name.clone(), lifted(&st.name));
    }
    for a in &c.actions {
        names.insert(a.name.clone(), lifted(&a.name));
    }
    for st in &c.states {
        child_subst.insert(st.name.clone(), Expr::Ident(names[&st.name].clone(), *span));
    }
    // Its own requests (LLP 1035.005.004 D1), renamed apart as its state is:
    // this use's instance owns them.
    let owned: Vec<&ResourceDecl> = c
        .resources
        .iter()
        .filter(|r| !super::reads_device(r))
        .collect();
    for r in &owned {
        let lifted = lifted(&r.name);
        child_subst.insert(r.name.clone(), Expr::Ident(lifted.clone(), *span));
        names.insert(r.name.clone(), lifted);
    }
    // And its mutations (D6): each instance sends, waits and runs its `then`
    // on its own.
    for m in &c.mutations {
        let lifted = lifted(&m.name);
        child_subst.insert(m.name.clone(), Expr::Ident(lifted.clone(), *span));
        names.insert(m.name.clone(), lifted);
    }
    if !owned.is_empty() || !c.mutations.is_empty() || !c.tasks.is_empty() {
        ctx.owned_uses.push(OwnedUse {
            component: name.clone(),
            instance,
            span: *span,
            repeat: ctx.repeats.last().copied(),
        });
    }
    // Its device facts read the root's one resource for them.
    for r in c.resources.iter().filter(|r| super::reads_device(r)) {
        let hoisted = super::hoisted(&c.name, &r.name);
        child_subst.insert(r.name.clone(), Expr::Ident(hoisted.clone(), *span));
        names.insert(r.name.clone(), hoisted);
    }
    let value_names = value_names(c);
    // Closure-convert child props/injects into hidden action
    // parameters. A handler evaluates these curried arguments
    // at its exact node site, so intervening `if`/`match`
    // frames and arbitrarily nested rows cannot change what the
    // lifted action reads.
    let captures: Vec<(Param, Expr, String)> = c
        .props
        .iter()
        .chain(&c.injects)
        .filter(|prop| !prop.ty.as_ref().is_some_and(is_action))
        .enumerate()
        .map(|(i, prop)| {
            let hidden = format!("@capture:{n}:{i}");
            (
                Param {
                    name: hidden.clone(),
                    ty: prop.ty.clone(),
                    span: prop.span,
                },
                child_subst[&prop.name].clone(),
                prop.name.clone(),
            )
        })
        .collect();
    // An action prop or injected action an action calls (LLP
    // 1089 D7): the action it names and the arguments it was
    // curried with, captured as the props above are (they are
    // the parent's), and where it was bound.
    let mut captures = captures;
    let mut called: BTreeMap<String, (String, Vec<Expr>, crate::Span)> = BTreeMap::new();
    for (pi, prop) in c.props.iter().chain(&c.injects).enumerate() {
        let is_action =
            matches!(prop.ty.as_ref(), Some(TypeExpr::Named(name, _)) if name == "action");
        let used = is_action
            && !crate::HOST_COMMANDS.contains(&prop.name.as_str())
            && c.actions.iter().any(|a| commands(&a.body, &prop.name));
        let Some(value) = child_subst.get(&prop.name).filter(|_| used) else {
            continue;
        };
        let (target, curried) = match value {
            Expr::Ident(target, _) => (target.clone(), Vec::new()),
            Expr::Call(target, curried, _) => (target.clone(), curried.clone()),
            other => {
                ctx.refuse(
                                "syntax-call-target",
                                format!("`{}` is called by an action, so it must name an action, as `{}=act` or `{}=act(args)` does", prop.name, prop.name, prop.name),
                                other.span(),
                            );
                // Keep the call marked; an unknown command here would only
                // repeat this binding's refusal in the child's body.
                ("?".into(), Vec::new())
            }
        };
        let binding = args.iter().find(|a| a.name == prop.name);
        let written = match binding.map(|a| &a.value) {
            Some(Expr::Call(_, args, _)) => args.as_slice(),
            _ => &[],
        };
        // Substitution prepends the arguments the action prop's value carries.
        // The root refuses an argument at its span, so it takes only one this
        // use wrote that is still at that span: a read an expression from
        // elsewhere replaced (a prop's literal, a `derive`'s) carries the other.
        let inherited = curried.len().saturating_sub(written.len());
        let mut held = Vec::new();
        for (j, arg) in curried.into_iter().enumerate() {
            let hidden = format!("@capture:{n}:a{pi}:{j}");
            let written = j.checked_sub(inherited).and_then(|i| written.get(i));
            if written.is_some_and(|e| e.span() == arg.span()) {
                ctx.curried_args
                    .insert(hidden.clone(), (arg.clone(), owner));
            }
            held.push(Expr::Ident(hidden.clone(), prop.span));
            captures.push((
                Param {
                    name: hidden,
                    ty: None,
                    span: prop.span,
                },
                arg,
                String::new(),
            ));
        }
        called.insert(
            prop.name.clone(),
            (target, held, binding.map_or(value.span(), |a| a.span)),
        );
    }
    // Resolve derives in the child's own scope before substituting
    // parent expressions for props. That distinction is what
    // keeps a parent `a` passed through a prop from being mistaken
    // for the child's derive `a`.
    // A resolved derive reads no other derive by name, so every
    // one is substituted against the same props, states and actions.
    let records = ctx.records;
    let derives = resolved_derives(c).unwrap_or_else(|e| {
        ctx.errors.push(e);
        c.derives.iter().map(|d| (d, absent(d.span))).collect()
    });
    // Lift action bodies first so components in files with computed `after`
    // delays capture only the props and curried action args each action (or a
    // callee) reads, keeping unread delay expressions out of unrelated actions.
    let component_names = {
        let mut action_subst = BTreeMap::new();
        for (param, _, source_name) in captures.iter().filter(|(_, _, n)| !n.is_empty()) {
            action_subst.insert(
                source_name.clone(),
                Expr::Ident(param.name.clone(), param.span),
            );
        }
        for st in &c.states {
            action_subst.insert(
                st.name.clone(),
                Expr::Ident(names[&st.name].clone(), st.span),
            );
        }
        for r in c.resources.iter().filter(|r| super::reads_device(r)) {
            action_subst.insert(
                r.name.clone(),
                Expr::Ident(super::hoisted(&c.name, &r.name), r.span),
            );
        }
        for r in &owned {
            action_subst.insert(r.name.clone(), Expr::Ident(names[&r.name].clone(), r.span));
        }
        for m in &c.mutations {
            action_subst.insert(m.name.clone(), Expr::Ident(names[&m.name].clone(), m.span));
        }
        let resolved: Vec<Expr> = {
            let mut base = Subst::new(&action_subst, records).with_value_only(&value_names);
            derives
                .iter()
                .map(|(_, expr)| subst_expr(expr, &mut base))
                .collect()
        };
        for ((derive, _), expr) in derives.iter().zip(resolved) {
            action_subst.insert(derive.name.clone(), expr);
        }
        action_subst
    };
    let raw_bodies: Vec<Vec<Stmt>> = c
        .actions
        .iter()
        .map(|a| {
            // An action's declared parameters are still the
            // innermost binders and shadow same-named captures.
            let mut action_subst = component_names.clone();
            for param in &a.params {
                action_subst.remove(&param.name);
            }
            let body = subst_stmts(
                &a.body,
                &mut Subst::new(&action_subst, records)
                    .with_value_only(&value_names)
                    .into_calls(&component_names),
                &names,
            );
            call_marked(body, &called)
        })
        .collect();
    let outer_fill_has = ctx.fill.as_ref().is_some_and(|f| f.has_computed_delay);
    let fill_has = c.slot
        && ctx.rendered_slots.contains(name)
        && nodes_have_computed_delay(
            children,
            &ctx.self_computed_delay,
            ctx.rendered_slots,
            outer_fill_has,
        );
    let prune = ctx.self_computed_delay.contains(name) || fill_has;
    if prune {
        let curried_caps: Vec<(String, Expr, Owner)> = captures
            .iter()
            .filter(|(p, _, _)| p.ty.is_none())
            .map(|(p, arg, _)| (p.name.clone(), arg.clone(), owner))
            .collect();
        if !curried_caps.is_empty() {
            ctx.pruned_captures.insert(instance, curried_caps);
        }
    }
    let action_caps: Vec<Vec<usize>> = if prune && !captures.is_empty() {
        raw_bodies
            .iter()
            .map(|body| used_captures(body, &captures))
            .collect()
    } else {
        vec![(0..captures.len()).collect(); c.actions.len()]
    };
    let args_for = |target: &str| match c.actions.iter().position(|a| a.name == target) {
        Some(i) => action_caps[i]
            .iter()
            .map(|&k| captures[k].1.clone())
            .collect(),
        None if prune => Vec::new(),
        None => captures.iter().map(|(_, v, _)| v.clone()).collect(),
    };
    for action in &c.actions {
        child_subst.insert(
            action.name.clone(),
            Expr::Call(names[&action.name].clone(), args_for(&action.name), *span),
        );
    }
    let resolved: Vec<Expr> = {
        let mut base = Subst::new(&child_subst, records).with_value_only(&value_names);
        derives
            .iter()
            .map(|(_, expr)| subst_expr(expr, &mut base))
            .collect()
    };
    for ((derive, _), expr) in derives.iter().zip(resolved) {
        ctx.thunks.push(Thunk {
            name: lifted(&derive.name),
            expr: expr.clone(),
            owner,
            instance,
            span: derive.span,
        });
        child_subst.insert(derive.name.clone(), expr);
    }
    let mut child = Subst::new(&child_subst, records).with_value_only(&value_names);
    for r in &owned {
        ctx.extra_resources.push((
            ResourceDecl {
                name: names[&r.name].clone(),
                args: r.args.iter().map(|a| subst_expr(a, &mut child)).collect(),
                gate: r.gate.as_ref().map(|g| subst_expr(g, &mut child)),
                ..(*r).clone()
            },
            owner,
            instance,
        ));
    }
    // A `then` runs its lifted action with the captured props a handler
    // would pass, read where the instance was made.
    for m in &c.mutations {
        let lift = |name: &String| names.get(name).cloned().unwrap_or_else(|| name.clone());
        ctx.extra_mutations.push((
            MutationDecl {
                name: names[&m.name].clone(),
                refreshes: m.refreshes.iter().map(|(r, s)| (lift(r), *s)).collect(),
                then: m.then.as_ref().map(|(a, s)| (lift(a), *s)),
                ..m.clone()
            },
            owner,
            instance,
            m.then
                .as_ref()
                .map(|(a, _)| args_for(a))
                .unwrap_or_default(),
        ));
    }
    for t in &c.tasks {
        ctx.extra_tasks.push((
            crate::Task {
                name: lifted(&t.name),
                gate: t.gate.as_ref().map(|e| subst_expr(e, &mut child)),
                key: t.key.as_ref().map(|e| subst_expr(e, &mut child)),
                timer: (
                    subst_expr(&t.timer.0, &mut child),
                    names
                        .get(&t.timer.1)
                        .cloned()
                        .unwrap_or_else(|| t.timer.1.clone()),
                    t.timer.2,
                ),
                ..t.clone()
            },
            owner,
            instance,
            args_for(&t.timer.1),
        ));
    }
    for st in &c.states {
        ctx.extra_states.push((
            Binding {
                name: names[&st.name].clone(),
                expr: subst_expr(&st.expr, &mut child),
                span: st.span,
            },
            owner,
            instance,
        ));
    }
    let callee_caps: BTreeMap<&str, Vec<(&str, crate::Span)>> = c
        .actions
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let held = action_caps[i]
                .iter()
                .map(|&k| (captures[k].0.name.as_str(), captures[k].0.span))
                .collect();
            (names[&a.name].as_str(), held)
        })
        .collect();
    for (i, (a, body)) in c.actions.iter().zip(raw_bodies).enumerate() {
        let held: BTreeSet<&str> = action_caps[i]
            .iter()
            .map(|&k| captures[k].0.name.as_str())
            .collect();
        ctx.extra_actions.push((
            Action {
                name: names[&a.name].clone(),
                params: action_caps[i]
                    .iter()
                    .map(|&k| captures[k].0.clone())
                    .chain(a.params.iter().cloned())
                    .collect(),
                body: with_captures(body, &callee_caps, &held),
                span: a.span,
            },
            owner,
            instance,
        ));
    }
    debug_assert!(c.slot || c.exposes.is_empty());
    if !children.is_empty() && !c.slot {
        ctx.refuse(
            "syntax-no-slot",
            format!("`{name}` declares no `slot`, so nothing can be indented under it"),
            children[0].span(),
        );
    }
    // An equal span (file included) is this same line from an enclosing use
    // of the same component, which the nearer use shadows (LLP 1006 §2).
    let taken: Vec<_> = c
        .exposes
        .iter()
        .filter(|b| {
            let supplier = ctx.provides.iter().rev().find(|p| p.name == b.name);
            supplier.is_some_and(|p| p.span != b.span)
        })
        .map(|b| format!("`{}`", b.name))
        .collect();
    if !taken.is_empty() {
        let names = taken.join(", ");
        let them = if taken.len() == 1 { "it" } else { "them" };
        let message = format!(
            "`{name}`'s `slot` lists {names}, and a `provide` section or another component's \
             `slot` already supplies {them} at this use: a slot never overrides a name its \
             caller supplies, so rename {them} in one of the two"
        );
        ctx.refuse("syntax-slot-name-taken", message, *span);
    }
    // The fill is the use site's: inlined in this scope, at each
    // `children` node of the child's view that renders it.
    let fill = (c.slot && !ctx.discarded_slots.contains(name)).then(|| {
        let mut provides = ctx.provides.clone();
        let nodes = if c.exposes.is_empty() {
            children.clone()
        } else {
            provides.extend(substitute_providers(&c.exposes, &mut child));
            rename_nodes(
                children,
                &BTreeMap::new(),
                n,
                ctx.discarded_slots,
                &mut ctx.source_keys,
            )
        };
        Rc::new(Fill {
            nodes,
            subst: subst.map().clone(),
            value_only: subst.value_only.clone(),
            provides,
            outer: ctx.fill.clone(),
            instance: ctx.instance,
            group: if c.exposes.is_empty() {
                ctx.group
            } else {
                Some(instance)
            },
            path: ctx.path.clone(),
            has_computed_delay: fill_has,
        })
    });
    // Rename only the view: declarations were lifted above.
    let mut renamed = rename_nodes(
        &c.view,
        &BTreeMap::new(),
        n,
        ctx.discarded_slots,
        &mut ctx.source_keys,
    );
    share_instance_props(c, &mut renamed, &child_subst, &derives, &value_names, ctx);
    let provides = substitute_providers(&c.provides, &mut child);
    Some(Prepared {
        view: renamed,
        subst: child_subst,
        value_only: value_names,
        fill,
        instance,
        provides,
    })
}

/// Share the instance's repeated computed prop and inject reads in its
/// renamed view (`share_view_props`).
fn share_instance_props(
    c: &Component,
    renamed: &mut [Node],
    child_subst: &BTreeMap<String, Expr>,
    derives: &[(&Binding, Expr)],
    value_names: &BTreeSet<String>,
    ctx: &Ctx<'_>,
) {
    let shared: BTreeSet<_> = c
        .props
        .iter()
        .chain(&c.injects)
        .filter(|p| !p.ty.as_ref().is_some_and(is_action))
        .filter(|p| computed(&child_subst[&p.name]))
        .filter(|p| !reads_clock(&child_subst[&p.name], ctx.file, &mut BTreeSet::new()))
        .map(|p| p.name.clone())
        .collect();
    if shared.is_empty() {
        return;
    }
    let derive_map = derives
        .iter()
        .map(|(d, e)| (d.name.clone(), e.clone()))
        .collect();
    let mut derive_subst = Subst::new(&derive_map, ctx.records).with_value_only(value_names);
    let actions = c
        .actions
        .iter()
        .map(|a| a.name.clone())
        .chain(
            c.props
                .iter()
                .chain(&c.injects)
                .filter(|p| p.ty.as_ref().is_some_and(is_action))
                .map(|p| p.name.clone()),
        )
        .collect();
    share_view_props(renamed, &mut derive_subst, &shared, &actions, ctx.file);
}

fn computed(mut e: &Expr) -> bool {
    while let Expr::Typed(inner, _, _) = e {
        e = inner;
    }
    !matches!(
        e,
        Expr::Ident(..) | Expr::Number(..) | Expr::Str(..) | Expr::Bool(..) | Expr::None(_)
    )
}

fn reads_clock(e: &Expr, file: &File, seen: &mut BTreeSet<String>) -> bool {
    match e {
        Expr::Call(name, _, _) if name == "performanceNow" => return true,
        Expr::Call(name, _, _) => {
            if seen.insert(format!("fn:{name}")) {
                if let Some(f) = file.fns.iter().find(|f| &f.name == name) {
                    if reads_clock(&f.body, file, seen) {
                        return true;
                    }
                }
            }
        }
        Expr::Ident(name, _) if seen.insert(format!("derive:{name}")) => {
            if let Some(d) = file.components[0].derives.iter().find(|d| &d.name == name) {
                if reads_clock(&d.expr, file, seen) {
                    return true;
                }
            }
        }
        _ => {}
    }
    e.operands().any(|e| reads_clock(e, file, seen))
}

/// Sharing stays within one binding, and so within one evaluation: the plan
/// has no value two bindings read, and only a binding's own refusal unsets
/// it, where a region subject's fails the render. A forwarded argument is one
/// expression wherever the callee reads it, its handlers included, so its
/// `let` is evaluated with it. Handlers keep their event-time reads, and an
/// action reference keeps the shape its callee calls.
fn share_view_props(
    nodes: &mut [Node],
    derives: &mut Subst<'_, Expr>,
    shared: &BTreeSet<String>,
    actions: &BTreeSet<String>,
    file: &File,
) {
    let names_action =
        |e: &Expr| matches!(e, Expr::Ident(n, _) | Expr::Call(n, _, _) if actions.contains(n));
    for node in nodes {
        let mut share = |e: &Expr| derives::share_props(&subst_expr(e, derives), shared);
        match node {
            Node::Element {
                tag,
                positional,
                attrs,
                ..
            } => {
                for e in positional {
                    *e = map_positional(tag, e, &mut share);
                }
                for attr in attrs {
                    if names_action(&attr.value) {
                        continue;
                    }
                    attr.value = map_attr_value(attr, &mut share);
                }
            }
            Node::When { cond, .. } => *cond = share(cond),
            Node::Each { list, key, .. } => {
                *list = share(list);
                *key = share(key);
            }
            Node::Match { subject, .. } => *subject = share(subject),
            Node::Use { name, args, .. } => {
                let callee = file.components.iter().find(|c| &c.name == name);
                for arg in args {
                    let value = callee.is_some_and(|c| {
                        c.props
                            .iter()
                            .any(|p| p.name == arg.name && !p.ty.as_ref().is_some_and(is_action))
                    });
                    if value && !names_action(&arg.value) {
                        arg.value = share(&arg.value);
                    }
                }
            }
            Node::Children { .. } => {}
        }
        for children in node.child_lists_mut() {
            share_view_props(children, derives, shared, actions, file);
        }
    }
}

/// `slot` components whose views reach `children` directly or through another
/// rendered slot.
// The least fixed point matters for cycles: a slot reached again through a
// recursive component only renders a fill if another path reaches `children`.
// Each component is scanned once per newly proven renderer, so empty fills
// cannot cause an unbounded recursive search during the depth preflight.
pub(super) fn rendered_slots(file: &crate::File) -> BTreeSet<String> {
    let mut rendered = BTreeSet::new();
    loop {
        let mut changed = false;
        for component in &file.components {
            if component.slot
                && !rendered.contains(&component.name)
                && renders_fill(&component.view, &rendered)
            {
                rendered.insert(component.name.clone());
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    rendered
}

pub(super) fn discarded_slots_from(
    file: &crate::File,
    rendered: &BTreeSet<String>,
) -> BTreeSet<String> {
    file.components
        .iter()
        // A slotless component renders no fill either: its children are an
        // error (`syntax-no-slot`), refused before they are copied.
        .filter(|component| !component.slot || !rendered.contains(&component.name))
        .map(|component| component.name.clone())
        .collect()
}

/// The components whose views never render the fill of a use: one without
/// `slot`, or one whose every `children` node is in the fill of a use of a
/// component that discards it.
pub fn discarded_slots(file: &crate::File) -> BTreeSet<String> {
    discarded_slots_from(file, &rendered_slots(file))
}

fn renders_fill(nodes: &[Node], rendered: &BTreeSet<String>) -> bool {
    Node::walk_with(nodes, (), |node, _| match node {
        Node::Use { name, .. } if !rendered.contains(name) => [None, None],
        _ => [Some(()), Some(())],
    })
    .any(|(node, _)| matches!(node, Node::Children { .. }))
}

fn exceeds_site_budget(
    nodes: &[Node],
    file: &crate::File,
    discarded_slots: &BTreeSet<String>,
    parent_depth: usize,
) -> bool {
    let mut pending: Vec<_> = nodes.iter().map(|node| (node, parent_depth)).collect();
    while let Some((node, parent_depth)) = pending.pop() {
        let depth =
            parent_depth + usize::from(!matches!(node, Node::Use { .. } | Node::Children { .. }));
        if depth > 256 {
            return true;
        }
        match node {
            Node::Element { children, .. } => {
                pending.extend(children.iter().map(|child| (child, depth)));
            }
            Node::When {
                then, otherwise, ..
            } => {
                pending.extend(then.iter().chain(otherwise).map(|child| (child, depth)));
            }
            Node::Each { body, .. } => {
                pending.extend(body.iter().map(|child| (child, depth)));
            }
            Node::Match { some, none, .. } => {
                pending.extend(some.1.iter().chain(none).map(|child| (child, depth)));
            }
            // A discarded slot fill is neither renamed nor emitted. Count a
            // fill only when the callee renders it, including forwarded slots.
            Node::Use { name, children, .. } => {
                if let Some(component) = file.components.iter().find(|c| &c.name == name) {
                    if component.slot && !discarded_slots.contains(name) {
                        pending.extend(children.iter().map(|child| (child, depth)));
                    }
                }
            }
            Node::Children { .. } => {}
        }
    }
    false
}

/// Whether expanding `nodes` (given whether an enclosing `children` fill
/// reaches one) instantiates a non-root component in `self_has`.
pub(super) fn nodes_have_computed_delay(
    nodes: &[Node],
    self_has: &BTreeSet<String>,
    rendered_slots: &BTreeSet<String>,
    fill_has: bool,
) -> bool {
    if self_has.is_empty() && !fill_has {
        return false;
    }
    Node::walk_with(nodes, (), |node, _| match node {
        Node::Use { name, .. } if !rendered_slots.contains(name) => [None, None],
        _ => [Some(()), Some(())],
    })
    .any(|(node, _)| match node {
        Node::Children { .. } => fill_has,
        Node::Use { name, .. } => self_has.contains(name),
        _ => false,
    })
}

/// Non-root components whose own view (ignoring any `children` fill)
/// instantiates a computed-delay `after` task. A `slot` component prunes an
/// instance's captures only when that instance's own view or rendered fill
/// encloses one.
pub(super) fn self_computed_delay_components(
    file: &File,
    rendered_slots: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut has: BTreeSet<String> = file
        .components
        .iter()
        .skip(1)
        .filter(|c| c.tasks.iter().any(crate::Task::is_computed_delay))
        .map(|c| c.name.clone())
        .collect();
    if has.is_empty() {
        return has;
    }
    for _ in 0..=file.components.len() {
        let before = has.len();
        for c in file.components.iter().skip(1) {
            if !has.contains(&c.name)
                && nodes_have_computed_delay(&c.view, &has, rendered_slots, false)
            {
                has.insert(c.name.clone());
            }
        }
        if has.len() == before {
            break;
        }
    }
    has
}

/// Indices of `captures` read anywhere in `stmts` (expanded same-component
/// `Stmt::Call` bodies and marked `@call:` arguments included).
fn used_captures(stmts: &[Stmt], captures: &[(Param, Expr, String)]) -> Vec<usize> {
    let mut exprs = Vec::new();
    stmt_exprs(stmts, &mut exprs);
    let read: BTreeSet<&str> = exprs
        .into_iter()
        .flat_map(Expr::walk)
        .filter_map(|n| match n {
            Expr::Ident(s, _) if s.starts_with("@capture:") => Some(s.as_str()),
            _ => None,
        })
        .collect();
    captures
        .iter()
        .enumerate()
        .filter(|(_, (p, _, _))| read.contains(p.name.as_str()))
        .map(|(i, _)| i)
        .collect()
}
