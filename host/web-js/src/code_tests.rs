//! Tests that both exhaustive opcode matches in `code.rs` refuse `CallFn`
//! (LLP 1005 §1; expo/exact#1110 landing 2a).

use super::{function, Scope, TernaryScan, Uses};
use exact_plan::asm::Asm;
use exact_plan::builder::PlanBuilder;
use exact_plan::TypeKind;
use exact_runner::vm::instructions;

#[test]
fn translator_and_ternary_scan_both_refuse_call_fn() {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let num = b.primitive(TypeKind::Number);
    let mut leaf = Asm::new();
    leaf.number(1.0);
    let f0 = b.fn_row(0, true, &leaf.finish());

    let mut direct = Asm::new();
    direct.call_fn(f0, 0);
    let direct_code = b.code(direct);
    b.derive("direct", num, direct_code);

    let mut branch_call = Asm::new();
    let else_lbl = branch_call.label();
    let end_lbl = branch_call.label();
    branch_call
        .bool(true)
        .jump_if_false(else_lbl)
        .call_fn(f0, 0)
        .jump(end_lbl)
        .place(else_lbl)
        .number(2.0)
        .place(end_lbl);
    let branch_call_code = b.code(branch_call);
    b.derive("branch_call", num, branch_call_code);

    let mut branch_pure = Asm::new();
    let else_lbl = branch_pure.label();
    let end_lbl = branch_pure.label();
    branch_pure
        .bool(true)
        .jump_if_false(else_lbl)
        .number(1.0)
        .jump(end_lbl)
        .place(else_lbl)
        .number(2.0)
        .place(end_lbl);
    let branch_pure_code = b.code(branch_pure);
    b.derive("branch_pure", num, branch_pure_code);

    let plan = b.finish().unwrap();

    // First exhaustive match (`TernaryScan::expr_arm_drops`): refuses CallFn arm, accepts pure neighbour.
    let call_bytes = plan.shared(branch_call_code);
    let call_ins: Vec<_> = instructions(call_bytes).collect::<Result<_, _>>().unwrap();
    let mut scan_call = TernaryScan::new(&plan, &call_ins, 0, call_ins.len(), call_bytes.len());
    assert!(scan_call.ternary_in(1, call_ins.len()).is_none());

    let pure_bytes = plan.shared(branch_pure_code);
    let pure_ins: Vec<_> = instructions(pure_bytes).collect::<Result<_, _>>().unwrap();
    let mut scan_pure = TernaryScan::new(&plan, &pure_ins, 0, pure_ins.len(), pure_bytes.len());
    assert!(scan_pure.ternary_in(1, pure_ins.len()).is_some());

    // Second exhaustive match (`Translator::range`): refuses CallFn directly and inside a branch.
    let scope = Scope::default();
    let mut uses = Uses::default();
    let err = function(&plan, plan.shared(direct_code), &scope, 0, &mut uses).unwrap_err();
    assert!(err.contains("CallFn"), "{err}");

    let err_branch = function(&plan, call_bytes, &scope, 0, &mut uses).unwrap_err();
    assert!(err_branch.contains("CallFn"), "{err_branch}");
}

/// Every roster entry an `Opcode::Call` can name has its `x_` export in
/// rt.js (or a runtime file it re-exports: clock.js, pieces.js, roster.js
/// and router.js; or budget.js, the checked string builders); `at`,
/// `formatDate` and `formatNumber` compiled and then failed
/// the bundle for want of one (an app's diary, 2026-10-04). `map` and
/// `filter` are opcodes with a callback body, never a call.
#[test]
fn every_called_roster_entry_has_a_runtime_export() {
    use exact_plan::Stdlib;
    let rt = [
        include_str!("../rt.js"),
        include_str!("../clock.js"),
        include_str!("../pieces.js"),
        include_str!("../roster.js"),
        include_str!("../router.js"),
        include_str!("../format.js"),
        include_str!("../budget.js"),
    ]
    .concat();
    let exported = |name: &str| {
        rt.match_indices(name).any(|(at, _)| {
            !rt[at + name.len()..]
                .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        })
    };
    let missing: Vec<&str> = Stdlib::ALL
        .iter()
        .map(|f| f.name())
        .filter(|name| !matches!(*name, "map" | "filter"))
        .filter(|name| !exported(&format!("x_{name}")))
        .collect();
    assert!(missing.is_empty(), "rt.js lacks x_ exports for {missing:?}");
}

#[test]
fn a_conditional_with_expression_arms_is_a_conditional_expression() {
    let plan = contract::compile(
        "component App\n  state a = true\n  state b = false\n  state c = true\n  derive pick = a ? (b ? \"ab\" : \"a\") : \"none\"\n  derive chain = a and not b and c\n  derive pair = (a and b) == (b or c)\n  action step\n    if a\n      b = true\n    else\n      c = false\n  view\n    column\n      text pick\n      text `${chain}`\n      text `${pair}`\n      button press=step\n        text \"step\"\n",
    )
    .unwrap();
    let js = crate::emit::emit(&plan, false, false).unwrap().js;
    // Nested ternary and chained `and`/`or` emit `(c?a:b)` with no labelled blocks.
    assert!(js.contains("?(s_1()?\"ab\":\"a\"):\"none\""), "{js}");
    assert!(js.contains("l0=(l0?!s_1():l0);"), "{js}");
    assert!(js.contains("return (l0?s_2():l0);"), "{js}");
    // In `pair`, the second short-circuit binds `l0` again, flushing the first to `s0` first.
    assert!(js.contains("s0=(l0?s_1():l0);l0=s_1();"), "{js}");
    // No `l1` is leaked across chained `and`/`or` once both arms drop `l0`.
    assert!(!js.contains("let l0,l1"), "{js}");
    // Only the action's `if/else` statement uses labelled blocks (`break L`), never the derives.
    let derive_part = js.split("const a_0=").next().unwrap_or(&js);
    assert!(
        !derive_part.contains("break L"),
        "derives kept labelled blocks:\n{derive_part}"
    );
}

#[test]
fn deep_ternary_chains_emit_as_conditionals_and_degrade_cleanly_at_statement_leaves() {
    let chain = (0..50)
        .map(|i| format!("name == \"k{i}\" ? \"v{i}\""))
        .collect::<Vec<_>>()
        .join(" : ");
    let pure = format!("fn pick(name: string): string = {chain} : \"\"\ncomponent App\n  state k = \"k49\"\n  view\n    text pick(k)\n");
    let js = crate::emit::emit(&contract::compile(&pure).unwrap(), false, false)
        .unwrap()
        .js;
    assert!(js.contains("((l0===\"k49\")?\"v49\":\"\")"), "{js}");
    assert!(!js.contains("break L"), "{js}");

    let impure = format!("fn pick(name: string, xs: string[]): string = {chain} : xs.join(\",\")\ncomponent App\n  state k = \"k49\"\n  state xs = [\"a\", \"b\"]\n  view\n    text pick(k, xs)\n");
    let js = crate::emit::emit(&contract::compile(&impure).unwrap(), false, false)
        .unwrap()
        .js;
    assert!(js.contains("x_join"), "{js}");
}
