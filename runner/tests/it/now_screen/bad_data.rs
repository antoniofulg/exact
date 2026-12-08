//! Bad data is not a reason to restart; what still poisons, and what a
//! poisoned runner leaks (nothing).
use super::*;

/// A repeated key is the data's error, not a reason to restart.
struct Duplicates;

impl DataSource for Duplicates {
    fn query(&mut self, source: &str, _args: &[Value]) -> Result<Value, DataError> {
        match source {
            "stations" => Ok(Value::list(vec![])),
            "departures" => Ok(Value::list(vec![
                departure("same", 1.0, 1.0),
                departure("same", 2.0, 2.0),
            ])),
            other => Err(DataError::UnknownSource(other.into())),
        }
    }
}

/// `label` answers `some` until `poke` has run, then `none`, which a
/// `when`'s subject unwraps: a trap in a region's subject, key or row
/// initializer still poisons (LLP 1017.003 D3).
pub(super) struct Fragile;

impl DataSource for Fragile {
    fn query(&mut self, _: &str, args: &[Value]) -> Result<Value, DataError> {
        Ok(match args[0].as_number() {
            Some(0.0) => Value::some(Value::str("ok")),
            _ => Value::NONE,
        })
    }
}

pub(super) fn fragile() -> Runner<Fragile> {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let label = b.option(string);
    let zero = b.constant(&Value::Number(0.));
    let pokes = b.slot("pokes", number, zero);
    let ticks = b.slot("ticks", number, zero);
    let mut arg = Asm::new();
    arg.load_slot(pokes);
    let arg = b.code(arg);
    let resource = b.resource("label", "label", &[arg], label, None);
    let ok = b.str("ok");
    let mut cond = Asm::new();
    cond.load_resource(resource)
        .op(Opcode::Unwrap, &[])
        .str(ok)
        .simple(Opcode::Eq);
    let cond = b.code(cond);
    let unit = b.constant(&Value::Unit);
    let root = b.node(NodeType::View as u8, None, None, 0, &[], &[], None);
    b.region(RegionKind::When, Some(root), None, 0, cond, unit, 2);
    let scheme = b.str("setScheme");
    let dark = b.str("dark");
    for (name, slot) in [("poke", pokes), ("tick", ticks)] {
        let mut body = Asm::new();
        body.str(dark)
            .command(scheme, 1)
            .load_slot(slot)
            .number(1.)
            .op(Opcode::Add, &[])
            .store_slot(slot)
            .op(Opcode::Unit, &[]);
        let body = b.code(body);
        let action = b.action(name, &[], &[slot], body);
        if name == "tick" {
            b.timer(1000, action, false);
        }
    }
    Runner::boot(
        b.finish().unwrap(),
        Fragile,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap()
}

#[test]
fn repeated_keys_render_in_order_and_a_poisoned_runner_leaks_no_commands() {
    let (plan, _) = now_screen();
    let r = Runner::boot(
        plan,
        Duplicates,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    assert!(!r.is_poisoned());
    assert!(
        r.journal()
            .any(|l| l.contains("repeats; this row is d1:s:same")),
        "{:?}",
        r.journal().collect::<Vec<_>>()
    );
    // A runner poisoned after commit leaks no commands, even ones queued earlier.
    let mut r = fragile();
    r.act("tick", vec![]).unwrap();
    assert!(matches!(
        r.act("poke", vec![]),
        Err(RunnerError::Instance(
            exact_runner::instance::InstanceError::Evaluation {
                trap: Trap::UnwrapNone { .. },
                ..
            }
        ))
    ));
    assert!(r.is_poisoned());
    assert!(r.take_commands().is_empty(), "no command survives a poison");
    assert!(matches!(r.act("tick", vec![]), Err(RunnerError::Poisoned)));
}

/// Data a row's grammar refuses is CSS's invalid value at computed-value
/// time: the row is unset, a journal line says so, and the runner goes on.
#[test]
fn an_invalid_value_from_data_unsets_its_row_and_is_journaled() {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let string = b.primitive(TypeKind::String);
    let number = b.primitive(TypeKind::Number);
    let color = b.constant(&Value::str("#112233"));
    let color = b.slot("color", string, color);
    let one = b.constant(&Value::Number(1.));
    let position = b.slot("position", number, one);
    let read = |b: &mut PlanBuilder, slot| {
        let mut a = Asm::new();
        a.load_slot(slot);
        b.code(a)
    };
    let (background, set_in) = (read(&mut b, color), read(&mut b, position));
    b.node(
        NodeType::View as u8,
        None,
        None,
        0,
        &[
            BindingsRow {
                kind: BindingKind::Style,
                id: StyleId::BackgroundColor as u16,
                expr: background,
                written: true,
            },
            BindingsRow {
                kind: BindingKind::Prop,
                id: PropId::AccessibilityPosInSet as u16,
                expr: set_in,
                written: true,
            },
        ],
        &[],
        None,
    );
    for (name, slot, ty) in [("paint", color, string), ("place", position, number)] {
        let mut body = Asm::new();
        body.load_param(0).store_slot(slot).op(Opcode::Unit, &[]);
        let body = b.code(body);
        b.action(name, &[("value", ty)], &[slot], body);
    }
    let mut r = Runner::boot(
        b.finish().unwrap(),
        Schedule::default(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let view = r.roots()[0];
    let has_background = |r: &Runner<Schedule>| {
        let mut row = exact_kernel::StyleMask::default();
        row.set(StyleId::BackgroundColor);
        r.kernel().node(view).unwrap().style.mask.intersects(row)
    };
    let position = |r: &Runner<Schedule>| {
        r.kernel()
            .node(view)
            .unwrap()
            .props
            .get(PropId::AccessibilityPosInSet)
            .cloned()
    };
    assert!(has_background(&r));
    r.act("paint", vec![Value::str("not a colour")]).unwrap();
    assert!(!r.is_poisoned());
    assert!(!has_background(&r), "unset, as CSS does an invalid value");
    assert!(r
        .journal()
        .any(|l| l.contains("invalid background-color value \"not a colour\"; unset")));
    assert!(
        r.kernel()
            .node(view)
            .unwrap()
            .style
            .written
            .has(StyleId::BackgroundColor),
        "an invalid authored value keeps its declaration's unset intent"
    );
    r.act("paint", vec![Value::str("#445566")]).unwrap();
    assert!(has_background(&r));
    assert_eq!(position(&r), Some(exact_kernel::PropValue::Int(1)));
    for invalid in [1.5, 0.] {
        r.act("place", vec![Value::Number(invalid)]).unwrap();
        assert_eq!(position(&r), None);
    }
    assert!(r
        .journal()
        .any(|l| l.contains("invalid accessibilityPosInSet value 0; unset")));
    r.act("place", vec![Value::Number(3.)]).unwrap();
    assert_eq!(position(&r), Some(exact_kernel::PropValue::Int(3)));
}

#[test]
fn out_of_range_rowcount_and_rowindex_unset_and_recover() {
    let mut r = Runner::boot(
        contract::compile(
            r#"component App
  state count = 100
  state idx = 40
  action setCount(v: number)
    count = v
  action setIdx(v: number)
    idx = v
  view
    table aria-rowcount=count testId="t"
      tr aria-rowindex=idx testId="r"
        td
          text "A"
"#,
        )
        .unwrap(),
        Schedule::default(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let prop = |r: &Runner<Schedule>, test_id: &str, p: PropId| {
        let key = r.kernel().find_first_by_test_id(test_id).unwrap();
        let id = r.kernel().node_by_key(key).unwrap().id;
        r.kernel().node(id).unwrap().props.get(p).cloned()
    };
    assert_eq!(
        prop(&r, "t", PropId::AccessibilityRowCount),
        Some(exact_kernel::PropValue::Int(100))
    );
    assert_eq!(
        prop(&r, "r", PropId::AccessibilityRowIndex),
        Some(exact_kernel::PropValue::Int(40))
    );
    for bad in [-1., 1.5] {
        r.act("setCount", vec![Value::Number(bad)]).unwrap();
        assert_eq!(prop(&r, "t", PropId::AccessibilityRowCount), None);
    }
    assert!(r
        .journal()
        .any(|l| l.contains("invalid accessibilityRowCount value -1; unset")));
    r.act("setCount", vec![Value::Number(0.)]).unwrap();
    assert_eq!(
        prop(&r, "t", PropId::AccessibilityRowCount),
        Some(exact_kernel::PropValue::Int(0))
    );
    for bad in [0., -3., 2.5] {
        r.act("setIdx", vec![Value::Number(bad)]).unwrap();
        assert_eq!(prop(&r, "r", PropId::AccessibilityRowIndex), None);
    }
    assert!(r
        .journal()
        .any(|l| l.contains("invalid accessibilityRowIndex value 0; unset")));
    r.act("setIdx", vec![Value::Number(7.)]).unwrap();
    assert_eq!(
        prop(&r, "r", PropId::AccessibilityRowIndex),
        Some(exact_kernel::PropValue::Int(7))
    );
}

/// A prop or style binding that traps is invalid at computed-value time, as
/// a refused value is: its row is unset, one journal line names its site and
/// the trap, and the runner goes on (LLP 1017.003 D3). Here a text and a
/// style binding pass the list-step bound once `n` grows. One that goes on
/// trapping is journaled once, until it evaluates to a value again.
#[test]
fn a_binding_that_traps_unsets_its_row_and_the_runner_goes_on() {
    const SOURCE: &str = "component App
  state n = 1
  state ticks = 0
  action grow
    n = 65537
  action regrow
    n = n + 1
  action shrink
    n = 2
  action tick
    ticks = ticks + 1
  task beat mount
    every(1000, tick)
  view
    column
      text range(n).map(i => \"x\").join(\",\") testId=\"names\" opacity=range(n).length / 65537
      text `${ticks}` testId=\"ticks\"
";
    let mut r = Runner::boot(
        contract::compile(SOURCE).unwrap(),
        Schedule::default(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let view = |r: &Runner<Schedule>, id: &str| {
        let key = r.kernel().find_first_by_test_id(id).unwrap();
        r.kernel().node_by_key(key).unwrap().id
    };
    let text = |r: &Runner<Schedule>, id: &str| {
        let node = r.kernel().node(view(r, id)).unwrap();
        node.props.get(PropId::Text).cloned()
    };
    let opacity = |r: &Runner<Schedule>| {
        let mut row = exact_kernel::StyleMask::default();
        row.set(StyleId::Opacity);
        let node = r.kernel().node(view(r, "names")).unwrap();
        node.style.mask.intersects(row)
    };
    assert_eq!(text(&r, "names"), Some(exact_kernel::PropValue::from("x")));
    assert!(opacity(&r));
    let before = r.journal().count();
    r.act("grow", vec![]).unwrap();
    assert!(!r.is_poisoned());
    assert_eq!(text(&r, "names"), None, "the text's row is unset");
    assert!(!opacity(&r), "and the style's");
    let trapped: Vec<_> = r
        .journal()
        .skip(before)
        .filter(|l| l.contains("trapped"))
        .collect();
    assert_eq!(trapped.len(), 2, "{trapped:?}");
    assert!(
        trapped[0].contains(": text trapped Trap(IterationLimit { pc: ")
            && trapped[0].ends_with(": past the 65,536 list steps one evaluation may take; unset")
            && trapped[0].contains("(site "),
        "{trapped:?}"
    );
    assert!(trapped[1].contains(": opacity trapped Trap(IterationLimit { pc: "));
    let trapping = |r: &Runner<Schedule>, from: usize| {
        r.journal()
            .skip(from)
            .filter(|l| l.contains("trapped"))
            .count()
    };
    let before = r.journal().count();
    r.act("regrow", vec![]).unwrap();
    assert_eq!(trapping(&r, before), 0, "still trapping: no new line");
    assert_eq!(text(&r, "names"), None);
    // Its next timer fires, and the row comes back when the binding does.
    r.advance(1_000.0).unwrap();
    assert_eq!(text(&r, "ticks"), Some(exact_kernel::PropValue::from("1")));
    r.act("shrink", vec![]).unwrap();
    assert_eq!(
        text(&r, "names"),
        Some(exact_kernel::PropValue::from("x,x"))
    );
    assert!(opacity(&r));
    let before = r.journal().count();
    r.act("grow", vec![]).unwrap();
    assert_eq!(trapping(&r, before), 2, "trapping again after a value");
}

#[test]
fn traps_name_the_evaluation_and_bound_without_changing_the_token() {
    let cases = [
        ("  derive visible = range(n).map(i => range(200).includes(i)).length\n", "      text `${visible}`\n", "derive \"visible\"", false),
        ("", "      Child(n=n)\ncomponent Child\n  props\n    n: number\n  derive visible = range(n).map(i => range(200).includes(i))\n  view\n    for x in visible key=x\n      text `${x}`\n", "each subject", true),
        ("", "      for x in [1] key=range(n).map(i => range(200).includes(i)).length\n        text `${x}`\n", "each key", true),
    ];
    for (declarations, view, label, poisoned) in cases {
        let source = format!("component App\n  state n = 1\n  action grow\n    n = 225\n{declarations}  view\n    column\n{view}");
        let mut r = Runner::boot(
            contract::compile(&source).unwrap(),
            Schedule::default(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap();
        let error = r.act("grow", vec![]).unwrap_err();
        let text = format!("{error:?}");
        assert!(text.contains("Trap(IterationLimit { pc: "), "{text}");
        assert!(
            text.contains(&format!(
                " {label}: past the 65,536 list steps one evaluation may take"
            )),
            "{text}"
        );
        if poisoned {
            assert!(
                text.contains(" in view ") && text.contains("(site "),
                "{text}"
            );
        }
        assert_eq!(r.is_poisoned(), poisoned, "{text}");
        assert!(r.journal().any(|line| line.contains(&text)), "{text}");
    }
}

#[test]
fn boot_commit_and_event_traps_name_their_reset_point() {
    struct Zero;
    impl DataSource for Zero {
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            Ok(Value::Number(0.))
        }
    }
    let boot = |source: &str| {
        Runner::boot(
            contract::compile(source).unwrap(),
            Zero,
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
    };
    let error = boot("component App\n  state n = range(65537).length\n  view\n    text `${n}`\n")
        .err()
        .unwrap();
    assert!(
        format!("{error:?}").contains(" in state \"n\" initializer: past the 65,536"),
        "{error:?}"
    );
    let mut r = boot("component App\n  state n = 1\n  action grow\n    n = range(65537).length\n  view\n    text `${n}`\n").unwrap();
    let error = r.act("grow", vec![]).unwrap_err();
    assert!(
        format!("{error:?}").contains(" in action \"grow\": past the 65,536"),
        "{error:?}"
    );
    let mut r = boot("component App\n  state n = 1\n  resource rows = load(0, range(n).length) as shape number\n  action grow\n    n = 65537\n  view\n    text `${rows}`\n").unwrap();
    let error = r.act("grow", vec![]).unwrap_err();
    assert!(
        format!("{error:?}").contains(" in resource \"rows\" argument 2: past the 65,536"),
        "{error:?}"
    );
    let mut r = boot("component App\n  state n = 1\n  action take(v: number)\n    n = v\n  view\n    button press=take(range(65537).length) testId=\"go\"\n      text `${n}`\n").unwrap();
    let key = r.kernel().find_first_by_test_id("go").unwrap();
    let view = r.kernel().node_by_key(key).unwrap().id;
    let error = r.dispatch(view, Event::Press).unwrap_err();
    assert!(
        format!("{error:?}").contains("press argument 1: past the 65,536"),
        "{error:?}"
    );
    assert!(!r.is_poisoned());
}
