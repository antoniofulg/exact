//! Computed `after` timer delay plan validation (LLP 1092 D8, D9).

use exact_plan::asm::Asm;
use exact_plan::builder::PlanBuilder;
use exact_plan::{Plan, PlanError, TimersRow, Value};

#[test]
fn computed_delay_row_validates_only_for_gated_or_keyed_one_shot_zero_interval() {
    let mut b = PlanBuilder::new(0, 0);
    let body = b.code(Asm::new());
    let action = b.action("tick", &[], &[], body);
    let delay = b.constant(&Value::Number(250.0));
    let id = b.computed_after(action, delay);
    let gate = b.constant(&Value::Bool(true));
    b.set_timer_gate(id, Some(gate), None);
    let plan = b.finish().unwrap();

    // Round-trip through encode/decode succeeds for a gated one-shot computed delay.
    let decoded = Plan::decode(&plan.encode()).unwrap();
    assert!(decoded.timers[0].computed_delay);
    assert_eq!(decoded.timers[0].interval_ms, 0);
    assert!(decoded.validate().is_ok());

    // Keyed-only one-shot computed delay is valid too.
    let mut keyed = plan.clone();
    keyed.timers[0].gated = false;
    keyed.timers[0].keyed = true;
    assert!(keyed.validate().is_ok());

    for (label, mutate) in [
        (
            "repeating",
            Box::new(|r: &mut TimersRow| r.once = false) as Box<dyn Fn(&mut TimersRow)>,
        ),
        (
            "mount",
            Box::new(|r| {
                r.gated = false;
                r.keyed = false;
            }),
        ),
        (
            "frame",
            Box::new(|r| {
                r.frame = true;
            }),
        ),
        (
            "change",
            Box::new(|r| {
                r.change = true;
                r.keyed = true;
            }),
        ),
        (
            "nonzero-interval",
            Box::new(|r| {
                r.interval_ms = 50;
            }),
        ),
    ] {
        let mut bad = plan.clone();
        mutate(&mut bad.timers[0]);
        assert_eq!(
            bad.validate(),
            Err(PlanError::TimerDelay { timer: 0 }),
            "{label}"
        );
    }
}
