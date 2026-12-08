use super::{prop_value, BridgeError};
use exact_kernel::{NodeType, PropId, PropKind, PropValue};
use exact_plan::Value;

#[test]
fn option_bool_aria_props_bridge_unset_bool_and_words() {
    let mut count = 0;
    for p in PropId::ALL.into_iter().filter(|p| p.admits_option_bool()) {
        count += 1;
        assert_eq!(
            prop_value(NodeType::View, p as u16, &Value::Option(None)),
            Err(BridgeError::Unset(p)),
            "{p:?}"
        );
        for b in [false, true] {
            let want = match p.kind() {
                PropKind::Bool => PropValue::Bool(b),
                PropKind::Str => PropValue::Str(if b { "true" } else { "false" }.into()),
                _ => unreachable!(),
            };
            assert_eq!(
                prop_value(NodeType::View, p as u16, &Value::some(Value::Bool(b))),
                Ok((p, want)),
                "{p:?} {b}"
            );
        }
        for bad in [
            Value::some(Value::str("true")),
            Value::some(Value::Number(1.0)),
            Value::some(Value::Option(None)),
        ] {
            assert!(
                matches!(
                    prop_value(NodeType::View, p as u16, &bad),
                    Err(BridgeError::PropKind { prop, .. }) if prop == p
                ),
                "{p:?} {bad:?}"
            );
        }
    }
    assert_eq!(count, 13);
    for p in [
        PropId::Disabled,
        PropId::Checked,
        PropId::Inert,
        PropId::AccessibilityLabel,
        PropId::AccessibilitySort,
    ] {
        assert!(
            matches!(
                prop_value(NodeType::View, p as u16, &Value::Option(None)),
                Err(BridgeError::PropKind { prop, .. }) if prop == p
            ),
            "{p:?}"
        );
    }
}

#[test]
fn omits_empty_props_bridge_empty_string_to_unset_and_keep_values() {
    let mut count = 0;
    for p in PropId::ALL
        .into_iter()
        .filter(|p| p.omits_empty(NodeType::View))
    {
        count += 1;
        assert_eq!(
            prop_value(NodeType::View, p as u16, &Value::str("")),
            Err(BridgeError::Unset(p)),
            "{p:?}"
        );
        assert_eq!(
            prop_value(NodeType::View, p as u16, &Value::str("0")),
            Ok((p, PropValue::Str("0".into()))),
            "{p:?}"
        );
    }
    assert_eq!(count, 23);
    // Decorative `<img alt="">` stays written on images, while `aria-label=""` omits elsewhere.
    assert_eq!(
        prop_value(
            NodeType::Image,
            PropId::AccessibilityLabel as u16,
            &Value::str("")
        ),
        Ok((PropId::AccessibilityLabel, PropValue::Str("".into())))
    );
    assert_eq!(
        prop_value(
            NodeType::Pressable,
            PropId::AccessibilityLabel as u16,
            &Value::str("")
        ),
        Err(BridgeError::Unset(PropId::AccessibilityLabel))
    );
    for kept in [
        PropId::AccessibilityInvalid,
        PropId::WritingSuggestions,
        PropId::Value,
        PropId::Placeholder,
        PropId::Title,
    ] {
        assert_eq!(
            prop_value(NodeType::View, kept as u16, &Value::str("")),
            Ok((kept, PropValue::Str("".into()))),
            "{kept:?}"
        );
    }
}

/// A computed `none` is no material: the row cleared, nothing journaled
/// (euxy's capsule, glass at rest and none while a charge holds).
#[test]
fn a_computed_none_material_clears_the_row() {
    use crate::{DataError, DataSource, Event, Runner};
    struct NoData;
    impl DataSource for NoData {
        fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(source.into()))
        }
    }
    let plan = contract::compile("component App\n  state on = false\n  action flip\n    on = not on\n  view\n    button press=flip testId=\"cap\" backgroundMaterial=(on ? \"none\" : \"glass\")\n      text \"x\"\n").unwrap();
    let mut r = Runner::boot(
        plan,
        NoData,
        exact_kernel::Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let material = |r: &Runner<NoData>| {
        let k = r.kernel();
        let node = k.node_by_key(k.find_by_test_id("cap")[0]).unwrap();
        (
            node.id,
            node.props
                .str(PropId::BackgroundMaterial)
                .map(str::to_owned),
        )
    };
    let (id, glass) = material(&r);
    assert_eq!(glass.as_deref(), Some("glass"));
    r.dispatch(id, Event::Press).unwrap();
    assert_eq!(material(&r).1, None);
    assert!(
        !r.journal().any(|l| l.contains("invalid")),
        "{:?}",
        r.journal().collect::<Vec<_>>()
    );
    r.dispatch(id, Event::Press).unwrap();
    assert_eq!(material(&r).1.as_deref(), Some("glass"));
    assert_eq!(
        prop_value(
            NodeType::View,
            PropId::BackgroundMaterial as u16,
            &Value::str("none")
        ),
        Err(BridgeError::Unset(PropId::BackgroundMaterial))
    );
}
