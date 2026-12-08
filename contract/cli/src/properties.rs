//! Authored tests and property read validation.

use crate::CompileError;
use contract_syntax::{PropertyDecl, Step, TestDecl, TicketAnswer};
use std::path::Path;

/// Parse properties without compiling an application.
pub fn properties(src: &str) -> Result<Vec<PropertyDecl>, CompileError> {
    Ok(contract_syntax::parse(src)?.properties)
}

/// Validate authored properties against the app before running its scripts.
pub fn check_properties_path(
    path: &Path,
    properties: &[PropertyDecl],
) -> Result<(), Vec<CompileError>> {
    resolve_properties_path(path, &mut properties.to_vec())
}

/// Validate properties and bind their action scopes to the app's expanded names.
pub fn resolve_properties_path(
    path: &Path,
    properties: &mut [PropertyDecl],
) -> Result<(), Vec<CompileError>> {
    let (file, expanded) = property_program(path)?;
    check_properties(&file, &expanded, properties)
}

/// Validate reads and resolve action scopes in a loaded program.
pub fn check_properties(
    file: &contract_syntax::File,
    expanded: &contract_syntax::Expanded,
    properties: &mut [PropertyDecl],
) -> Result<(), Vec<CompileError>> {
    let errors: Vec<_> = contract_analyze::check_properties(&expanded.root, &file.fns, properties)
        .into_iter()
        .chain(contract_analyze::resolve_actions(expanded, properties))
        .map(CompileError::from)
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Check package substitutes against the names linked into this app.
pub fn check_test_substitutes(
    path: &Path,
    file: &contract_syntax::File,
    compiled: Option<&exact_plan::Plan>,
) -> Result<(), Vec<CompileError>> {
    check_and_resolve_test_substitutes(path, file, &mut [], compiled)
}

/// Check package substitutes, held tickets, source faults, sent assertions, and
/// listed-entry taps against the app plan, resolving each `tap listed` step's
/// `key_field` from the matched package's `substitute.list.key`.
pub fn check_and_resolve_test_substitutes(
    path: &Path,
    file: &contract_syntax::File,
    tests: &mut [TestDecl],
    compiled: Option<&exact_plan::Plan>,
) -> Result<(), Vec<CompileError>> {
    let mut hosts = Vec::new();
    if file.tests.iter().all(|t| !t.hosts.is_empty()) {
        for host in file.tests.iter().flat_map(|t| &t.hosts) {
            if !hosts.contains(host) {
                hosts.push(host.clone());
            }
        }
    }
    let steps: Vec<_> = file
        .launch
        .iter()
        .map(|s| (s, &hosts))
        .chain(
            file.tests
                .iter()
                .flat_map(|t| t.steps.iter().map(|s| (s, &t.hosts))),
        )
        .filter_map(|(s, hosts)| match s {
            Step::PreferExtension { key, value, span } => Some((key, value, *span, hosts)),
            _ => None,
        })
        .collect();
    fn collect_tickets<'a>(
        steps: &'a [Step],
        out: &mut Vec<(&'a str, &'a TicketAnswer, contract_syntax::Span)>,
    ) {
        for step in steps {
            match step {
                Step::Ticket {
                    target,
                    answer,
                    span,
                } => out.push((target.as_str(), answer, *span)),
                Step::Perf { steps, .. } => collect_tickets(steps, out),
                _ => {}
            }
        }
    }
    fn collect_source_faults<'a>(
        steps: &'a [Step],
        out: &mut Vec<(&'static str, &'a str, contract_syntax::Span)>,
    ) {
        for step in steps {
            match step {
                Step::FailSource { source, span, .. } => {
                    out.push(("fail source", source.as_str(), *span))
                }
                Step::PassSource { source, span, .. } => {
                    out.push(("pass source", source.as_str(), *span))
                }
                Step::Perf { steps, .. } => collect_source_faults(steps, out),
                _ => {}
            }
        }
    }
    fn collect_sent<'a>(steps: &'a [Step], out: &mut Vec<(&'a str, contract_syntax::Span)>) {
        for step in steps {
            match step {
                Step::ExpectSent { source, span, .. } => out.push((source.as_str(), *span)),
                Step::Perf { steps, .. } => collect_sent(steps, out),
                _ => {}
            }
        }
    }
    type ListedStep<'a> = (
        &'a str,
        Option<&'a str>,
        Option<&'a str>,
        contract_syntax::Span,
    );
    fn collect_listed<'a>(steps: &'a [Step], out: &mut Vec<ListedStep<'a>>) {
        for step in steps {
            match step {
                Step::TapListed {
                    state,
                    kind,
                    choice,
                    span,
                    ..
                } => out.push((state.as_str(), kind.as_deref(), choice.as_deref(), *span)),
                Step::Perf { steps, .. } => collect_listed(steps, out),
                _ => {}
            }
        }
    }
    let mut ticket_steps = Vec::new();
    let mut source_faults = Vec::new();
    let mut sent_steps = Vec::new();
    let mut listed_steps = Vec::new();
    collect_source_faults(&file.launch, &mut source_faults);
    for test in &file.tests {
        collect_tickets(&test.steps, &mut ticket_steps);
        collect_source_faults(&test.steps, &mut source_faults);
        collect_sent(&test.steps, &mut sent_steps);
        collect_listed(&test.steps, &mut listed_steps);
    }
    if steps.is_empty()
        && ticket_steps.is_empty()
        && source_faults.is_empty()
        && sent_steps.is_empty()
        && listed_steps.is_empty()
    {
        return Ok(());
    }
    let built;
    let plan = match compiled {
        Some(plan) => plan,
        None => {
            built = crate::compile_web_js(path, None, None, false).0?.0;
            &built
        }
    };
    let root = path.parent().unwrap_or_else(|| Path::new("."));
    let mut errors = Vec::new();
    let mut declarations = std::collections::BTreeMap::new();
    for (key, value, span, hosts) in steps {
        if let Err(why) =
            test_substitute(plan, root, key, value.as_deref(), hosts, &mut declarations)
        {
            errors.push(crate::modules::error(
                "test-extension-substitute",
                format!("prefer extension: {why}"),
                span,
            ));
        }
    }
    check_launch_arrivals(plan, file, &mut errors);
    check_test_tickets(plan, &ticket_steps, &mut errors);
    check_test_source_faults(plan, &source_faults, &mut errors);
    check_test_sent(plan, &sent_steps, &mut errors);
    check_and_resolve_listed(plan, &listed_steps, tests, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Refuse `fail source` / `pass source` targeting unknown or runner-owned sources.
fn check_test_source_faults(
    plan: &exact_plan::Plan,
    steps: &[(&'static str, &str, contract_syntax::Span)],
    errors: &mut Vec<CompileError>,
) {
    if steps.is_empty() {
        return;
    }
    let mut known: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for s in &plan.sources {
        let name = plan.str(s.name);
        if !exact_plan::runner_owned_source(name) && !exact_plan::is_geometry_source(name) {
            known.insert(name);
        }
    }
    for r in &plan.resources {
        let name = plan.str(r.source);
        if !exact_plan::runner_owned_source(name) && !exact_plan::is_geometry_source(name) {
            known.insert(name);
        }
    }
    for &(verb, source, span) in steps {
        if exact_plan::runner_owned_source(source) || exact_plan::is_geometry_source(source) {
            let kind = if exact_plan::is_geometry_source(source) {
                "a geometry fact"
            } else {
                "a runner-owned source"
            };
            errors.push(crate::modules::error(
                "test-source-fault",
                format!(
                    "`{verb} {source}`: `{source}` is {kind} and cannot be failed; use `prefer` to control host facts"
                ),
                span,
            ));
        } else if !known.contains(source) {
            let available = if known.is_empty() {
                String::from(" (this app declares no external sources)")
            } else {
                format!(
                    "; declared sources: {}",
                    known.iter().copied().collect::<Vec<_>>().join(", ")
                )
            };
            errors.push(crate::modules::error(
                "test-source-fault",
                format!("`{verb} {source}`: unknown source `{source}`{available}"),
                span,
            ));
        }
    }
}

/// Refuse `expect sent` targeting an answerless module send or an unknown source,
/// hinting when the test named a mutation or forgot the `.0` argument index.
fn check_test_sent(
    plan: &exact_plan::Plan,
    steps: &[(&str, contract_syntax::Span)],
    errors: &mut Vec<CompileError>,
) {
    if steps.is_empty() {
        return;
    }
    let known: std::collections::BTreeSet<&str> = plan
        .sources
        .iter()
        .map(|s| plan.str(s.name))
        .chain(plan.resources.iter().map(|r| plan.str(r.source)))
        .collect();
    let mutations: std::collections::BTreeSet<&str> =
        plan.mutations.iter().map(|m| plan.str(m.name)).collect();
    let available = if known.is_empty() {
        String::from(" (this app declares no sources)")
    } else {
        format!(
            "; declared sources: {}",
            known.iter().copied().collect::<Vec<_>>().join(", ")
        )
    };
    for &(source, span) in steps {
        if plan.module_named(source).is_some_and(|row| {
            row.send
                && serde_json::from_str::<serde_json::Value>(plan.str(row.substitute))
                    .is_ok_and(|sub| sub["effect"] == true)
        }) {
            debug_assert!(known.contains(source));
            errors.push(crate::modules::error(
                "test-sent-source",
                format!(
                    "`expect sent {source}`: `{source}` answers nothing: action-statement and data-code calls leave no `state.sent` entry, and `expect sent` reads only what `send m = <source>(…)` sends; check the app's state with `expect state`"
                ),
                span,
            ));
            continue;
        }
        if known.contains(source) {
            continue;
        }
        let message = if let Some((head, rest)) =
            source.split_once('.').filter(|(h, _)| known.contains(h))
        {
            format!(
                "`expect sent {source}`: unknown source `{source}`; did you mean `expect sent {head}.0.{rest}`? Sent arguments are a list indexed from `.0`"
            )
        } else if mutations.contains(source) {
            format!(
                "`expect sent {source}`: `{source}` is a mutation name, not a source name; `expect sent` names the source sent to{available}"
            )
        } else {
            format!("`expect sent {source}`: unknown source `{source}`{available}")
        };
        errors.push(crate::modules::error("test-sent-source", message, span));
    }
}

/// Validate `tap listed <state> "<key>" [kind <kind>] [<choice>]` against the
/// package `substitute.list` declarations linked into `plan`, and fill in each
/// step's resolved `key_field` from `list.key` (#2454).
fn check_and_resolve_listed(
    plan: &exact_plan::Plan,
    steps: &[(&str, Option<&str>, Option<&str>, contract_syntax::Span)],
    tests: &mut [TestDecl],
    errors: &mut Vec<CompileError>,
) {
    use serde_json::Value;
    use std::collections::{BTreeMap, BTreeSet};
    if steps.is_empty() {
        return;
    }
    struct ListDecl {
        key: Option<String>,
        kind: Option<String>,
        has_plain: bool,
        actions_open: bool,
        choices: BTreeSet<String>,
    }
    let mut by_state: BTreeMap<String, Vec<ListDecl>> = BTreeMap::new();
    for row in &plan.modules {
        let sub: Value = serde_json::from_str(plan.str(row.substitute)).unwrap_or_default();
        let Some(list) = sub.get("list").and_then(Value::as_object) else {
            continue;
        };
        let Some(state) = list.get("state").and_then(Value::as_str) else {
            continue;
        };
        let Some(tap) = list.get("tap").and_then(Value::as_object) else {
            continue;
        };
        let mut choices = BTreeSet::new();
        if let Some(map) = tap.get("choices").and_then(Value::as_object) {
            for name in map.keys() {
                choices.insert(name.clone());
            }
        }
        if tap.get("releaseEvent").and_then(Value::as_str).is_some() {
            choices.insert("down".into());
            choices.insert("up".into());
        }
        by_state
            .entry(state.to_owned())
            .or_default()
            .push(ListDecl {
                key: list.get("key").and_then(Value::as_str).map(str::to_owned),
                kind: list.get("kind").and_then(Value::as_str).map(str::to_owned),
                has_plain: tap.contains_key("event"),
                actions_open: tap.get("actions").and_then(Value::as_str).is_some(),
                choices,
            });
    }
    let available = if by_state.is_empty() {
        String::from(" (this app links no tappable listed package state)")
    } else {
        format!(
            "; declared lists: {}",
            by_state.keys().cloned().collect::<Vec<_>>().join(", ")
        )
    };
    for &(state, kind, choice, span) in steps {
        let Some(decls) = by_state.get(state) else {
            errors.push(crate::modules::error(
                "test-listed-target",
                format!("`tap listed {state}`: unknown listed state `{state}`{available}"),
                span,
            ));
            continue;
        };
        let matched: Vec<&ListDecl> = match kind {
            Some(k) => decls
                .iter()
                .filter(|d| d.kind.as_deref() == Some(k))
                .collect(),
            None => decls.iter().collect(),
        };
        if matched.is_empty() {
            let kinds: Vec<&str> = decls
                .iter()
                .filter_map(|d| d.kind.as_deref())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let msg = if kinds.is_empty() {
                format!(
                    "`tap listed {state}`: `{state}` declares no `kind`; omit `kind {}`",
                    kind.unwrap_or("")
                )
            } else {
                format!(
                    "`tap listed {state}`: unknown kind `{}`; declared kinds: {}",
                    kind.unwrap_or(""),
                    kinds.join(", ")
                )
            };
            errors.push(crate::modules::error("test-listed-target", msg, span));
            continue;
        }
        match choice {
            None => {
                if !matched.iter().any(|d| d.has_plain) {
                    let allowed: Vec<&str> = matched
                        .iter()
                        .flat_map(|d| d.choices.iter().map(String::as_str))
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    errors.push(crate::modules::error(
                        "test-listed-target",
                        format!(
                            "`tap listed {state}` requires a choice: {}",
                            allowed.join(", ")
                        ),
                        span,
                    ));
                }
            }
            Some(c) => {
                let ok = matched
                    .iter()
                    .any(|d| d.actions_open || d.choices.contains(c));
                if !ok {
                    let allowed: Vec<&str> = matched
                        .iter()
                        .flat_map(|d| d.choices.iter().map(String::as_str))
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    let msg = if allowed.is_empty() {
                        format!(
                            "`tap listed {state}` takes no choice (`{c}` is not accepted); omit the choice"
                        )
                    } else {
                        format!(
                            "`tap listed {state}`: unknown choice `{c}`; allowed choices: {}",
                            allowed.join(", ")
                        )
                    };
                    errors.push(crate::modules::error("test-listed-target", msg, span));
                }
            }
        }
    }
    fn fill(steps: &mut [Step], by_state: &BTreeMap<String, Vec<ListDecl>>) {
        for step in steps {
            match step {
                Step::TapListed {
                    state,
                    kind,
                    key_field,
                    ..
                } => {
                    if let Some(decls) = by_state.get(state) {
                        let keys: BTreeSet<&str> = decls
                            .iter()
                            .filter(|d| kind.is_none() || d.kind.as_deref() == kind.as_deref())
                            .filter_map(|d| d.key.as_deref())
                            .collect();
                        if keys.len() == 1 {
                            *key_field = Some((*keys.iter().next().unwrap()).to_owned());
                        }
                    }
                }
                Step::Perf { steps, .. } => fill(steps, by_state),
                _ => {}
            }
        }
    }
    for test in tests {
        fill(&mut test.steps, &by_state);
    }
}

/// Check authored held-ticket answers against package `choose` declarations linked into `plan`.
/// Targets not declared as a package `choose` ticket (built-in host capabilities or picker ids)
/// pass unchecked here and are matched at runtime by the driver.
fn check_test_tickets(
    plan: &exact_plan::Plan,
    ticket_steps: &[(&str, &TicketAnswer, contract_syntax::Span)],
    errors: &mut Vec<CompileError>,
) {
    use serde_json::Value;
    use std::collections::{BTreeMap, BTreeSet};
    if ticket_steps.is_empty() {
        return;
    }
    let mut declared: BTreeMap<String, (BTreeSet<String>, bool)> = BTreeMap::new();
    for row in &plan.modules {
        let sub: Value = serde_json::from_str(plan.str(row.substitute)).unwrap_or_default();
        let Some(choose) = sub.get("choose").and_then(Value::as_object) else {
            continue;
        };
        let Some(ticket) = choose.get("ticket").and_then(Value::as_str) else {
            continue;
        };
        let entry = declared.entry(ticket.to_owned()).or_default();
        if let Some(choices) = choose.get("choices").and_then(Value::as_array) {
            for c in choices.iter().filter_map(Value::as_str) {
                entry.0.insert(c.to_owned());
            }
        }
        if choose.get("typed").and_then(Value::as_bool).unwrap_or(true) {
            entry.1 = true;
        }
    }
    const BUILTIN_HOST_TICKETS: &[&str] = &[
        "share",
        "showFile",
        "auth",
        "presence",
        "pick",
        "open-file",
        "open-directory",
        "save-file",
        "export",
    ];
    for &(target, answer, span) in ticket_steps {
        if BUILTIN_HOST_TICKETS.contains(&target) {
            continue;
        }
        let Some((choices, typed_allowed)) = declared.get(target) else {
            continue;
        };
        let allowed = || {
            let mut list: Vec<&str> = choices.iter().map(String::as_str).collect();
            if !choices.contains("cancel") {
                list.push("cancel");
            }
            list.join(", ")
        };
        match answer {
            TicketAnswer::Choice(choice) => {
                if choice != "cancel" && !choices.contains(choice.as_str()) {
                    errors.push(crate::modules::error(
                        "test-ticket-choice",
                        format!(
                            "tap \"@{target}\" {choice}: unknown choice for `@{target}`; expected one of: {}",
                            allowed()
                        ),
                        span,
                    ));
                }
            }
            TicketAnswer::Text(_) => {
                if !typed_allowed {
                    errors.push(crate::modules::error(
                        "test-ticket-choice",
                        format!(
                            "type \"@{target}\": `@{target}` takes a choice, not typed text; use `tap \"@{target}\" <choice>` ({})",
                            allowed()
                        ),
                        span,
                    ));
                }
            }
        }
    }
}

// Leading values reach the package together, including a tag list written after its field.
fn check_launch_arrivals(
    plan: &exact_plan::Plan,
    file: &contract_syntax::File,
    errors: &mut Vec<CompileError>,
) {
    use serde_json::Value;
    use std::collections::BTreeMap;
    let mut arrivals = BTreeMap::new();
    for row in &plan.modules {
        let extension = plan.str(row.extension);
        if !arrivals.contains_key(extension) {
            let sub: Value = serde_json::from_str(plan.str(row.substitute)).unwrap_or_default();
            if sub["arrival"].is_object() {
                arrivals.insert(extension, sub["arrival"].clone());
            }
        }
    }
    if arrivals.is_empty() {
        return;
    }
    for test in &file.tests {
        let mut initial = BTreeMap::new();
        for step in file.launch.iter().chain(
            test.steps
                .iter()
                .take_while(|s| contract_syntax::is_launch(s)),
        ) {
            if let Step::PreferExtension { key, value, span } = step {
                match value
                    .as_deref()
                    .and_then(|v| serde_json::from_str::<Value>(v).ok())
                {
                    Some(v) => {
                        initial.insert(key.as_str(), (v, *span));
                    }
                    None => {
                        initial.remove(key.as_str());
                    }
                }
            }
        }
        for (extension, arrival) in &arrivals {
            let Some(field) = arrival["field"].as_str() else {
                continue;
            };
            let Some((v, span)) = initial.get(format!("{extension}.{field}").as_str()) else {
                continue;
            };
            if let Some(why) =
                exact_runner::runner::check_arrival_field(extension, field, arrival, v, |k| {
                    initial.get(k).map(|(v, _)| v)
                })
            {
                errors.push(crate::modules::error(
                    "test-extension-substitute",
                    format!("test `{}`: {why}", test.name),
                    *span,
                ));
            }
        }
    }
}

fn test_substitute(
    plan: &exact_plan::Plan,
    root: &Path,
    key: &str,
    value: Option<&str>,
    hosts: &[String],
    declarations: &mut std::collections::BTreeMap<String, serde_json::Value>,
) -> Result<(), String> {
    let (extension, name) = key.split_once('.').unwrap();
    let value = value
        .map(serde_json::from_str)
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut package_words = None;
    for row in plan
        .modules
        .iter()
        .filter(|row| plan.str(row.extension) == extension)
    {
        let sub: serde_json::Value =
            serde_json::from_str(plan.str(row.substitute)).unwrap_or_default();
        let (word, owner) = name
            .split_once('#')
            .map_or((name, None), |(w, o)| (w, Some(o)));
        if word == plan.str(row.declared) && owner == sub["owner"].as_str() {
            let mut failures = std::collections::BTreeMap::<String, Vec<&str>>::new();
            for target in contract_syntax::parser::TEST_HOSTS {
                if !hosts.is_empty() && !hosts.iter().any(|h| h == target) {
                    continue;
                }
                if let Err(why) = exact_runner::runner::check_source_substitute(
                    plan,
                    row,
                    key,
                    &sub,
                    value.as_ref(),
                    target,
                    |_| None,
                ) {
                    failures.entry(why).or_default().push(target);
                }
            }
            if !failures.is_empty() {
                return Err(failures
                    .into_iter()
                    .map(|(why, targets)| format!("{why} (on {})", targets.join(", ")))
                    .collect::<Vec<_>>()
                    .join("; "));
            }
            return Ok(());
        }
        package_words.get_or_insert_with(|| (plan.str(row.package), sub["agent"].clone()));
    }
    let package_words = package_words.or_else(|| {
        let view = plan
            .views
            .iter()
            .find(|v| plan.str(v.extension) == extension)?;
        Some((
            plan.str(view.package),
            serde_json::from_str(plan.str(view.agent)).unwrap_or_default(),
        ))
    });
    let (package, words) =
        package_words.ok_or_else(|| format!("unknown package `{extension}` in this app"))?;
    let ty = words[name]
        .as_str()
        .ok_or_else(|| format!("unknown substitute `{name}` in package `{package}`"))?;
    let Some(value) = value else { return Ok(()) };
    let shapes = match declarations.entry(package.to_owned()) {
        std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
        std::collections::btree_map::Entry::Vacant(entry) => {
            entry.insert(crate::declaration::agent_shapes(root, package)?)
        }
    };
    if crate::declaration::agent_value_fits(ty, &value, shapes)? {
        Ok(())
    } else {
        Err(format!("`{key}` expects {ty}"))
    }
}

/// Resolve stored fixtures to the app's scopes and check state comparisons against its types.
pub fn resolve_test_states_path(
    path: &Path,
    tests: &mut [TestDecl],
) -> Result<(), Vec<CompileError>> {
    use contract_syntax::{StateComparison as C, StateOperand};
    use contract_types::{Ty, TypeError};
    fn relations<'a>(steps: &'a [Step], out: &mut Vec<&'a Step>) {
        for step in steps {
            match step {
                Step::ExpectState {
                    value: StateOperand::State(_),
                    ..
                }
                | Step::ExpectSent {
                    value: StateOperand::State(_),
                    ..
                } => out.push(step),
                Step::Perf { steps, .. } => relations(steps, out),
                Step::Drag { during, path, .. } => {
                    for op in during.iter().chain(path.iter().flat_map(|leg| &leg.during)) {
                        if let contract_syntax::DuringOp::Expect(step) = op {
                            relations(std::slice::from_ref(step.as_ref()), out);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut steps = Vec::new();
    let mut stored = Vec::new();
    for step in tests.iter_mut().flat_map(|test| &mut test.steps) {
        match step {
            Step::Stored { name, window, .. } => stored.push((name, window)),
            step => relations(std::slice::from_ref(step), &mut steps),
        }
    }
    if steps.is_empty() && (stored.is_empty() || !path.is_file()) {
        return Ok(());
    }
    let (file, expanded) = property_program(path)?;
    for (name, window) in stored {
        *window = expanded
            .root
            .persistence(name)
            .is_some_and(|state| state.window);
    }
    if steps.is_empty() {
        return Ok(());
    }
    let checked = contract_types::check_all(
        &file,
        false,
        contract_lower::tags::style,
        crate::strings_tables(path.parent().unwrap_or_else(|| Path::new("."))).map_err(
            |message| {
                vec![CompileError::from(TypeError {
                    id: "type-test-state",
                    message,
                    span: contract_syntax::Span::point(1, 1),
                })]
            },
        )?,
    )
    .map_err(|errors| {
        errors
            .into_iter()
            .map(CompileError::from)
            .collect::<Vec<_>>()
    })?;
    let root = &checked.expanded.root;
    let scope = checked
        .types
        .component_scope(root, &checked.types.components[0]);
    let path_type = |path: &str, span| -> Result<Ty, TypeError> {
        let bad = || TypeError {
            id: "type-test-state",
            message: format!("`state {path}` is not a state path in the app"),
            span,
        };
        let mut parts = path.split('.');
        let name = parts.next().unwrap();
        if !root.states.iter().any(|s| s.name == name)
            && !root.derives.iter().any(|d| d.name == name)
            && !root.resources.iter().any(|r| r.name == name)
            && !root.mutations.iter().any(|m| m.name == name)
        {
            return Err(bad());
        }
        let mut ty = scope.lookup(name).ok_or_else(bad)?.1.clone();
        for part in parts {
            while let Ty::Option(inner) = ty {
                ty = *inner;
            }
            ty = match &ty {
                Ty::List(inner) if part.parse::<u32>().is_ok() => *inner.clone(),
                Ty::List(_) if part == "length" => Ty::Number,
                Ty::Record(name) => checked
                    .types
                    .shapes
                    .field(name, part)
                    .ok_or_else(bad)?
                    .1
                    .clone(),
                _ => return Err(bad()),
            };
        }
        Ok(ty)
    };
    let mut errors = Vec::new();
    for step in steps {
        let check = || match step {
            Step::ExpectState {
                name,
                comparison,
                value: StateOperand::State(other),
                span,
            } => {
                debug_assert!(!name.starts_with('.'));
                let left = path_type(name, *span)?;
                let right = path_type(other, *span)?;
                let valid = match comparison {
                    C::Equal | C::NotEqual => left.unify(&right).is_some(),
                    C::AtLeast | C::AtMost => left == Ty::Number && right == Ty::Number,
                    C::In => matches!(&right, Ty::List(inner) if left.unify(inner).is_some()),
                };
                if valid {
                    return Ok(());
                }
                let operator = match comparison {
                    C::Equal => "==",
                    C::NotEqual => "!=",
                    C::AtLeast => ">=",
                    C::AtMost => "<=",
                    C::In => "in",
                };
                Err(TypeError {
                    id: "type-test-state",
                    message: format!(
                        "cannot compare `state {name}` ({left}) {operator} `state {other}` ({right})"
                    ),
                    span: *span,
                })
            }
            Step::ExpectSent {
                source,
                times,
                comparison,
                value: StateOperand::State(other),
                span,
                ..
            } => {
                let right = path_type(other, *span)?;
                if !*times {
                    return Ok(());
                }
                let valid = match comparison {
                    C::Equal | C::NotEqual | C::AtLeast | C::AtMost => right == Ty::Number,
                    C::In => matches!(&right, Ty::List(inner) if **inner == Ty::Number),
                };
                if valid {
                    return Ok(());
                }
                let operator = match comparison {
                    C::Equal => "==",
                    C::NotEqual => "!=",
                    C::AtLeast => ">=",
                    C::AtMost => "<=",
                    C::In => "in",
                };
                Err(TypeError {
                    id: "type-test-state",
                    message: format!(
                        "cannot compare `sent {source} times` (number) {operator} `state {other}` ({right})"
                    ),
                    span: *span,
                })
            }
            _ => unreachable!(),
        };
        if let Err(error) = check() {
            errors.push(error.into());
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Check observed suggestions against every write and caller before printing them.
pub fn check_suggestions_path(
    path: &Path,
    properties: &[PropertyDecl],
) -> Result<Vec<contract_analyze::SuggestionCheck>, Vec<CompileError>> {
    let (file, expanded) = property_program(path)?;
    check_suggestions(&file, &expanded, properties)
}

/// Check observed suggestions against a loaded program before printing them.
pub fn check_suggestions(
    file: &contract_syntax::File,
    expanded: &contract_syntax::Expanded,
    properties: &[PropertyDecl],
) -> Result<Vec<contract_analyze::SuggestionCheck>, Vec<CompileError>> {
    let mut resolved = properties.to_vec();
    let errors = contract_analyze::resolve_actions(expanded, &mut resolved);
    if !errors.is_empty() {
        return Err(errors.into_iter().map(CompileError::from).collect());
    }
    Ok(contract_analyze::check_suggestions(
        expanded, file, &resolved,
    ))
}

/// Load the app and expand its components for property checks.
pub fn property_program(
    path: &Path,
) -> Result<(contract_syntax::File, contract_syntax::Expanded), Vec<CompileError>> {
    // A relative path makes the `use` containment check compare a canonical
    // sibling against a relative root and refuse it as leaving the app directory
    // (`docs/agent-pitfalls.md`); the device runner passes the test file as typed.
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = canonical.as_path();
    let src = crate::read_source(path)?;
    let root = path.parent().unwrap_or_else(|| Path::new("."));
    let (file, sources) = crate::sources::load(path, &src, root)?;
    let expanded = contract_syntax::expand(&file).map_err(|e| sources.resolve(e.into()))?;
    Ok((file, expanded))
}

/// The `test` blocks of a file (LLP 1017 P7) — normally `app.test.contract`
/// beside the app, holding nothing else. Parsed, never compiled: a test is a
/// script for the agent driver (`scripts/agent.mjs --test`), and its steps
/// are the eight operations plus `expect` lines that read their replies.
/// The file's top-level launch lines lead each test's steps, unless the test
/// names the same fact itself (habits F7, calendar F13).
pub fn tests(src: &str) -> Result<Vec<TestDecl>, CompileError> {
    let file = contract_syntax::parse(src)?;
    Ok(tests_with_defaults(file.tests, &file.launch))
}

/// Apply a file's launch defaults after checking the steps as written.
pub fn tests_with_defaults(tests: Vec<TestDecl>, launch: &[Step]) -> Vec<TestDecl> {
    tests
        .into_iter()
        .map(|mut test| {
            // By fact, among the test's own leading launch lines: a `fail
            // fetch` line by its prefix (LLP 1103 D3); a later one is a step.
            let inherited = contract_syntax::inherited_launch(launch, &test.steps)
                .cloned()
                .collect::<Vec<_>>();
            test.steps = inherited.into_iter().chain(test.steps).collect();
            test
        })
        .collect()
}
