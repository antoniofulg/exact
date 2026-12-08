//! A virtualized list's window changes lay out inside the list: every report
//! the host sends (rows built, measured, released; rows inserted and removed)
//! leaves a layout bit-equal to a fresh one from the columns (LLP 1044 §4.5,
//! `kernel/tests/it/layout_equality.rs`'s rule). The shape is List Bench's:
//! a header over a `flex=1` list whose rows are nested flex boxes, a
//! horizontal swipe scroller and text.
use exact_kernel::{Kernel, MonospaceMeasurer, Offer};
use exact_plan::Value;
use exact_runner::{CollectionFeedback, DataError, DataSource, RowMeasurement, Runner};
use std::collections::BTreeSet;
use std::time::Instant;

const SOURCE: &str = r##"shape Message
  id: string
  title: string
  body: string
  attachment: bool
component App
  state saved = ""
  state revision = 0
  resource rows = rows(revision) as shape Message[]
  action save(id: string)
    saved = id
  action bump
    revision = revision + 1
  view
    column testId="main" width="100%" height="100%" overflow="hidden"
      column flex-shrink=0 padding=12 gap=12
        row align-items="center" gap=12
          text "Messages" font-size=17
          box flex=1
          text `saved ${saved}` font-size=17
      list testId="messages" virtualized=true estimated-item-height=130 flex=1 min-height=0 width="100%" overflow-x="hidden"
        for m in rows key=m.id
          Row(m=m, saved=saved == m.id, save=save)
component Row
  props
    m: Message
    saved: bool
    save: action
  view
    column width="100%" box-sizing="border-box" padding-left=16 padding-right=16
      scroll width="100%" overflow-x="scroll" overflow-y="hidden"
        row width="100%"
          column width="100%" flex-shrink=0 background-color="#ffffff"
            row width="100%" align-items="center"
              column flex=1 min-width=0 padding-left=16 padding-right=16 padding-top=21 padding-bottom=18 gap=10
                row align-items="center" gap=8
                  row align-items="center" gap=12 flex=1 min-width=0
                    box width=28 height=24
                    text m.title font-size=17 line-height="22px"
                  button press=save(m.id) testId=`save-${m.id}` min-width=44 min-height=44
                text m.body font-size=17 line-height="22px" white-space="pre-wrap"
                if saved
                  text "Saved for later" font-size=12 line-height="16px"
                if m.attachment
                  row align-self="flex-start" padding=8
                    text "Weekend itinerary.pdf" font-size=12 line-height="14px"
          button width=90 flex-shrink=0
"##;

const COUNT: usize = 10_000;
const BODIES: [&str; 4] = [
    "Are we still meeting for coffee?",
    "Yes! I found a place near the park. We can walk over afterward if the weather holds.",
    "Things to bring:\nCamera\nA warm jacket\nSomething for the picnic",
    "Sounds good. See you there",
];

/// Ten thousand messages; the test removes some to insert and remove rows.
#[derive(Default)]
struct Messages {
    removed: BTreeSet<usize>,
}
impl DataSource for Messages {
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        Ok(Value::list(
            (0..COUNT)
                .filter(|i| !self.removed.contains(i))
                .map(|i| {
                    Value::record(vec![
                        Value::str(&format!("m{i}")),
                        Value::str(&format!("Message {}", i + 1)),
                        Value::str(BODIES[i % 4]),
                        Value::Bool(i % 5 == 0),
                    ])
                })
                .collect(),
        ))
    }
}

const WIDTH: f32 = 402.0;
const HEIGHT: f32 = 874.0;

fn boot() -> Runner<Messages> {
    boot_source(SOURCE)
}

fn boot_source(source: &str) -> Runner<Messages> {
    let plan = contract::compile(source).unwrap();
    let mut r = Runner::boot(
        plan,
        Messages::default(),
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    layout(&mut r);
    r
}

fn layout(r: &mut Runner<Messages>) {
    let root = r.roots()[0];
    r.kernel_mut()
        .compute_layout(root, Offer::definite(WIDTH, HEIGHT))
        .unwrap();
}

/// What one host report cost.
#[derive(Default, Clone, Copy)]
struct Cost {
    reports: usize,
    feedback_ms: f64,
    layout_ms: f64,
}

/// Report the list's measured rows at `top` until the window settles, laying
/// out after each report as a host does.
fn settle(r: &mut Runner<Messages>, sequence: &mut u64, top: f64, check: bool) -> Cost {
    let mut cost = Cost::default();
    for _ in 0..16 {
        let snapshot = r.collections().pop().unwrap();
        let port = r.kernel().node(snapshot.view).unwrap().frame;
        let top = top.clamp(0.0, (snapshot.total_extent - port.height as f64).max(0.0));
        let measurements = snapshot
            .rows
            .iter()
            .map(|row| RowMeasurement {
                view: row.view,
                epoch: row.epoch,
                size: r.kernel().node(row.view).unwrap().frame.height as f64,
            })
            .collect();
        *sequence += 1;
        let facts = CollectionFeedback {
            view: snapshot.view,
            revision: snapshot.revision,
            scroll_sequence: *sequence,
            offset: top,
            port_cross: port.width as f64,
            port_main: port.height as f64,
            cross: port.width as f64,
            padding: [0.0; 2],
            measurements,
            focus_view: None,
            interaction_view: None,
        };
        let at = Instant::now();
        let advanced = r.collection_feedback(facts).unwrap();
        cost.feedback_ms += at.elapsed().as_secs_f64() * 1000.0;
        if advanced.receipts.is_empty() {
            return cost;
        }
        cost.reports += 1;
        let at = Instant::now();
        layout(r);
        cost.layout_ms += at.elapsed().as_secs_f64() * 1000.0;
        if check {
            equal_fresh(r);
        }
    }
    panic!("the window did not settle");
}

/// Every live frame and scroll extent equals a fresh layout's, bit for bit.
fn equal_fresh(r: &Runner<Messages>) {
    let k = r.kernel();
    let mut fresh = k.rehydrate(Box::new(MonospaceMeasurer::default()));
    fresh
        .compute_layout(r.roots()[0], Offer::definite(WIDTH, HEIGHT))
        .unwrap();
    let (a, b) = (k.arena(), fresh.arena());
    for slot in a.iter_live() {
        assert!(
            a.frame(slot).bits_eq(b.frame(slot)),
            "frame of {}: {:?} != {:?}",
            a.local_id(slot),
            a.frame(slot),
            b.frame(slot)
        );
        let bits = |(w, h): (f32, f32)| (w.to_bits(), h.to_bits());
        assert_eq!(
            bits(a.content(slot)),
            bits(b.content(slot)),
            "overflow of {}",
            a.local_id(slot)
        );
    }
}

fn save(r: &mut Runner<Messages>, id: &str) {
    let key = r
        .kernel()
        .find_first_by_test_id(&format!("save-{id}"))
        .unwrap_or_else(|| panic!("save-{id} is not mounted"));
    let view = r.kernel().node_by_key(key).unwrap().id;
    r.dispatch(view, exact_runner::Event::Press).unwrap();
    layout(r);
}

fn mounted(r: &Runner<Messages>) -> Vec<usize> {
    r.collections()[0]
        .rows
        .iter()
        .map(|row| row.index)
        .collect()
}

#[test]
fn mounting_styled_text_keeps_list_measurements_but_inherited_font_changes_do_not() {
    let mut r = boot_source(
        r#"shape Message
  id: string
  title: string
  body: string
  attachment: bool
component App
  state panel = false
  state font = 16
  resource rows = rows() as shape Message[]
  action open
    panel = true
  action enlarge
    font = 24
  view
    column width="100%" height="100%" font-size=font
      list virtualized=true estimated-item-height=32 flex=1 min-height=0 width="100%"
        for m in rows key=m.id
          text m.body
      if panel
        column position="absolute" top=0 left=0
          text "Panel" testId="panel" font-size=12
"#,
    );
    let mut sequence = 0;
    settle(&mut r, &mut sequence, 0.0, true);
    let before = r.collections().pop().unwrap();
    assert!(!before.rows.is_empty());
    assert!(before.rows.iter().all(|row| row.measured));
    let height = r.kernel().node(before.rows[0].view).unwrap().frame.height;

    r.act("open", vec![]).unwrap();
    layout(&mut r);
    assert!(r.kernel().find_first_by_test_id("panel").is_some());
    assert_eq!(
        r.collections()[0],
        before,
        "new text outside the list preserves heights, measurement epochs and revision"
    );
    equal_fresh(&r);

    r.act("enlarge", vec![]).unwrap();
    layout(&mut r);
    let after = r.collections().pop().unwrap();
    assert!(after.revision > before.revision);
    assert_eq!(after.rows.len(), before.rows.len());
    for (old, new) in before.rows.iter().zip(&after.rows) {
        assert_eq!(
            (old.index, old.view, old.root, old.size),
            (new.index, new.view, new.root, new.size),
            "existing heights remain provisional estimates"
        );
        assert!(!new.measured);
        assert_ne!(new.epoch, old.epoch);
    }
    assert!(r.kernel().node(after.rows[0].view).unwrap().frame.height > height);
    settle(&mut r, &mut sequence, 0.0, true);
    assert!(r.collections()[0].rows.iter().all(|row| row.measured));
}

#[test]
fn window_changes_equal_a_fresh_layout() {
    let mut r = boot();
    let mut sequence = 0;
    // Build the first window, then scroll through it, as a fling does.
    for step in 0..24 {
        settle(&mut r, &mut sequence, step as f64 * 240.0, true);
    }
    // A mounted row's height changes from inside it.
    let row = mounted(&r)[3];
    save(&mut r, &format!("m{row}"));
    equal_fresh(&r);
    settle(&mut r, &mut sequence, 23.0 * 240.0, true);
    // Rows around the window are removed, then come back.
    let at = mounted(&r)[2];
    r.data().removed.extend([at, at + 1, at + 7, at - 30]);
    r.act("bump", vec![]).unwrap();
    layout(&mut r);
    equal_fresh(&r);
    settle(&mut r, &mut sequence, 23.0 * 240.0, true);
    r.data().removed.clear();
    r.act("bump", vec![]).unwrap();
    layout(&mut r);
    equal_fresh(&r);
    settle(&mut r, &mut sequence, 23.0 * 240.0, true);
    // A jump far down, then back up.
    settle(&mut r, &mut sequence, 600_000.0, true);
    settle(&mut r, &mut sequence, 1_000.0, true);
}

#[test]
fn align_content_end_underflow_slack_resizes_and_transitions_cleanly_to_overflow() {
    struct ChatData {
        count: usize,
    }
    impl DataSource for ChatData {
        fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
            Ok(Value::list(
                (0..self.count).map(|i| Value::Number(i as f64)).collect(),
            ))
        }
    }
    const CHAT: &str = r#"component Chat
  state rev = 0
  resource items = items(rev) as shape number[]
  action bump
    rev = rev + 1
  view
    column width=300 height=300
      list virtualized=true appearance="none" align-content="end" scroll-start="end" scrollFollowEnd=true padding-top=10 padding-bottom=10 height=300 width=300 testId="feed"
        box height=20 testId="lead"
        for x in items key=x
          box height=40 testId=`row-${x}`
        box height=10 testId="trail"
"#;
    let plan = contract::compile(CHAT).unwrap();
    let mut r = Runner::boot(
        plan,
        ChatData { count: 2 },
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let feed = r.collections()[0].view;
    let mut seq = 0u64;
    let mut step = |r: &mut Runner<ChatData>, port: f64, offset: f64| -> bool {
        let root = r.roots()[0];
        r.kernel_mut()
            .compute_layout(root, Offer::definite(300.0, port as f32))
            .unwrap();
        let snap = r.collections().pop().unwrap();
        let mut measurements: Vec<RowMeasurement> = snap
            .rows
            .iter()
            .map(|row| RowMeasurement {
                view: row.view,
                epoch: row.epoch,
                size: f64::from(r.kernel().node(row.view).unwrap().frame.height),
            })
            .collect();
        let fixed = r
            .kernel()
            .collection_fixed_sizes(feed, &snap.fixed[0].roots, &snap.fixed[1].roots)
            .unwrap();
        for (side, item) in snap.fixed.iter().enumerate() {
            measurements.push(RowMeasurement {
                view: item.view,
                epoch: 1,
                size: fixed[side],
            });
        }
        let rev_before = snap.revision;
        seq += 1;
        r.collection_feedback(CollectionFeedback {
            view: feed,
            revision: snap.revision,
            scroll_sequence: seq,
            offset,
            port_main: port,
            port_cross: 300.0,
            cross: 300.0,
            padding: [10.0, 10.0],
            measurements,
            focus_view: None,
            interaction_view: None,
        })
        .unwrap();
        let changed = r.collections()[0].revision != rev_before;
        r.kernel_mut()
            .compute_layout(root, Offer::definite(300.0, port as f32))
            .unwrap();
        changed
    };

    // Settle underflow: 2 rows (80) + lead (20) + trail (10) = 110 in inner 280 -> slack = 170.
    for _ in 0..4 {
        step(&mut r, 300.0, -10.0);
    }
    assert!(
        !step(&mut r, 300.0, -10.0),
        "underflow with fixed content must settle without a feedback loop"
    );
    let snap = r.collections().pop().unwrap();
    assert_eq!(snap.total_extent, 110.0, "slack stays outside SizeIndex");
    let frame_of = |r: &Runner<ChatData>, id: &str| {
        let k = r.kernel();
        k.node_by_key(k.find_by_test_id(id)[0]).unwrap().frame
    };
    assert_eq!(frame_of(&r, "lead").y, 180.0);
    assert_eq!(frame_of(&r, "row-0").y, 200.0);
    assert_eq!(frame_of(&r, "row-1").y, 240.0);
    assert_eq!(frame_of(&r, "trail").y, 280.0);

    // Keyboard shrinks port from 300 to 200 (inner 180): slack shrinks from 170 to 70.
    step(&mut r, 200.0, -10.0);
    assert!(!step(&mut r, 200.0, -10.0));
    assert_eq!(frame_of(&r, "lead").y, 80.0);
    assert_eq!(frame_of(&r, "trail").y, 180.0);

    // Grow past overflow: 10 rows (400) + fixed (30) = 430 > 280 -> slack removed, no negative y!
    r.data().count = 10;
    r.act("bump", vec![]).unwrap();
    let mut offset = 0.0;
    for _ in 0..4 {
        step(&mut r, 300.0, offset);
        if let Some(c) = r.collections()[0].correction {
            offset = c.offset;
        }
    }
    let children = r.kernel().node(feed).unwrap().children();
    assert!(
        !children.iter().any(|&v| r.kernel().is_collection_slack(v)),
        "slack spacer is removed once content overflows"
    );
    assert_eq!(
        frame_of(&r, "lead").y,
        10.0,
        "overflowing list never shifts into negative coordinates"
    );
    // Logical offset counts from below padding-top (10): total(430) + padBottom(10) - port(300) = 140
    // (which corresponds to physical scrollTop = 150).
    assert_eq!(offset, 140.0, "scrollFollowEnd lands at exact bottom");
}

#[test]
fn measure_laid_out_rows_syncs_underflow_slack_spacer() {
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
    column width=300 height=400 display="flex" flex-direction="column"
      list id="transcript" testId="transcript" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 flex=1 min-height=0
        for i in range(count) key=i
          box height=(compact ? 40 : 100) testId=`row-${i}`
"#;
    let plan = contract::compile(APP).unwrap();
    let mut r = Runner::boot(
        plan,
        NoData,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let root = r.roots()[0];
    let feed = r.collections()[0].view;
    let feed_key = r.kernel().node(feed).unwrap().key;
    let lay_out = |r: &mut Runner<NoData>| {
        r.kernel_mut()
            .compute_layout(root, Offer::definite(300.0, 400.0))
            .unwrap();
    };
    let slack_view = |r: &Runner<NoData>| -> Option<exact_kernel::ViewId> {
        r.kernel()
            .node(feed)
            .unwrap()
            .children()
            .into_iter()
            .find(|&v| r.kernel().is_collection_slack(v))
    };
    let slack_height = |r: &Runner<NoData>| -> Option<f32> {
        slack_view(r).map(|v| r.kernel().node(v).unwrap().frame.height)
    };
    let frame_of = |r: &Runner<NoData>, id: &str| {
        let k = r.kernel();
        k.node_by_key(k.find_by_test_id(id)[0]).unwrap().frame
    };

    // Initial layout + port geometry report: 1 row of 100 pt in 400 pt port -> 300 pt slack.
    lay_out(&mut r);
    assert!(r.measure_laid_out_rows().unwrap().is_none());
    let snap = r.collections().pop().unwrap();
    r.collection_feedback(CollectionFeedback {
        view: feed,
        revision: snap.revision,
        scroll_sequence: 1,
        offset: 0.0,
        port_main: 400.0,
        port_cross: 300.0,
        cross: 300.0,
        padding: [0.0, 0.0],
        measurements: vec![],
        focus_view: None,
        interaction_view: None,
    })
    .unwrap();
    lay_out(&mut r);
    assert!(r.measure_laid_out_rows().unwrap().is_none());
    assert_eq!(slack_height(&r), Some(300.0));

    // 1. Underflow shrink: append a 100 pt row (estimated 32 pt).
    // Slack shrinks from 268 pt to 200 pt via SetStyle alone (no create/destroy/SetChildren).
    r.act("append", vec![]).unwrap();
    lay_out(&mut r);
    let existing_slack = slack_view(&r).expect("leading slack spacer");
    let existing_slack_key = r.kernel().node(existing_slack).unwrap().key;
    let rev_before = r.collections()[0].revision;
    assert_eq!(slack_height(&r), Some(268.0));
    let receipt = r
        .measure_laid_out_rows()
        .unwrap()
        .expect("underflow shrink emits a slack spacer receipt");
    assert!(receipt.created.is_empty());
    assert!(receipt.destroyed.is_empty());
    assert_eq!(receipt.touched, vec![existing_slack_key]);
    assert!(r.collections()[0].revision > rev_before);
    lay_out(&mut r);
    assert_eq!(slack_height(&r), Some(200.0));
    assert_eq!(
        frame_of(&r, "row-1").y + frame_of(&r, "row-1").height,
        400.0
    );

    // 2. Idempotence: a second pass after re-layout emits nothing and leaves revision unchanged.
    let rev_settled = r.collections()[0].revision;
    assert!(r.measure_laid_out_rows().unwrap().is_none());
    assert_eq!(r.collections()[0].revision, rev_settled);

    // 3. Underflow -> overflow transition: append rows until measured total (500) > port (400).
    let mut saw_destroy = false;
    for _ in 0..3 {
        r.act("append", vec![]).unwrap();
        lay_out(&mut r);
        if let Some(receipt) = r.measure_laid_out_rows().unwrap() {
            lay_out(&mut r);
            if !receipt.destroyed.is_empty() {
                assert_eq!(receipt.destroyed, vec![existing_slack_key]);
                assert!(receipt.touched.contains(&feed_key));
                assert!(slack_view(&r).is_none());
                saw_destroy = true;
            }
        }
    }
    assert!(saw_destroy, "overflow transition must destroy slack spacer");
    assert_eq!(r.collections()[0].total_extent, 500.0);
    assert!(slack_view(&r).is_none());
    assert_eq!(frame_of(&r, "row-0").y, 0.0);
    let rev_overflow = r.collections()[0].revision;
    assert!(r.measure_laid_out_rows().unwrap().is_none());
    assert_eq!(r.collections()[0].revision, rev_overflow);

    // 4. Overflow -> underflow transition: shrink rows in place from 100 pt to 40 pt (total 200 < 400).
    r.act("shrink", vec![]).unwrap();
    lay_out(&mut r);
    assert!(slack_view(&r).is_none());
    let rev_before_create = r.collections()[0].revision;
    let receipt = r
        .measure_laid_out_rows()
        .unwrap()
        .expect("overflow -> underflow creates a slack spacer");
    let created_slack = slack_view(&r).expect("slack spacer created");
    let created_key = r.kernel().node(created_slack).unwrap().key;
    assert_eq!(receipt.created, vec![created_key]);
    assert!(receipt.destroyed.is_empty());
    assert!(receipt.touched.contains(&feed_key));
    assert_eq!(
        r.kernel().node(feed).unwrap().children().first().copied(),
        Some(created_slack),
        "created slack spacer must be first child"
    );
    assert!(r.collections()[0].revision > rev_before_create);
    lay_out(&mut r);
    assert_eq!(slack_height(&r), Some(200.0));
    assert_eq!(
        frame_of(&r, "row-4").y + frame_of(&r, "row-4").height,
        400.0
    );
    let rev_after_create = r.collections()[0].revision;
    assert!(r.measure_laid_out_rows().unwrap().is_none());
    assert_eq!(r.collections()[0].revision, rev_after_create);

    // 5. Non-align-content="end" list: measuring a tall appended row returns Ok(None) (zero ops).
    let plain_plan = contract::compile(&APP.replace(r#" align-content="end""#, "")).unwrap();
    let mut plain = Runner::boot(
        plain_plan,
        NoData,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let plain_root = plain.roots()[0];
    let plain_feed = plain.collections()[0].view;
    plain
        .kernel_mut()
        .compute_layout(plain_root, Offer::definite(300.0, 400.0))
        .unwrap();
    assert!(plain.measure_laid_out_rows().unwrap().is_none());
    let snap = plain.collections().pop().unwrap();
    plain
        .collection_feedback(CollectionFeedback {
            view: plain_feed,
            revision: snap.revision,
            scroll_sequence: 1,
            offset: 0.0,
            port_main: 400.0,
            port_cross: 300.0,
            cross: 300.0,
            padding: [0.0, 0.0],
            measurements: vec![],
            focus_view: None,
            interaction_view: None,
        })
        .unwrap();
    plain.act("append", vec![]).unwrap();
    plain
        .kernel_mut()
        .compute_layout(plain_root, Offer::definite(300.0, 400.0))
        .unwrap();
    assert!(plain.measure_laid_out_rows().unwrap().is_none());
    let rev = plain.collections()[0].revision;
    assert!(plain.measure_laid_out_rows().unwrap().is_none());
    assert_eq!(plain.collections()[0].revision, rev);
}

#[test]
fn measure_laid_out_rows_defers_outer_list_until_nested_slack_settles() {
    struct NoData;
    impl DataSource for NoData {
        fn query(&mut self, name: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(name.into()))
        }
    }
    const APP: &str = r#"component App
  state innerCount = 1
  action append
    innerCount = innerCount + 1
  view
    column width=300 height=400 display="flex" flex-direction="column"
      list id="outer" testId="outer" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 flex=1 min-height=0
        for g in range(1) key=g
          column testId=`outer-row-${g}`
            list id="inner" testId="inner" appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 min-height=200 max-height=300
              for i in range(innerCount) key=i
                box height=100 testId=`inner-row-${i}`
"#;
    let plan = contract::compile(APP).unwrap();
    let mut r = Runner::boot(
        plan,
        NoData,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap();
    let root = r.roots()[0];
    let id_of = |r: &Runner<NoData>, name: &str| {
        let k = r.kernel();
        k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
    };
    let lay_out = |r: &mut Runner<NoData>| {
        r.kernel_mut()
            .compute_layout(root, Offer::definite(300.0, 400.0))
            .unwrap();
    };
    let send_port = |r: &mut Runner<NoData>, view: exact_kernel::ViewId, port_main: f64| {
        let rev = r
            .collections()
            .into_iter()
            .find(|c| c.view == view)
            .unwrap()
            .revision;
        r.collection_feedback(CollectionFeedback {
            view,
            revision: rev,
            scroll_sequence: 1,
            offset: 0.0,
            port_main,
            port_cross: 300.0,
            cross: 300.0,
            padding: [0.0, 0.0],
            measurements: vec![],
            focus_view: None,
            interaction_view: None,
        })
        .unwrap();
    };
    let outer = id_of(&r, "outer");
    let inner = id_of(&r, "inner");
    lay_out(&mut r);
    assert!(r.measure_laid_out_rows().unwrap().is_none());
    send_port(&mut r, inner, 200.0);
    send_port(&mut r, outer, 400.0);
    lay_out(&mut r);
    assert!(r.measure_laid_out_rows().unwrap().is_none());

    // Appending a 100 pt inner row (32 pt estimate) gives a temporary 268 pt inner height.
    // Pass 1 must settle only the inner slack spacer without recording 268 pt on the outer list.
    r.act("append", vec![]).unwrap();
    lay_out(&mut r);
    let inner_receipt = r
        .measure_laid_out_rows()
        .unwrap()
        .expect("inner slack destruction emits a receipt");
    assert!(!inner_receipt.destroyed.is_empty());
    let outer_snap = r
        .collections()
        .into_iter()
        .find(|c| c.view == outer)
        .unwrap();
    assert_eq!(
        outer_snap.rows[0].size, 200.0,
        "outer list must not measure the transient 268 pt enclosing row"
    );

    // After re-layout, inner is settled at 200 pt and outer settles at 200 pt with no further ops.
    lay_out(&mut r);
    assert!(r.measure_laid_out_rows().unwrap().is_none());
    let outer_snap = r
        .collections()
        .into_iter()
        .find(|c| c.view == outer)
        .unwrap();
    assert_eq!(outer_snap.rows[0].size, 200.0);
    let outer_row = r.kernel().node(outer_snap.rows[0].view).unwrap().frame;
    assert_eq!((outer_row.y, outer_row.height), (200.0, 200.0));
}

/// Measuring syncs the slack to the last report's port, or to the smaller port the
/// list's box has since shrunk to (its rows, its `min-height` or a flex sibling
/// moved it): a box its rows alone size holds no slack, and slack never holds a box
/// open past its `min-height`. A box a flex sibling grew is filled once the host
/// reports its port.
#[test]
fn measure_laid_out_rows_fills_the_smaller_of_the_reported_and_laid_out_ports() {
    struct NoData;
    impl DataSource for NoData {
        fn query(&mut self, name: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(name.into()))
        }
    }
    const AUTO: &str = "min-height=minHeight max-height=300";
    const FLEX: &str = "flex=1 min-height=0";
    /// Rows, the list's sizing, row height, min-height and footer before and after
    /// the commit, and the list's box and slack, 0 for none, before it, once measured
    /// and once the host has reported its port.
    type Case = (u32, &'static str, [[u32; 2]; 3], [(f32, f32); 3]);
    #[rustfmt::skip]
    const CASES: &[Case] = &[
        (2, AUTO, [[100, 40], [0, 0], [0, 0]], [(200., 0.), (80., 0.), (80., 0.)]),
        (2, AUTO, [[100, 40], [150, 150], [0, 0]], [(200., 0.), (150., 70.), (150., 70.)]),
        (1, AUTO, [[100, 40], [200, 150], [0, 0]], [(200., 100.), (150., 110.), (150., 110.)]),
        (2, AUTO, [[40, 55], [150, 150], [0, 0]], [(150., 70.), (150., 40.), (150., 40.)]),
        (1, FLEX, [[100, 40], [0, 0], [40, 80]], [(360., 260.), (320., 280.), (320., 280.)]),
        (1, FLEX, [[100, 40], [0, 0], [100, 40]], [(300., 200.), (360., 260.), (360., 320.)]),
    ];
    for &(rows, sizing, [[row0, row1], [min0, min1], [foot0, foot1]], shown) in CASES {
        let [before, measured, reported] = shown;
        let app = format!(
            r#"component App
  state rowHeight = {row0}
  state minHeight = {min0}
  state footer = {foot0}
  action change
    rowHeight = {row1}
    minHeight = {min1}
    footer = {foot1}
  view
    column width=300 height=400 display="flex" flex-direction="column"
      list appearance="none" virtualized=true align-content="end" scroll-start="end" scrollFollowEnd=true estimated-item-height=32 {sizing}
        for i in range({rows}) key=i
          box height=rowHeight
      box height=footer flex-shrink=0
"#
        );
        let mut r = Runner::boot(
            contract::compile(&app).unwrap(),
            NoData,
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap();
        let root = r.roots()[0];
        let list = r.collections()[0].view;
        let lay_out = |r: &mut Runner<NoData>| {
            r.kernel_mut()
                .compute_layout(root, Offer::definite(300.0, 400.0))
                .unwrap();
            let k = r.kernel();
            let slack = (k.node(list).unwrap().children().into_iter())
                .find(|&v| k.is_collection_slack(v))
                .map_or(0.0, |v| k.node(v).unwrap().frame.height);
            (k.node(list).unwrap().frame.height, slack)
        };
        // The host's report of the port it laid out, as the list's box
        let report = |r: &mut Runner<NoData>, scroll_sequence: u64| {
            let revision = r.collections()[0].revision;
            let port_main = f64::from(r.kernel().node(list).unwrap().frame.height);
            r.collection_feedback(CollectionFeedback {
                view: list,
                revision,
                scroll_sequence,
                offset: 0.0,
                port_main,
                port_cross: 300.0,
                cross: 300.0,
                padding: [0.0, 0.0],
                measurements: vec![],
                focus_view: None,
                interaction_view: None,
            })
            .unwrap();
        };
        let case =
            format!("{rows} x {row0}->{row1}, {sizing} {min0}->{min1}, footer {foot0}->{foot1}");
        assert_eq!(lay_out(&mut r), (before.0, 0.0), "{case}");
        assert!(r.measure_laid_out_rows().unwrap().is_none(), "{case}");
        report(&mut r, 1);
        assert_eq!(lay_out(&mut r), before, "{case}");
        assert!(r.measure_laid_out_rows().unwrap().is_none(), "{case}");

        r.act("change", vec![]).unwrap();
        lay_out(&mut r);
        let receipt = r.measure_laid_out_rows().unwrap();
        assert_eq!(receipt.is_some(), measured.1 != before.1, "{case}");
        assert_eq!(lay_out(&mut r), measured, "{case}");
        assert!(r.measure_laid_out_rows().unwrap().is_none(), "{case}");

        report(&mut r, 2);
        assert_eq!(lay_out(&mut r), reported, "{case}");
        assert!(r.measure_laid_out_rows().unwrap().is_none(), "{case}");
    }
}
