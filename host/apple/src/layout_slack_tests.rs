//! First-frame slack-spacer sync on Apple for `align-content="end"` virtualized lists.
use super::*;
use exact_runner::{CollectionFeedback, CollectionFill, DataError, Event, Value};

struct NoData;
impl DataSource for NoData {
    fn query(&mut self, name: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(name.into()))
    }
}

const APP: &str = r#"component App
  state count = 1
  state compact = false
  action append
    count = count + 1
  action shrink
    compact = true
  view
    column width=300 height=440 display="flex" flex-direction="column"
      list id="transcript" testId="transcript" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 flex=1 min-height=0
        for i in range(count) key=i
          box height=(compact ? 40 : 100) testId=`row-${i}`
      button press=append testId="append" height=20
        text "Append"
      button press=shrink testId="shrink" height=20
        text "Shrink"
"#;

fn id_of(host: &Host<NoData>, test_id: &str) -> ViewId {
    let k = host.runner().kernel();
    k.node_by_key(k.find_by_test_id(test_id)[0]).unwrap().id
}

fn slack_id(host: &Host<NoData>, list: ViewId) -> Option<ViewId> {
    let k = host.runner().kernel();
    k.node(list)?
        .children()
        .into_iter()
        .find(|&v| k.is_collection_slack(v))
}

fn last_frame(batch: &str, id: ViewId) -> Option<[f64; 4]> {
    let json: serde_json::Value = serde_json::from_str(batch).unwrap();
    json["ops"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|op| op["op"] == "frame" && op["id"] == id)
        .map(|op| {
            [
                op["x"].as_f64().unwrap(),
                op["y"].as_f64().unwrap(),
                op["w"].as_f64().unwrap(),
                op["h"].as_f64().unwrap(),
            ]
        })
}

#[test]
fn align_content_end_slack_syncs_in_same_layout_batch_across_shrink_overflow_and_underflow() {
    let plan = contract::compile(APP).unwrap().encode();
    let (mut host, _) = Host::boot(
        &plan,
        NoData,
        Box::new(exact_kernel::MonospaceMeasurer::default()),
        300.,
        440.,
    )
    .unwrap();
    let list = id_of(&host, "transcript");
    let append = id_of(&host, "append");
    let shrink = id_of(&host, "shrink");
    let s0 = host.runner().collections().pop().unwrap();
    let fb = CollectionFeedback {
        view: list,
        revision: s0.revision,
        scroll_sequence: 1,
        offset: 0.0,
        port_main: 400.0,
        port_cross: 300.0,
        cross: 300.0,
        padding: [0.0, 0.0],
        measurements: vec![],
        focus_view: None,
        interaction_view: None,
    };
    let bytes = fb.encode_with(CollectionFill::default()).unwrap();
    let init = host.collection_feedback(&bytes, 10.);
    assert!(init.contains("\"error\":null"), "{init}");
    let spacer = slack_id(&host, list).expect("initial slack spacer");
    let spacer_key = host.runner().kernel().node(spacer).unwrap().key;
    assert_eq!(last_frame(&init, spacer).unwrap()[3], 300.0);

    // 1. Append a tall row: same batch shrinks slack spacer to 200 pt and frames row-1 at y=300..400.
    let batch = host.dispatch_at(append, Event::Press, 20.);
    assert!(batch.contains("\"error\":null"), "{batch}");
    let row1_wrapper = host.runner().collections()[0].rows[1].view;
    assert_eq!(last_frame(&batch, spacer).unwrap()[3], 200.0, "{batch}");
    let row1_frame = last_frame(&batch, row1_wrapper).expect("row 1 wrapper framed");
    assert_eq!(row1_frame[1], 300.0, "row 1 sits at bottom: {batch}");
    assert_eq!(row1_frame[3], 100.0);
    assert_eq!(host.mirror[&list].content, Some((0.0, 0.0, 300.0, 400.0)));
    assert!(
        host.runner().collections()[0]
            .rows
            .iter()
            .all(|r| r.measured),
        "all mounted rows acknowledged as measured"
    );

    // 2. Append three more tall rows -> overflow (500 > 400): slack spacer destroyed and removed from children.
    let mut destroy_batch = String::new();
    for at in [30., 40., 50.] {
        let b = host.dispatch_at(append, Event::Press, at);
        assert!(b.contains("\"error\":null"), "{b}");
        if b.contains(&format!("{{\"op\":\"destroy\",\"id\":{spacer}}}")) {
            destroy_batch = b;
        }
    }
    assert!(
        !destroy_batch.is_empty(),
        "overflow batch must destroy the slack spacer"
    );
    let destroy_ops: serde_json::Value = serde_json::from_str(&destroy_batch).unwrap();
    assert!(
        destroy_ops["ops"].as_array().unwrap().iter().any(|op| {
            op["op"] == "children"
                && op["id"] == list
                && op["ids"]
                    .as_array()
                    .is_some_and(|c| !c.contains(&serde_json::json!(spacer)))
        }),
        "overflow batch must remove slack spacer from list children: {destroy_batch}"
    );
    assert!(slack_id(&host, list).is_none());
    assert!(!host.mirror.contains_key(&spacer));
    assert_eq!(
        host.engine.target(
            exact_kernel::motion::motion_node(spacer_key),
            Property::Opacity
        ),
        None,
        "destroyed slack spacer must be retired from the motion engine"
    );
    let row0_wrapper = host.runner().collections()[0].rows[0].view;
    assert_eq!(
        host.mirror[&row0_wrapper].frame.unwrap().1,
        0.0,
        "overflowing list starts at y=0"
    );

    // 3. Shrink rows in place (5 * 40 = 200 < 400): same batch creates a new slack spacer at index 0
    // and positions the last row flush at y=360..400.
    let batch = host.dispatch_at(shrink, Event::Press, 60.);
    assert!(batch.contains("\"error\":null"), "{batch}");
    let created = slack_id(&host, list).expect("slack spacer re-created on underflow");
    let created_key = host.runner().kernel().node(created).unwrap().key;
    let ops: serde_json::Value = serde_json::from_str(&batch).unwrap();
    let ops = ops["ops"].as_array().unwrap();
    assert!(
        ops.iter()
            .any(|op| op["op"] == "create" && op["id"] == created),
        "batch must create the new slack spacer: {batch}"
    );
    assert!(
        ops.iter().any(|op| {
            op["op"] == "children"
                && op["id"] == list
                && op["ids"].as_array().and_then(|c| c.first()) == Some(&serde_json::json!(created))
        }),
        "batch must place slack spacer first in list children: {batch}"
    );
    assert!(
        ops.iter()
            .any(|op| op["op"] == "rank" && op["id"] == created),
        "batch must emit paint rank for created slack spacer: {batch}"
    );
    assert_eq!(last_frame(&batch, created).unwrap()[3], 200.0, "{batch}");
    let row4_wrapper = host.runner().collections()[0].rows[4].view;
    let row4_frame = last_frame(&batch, row4_wrapper).expect("last row framed");
    assert_eq!(row4_frame[1] + row4_frame[3], 400.0, "{batch}");

    // 4. Overflow again (11 * 40 = 440 > 400): re-created slack spacer is also retired cleanly.
    for i in 0..6 {
        let b = host.dispatch_at(append, Event::Press, 70. + i as f64 * 10.);
        assert!(b.contains("\"error\":null"), "{b}");
    }
    assert!(slack_id(&host, list).is_none());
    assert_eq!(
        host.engine.target(
            exact_kernel::motion::motion_node(created_key),
            Property::Opacity
        ),
        None,
        "re-created slack spacer must also be retired from the motion engine"
    );
}

#[test]
fn slack_repass_refreshes_presented_height_epoch_during_sibling_height_transition() {
    const SRC: &str = r#"component App
  state count = 1
  state expanded = false
  action grow
    count = count + 1
    expanded = true
  view
    column width=300 height=500 display="flex" flex-direction="column"
      box testId="panel" height=(expanded ? 100 : 40) box-sizing="border-box" transition="height 200ms linear"
      list id="transcript" testId="transcript" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 height=400
        for i in range(count) key=i
          box height=100 testId=`row-${i}`
      button press=grow testId="grow" height=20
        text "Grow"
"#;
    let plan = contract::compile(SRC).unwrap().encode();
    let (mut host, _) = Host::boot(
        &plan,
        NoData,
        Box::new(exact_kernel::MonospaceMeasurer::default()),
        300.,
        500.,
    )
    .unwrap();
    let list = id_of(&host, "transcript");
    let panel = id_of(&host, "panel");
    let panel_key = host.runner().kernel().node(panel).unwrap().key;
    let grow = id_of(&host, "grow");
    let s0 = host.runner().collections().pop().unwrap();
    let bytes = CollectionFeedback {
        view: list,
        revision: s0.revision,
        scroll_sequence: 1,
        offset: 0.0,
        port_main: 400.0,
        port_cross: 300.0,
        cross: 300.0,
        padding: [0.0, 0.0],
        measurements: vec![],
        focus_view: None,
        interaction_view: None,
    }
    .encode_with(CollectionFill::default())
    .unwrap();
    let init = host.collection_feedback(&bytes, 10.);
    assert!(init.contains("\"error\":null"), "{init}");
    let spacer = slack_id(&host, list).expect("initial slack spacer");
    assert_eq!(last_frame(&init, spacer).unwrap()[3], 300.0);

    let batch = host.dispatch_at(grow, Event::Press, 20.);
    assert!(batch.contains("\"error\":null"), "{batch}");
    assert!(
        host.engine.is_active(
            exact_kernel::motion::motion_node(panel_key),
            Property::Height
        ),
        "sibling height transition must stay active across slack re-layout"
    );
    assert_eq!(last_frame(&batch, spacer).unwrap()[3], 200.0, "{batch}");
    let row1_wrapper = host.runner().collections()[0].rows[1].view;
    let row1_frame = last_frame(&batch, row1_wrapper).expect("row 1 framed");
    assert_eq!((row1_frame[1], row1_frame[3]), (300.0, 100.0), "{batch}");
}

#[test]
fn nested_align_content_end_list_settles_inner_spacer_before_measuring_enclosing_row() {
    const SRC: &str = r#"component App
  state innerCount = 1
  state secondHeight = 100
  action append100
    innerCount = 2
    secondHeight = 100
  action reset
    innerCount = 1
  action append150
    innerCount = 2
    secondHeight = 150
  view
    column width=300 height=460 display="flex" flex-direction="column"
      list id="outer" testId="outer" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 flex=1 min-height=0
        for g in range(1) key=g
          column testId=`outer-row-${g}`
            list id="inner" testId="inner" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 min-height=200 max-height=300
              for i in range(innerCount) key=i
                box height=(i == 1 ? secondHeight : 100) testId=`inner-row-${i}`
      button press=append100 testId="append100" height=20
        text "Append 100"
      button press=reset testId="reset" height=20
        text "Reset"
      button press=append150 testId="append150" height=20
        text "Append 150"
"#;
    let plan = contract::compile(SRC).unwrap().encode();
    let (mut host, _) = Host::boot(
        &plan,
        NoData,
        Box::new(exact_kernel::MonospaceMeasurer::default()),
        300.,
        460.,
    )
    .unwrap();
    let outer = id_of(&host, "outer");
    let inner = id_of(&host, "inner");
    let append100 = id_of(&host, "append100");
    let reset = id_of(&host, "reset");
    let append150 = id_of(&host, "append150");

    let send_port = |host: &mut Host<NoData>, view: ViewId, port_main: f64, seq: u64, at: f64| {
        let rev = host
            .runner()
            .collections()
            .into_iter()
            .find(|c| c.view == view)
            .unwrap()
            .revision;
        let bytes = CollectionFeedback {
            view,
            revision: rev,
            scroll_sequence: seq,
            offset: 0.0,
            port_main,
            port_cross: 300.0,
            cross: 300.0,
            padding: [0.0, 0.0],
            measurements: vec![],
            focus_view: None,
            interaction_view: None,
        }
        .encode_with(CollectionFill::default())
        .unwrap();
        let b = host.collection_feedback(&bytes, at);
        assert!(b.contains("\"error\":null"), "{b}");
    };
    send_port(&mut host, inner, 200.0, 1, 10.);
    send_port(&mut host, outer, 400.0, 1, 10.);
    assert_eq!(
        host.mirror[&slack_id(&host, inner).unwrap()]
            .frame
            .unwrap()
            .3,
        100.0
    );
    assert_eq!(
        host.mirror[&slack_id(&host, outer).unwrap()]
            .frame
            .unwrap()
            .3,
        200.0
    );

    // 1. Append second 100 pt inner row (32 pt estimate -> pre-measure inner slack 68 pt,
    // temporary inner height 268 pt). Inner spacer must settle to 0 before outer measures.
    let batch = host.dispatch_at(append100, Event::Press, 20.);
    assert!(batch.contains("\"error\":null"), "{batch}");
    assert!(slack_id(&host, inner).is_none());
    let outer_snap = host
        .runner()
        .collections()
        .into_iter()
        .find(|c| c.view == outer)
        .unwrap();
    assert_eq!(
        outer_snap.rows[0].size, 200.0,
        "outer snapshot must record settled 200 pt row"
    );
    let outer_row_frame = host.mirror[&outer_snap.rows[0].view].frame.unwrap();
    assert_eq!(
        (outer_row_frame.1, outer_row_frame.3),
        (200.0, 200.0),
        "outer row must stay flush at y=200..400: {batch}"
    );

    // 2. Single turn where BOTH inner slack (68 -> 0) and outer slack (200 -> 150) move:
    // inner grows from 200 to 250 pt (temporarily 300 pt before inner slack settles).
    let batch = host.dispatch_at(reset, Event::Press, 30.);
    assert!(batch.contains("\"error\":null"), "{batch}");
    assert!(slack_id(&host, inner).is_some());
    let batch = host.dispatch_at(append150, Event::Press, 40.);
    assert!(batch.contains("\"error\":null"), "{batch}");
    assert!(slack_id(&host, inner).is_none());
    let outer_snap = host
        .runner()
        .collections()
        .into_iter()
        .find(|c| c.view == outer)
        .unwrap();
    assert_eq!(outer_snap.rows[0].size, 250.0);
    let outer_row_frame = host.mirror[&outer_snap.rows[0].view].frame.unwrap();
    assert_eq!(
        (outer_row_frame.1, outer_row_frame.3),
        (150.0, 250.0),
        "outer row must land flush at y=150..400: {batch}"
    );
}

#[test]
fn slack_repass_under_flat_nodes_preserves_sibling_rank_from_outer_commit() {
    const SRC: &str = r#"component App
  state count = 1
  state raised = false
  action append
    count = count + 1
    raised = true
  view
    column width=300 height=440 display="flex" flex-direction="column"
      box height=20
        box testId="badge" position="relative" z-index=(raised ? 5 : 0) height=20
      list id="transcript" testId="transcript" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 flex=1 min-height=0
        for i in range(count) key=i
          box height=100 testId=`row-${i}`
      button press=append testId="append" height=20
        text "Append"
"#;
    let plan = contract::compile(SRC).unwrap().encode();
    let (mut host, _) = Host::boot_stored_after_decode(
        PlanBytes::Copied(&plan),
        NoData,
        Box::new(exact_kernel::MonospaceMeasurer::default()),
        LaunchLayout {
            flat_nodes: true,
            ..LaunchLayout::NONE
        },
        exact_runner::Viewport::sized(300., 440.),
        None,
        Vec::new(),
        None,
        None,
        None,
        None,
        "/",
        false,
        None,
        crate::link::Links::ALL,
        None,
        |_| Ok(()),
    )
    .unwrap();
    host.commit_boot();
    let list = id_of(&host, "transcript");
    let badge = id_of(&host, "badge");
    let append = id_of(&host, "append");
    let s0 = host.runner().collections().pop().unwrap();
    let bytes = CollectionFeedback {
        view: list,
        revision: s0.revision,
        scroll_sequence: 1,
        offset: 0.0,
        port_main: 400.0,
        port_cross: 300.0,
        cross: 300.0,
        padding: [0.0, 0.0],
        measurements: vec![],
        focus_view: None,
        interaction_view: None,
    }
    .encode_with(CollectionFill::default())
    .unwrap();
    let init = host.collection_feedback(&bytes, 10.);
    assert!(init.contains("\"error\":null"), "{init}");

    let batch = host.dispatch_at(append, Event::Press, 20.);
    assert!(batch.contains("\"error\":null"), "{batch}");
    let ops: serde_json::Value = serde_json::from_str(&batch).unwrap();
    let ops = ops["ops"].as_array().unwrap();
    assert!(
        ops.iter()
            .any(|op| op["op"] == "rank" && op["id"] == badge && op["rank"] == 10),
        "sibling rank from outer commit must not be dropped by slack re-pass: {batch}"
    );
    assert_eq!(host.ranks.get(&badge), Some(&10));
    let row1 = id_of(&host, "row-1");
    assert!(
        ops.iter().any(|op| op["op"] == "rank" && op["id"] == row1),
        "newly mounted row rank must not be dropped by slack re-pass: {batch}"
    );
    assert_eq!(host.ranks.get(&row1), Some(&0));
}

#[test]
fn commit_tree_keeps_roles_bound_during_grouped_separator_layout_with_two_hosts() {
    const GROUPED: &str = r#"component App
  state count = 1
  action add
    count = count + 1
  view
    column width=300 height=400
      list appearance="auto"
        section
          for i in range(count) key=i
            row testId=`row-${i}`
              text `Row ${i}`
      button press=add testId="add" height=20
        text "Add"
"#;
    let plan = contract::compile(GROUPED).unwrap().encode();
    let (mut first, _) = Host::boot(
        &plan,
        NoData,
        Box::new(exact_kernel::MonospaceMeasurer::default()),
        300.,
        400.,
    )
    .unwrap();
    let (second, _) = Host::boot(
        &plan,
        NoData,
        Box::new(exact_kernel::MonospaceMeasurer::default()),
        300.,
        400.,
    )
    .unwrap();
    let sep_role = exact_kernel::style::roles::role("-exact-separator").unwrap();
    first.runner.roles().set(&[(
        sep_role,
        exact_kernel::ColorValue::Fixed(exact_kernel::Color::parse("#112233").unwrap()),
    )]);
    second.runner.roles().set(&[(
        sep_role,
        exact_kernel::ColorValue::Fixed(exact_kernel::Color::parse("#445566").unwrap()),
    )]);
    let add = id_of(&first, "add");
    let batch = first.dispatch_at(add, Event::Press, 10.);
    assert!(batch.contains("\"error\":null"), "{batch}");
    let row0 = id_of(&first, "row-0");
    if !cfg!(target_os = "ios") {
        let sep = first.mirror[&row0]
            .props
            .get(super::separator::PROP)
            .expect("first row has groupedSeparator");
        let parsed: serde_json::Value = serde_json::from_str(sep).unwrap();
        assert_eq!(
            parsed["color"],
            serde_json::json!([0x11, 0x22, 0x33, 255]),
            "separator must use first host's own role binding, not second host's: {sep}"
        );
    }
    drop(second);
}

#[test]
fn set_height_owner_none_does_not_auto_re_register_during_slack_repass() {
    const SRC: &str = r#"component App
  action release(height: number, velocity: number)
    let _ = height + velocity
  view
    column width=300 height=400 display="flex" flex-direction="column"
      list id="transcript" testId="transcript" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 flex=1 min-height=0
        for i in range(1) key=i
          box id="panel" testId="panel" height=100 box-sizing="border-box"
            box testId="handle" height=20 heightDragFor="panel" heightrelease=release
"#;
    let plan = contract::compile(SRC).unwrap().encode();
    let (mut host, _) = Host::boot(
        &plan,
        NoData,
        Box::new(exact_kernel::MonospaceMeasurer::default()),
        300.,
        400.,
    )
    .unwrap();
    let list = id_of(&host, "transcript");
    let s0 = host.runner().collections().pop().unwrap();
    let bytes = CollectionFeedback {
        view: list,
        revision: s0.revision,
        scroll_sequence: 1,
        offset: 0.0,
        port_main: 400.0,
        port_cross: 300.0,
        cross: 300.0,
        padding: [0.0, 0.0],
        measurements: vec![],
        focus_view: None,
        interaction_view: None,
    }
    .encode_with(CollectionFill::default())
    .unwrap();
    let init = host.collection_feedback(&bytes, 10.);
    assert!(init.contains("\"error\":null"), "{init}");
    let spacer = slack_id(&host, list).expect("initial slack spacer");
    assert_eq!(last_frame(&init, spacer).unwrap()[3], 300.0);

    let panel_key = host.runner().kernel().find_by_test_id("panel")[0];
    let handle_key = host.runner().kernel().find_by_test_id("handle")[0];
    assert_eq!(host.height_owner(), Some(panel_key));
    let start = host.height_drag_begin(handle_key, panel_key, 20.);
    let serial: u64 = start
        .split("\"token\":\"")
        .nth(1)
        .and_then(|t| t.split('"').next())
        .and_then(|t| t.parse().ok())
        .unwrap_or_else(|| panic!("{start}"));
    let updated = host.height_drag_update(serial, 200., 30., 30.);
    assert!(updated.contains("\"error\":null"), "{updated}");
    assert_eq!(last_frame(&updated, spacer).unwrap()[3], 200.0, "{updated}");

    let cleared = host.set_height_owner(None).unwrap();
    assert_eq!(
        cleared.disposition,
        HeightOwnerDisposition::Cleared {
            previous: panel_key
        }
    );
    assert_eq!(
        host.height_owner(),
        None,
        "slack re-pass inside set_height_owner(None) must not re-adopt panel: {}",
        cleared.batch
    );
    assert_eq!(
        last_frame(&cleared.batch, spacer).unwrap()[3],
        300.0,
        "slack spacer must still expand back to 300: {}",
        cleared.batch
    );
}
