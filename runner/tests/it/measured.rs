//! A host that sets facts one commit each puts one back against what layout made of the facts
//! before it applied (`Runner::measured`): the commit that restores it reads each geometry row as
//! it stood with it, a row asleep then included, and the layout's return delivers no geometry.

use super::geometry_delivery::NoData;
use exact_kernel::{Kernel, Offer, Rect};
use exact_runner::{agent, Event, Fold, Pointer, Posture, Preferences, Runner};

/// `bad` refuses a fine pointer beside a box taller than 20: a pair that never stands, since the
/// box is 40 only for a coarse one. `slept` reads the box only while the pointer is coarse.
const APP: &str = "shape Viewport
  pointer: string
shape Rect
  height: number
shape Geom
  generation: number
  frame: option<Rect>
component App
  state zero = 0
  state resizes = 0
  state taps = 0
  resource v = exactViewport() as shape Viewport
  resource g = exactGeometry(\"box\") as shape Geom
  resource slept = exactGeometry(\"box\") when v.pointer == \"coarse\" as shape Geom
  derive h = match g.frame { case some(f) => f.height, case none => 0 }
  derive kept = match slept.frame { case some(f) => f.height, case none => 0 }
  action noop
    zero = 0
  action tap
    taps = taps + 1
  action fit(w: number, hh: number, r: DOMRectReadOnly)
    resizes = resizes + 1
  task bad when v.pointer == \"fine\" and h > 20 key=(1 / zero)
    after(100, noop)
  task badKept when v.pointer == \"fine\" and kept > 20 key=(1 / zero)
    after(100, noop)
  view
    column
      box id=\"box\" width=40 height=(v.pointer == \"coarse\" ? 40 : 10) flex-shrink=0 resize=fit
      button press=tap testId=\"tap\"
        text \"tap\"
      text `${g.generation} ${taps}` testId=\"generation\"
";

/// `tall` reads the box through a list whose one member is there only for a fine pointer.
const LIST: &str = "shape Viewport
  pointer: string
shape Rect
  height: number
shape Geom
  frame: option<Rect>
component App
  state zero = 0
  resource v = exactViewport() as shape Viewport
  derive ids = v.pointer == \"fine\" ? [\"box\"] : []
  resource gs = exactGeometry(id) for id in ids as shape Geom
  derive tall = gs.map(g => match g.frame { case some(f) => f.height, case none => 0 }).filter(h => h > 20).length
  action noop
    zero = 0
  task bad when v.pointer == \"fine\" and tall > 0 key=(1 / zero)
    after(100, noop)
  view
    column
      box id=\"box\" width=40 height=(v.pointer == \"coarse\" ? 400 : 10) flex-shrink=0
";

/// `seg` is as wide as the first viewport segment, or 40 without one. Nothing reads
/// `exactViewport()`, so a fold asks no reader again.
const FOLD: &str = "shape Rect
  width: number
shape Geom
  generation: number
  frame: option<Rect>
component App
  resource g = exactGeometry(\"seg\") as shape Geom
  derive w = match g.frame { case some(f) => f.width, case none => 0 }
  view
    column
      box id=\"seg\" width=\"env(viewport-segment-width 0 0, 40px)\" height=10 flex-shrink=0
      text `${g.generation} ${w}` testId=\"out\"
";

/// `g` reads `a` for a fine pointer and `b` for a coarse one; `bad` refuses a fine pointer
/// whose answer is not current.
const RETARGET: &str = "shape Viewport
  pointer: string
shape Geom
  generation: number
component App
  state zero = 0
  resource v = exactViewport() as shape Viewport
  resource g = exactGeometry(v.pointer == \"fine\" ? \"a\" : \"b\") as shape Geom
  action noop
    zero = 0
  task bad when v.pointer == \"fine\" and !current(g) key=(1 / zero)
    after(100, noop)
  view
    column
      box id=\"a\" width=40 height=10
      box id=\"b\" width=40 height=20
";

/// `Child` reads `a` for the fine pointer its parent passes and `b` for a coarse one; `a` is 10
/// tall for a fine pointer and `b` always 400. `bad` refuses a fine pointer beside 400, a pair
/// that never stands. Used inside a region, each instance owns its request.
const CHILD: &str = "shape Viewport
  pointer: string
shape Rect
  height: number
shape Geom
  frame: option<Rect>
component App
  state open = true
  resource v = exactViewport() as shape Viewport
  view
    column
      box id=\"a\" width=40 height=(v.pointer == \"coarse\" ? 400 : 10) flex-shrink=0
      box id=\"b\" width=40 height=400 flex-shrink=0
      if open
        Child(pointer=v.pointer)
component Child
  props
    pointer: string
  state zero = 0
  resource g = exactGeometry(pointer == \"fine\" ? \"a\" : \"b\") as shape Geom
  derive h = match g.frame { case some(f) => f.height, case none => 0 }
  action noop
    zero = 0
  task bad when pointer == \"fine\" and h > 20 key=(1 / zero)
    after(100, noop)
  view
    text `${h}` testId=\"h\"
";

fn boot() -> Runner<NoData> {
    boot_app(APP)
}

fn boot_app(app: &str) -> Runner<NoData> {
    let plan = contract::compile(app).unwrap();
    let kernel = Kernel::with_monospace();
    Runner::boot(plan, NoData, kernel, Default::default(), "/").unwrap()
}

/// Lays out and delivers the geometry facts until they rest, then notes each resize due as
/// delivered: how many deliveries committed, and how many resizes were due.
fn settle(r: &mut Runner<NoData>) -> (usize, usize) {
    for delivered in 0..16 {
        let root = r.roots()[0];
        (r.kernel_mut())
            .compute_layout(root, Offer::definite(400.0, 800.0))
            .unwrap();
        if r.refresh_geometry().unwrap().is_none() {
            let due = r.resize_due(0);
            for &(view, rect, _) in &due {
                assert!(r.resize_delivered(view, rect));
            }
            return (delivered, due.len());
        }
    }
    panic!("the geometry facts did not rest");
}

fn with_pointer(r: &Runner<NoData>, pointer: Pointer) -> Preferences {
    Preferences {
        pointer,
        ..r.viewport().preferences
    }
}

/// The text of the node whose `testId` is `test_id`.
fn text(r: &Runner<NoData>, test_id: &str) -> String {
    let tree = agent::tree(r);
    let key = format!("\"testId\":\"{test_id}\"");
    let node = tree.split("{\"id\":").find(|n| n.contains(&key)).unwrap();
    let at = node.find("\"text\":\"").unwrap() + 8;
    node[at..].split('"').next().unwrap().to_string()
}

/// Folds the 400-wide page into `cols` even columns with no gap, as a host tells the kernel its
/// segments and the runner its fold: whether the runner committed.
fn fold(r: &mut Runner<NoData>, posture: Posture, cols: u32) -> bool {
    let width = 400.0 / cols as f32;
    // One segment is no segment: CSS defines no segment variable for it.
    let rects = (0..cols).filter(|_| cols > 1).map(|c| Rect {
        x: c as f32 * width,
        y: 0.0,
        width,
        height: 800.0,
    });
    (r.kernel_mut().set_segments(cols as u8, 1, rects.collect())).unwrap();
    let fold = Fold {
        posture,
        cols,
        rows: 1,
    };
    r.set_fold(fold).unwrap().is_some()
}

fn tap(r: &mut Runner<NoData>) {
    let key = r.kernel().find_by_test_id("tap")[0];
    let button = r.kernel().node_by_key(key).unwrap().id;
    r.dispatch(button, Event::Press).unwrap();
}

#[test]
fn a_fact_put_back_reads_the_geometry_that_stood_with_it() {
    let mut r = boot();
    assert_eq!(
        settle(&mut r),
        (1, 1),
        "the box is observed from its first layout"
    );
    let before = r.measured();
    let fine = r.viewport().preferences;
    r.set_preferences(with_pointer(&r, Pointer::Coarse))
        .unwrap();
    assert_eq!(settle(&mut r), (1, 1), "the box grew to 40");

    // Put back alone, the fact's commit reads the 40 a later layout made, which `slept`, asleep
    // again, keeps too: the app refuses the pair (fine, 40) that never stood.
    assert!(r.set_preferences(fine).is_err());
    assert_eq!(r.viewport().preferences.pointer, Pointer::Coarse);

    r.hold_measured(Some(&before));
    r.set_preferences(fine).unwrap();
    r.restore_measured(before);
    assert_eq!(r.viewport().preferences, fine);
    assert_eq!(
        settle(&mut r),
        (0, 1),
        "the box's return to 10 delivers no geometry, and the resize observer reports it"
    );
}

/// A hold that no commit took asks nothing of a later one: a tap after it reads the geometry
/// generation the facts stood at.
#[test]
fn a_hold_no_commit_took_leaves_nothing_behind() {
    let mut r = boot();
    settle(&mut r);
    let before = r.measured();
    let shown = text(&r, "generation");
    r.hold_measured(Some(&before));
    r.restore_measured(before);
    tap(&mut r);
    assert_eq!(settle(&mut r), (0, 0));
    let generation = shown.split(' ').next().unwrap();
    assert_eq!(text(&r, "generation"), format!("{generation} 1"));
}

/// A list member that a fact's return brings back settles from the state it held with that
/// fact, not from the layout a later fact made.
#[test]
fn a_list_member_a_fact_brings_back_reads_the_geometry_that_stood_with_it() {
    let mut r = boot_app(LIST);
    settle(&mut r);
    let before = r.measured();
    let fine = r.viewport().preferences;
    r.set_preferences(with_pointer(&r, Pointer::Coarse))
        .unwrap();
    settle(&mut r);

    // Asked anew, the member would read the 400 the coarse layout left: the pair (fine, 400)
    // that never stood, which `bad` refuses.
    r.hold_measured(Some(&before));
    r.set_preferences(fine).unwrap();
    r.restore_measured(before);
}

/// A fact put back that no reader reads still commits while a held row shows another state: the
/// fold's own commit settles the box's row as it stood, and the layout's return delivers nothing.
#[test]
fn a_fact_no_reader_reads_commits_to_settle_the_geometry_it_held() {
    let mut r = boot_app(FOLD);
    settle(&mut r);
    let (before, shown) = (r.measured(), text(&r, "out"));
    assert!(!fold(&mut r, Posture::Folded, 2), "no reader asked again");
    assert_eq!(
        settle(&mut r).0,
        1,
        "a delivery answers the segment's width"
    );
    assert_ne!(text(&r, "out"), shown);

    r.hold_measured(Some(&before));
    assert!(fold(&mut r, Posture::Continuous, 1));
    r.restore_measured(before);
    assert_eq!(text(&r, "out"), shown);
    assert_eq!(settle(&mut r), (0, 0));
    assert_eq!(text(&r, "out"), shown);
}

/// Where the host marks inputs, the commit that puts a fact back reads each row's publication as
/// it stood with that fact, so `current` answers as it did then.
#[test]
fn a_fact_put_back_reads_the_publication_that_stood_with_it() {
    let mut r = boot_app(RETARGET);
    r.mark_inputs(true);
    settle(&mut r);
    let before = r.measured();
    let fine = r.viewport().preferences;
    r.set_preferences(with_pointer(&r, Pointer::Coarse))
        .unwrap();
    assert_eq!(settle(&mut r).0, 1, "a delivery publishes b");

    r.hold_measured(Some(&before));
    r.set_preferences(fine).unwrap();
    r.restore_measured(before);
    assert_eq!(settle(&mut r), (0, 0));
}

/// A child's instance whose arguments a fact moves settles from the arguments and answer it held
/// with that fact: asked by the arguments the coarse render left, then again by its own once the
/// render passes the fine pointer, it would read the 400 the coarse layout left for `a`.
#[test]
fn a_child_whose_query_a_fact_moves_reads_the_geometry_that_stood_with_it() {
    let mut r = boot_app(CHILD);
    settle(&mut r);
    assert_eq!(text(&r, "h"), "10");
    let before = r.measured();
    let fine = r.viewport().preferences;
    r.set_preferences(with_pointer(&r, Pointer::Coarse))
        .unwrap();
    settle(&mut r);
    assert_eq!(text(&r, "h"), "400");

    r.hold_measured(Some(&before));
    r.set_preferences(fine).unwrap();
    r.restore_measured(before);
    assert_eq!(text(&r, "h"), "10");
    assert_eq!(settle(&mut r), (0, 0));
}
