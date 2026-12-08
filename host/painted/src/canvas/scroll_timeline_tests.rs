//! A shift moves the kept drawing only while the presented values its
//! picture painted stand: a scroll that moves a scroll or view timeline's
//! sampled consumer repaints, one the reader follows does not, and a row
//! that mounts with a static shape does not. A stream that places no group
//! for a followed scroller holds its consumer where the engine has it.
use super::super::tracks::Tracks;
use super::tests::{boot, named, paint};
use super::Painted;
use crate::presenter::{PainterChoice, Presenter};
use exact_runner::{DataError, DataSource, Event, Value};

/// A bar the scroller `list` drives, and a scroller `other` that drives nothing.
const BAR: &str = r##"keyframes progress
  from opacity=0.2
  to opacity=1

component App
  view
    box timeline-scope="--read" width=200 height=200 position="relative"
      box testId="bar" width=200 height=10 background-color="#2563eb" animation="progress 1s linear both" animation-timeline="--read"
      scroll testId="list" scroll-timeline="--read y" width=200 height=95
        box height=600 flex-shrink=0
      scroll testId="other" width=200 height=95
        box height=600 flex-shrink=0
"##;

/// Lowering on or off, with rows on in the host and its painter, whatever
/// the environment booted.
fn pin_lowering(p: &mut Presenter<()>, on: bool) {
    p.host_mut().pin_lowering(on);
    p.brush.pin_rows();
}

#[test]
fn a_reader_scroll_that_moves_a_scroll_timeline_consumer_repaints() {
    let mut p = boot(&crate::test_plan(BAR));
    pin_lowering(&mut p, false);
    paint(&mut p);
    let (list, other, bar) = (named(&p, "list"), named(&p, "other"), named(&p, "bar"));
    let mut painted = Painted::capture(&p).unwrap();
    p.reader_under(30., 50., 1.);
    p.reader_under(30., 150., 1.);
    p.reader_scrollers(&painted.groups, 1.).unwrap();
    assert!(p.reader_places_group(list, 1.) && p.reader_places_group(other, 1.));

    assert_eq!(p.reader_scrolled(other, (0., 80.), 0), Some((0., 80.)));
    assert!(
        painted.shift(&mut p, None, 1., true).is_some(),
        "the reader moves a scroller no timeline reads"
    );

    let opacity = p.host().presented(bar).opacity;
    assert_eq!(p.reader_scrolled(list, (0., 100.), 0), Some((0., 100.)));
    assert!((p.host().presented(bar).opacity - opacity).abs() > 0.05);
    assert!(painted.shift(&mut p, None, 1., true).is_none());
    assert!(painted.shift(&mut p, None, 1., false).is_none());
}

/// A consumer the reader follows (LLP 1057.003 D5): its paint carries
/// tracks on its scroller's offset, and a reader scroll of that scroller
/// moves the kept drawing while Rust's engine still seeks the consumer.
#[test]
fn a_reader_scroll_moves_a_lowered_consumer_without_a_repaint() {
    let source = BAR
        .replace("  view\n", "  state shown = false\n  action show\n    shown = true\n  view\n")
        .replace(
            "      box testId=\"bar\"",
            "      if shown\n        box testId=\"bar\"",
        )
        .replace(
            "      scroll testId=\"other\"",
            "      button testId=\"show\" press=show width=20 height=20\n      scroll testId=\"other\"",
        );
    let mut p = boot(&crate::test_plan(&source));
    pin_lowering(&mut p, true);
    paint(&mut p);
    p.tap(named(&p, "show")).unwrap();
    let mut ops = paint(&mut p);
    let (list, bar) = (named(&p, "list"), named(&p, "bar"));
    let key = p.host().kernel().node(bar).unwrap().key;
    assert_ne!(p.host().lowered_mask(key), 0);
    let groups = super::super::GROUPS.with(|g| g.borrow().clone());
    Tracks::default().send(&p, 0, &groups, &mut ops);
    let sent = sent(&ops);
    let [words] = &sent[..] else {
        panic!("one layer's tracks: {sent:?}")
    };
    assert_eq!(
        (words[2], words[9], words[10]),
        (2, list, 0),
        "on list's offset down"
    );

    let mut painted = Painted::capture(&p).unwrap();
    p.reader_under(30., 50., 1.);
    p.reader_scrollers(&painted.groups, 1.).unwrap();
    assert!(p.reader_places_group(list, 1.));
    let node = exact_kernel::motion::motion_node(key);
    let seek = |p: &Presenter<()>| p.host().engine().animation_plays(node)[0].hold;
    let (opacity, held) = (p.host().presented(bar).opacity, seek(&p));
    assert_eq!(p.reader_scrolled(list, (0., 100.), 0), Some((0., 100.)));
    assert_ne!(
        seek(&p),
        held,
        "the engine follows the scroll for Rust's reads"
    );
    assert_eq!(
        p.host().presented(bar).opacity,
        opacity,
        "and paints none of it"
    );
    assert!(
        painted.shift(&mut p, None, 1., true).is_some(),
        "the reader moves the scroller and the consumer with it"
    );
}

/// Each layer's tracks a stream carries.
fn sent(ops: &[u32]) -> Vec<Vec<u32>> {
    let mut at = 0;
    let mut sent = Vec::new();
    while at < ops.len() {
        let next = super::super::stream::end(ops, at).unwrap();
        if ops[at] == super::super::layer::TRACKS {
            sent.push(ops[at + 3..next].to_vec());
        }
        at = next;
    }
    sent
}

/// Each layer's tracks a stream carries: the first track's mode and hold.
fn modes(ops: &[u32]) -> Vec<(u32, f32)> {
    let sent = sent(ops).into_iter();
    sent.map(|w| (w[2], f32::from_bits(w[3]))).collect()
}

/// A consumer the reader plays whose scroller a paint gives no group (here,
/// its rows are inside a box's layer): the paint holds its plays where the
/// engine has them, and the next paint where the scroll has moved them.
#[test]
fn a_paint_without_a_followed_scrollers_group_holds_its_consumer() {
    let mut p = boot(&crate::test_plan(
        r##"keyframes progress
  from opacity=0.2
  to opacity=1

keyframes pulse
  from opacity=0.5
  to opacity=1

component App
  state shown = false
  action show
    shown = true
  view
    box timeline-scope="--read" width=200 height=200 position="relative"
      button testId="show" press=show width=20 height=20
      if shown
        box testId="bar" width=200 height=10 animation="progress 1s linear both" animation-timeline="--read" animation-range="0px 300px"
        box animation="pulse 100s linear both"
          scroll testId="list" scroll-timeline="--read y" width=200 height=95
            box height=600 flex-shrink=0
"##,
    ));
    pin_lowering(&mut p, true);
    paint(&mut p);
    p.tap(named(&p, "show")).unwrap();
    let mut tracks = Tracks::default();
    let (list, bar) = (named(&p, "list"), named(&p, "bar"));
    let key = p.host().kernel().node(bar).unwrap().key;
    assert_ne!(p.host().lowered_mask(key), 0);
    let node = exact_kernel::motion::motion_node(key);
    let hold = |p: &Presenter<()>| p.host().engine().animation_plays(node)[0].hold.unwrap();
    let mut held = Vec::new();
    for scroll in [false, true] {
        if scroll {
            p.wheel_at(100., 80., 0., 100.);
        }
        let mut ops = paint(&mut p);
        let groups = super::super::GROUPS.with(|g| g.borrow().clone());
        assert!(!groups.iter().any(|(id, _)| *id == list), "{groups:?}");
        tracks.send(&p, 0, &groups, &mut ops);
        let modes = modes(&ops);
        assert!(modes.contains(&(1, hold(&p) as f32)), "held: {modes:?}");
        assert!(!modes.iter().any(|(mode, _)| *mode == 2), "{modes:?}");
        held.push(hold(&p));
    }
    assert!(held[1] > held[0], "the scroll moved them: {held:?}");
}

/// An agent reads what the screen shows of a consumer the reader fades: the
/// engine's opacity at the scroller's offset, where the layer keeps its base
/// (LLP 1057.003 D5), and no more than 1 where an easing overshoots.
#[test]
fn an_agent_reads_a_lowered_consumers_opacity_from_the_engine() {
    for (easing, overshoots) in [("linear", false), ("cubic-bezier(0.5,2,0.5,2)", true)] {
        let mut p = boot(&crate::test_plan(&format!(
            r##"keyframes fade
  from opacity=0
  to opacity=1

component App
  state shown = false
  action show
    shown = true
  view
    box timeline-scope="--read" width=200 height=200
      button testId="show" press=show width=20 height=20
      if shown
        box testId="bar" width=100 height=10 -exact-layout-transition="1s linear" animation="fade 1s {easing} both" animation-timeline="--read" animation-range="0px 200px"
      scroll testId="list" scroll-timeline="--read y" width=200 height=100
        box height=600 flex-shrink=0
"##
        )));
        pin_lowering(&mut p, true);
        paint(&mut p);
        p.tap(named(&p, "show")).unwrap();
        let (list, bar) = (named(&p, "list"), named(&p, "bar"));
        let key = p.host().kernel().node(bar).unwrap().key;
        assert_ne!(p.host().lowered_mask(key), 0, "{easing}");
        p.wheel_at(100., 80., 0., 100.);
        paint(&mut p);
        let at = p.scroll_offsets()[&list].1;
        assert!(at > 0.0 && at < 200.0, "{at}");
        let reply = crate::agent::handle(&mut p, r#"{"op":"state"}"#);
        let state: serde_json::Value = serde_json::from_str(&reply).unwrap();
        let presence = state["presence"].as_array().unwrap().iter();
        let [shown] = &presence.filter(|b| b["id"] == bar).collect::<Vec<_>>()[..] else {
            panic!("one bar: {}", state["presence"])
        };
        let opacity = shown["opacity"].as_f64().unwrap() as f32;
        let node = exact_kernel::motion::motion_node(key);
        let one = exact_motion::Value::scalar(1.0);
        let engine = (p.host().engine()).animated(node, exact_motion::Property::Opacity, one);
        let engine = engine.unwrap().x as f32;
        assert_eq!(engine > 1.0, overshoots, "{easing}: {engine} at {at}");
        if !overshoots {
            assert!((opacity - at / 200.0).abs() < 1e-4, "{opacity} at {at}");
        }
        assert_eq!(opacity, engine.clamp(0.0, 1.0), "{easing} at {at}");
        assert_eq!(p.host().presented(bar).opacity, 1.0, "the layer's base");
    }
}

#[test]
fn a_scroll_that_moves_a_view_timeline_consumer_repaints() {
    let mut p = boot(&crate::test_plan(
        r##"keyframes reveal
  from opacity=0.2
  to opacity=1

component App
  view
    scroll testId="list" width=200 height=200
      box height=160 flex-shrink=0
      box testId="card" width=200 height=80 background-color="#2563eb" animation="reveal 1s linear both" animation-timeline="view()" animation-range="entry 0% entry 100%" flex-shrink=0
      box height=400 flex-shrink=0
"##,
    ));
    pin_lowering(&mut p, false);
    paint(&mut p);
    let (list, card) = (named(&p, "list"), named(&p, "card"));
    let opacity = p.host().presented(card).opacity;
    let mut painted = Painted::capture(&p).unwrap();
    p.reader_under(30., 50., 1.);
    assert_eq!(p.reader_scrolled(list, (0., 40.), 0), Some((0., 40.)));
    assert!((p.host().presented(card).opacity - opacity).abs() > 0.05);
    assert!(painted.shift(&mut p, None, 1., false).is_none());
}

/// The recording carries the presented values its picture painted, not
/// those a commit during its acknowledgement left.
#[test]
fn a_shift_compares_the_values_its_picture_painted() {
    let mut p = boot(&crate::test_plan(
        r##"keyframes reveal
  from opacity=0.2
  to opacity=1

component App
  state tall = true
  action shrink
    tall = false
  view
    column
      button "Shrink" press=shrink testId="shrink" height=20
      scroll testId="list" width=200 height=100 flex-shrink=0
        box height=(tall ? 300 : 60) flex-shrink=0
        box testId="card" width=200 height=80 background-color="#2563eb" animation="reveal 1s linear both" animation-timeline="view()" animation-range="entry 0% entry 100%" flex-shrink=0
        box height=400 flex-shrink=0
      scroll testId="other" width=200 height=60 flex-shrink=0
        box height=600 flex-shrink=0
"##,
    ));
    pin_lowering(&mut p, false);
    paint(&mut p);
    let (card, other, shrink) = (named(&p, "card"), named(&p, "other"), named(&p, "shrink"));
    let opacity = p.host().presented(card).opacity;
    let frame = p.display_frame().unwrap();
    // The placeholder above the card shortens after the picture was painted.
    assert_eq!(p.host_mut().dispatch_at(shrink, Event::Press, 0.), None);
    assert_eq!(p.after_commit(), None);
    assert!((p.host().presented(card).opacity - opacity).abs() > 0.05);
    assert!(p.display_complete(&frame));
    super::super::FINISHED.with(|f| f.borrow_mut().take());
    let mut painted = Painted::capture(&p).unwrap();
    p.reader_under(30., 150., 1.);
    assert_eq!(p.reader_scrolled(other, (0., 50.), 0), Some((0., 50.)));
    assert!(painted.shift(&mut p, None, 1., false).is_none());
}

#[derive(Default)]
struct Rows;
impl DataSource for Rows {
    fn query(&mut self, _: &str, args: &[Value]) -> Result<Value, DataError> {
        let (first, count) = match args {
            [Value::Number(first), Value::Number(count)] => (*first, *count),
            _ => (0., 400.),
        };
        Ok(Value::list(
            (0..count as u32)
                .map(|n| Value::Number(first + f64::from(n)))
                .collect(),
        ))
    }
}

/// Rows a scroll mounts out of view leave the picture as it was (the quiet
/// epoch `refine.rs` keeps shifting through): a static shape's first
/// sample is the geometry a paint would show anyway.
#[test]
fn static_shapes_mounting_out_of_view_leave_the_picture_still() {
    let (mut p, error) = Presenter::boot_with(
        &crate::test_plan(
            r##"component App
  resource rows = rows() as shape number[]
  view
    list virtualized=true width=200 height=200 testId="port"
      for x in rows key=x
        row height=40
          svg width=20 height=20
            circle cx=10 cy=10 r=5 fill="#2563eb"
"##,
        ),
        Rows,
        (200., 200.),
        1.,
        Default::default(),
        PainterChoice::Canvas,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    let frame = p.display_frame().unwrap();
    assert!(p.display_complete(&frame));
    super::super::FINISHED.with(|f| f.borrow_mut().take());
    let painted = Painted::capture(&p).unwrap();
    let epoch = p.host().kernel().epoch();
    p.wheel_at(50., 50., 0., 40.);
    let still = p.still().unwrap();
    let now = p.host().kernel().epoch();
    assert_ne!(now, epoch, "the scroll mounted rows");
    assert!(painted.still.same_at(&still, now));
}
