use super::*;
use std::io::Write;
use std::time::Duration;

const APP: &str = r#"component App
  state zoom = 1
  action zoomTo(value: number)
    zoom = value
  view
    column
      scroll testId="port" width=300 height=300 -exact-min-zoom=0.25 -exact-max-zoom=4 scrollZoom=zoom
        image "photo.png" testId="photo" width=200 height=200
      button "Four" testId="four" press=zoomTo(4)
      button "Two" testId="two" press=zoomTo(2)
      button "One" testId="one" press=zoomTo(1)
"#;

const INK: [u8; 4] = [20, 80, 160, 255];
const CENTRE: (f32, f32) = (150., 150.);

struct AssetsDir(PathBuf);

impl AssetsDir {
    fn new() -> Self {
        let token = getrandom::u64().unwrap();
        let root = std::env::temp_dir().join(format!("exact-zoom-picture-{token:x}"));
        std::fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn png(&self, width: u32, height: u32) {
        let mut encoder = png::Encoder::new(
            std::fs::File::create(self.0.join("photo.png")).unwrap(),
            width,
            height,
        );
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        let row: Vec<_> = (0..width).flat_map(|_| INK).collect();
        let mut stream = writer.stream_writer().unwrap();
        for _ in 0..height {
            stream.write_all(&row).unwrap();
        }
        stream.finish().unwrap();
        writer.finish().unwrap();
    }

    fn boot(&self, source: &str, scale: f32) -> Presenter<()> {
        let (p, error) = Presenter::boot_with(
            &contract::compile(source).unwrap().encode(),
            (),
            (300., 400.),
            scale,
            self.0.clone(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert_eq!(error, None);
        p
    }
}

impl Drop for AssetsDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn named(p: &Presenter<()>, name: &str) -> ViewId {
    let k = p.host.kernel();
    k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
}

fn write_zoom(p: &mut Presenter<()>, button: &str) {
    let id = named(p, button);
    assert_eq!(p.host.dispatch_at(id, Event::Press, p.host.now()), None);
    assert_eq!(p.after_commit(), None);
}

fn size(p: &Presenter<()>) -> (u32, u32) {
    let bitmap = &p.images.bitmaps[&named(p, "photo")];
    (bitmap.width(), bitmap.height())
}

fn wait_for_picture(p: &mut Presenter<()>, expected: (u32, u32)) {
    if p.dirty() {
        p.frame();
    }
    p.wait_images(Duration::from_secs(30));
    assert!(!p.images.pending());
    assert_eq!(size(p), expected);
}

fn paint_picture(p: &mut Presenter<()>) {
    let frame = p.frame();
    let sample = frame
        .pixel(CENTRE.0 as u32, CENTRE.1 as u32)
        .unwrap()
        .demultiply();
    assert_eq!(
        [sample.red(), sample.green(), sample.blue(), sample.alpha()],
        INK
    );
}

fn paint_held(p: &mut Presenter<()>, side: u32, cancelled: u64) {
    paint_picture(p);
    assert_eq!(size(p), (side, side));
    assert_eq!(p.images.stats().cancelled, cancelled);
    assert!(!p.images.pending());
}

fn paint_rest(p: &mut Presenter<()>, side: u32, cancelled: u64) {
    assert!(p.dirty(), "a resting zoom owes a paint");
    paint_picture(p);
    wait_for_picture(p, (side, side));
    paint_picture(p);
    assert_eq!(p.images.stats().cancelled, cancelled);
}

#[test]
fn instant_zoom_writes_follow_raster_size_buckets() {
    let assets = AssetsDir::new();
    assets.png(2000, 2000);
    let mut p = assets.boot(APP, 1.);
    wait_for_picture(&mut p, (256, 256));
    for (button, side, drawn) in [("two", 512, 400.), ("four", 896, 800.)] {
        write_zoom(&mut p, button);
        wait_for_picture(&mut p, (side, side));
        let photo = named(&p, "photo");
        assert_eq!(p.rect_of(photo).unwrap().2, drawn);
    }
}

#[test]
fn a_zoom_at_boot_obeys_the_raster_size_caps() {
    let assets = AssetsDir::new();
    let zoomed = APP.replace("state zoom = 1", "state zoom = 4");
    assets.png(600, 600);
    let mut p = assets.boot(&zoomed, 1.);
    wait_for_picture(&mut p, (600, 600));
    assert_eq!(p.images.stats().cancelled, 0);
    drop(p);

    assets.png(2304, 1152);
    let wider = zoomed.replace("width=200 height=200", "width=600 height=300");
    let mut p = assets.boot(&wider, 1.);
    wait_for_picture(&mut p, (2048, 1024));
    assert_eq!(p.images.stats().cancelled, 0);
}

#[test]
fn a_zoom_below_one_uses_the_layout_box_for_scale_down() {
    let assets = AssetsDir::new();
    assets.png(240, 240);
    let source = APP.replace("state zoom = 1", "state zoom = 0.25").replace(
        "width=200 height=200",
        "width=400 height=400 object-fit=\"scale-down\"",
    );
    let mut p = assets.boot(&source, 2.);
    wait_for_picture(&mut p, (128, 128));
}

#[test]
fn nested_resting_zooms_multiply() {
    let assets = AssetsDir::new();
    assets.png(2000, 2000);
    let source = APP.replace("state zoom = 1", "state zoom = 2").replace(
        "        image",
        "        scroll width=200 height=200 -exact-max-zoom=4 scrollZoom=1.5\n          image",
    );
    let mut p = assets.boot(&source, 1.);
    wait_for_picture(&mut p, (640, 640));
    let photo = named(&p, "photo");
    assert_eq!(p.rect_of(photo).unwrap().2, 600.);
}

#[test]
fn a_fixed_picture_escapes_its_scrollers_zoom() {
    let assets = AssetsDir::new();
    assets.png(600, 600);
    let source = APP.replace("state zoom = 1", "state zoom = 4").replace(
        "width=200 height=200",
        "width=200 height=200 position=\"fixed\" top=0 left=0",
    );
    let mut p = assets.boot(&source, 1.);
    wait_for_picture(&mut p, (256, 256));
    let photo = named(&p, "photo");
    assert_eq!(p.rect_of(photo), Some((0., 0., 200., 200.)));
}

#[test]
fn a_picture_in_a_dialog_escapes_its_scrollers_zoom() {
    let assets = AssetsDir::new();
    assets.png(600, 600);
    let source = APP.replace("state zoom = 1", "state zoom = 4").replace(
        "        image \"photo.png\" testId=\"photo\" width=200 height=200",
        r#"        column
          box width=300 height=300
          dialog id="panel" testId="panel" width=200 height=200 padding=0
            image "photo.png" testId="photo" width=200 height=200"#,
    );
    let mut p = assets.boot(&source, 1.);
    p.serve_overlays();
    let panel = named(&p, "panel");
    let key = p.host.kernel().node(panel).unwrap().key;
    assert!(p.alert_present(Some(key), "panel", None, None, true, 0.));
    wait_for_picture(&mut p, (256, 256));
    let photo = named(&p, "photo");
    assert_eq!(p.rect_of(photo).unwrap().2, 200.);
    assert_eq!(
        p.zooms
            .picture_zoom(p.host.kernel(), &p.brush.alerts, photo),
        1.
    );
}

#[test]
fn a_pinch_keeps_the_picture_until_rest_and_obeys_hysteresis_on_the_way_out() {
    let assets = AssetsDir::new();
    assets.png(2000, 2000);
    let mut p = assets.boot(APP, 1.);
    wait_for_picture(&mut p, (256, 256));
    paint_picture(&mut p);
    let port = named(&p, "port");
    let cancelled = p.images.stats().cancelled;

    p.zoom_pinch_began(port);
    for factor in [2., 2.] {
        p.zoom_pinched(port, factor, CENTRE, CENTRE);
        paint_held(&mut p, 256, cancelled);
    }
    assert_eq!(p.reported_zoom(port), 4.);
    let (decoded, decoding) = std::sync::mpsc::channel();
    let (release, held) = std::sync::mpsc::channel();
    let held = std::sync::Mutex::new(held);
    p.images.observe_decode(move |bitmap| {
        if bitmap.width() == 896 && decoded.send(()).is_ok() {
            let _ = held.lock().unwrap().recv_timeout(Duration::from_secs(30));
        }
    });
    p.zoom_pinch_ended(port);
    assert!(p.dirty(), "a resting pinch owes a paint");
    paint_picture(&mut p);
    decoding.recv_timeout(Duration::from_secs(30)).unwrap();
    assert!(p.images.pending());
    paint_picture(&mut p);
    assert_eq!(size(&p), (256, 256));
    release.send(()).unwrap();
    wait_for_picture(&mut p, (896, 896));
    paint_picture(&mut p);
    assert_eq!(p.images.stats().cancelled, cancelled + 1);

    for (rest, side, requests) in [(2., 896, 1), (1., 256, 2)] {
        p.zoom_pinch_began(port);
        p.zoom_pinched(port, 0.5, CENTRE, CENTRE);
        assert_eq!(p.reported_zoom(port), rest);
        paint_held(&mut p, 896, cancelled + 1);
        p.zoom_pinch_ended(port);
        paint_rest(&mut p, side, cancelled + requests);
    }

    p.zoom_pinch_began(port);
    for factor in [4., 0.25] {
        p.zoom_pinched(port, factor, CENTRE, CENTRE);
        paint_held(&mut p, 256, cancelled + 2);
    }
    p.zoom_pinch_ended(port);
    paint_held(&mut p, 256, cancelled + 2);
}

#[test]
fn wheel_zoom_replaces_the_picture_at_the_last_ticks_deadline() {
    let assets = AssetsDir::new();
    assets.png(2000, 2000);
    let mut p = assets.boot(APP, 1.);
    wait_for_picture(&mut p, (256, 256));
    paint_picture(&mut p);
    let cancelled = p.images.stats().cancelled;
    let wall = std::rc::Rc::new(std::cell::Cell::new(0.));
    let sample = wall.clone();
    p.set_live_clock(Some(std::rc::Rc::new(move || sample.get())));
    for (at, dy) in [(100., -70.), (200., -100.)] {
        wall.set(at);
        assert!(p.wheel_zoom(CENTRE.0, CENTRE.1, dy));
        paint_held(&mut p, 256, cancelled);
        assert_eq!(p.wheel_zoom_due(), Some(at + WHEEL_QUIET_MS));
    }
    let port = named(&p, "port");
    assert_eq!(p.reported_zoom(port), 4.);
    wall.set(349.);
    assert_eq!(p.advance(349.), None);
    paint_held(&mut p, 256, cancelled);
    assert_eq!(p.wake_due_ms(), Some(350.));
    wall.set(350.);
    assert_eq!(p.pump(349.), None);
    assert_eq!(p.host.now(), 349.);
    assert_eq!(p.wheel_zoom_due(), None);
    paint_rest(&mut p, 896, cancelled + 1);
    assert!(p.wake_due_ms().is_none_or(|due| due > 350.));
}

#[test]
fn agent_clock_settle_waits_for_a_wheel_zoom() {
    let plan = crate::test_plan(
        "component App\n  view\n    scroll testId=\"port\" width=300 height=300 -exact-max-zoom=4\n      box width=200 height=200\n",
    );
    let (mut p, error) = Presenter::boot_with(
        &plan,
        (),
        (300., 400.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert_eq!(error, None);
    let port = named(&p, "port");
    let tap = format!(r#"{{"op":"tap","id":{port},"wheel":[0,-100],"modifiers":"Control"}}"#);
    let reply: serde_json::Value =
        serde_json::from_str(&crate::agent::handle(&mut p, &tap)).unwrap();
    assert_eq!(reply["tapped"], port, "{reply}");
    assert_eq!(p.wheel_zoom_due(), Some(WHEEL_QUIET_MS));
    let reply = crate::agent::handle(&mut p, r#"{"op":"clock","settle":true}"#);
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(reply["settled"], true, "{reply}");
    assert_eq!(reply["clock"].as_f64(), Some(WHEEL_QUIET_MS), "{reply}");
    assert_eq!(p.wheel_zoom_due(), None);
}

#[test]
fn a_scroll_handlers_zoom_write_keeps_the_picture_until_the_wheel_rests() {
    let assets = AssetsDir::new();
    assets.png(2000, 2000);
    let source = APP
        .replace(
            "  view\n",
            "  action scrolled(x: number, y: number, e: ScrollEvent)\n    if e.scrollZoom == 2\n      zoom = 3\n  view\n",
        )
        .replace("scrollZoom=zoom", "scrollZoom=zoom scroll=scrolled");
    let mut p = assets.boot(&source, 1.);
    wait_for_picture(&mut p, (256, 256));
    let photo = named(&p, "photo");
    let original = p.images.bitmaps[&photo].clone();
    let port = named(&p, "port");
    let cancelled = p.images.stats().cancelled;
    p.hold_modifier("ControlLeft", true);
    for zoom in [3., 4.] {
        p.wheel_at(CENTRE.0, CENTRE.1, 0., -100. * 2f32.ln());
        assert_eq!(p.host.now(), 0.);
        assert_eq!(p.reported_zoom(port), zoom);
        assert_eq!(p.wheel_zoom_due(), Some(WHEEL_QUIET_MS));
        paint_held(&mut p, 256, cancelled);
        assert!(std::sync::Arc::ptr_eq(&p.images.bitmaps[&photo], &original));
    }
    p.hold_modifier("ControlLeft", false);
    assert_eq!(p.advance(WHEEL_QUIET_MS - 1.), None);
    paint_held(&mut p, 256, cancelled);
    assert!(std::sync::Arc::ptr_eq(&p.images.bitmaps[&photo], &original));
    assert_eq!(p.advance(WHEEL_QUIET_MS), None);
    assert_eq!(p.wheel_zoom_due(), None);
    paint_rest(&mut p, 896, cancelled + 1);
}

#[test]
fn an_animated_zoom_write_replaces_the_picture_only_on_its_final_frame() {
    let assets = AssetsDir::new();
    assets.png(2000, 2000);
    let source = APP.replace(
        "scrollZoom=zoom",
        "scrollZoom=zoom scroll-behavior=\"smooth\"",
    );
    let mut p = assets.boot(&source, 1.);
    wait_for_picture(&mut p, (256, 256));
    paint_picture(&mut p);
    p.set_live_clock(Some(std::rc::Rc::new(|| 0.)));
    let port = named(&p, "port");
    let cancelled = p.images.stats().cancelled;
    write_zoom(&mut p, "four");
    for now in [0., 75., 150., 225., ZOOM_MS - 1.] {
        p.tick(now);
        assert!(p.zooms_moving());
        paint_held(&mut p, 256, cancelled);
    }
    p.tick(ZOOM_MS);
    assert!(!p.zooms_moving());
    assert_eq!(p.reported_zoom(port), 4.);
    paint_rest(&mut p, 896, cancelled + 1);
}

/// Mounts under a live clock so the first authored zoom starts an animation.
#[test]
fn a_scroller_mounting_with_smooth_zoom_decodes_its_picture_once() {
    let assets = AssetsDir::new();
    assets.png(2000, 2000);
    let source = r#"component App
  state shown = false
  action mount
    shown = true
  view
    column
      if shown
        scroll testId="port" width=300 height=300 -exact-max-zoom=4 scrollZoom=4 scroll-behavior="smooth"
          image "photo.png" testId="photo" width=200 height=200
      button "Mount" testId="mount" press=mount
"#;
    let mut p = assets.boot(source, 1.);
    let (decoded, decodes) = std::sync::mpsc::channel();
    p.images.observe_decode(move |bitmap| {
        decoded.send((bitmap.width(), bitmap.height())).unwrap();
    });
    p.set_live_clock(Some(std::rc::Rc::new(|| 0.)));
    write_zoom(&mut p, "mount");
    let port = named(&p, "port");
    assert!(p.zooms_moving());
    assert_eq!(p.reported_zoom(port), 1.);
    wait_for_picture(&mut p, (896, 896));
    for now in [0., 75., 150., 225., ZOOM_MS - 1.] {
        p.tick(now);
        assert!(p.zooms_moving());
        paint_held(&mut p, 896, 0);
    }
    p.tick(ZOOM_MS);
    assert!(!p.zooms_moving());
    assert_eq!(p.reported_zoom(port), 4.);
    paint_held(&mut p, 896, 0);
    assert_eq!(decodes.try_iter().collect::<Vec<_>>(), [(896, 896)]);
}

#[test]
fn a_zoomed_svg_resolves_at_its_layout_size_and_paints_at_the_zoomed_size() {
    let assets = AssetsDir::new();
    std::fs::write(
        assets.0.join("photo.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200">
          <rect width="100" height="200" fill="#ff0000"/>
          <rect x="100" width="100" height="200" fill="#0000ff"/>
        </svg>"##,
    )
    .unwrap();
    let mut p = assets.boot(&APP.replace("photo.png", "photo.svg"), 1.);
    wait_for_picture(&mut p, (200, 200));
    write_zoom(&mut p, "four");
    wait_for_picture(&mut p, (800, 800));
    let frame = p.frame();
    let pixel = |x| {
        let c = frame.pixel(x, 150).unwrap().demultiply();
        [c.red(), c.green(), c.blue()]
    };
    assert_eq!(pixel(75), [255, 0, 0]);
    assert_eq!(pixel(225), [0, 0, 255]);
}

#[test]
fn a_capped_zoomed_svg_paints_both_halves_of_its_css_viewport() {
    let assets = AssetsDir::new();
    std::fs::write(
        assets.0.join("photo.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="800">
          <rect width="400" height="800" fill="#ff0000"/>
          <rect x="400" width="400" height="800" fill="#0000ff"/>
        </svg>"##,
    )
    .unwrap();
    let source = APP
        .replace("photo.png", "photo.svg")
        .replace("width=200 height=200", "width=800 height=800");
    let mut p = assets.boot(&source, 1.);
    wait_for_picture(&mut p, (800, 800));
    // At 1× pan to the middle of the picture, where the 4× write keeps it.
    let port = named(&p, "port");
    p.wheel(port, 250., 250.).unwrap();
    write_zoom(&mut p, "four");
    wait_for_picture(&mut p, (1600, 1600));
    let frame = p.frame();
    for (x, expected) in [(75, [255, 0, 0]), (225, [0, 0, 255])] {
        let c = frame.pixel(x, 150).unwrap().demultiply();
        assert_eq!([c.red(), c.green(), c.blue()], expected);
    }
}

#[test]
fn a_photo_laid_out_zoomed_in_its_stage_is_painted_from_the_part_that_shows() {
    // The app of #3221: the zoom is the picture's laid-out size. Placed by
    // `object-position` in a box with padding and a border, its part is cut
    // where the painter draws it; in a shared element, whose drawing flies
    // apart from its clips (`paint::shared`), it is drawn whole.
    let photo = r#"image "photo.png" testId="photo" object-fit="contain""#;
    let placed = r#"width=(400 * zoom) height=(400 * zoom) object-position="left top" padding=10 border-width=2 border-style="solid""#;
    for (picture, part) in [
        (format!("      {photo} width=(400 * zoom) height=(300 * zoom)"), true),
        (format!("      {photo} {placed}"), true),
        (
            format!(
                "      column sharedElement=\"hero\" flex-shrink=0\n        {photo} width=(400 * zoom) height=(300 * zoom)"
            ),
            false,
        ),
    ] {
        let app = format!(
            r#"component App
  state zoom = 1
  action more
    zoom = zoom * 2
  view
    column overflow="hidden" width="100%" height="100%" press=more testId="stage"
{picture}
"#
        );
        let assets = AssetsDir::new();
        assets.png(4000, 3000);
        let mut p = assets.boot(&app, 1.);
        wait_for_picture(&mut p, (512, 384));
        // 8×: drawn 3200×2400, past the 2,048 px an ordinary decode is.
        for _ in 0..3 {
            write_zoom(&mut p, "stage");
        }
        // The ordinary decode lands, then its part, which the next paint draws.
        for _ in 0..4 {
            if p.dirty() {
                p.frame();
            }
            p.wait_images(Duration::from_secs(30));
        }
        let frame = p.frame();
        let crop = p.images.bitmaps[&named(&p, "photo")].crop();
        if part {
            let full = (crop.full.width, crop.full.height);
            assert!(!crop.whole() && full == (3200, 2400), "{picture}");
            assert!(p.images.shows_part() && p.still().is_none(), "{picture}");
        } else {
            assert!(crop.whole() && !p.images.shows_part(), "{picture}");
        }
        for (x, y) in [(20, 20), (150, 200), (298, 398)] {
            let c = frame.pixel(x, y).unwrap().demultiply();
            assert_eq!([c.red(), c.green(), c.blue(), c.alpha()], INK, "at {x},{y}");
        }
    }
}

#[test]
fn a_photo_in_a_content_region_is_drawn_from_its_ordinary_decode() {
    // A region's picture is kept and replayed where its scroll moves it
    // (`paint::region`): a part holds only what showed when it was taken.
    const REGION: &str = r#"component App
  view
    column width=300 height=400
      view id="owner" width=300 height=400 overflow-x="hidden" overflow-y="hidden"
        scroll id="content" width=300 height=400
          image "photo.png" testId="photo" width=3200 height=2400 object-fit="contain"
        text "Preparing content" id="pending" position="absolute"
"#;
    let _service = crate::content_region::test_service();
    let assets = AssetsDir::new();
    assets.png(4000, 3000);
    let region = crate::content_region::ContentRegionRegistration {
        activate: None,
        owner: "owner",
        content: "content",
        pending: "pending",
    };
    let plan = contract::compile(REGION).unwrap().encode();
    let (mut p, error) = Presenter::boot_region_with_fixture_fonts(
        &plan,
        (),
        (300., 400.),
        1.,
        assets.0.clone(),
        PainterChoice::Cpu,
        region,
    )
    .unwrap();
    assert_eq!(error, None);
    let end = std::time::Instant::now() + Duration::from_secs(90);
    while !(p.host.content_region().unwrap().receipt()).is_some_and(|r| r.current) {
        assert!(std::time::Instant::now() < end, "the region's publication");
        std::thread::sleep(Duration::from_millis(1));
        assert!(p.poll_content_region().is_none());
    }
    for _ in 0..4 {
        if p.dirty() {
            p.frame();
        }
        p.wait_images(Duration::from_secs(30));
    }
    p.frame();
    let bitmap = &p.images.bitmaps[&named(&p, "photo")];
    assert!(bitmap.crop().whole() && bitmap.width() == 2048 && !p.images.shows_part());
}

#[test]
fn a_small_zoom_step_keeps_a_covering_source_resolution_part() {
    let app = r#"component App
  state width = 6400
  state height = 4800
  action step
    width = width + 64
    height = height + 48
  view
    column overflow="hidden" width="100%" height="100%" press=step testId="stage"
      image "photo.png" testId="photo" width=width height=height flex-shrink=0 object-fit="contain"
"#;
    let assets = AssetsDir::new();
    assets.png(4000, 3000);
    let (mut p, error) = Presenter::boot_with(
        &contract::compile(app).unwrap().encode(),
        (),
        (1280., 800.),
        1.,
        assets.0.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert_eq!(error, None);
    for _ in 0..4 {
        if p.dirty() {
            p.frame();
        }
        p.wait_images(Duration::from_secs(30));
    }
    p.frame();
    let photo = named(&p, "photo");
    assert_eq!(p.rect_of(photo), Some((0., 0., 6400., 4800.)));
    let initial = p.images.bitmaps[&photo].crop();
    assert!(!initial.whole() && (initial.full.width, initial.full.height) == (4000, 3000));
    assert!(p.images.shows_part());
    let decodes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = decodes.clone();
    p.images.observe_decode(move |_| {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    for step in 0..3 {
        write_zoom(&mut p, "stage");
        let _frame = p.frame();
        let crop = p.images.bitmaps[&photo].crop();
        assert!(
            !crop.whole() && crop == initial && p.images.shows_part(),
            "step {step} fell back from source-res part: {crop:?} != {initial:?}"
        );
        assert!(
            !p.images.pending(),
            "step {step} should not queue a re-decode for a covering source-res part"
        );
        assert_eq!(
            decodes.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "step {step} decoded again"
        );
    }
}

#[test]
fn a_drag_preview_draws_a_clipped_rows_image_from_its_ordinary_decode() {
    let app = r##"component App
  view
    column width=600 height=400 background-color="#ffffff"
      box overflow="hidden" width=200 height=200
        box testId="row" width=400 height=200 visibility="hidden"
          image "photo.png" testId="photo" width=3200 height=2400 flex-shrink=0 visibility="visible" object-fit="contain"
"##;
    let assets = AssetsDir::new();
    assets.png(4000, 3000);
    let (mut p, error) = Presenter::boot_with(
        &contract::compile(app).unwrap().encode(),
        (),
        (600., 400.),
        1.,
        assets.0.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert_eq!(error, None);
    for _ in 0..4 {
        if p.dirty() {
            p.frame();
        }
        p.wait_images(Duration::from_secs(30));
    }
    p.frame();
    let photo = named(&p, "photo");
    assert!(
        !p.images.bitmaps[&photo].crop().whole() && p.images.shows_part(),
        "clipped photo should draw from its part before drag"
    );
    let row = p.host.kernel().find_by_test_id("row")[0];
    p.brush.lift.ghost = Some(crate::paint::Ghost {
        wrapper: row,
        at: (200., 0.),
        scale: 1.,
        opacity: 1.,
        shadow: 0.,
    });
    let frame = p.frame();
    assert!(
        p.images.bitmaps[&photo].crop().whole() && !p.images.shows_part(),
        "image inside active drag preview must draw its ordinary whole bitmap"
    );
    // x = 550 is 350 px into the ghost (well outside the 200 px list clip and crop).
    let c = frame.pixel(550, 100).unwrap().demultiply();
    assert_eq!(
        [c.red(), c.green(), c.blue(), c.alpha()],
        INK,
        "drag preview must not leave pixels outside the original list clip blank"
    );
}

#[test]
fn a_playing_video_releases_its_hidden_posters_part() {
    let app = r#"component App
  view
    scroll testId="scroller" width=300 height=400
      video src="a.mp4" poster="photo.png" testId="video" width=3200 height=2400 flex-shrink=0 object-fit="contain"
"#;
    let assets = AssetsDir::new();
    assets.png(4000, 3000);
    let (mut p, error) = Presenter::boot_with(
        &contract::compile(app).unwrap().encode(),
        (),
        (300., 400.),
        1.,
        assets.0.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert_eq!(error, None);
    for _ in 0..4 {
        if p.dirty() {
            p.frame();
        }
        p.wait_images(Duration::from_secs(30));
    }
    p.frame();
    let video_key = p.host.kernel().find_by_test_id("video")[0];
    let video = p.host.kernel().node_by_key(video_key).unwrap().id;
    assert!(
        !p.images.bitmaps[&video].crop().whole() && p.images.shows_part(),
        "clipped video poster should decode a sharp part before frameReady"
    );
    assert!(
        !p.images.part_ancestors(p.host.kernel()).is_empty(),
        "drawn poster part blocks ancestor scroll-group movement"
    );
    let session = p.brush.native_session;
    assert!(p.reader_media(
        video,
        video_key,
        session,
        "",
        "",
        r#"{"frameReady":true}"#,
        1.
    ));
    assert!(
        !p.images.has_parts() && p.images.bitmaps[&video].crop().whole(),
        "first video frame must release the hidden poster's optional part immediately"
    );
    // Polling images before the next paint must not re-request the hidden poster's part.
    p.poll_images();
    assert!(
        !p.images.has_parts(),
        "poll_images before next paint must not re-request a hidden video poster's part"
    );
    p.frame();
    assert!(!p.images.shows_part());
    assert!(
        p.images.part_ancestors(p.host.kernel()).is_empty(),
        "hidden poster must not block ancestor scroll-group movement"
    );
    assert_eq!(p.sync_images(), None);
    assert!(
        !p.images.has_parts(),
        "sync_images must not re-plan a part for a hidden video poster"
    );
    // Also verify `frameReady` arriving while a poster crop is queued and never drawn.
    assert!(p.reader_media(
        video,
        video_key,
        session,
        "",
        "",
        r#"{"frameReady":false}"#,
        2.
    ));
    p.images.session().trim();
    p.frame();
    // Crop is now queued (never drawn): report frameReady before it lands, then poll before paint.
    assert!(p.images.has_parts() && !p.images.shows_part());
    assert!(p.reader_media(
        video,
        video_key,
        session,
        "",
        "",
        r#"{"frameReady":true}"#,
        3.
    ));
    assert!(!p.images.has_parts());
    p.poll_images();
    assert!(
        !p.images.has_parts(),
        "poll_images after frameReady on a queued poster crop must not re-request it"
    );
}

#[test]
fn a_deferred_display_frame_keeps_its_part_until_acknowledged() {
    let app = r#"component App
  state width = 6400
  state height = 4800
  action step
    width = width + 64
    height = height + 48
  view
    column overflow="hidden" width="100%" height="100%" press=step testId="stage"
      image "photo.png" testId="photo" width=width height=height flex-shrink=0 object-fit="contain"
"#;
    let assets = AssetsDir::new();
    assets.png(4000, 3000);
    let (mut p, error) = Presenter::boot_with(
        &contract::compile(app).unwrap().encode(),
        (),
        (1280., 800.),
        1.,
        assets.0.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert_eq!(error, None);
    for _ in 0..4 {
        if let Some(frame) = p.display_frame() {
            assert!(p.display_complete(&frame));
        }
        p.wait_images(Duration::from_secs(30));
    }
    let photo = named(&p, "photo");
    let initial = p.images.bitmaps[&photo].crop();
    assert!(!initial.whole() && (initial.full.width, initial.full.height) == (4000, 3000));
    assert!(p.images.shows_part());
    // 1% zoom step commits epoch E2; display_frame paints B at E2 and restores
    // A's boxes until acknowledgement.
    write_zoom(&mut p, "stage");
    let frame_b = p.display_frame().expect("frame B");
    assert_eq!(p.sync_images(), None);
    assert_eq!(
        p.images.bitmaps[&photo].crop(),
        initial,
        "sync_images before frame B acknowledgement must not drop covering part"
    );
    assert!(p.images.shows_part());
    // Viewport resize while frame B is unacknowledged must also keep the part.
    p.resize(1200., 800.);
    assert_eq!(p.sync_images(), None);
    assert_eq!(
        p.images.bitmaps[&photo].crop(),
        initial,
        "viewport resize before frame B acknowledgement must not drop covering part"
    );
    assert!(p.display_complete(&frame_b));
}

#[test]
fn a_deferred_display_frame_promotes_a_deferred_part_on_acknowledgement() {
    let app = r#"component App
  state width = 3200
  state height = 2400
  action step
    width = 6400
    height = 4800
  view
    column overflow="hidden" width="100%" height="100%" press=step testId="stage"
      image "photo.png" testId="photo" width=width height=height flex-shrink=0 object-fit="contain"
"#;
    let assets = AssetsDir::new();
    assets.png(4000, 3000);
    let (mut p, error) = Presenter::boot_with(
        &contract::compile(app).unwrap().encode(),
        (),
        (1280., 800.),
        1.,
        assets.0.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert_eq!(error, None);
    for _ in 0..4 {
        if let Some(frame) = p.display_frame() {
            assert!(p.display_complete(&frame));
        }
        p.wait_images(Duration::from_secs(30));
    }
    let photo = named(&p, "photo");
    let crop_2x = p.images.bitmaps[&photo].crop();
    assert!(!crop_2x.whole() && crop_2x.full.width == 3200);
    assert!(p.images.shows_part());
    // Zoom 2× -> 4×; frame B paints at 4× and asks for the 4,000 px crop, then
    // restores 2× boxes until acknowledged.
    write_zoom(&mut p, "stage");
    let frame_b = p.display_frame().expect("frame B");
    // Placement sync before frame B acknowledgement marks boxes stale.
    assert_eq!(p.sync_images(), None);
    // Wait until the 4,000 px decode finishes into Ready while boxes are still stale.
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let seq = p.images.session().session_sequence();
        if p.images.stats().ready > 0 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "4× crop did not reach Ready"
        );
        p.images
            .session()
            .wait_session_since(seq, Duration::from_millis(50));
    }
    // Poll while still stale: existing 2× lease defers swapping until ack/paint.
    p.poll_images();
    assert!(!p.dirty() && !p.pictures_need_paint());
    // Acknowledging frame B must recheck the deferred crop and schedule paint.
    assert!(p.display_complete(&frame_b));
    assert!(
        p.dirty() && p.pictures_need_paint(),
        "acknowledgement must recheck deferred crop and schedule paint"
    );
    let frame_c = p.display_frame().expect("frame C");
    let crop_4x = p.images.bitmaps[&photo].crop();
    assert!(
        !crop_4x.whole() && crop_4x.full.width == 4000 && p.images.shows_part(),
        "frame C must paint the 4,000 px crop, got {crop_4x:?}"
    );
    assert!(p.display_complete(&frame_c));
}

#[test]
fn a_deferred_display_scroll_from_letterbox_keeps_and_promotes_the_new_crop() {
    // 4000×3000 photo in a 6400×6400 `object-fit="contain"` box: picture sits at
    // y in [800, 5600], so scroll (0, 0) on a 1280×800 stage shows pure letterbox.
    let app = r#"component App
  view
    scroll width="100%" height="100%" testId="stage"
      image "photo.png" testId="photo" width=6400 height=6400 flex-shrink=0 object-fit="contain"
"#;
    let assets = AssetsDir::new();
    assets.png(4000, 3000);
    let (mut p, error) = Presenter::boot_with(
        &contract::compile(app).unwrap().encode(),
        (),
        (1280., 800.),
        1.,
        assets.0.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert_eq!(error, None);
    for _ in 0..4 {
        if let Some(frame) = p.display_frame() {
            assert!(p.display_complete(&frame));
        }
        p.wait_images(Duration::from_secs(30));
    }
    let stage = named(&p, "stage");
    let photo = named(&p, "photo");
    let epoch_before = p.host.kernel().epoch();
    assert!(
        !p.images.has_parts() && p.images.bitmaps[&photo].crop().whole(),
        "pure letterbox must not request a part"
    );
    // Pan from the letterbox into the photo without changing layout epoch or viewport.
    assert!(p.scroll_to(stage, (0., 1600.)).is_some());
    assert_eq!(p.host.kernel().epoch(), epoch_before);
    let frame_b = p.display_frame().expect("frame B");
    assert!(
        p.images.has_parts(),
        "frame B's post-paint sync must ask for the visible photo region's crop"
    );
    // Syncing images before frame B is acknowledged must not read frame A's letterbox
    // bounds and cancel frame B's new crop.
    assert_eq!(p.sync_images(), None);
    assert!(
        p.images.has_parts(),
        "sync_images before frame B acknowledgement must not cancel the new crop"
    );
    assert!(p.display_complete(&frame_b));
    p.wait_images(Duration::from_secs(30));
    if let Some(frame_c) = p.display_frame() {
        assert!(p.display_complete(&frame_c));
    }
    let crop = p.images.bitmaps[&photo].crop();
    assert!(
        !crop.whole() && crop.full.width == 4000 && p.images.shows_part(),
        "photo scrolled out of letterbox must paint its 4,000 px crop, got {crop:?}"
    );
    // Also pan between two photo regions without changing epoch or viewport: a crop
    // that finishes while frame D is unacknowledged must promote on acknowledgement.
    assert!(p.scroll_to(stage, (0., 4000.)).is_some());
    assert_eq!(p.host.kernel().epoch(), epoch_before);
    let frame_d = p.display_frame().expect("frame D");
    assert_eq!(p.sync_images(), None);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let seq = p.images.session().session_sequence();
        if p.images.stats().ready > 0 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "panned crop did not reach Ready"
        );
        p.images
            .session()
            .wait_session_since(seq, Duration::from_millis(50));
    }
    assert!(!p.dirty() && !p.pictures_need_paint());
    assert!(p.display_complete(&frame_d));
    assert!(
        p.dirty() && p.pictures_need_paint(),
        "acknowledgement after pure scroll must recheck stale placement and schedule paint"
    );
    let frame_e = p.display_frame().expect("frame E");
    let panned = p.images.bitmaps[&photo].crop();
    assert!(
        !panned.whole() && panned.full.width == 4000 && panned.y > crop.y && p.images.shows_part(),
        "frame E must paint the panned 4,000 px crop, got {panned:?} (prev {crop:?})"
    );
    assert!(p.display_complete(&frame_e));
}

#[test]
fn a_deferred_display_scroll_from_offscreen_keeps_ordinary_lease_and_crop_until_ack() {
    let app = r#"component App
  view
    scroll width="100%" height="100%" testId="stage"
      column
        box height=2000 flex-shrink=0
        image "photo.png" testId="photo" width=6400 height=4800 flex-shrink=0 object-fit="contain"
"#;
    let assets = AssetsDir::new();
    assets.png(4000, 3000);
    let (mut p, error) = Presenter::boot_with(
        &contract::compile(app).unwrap().encode(),
        (),
        (1280., 800.),
        1.,
        assets.0.clone(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert_eq!(error, None);
    for _ in 0..3 {
        if let Some(frame) = p.display_frame() {
            assert!(p.display_complete(&frame));
        }
        p.wait_images(Duration::from_secs(30));
    }
    let stage = named(&p, "stage");
    let photo = named(&p, "photo");
    // Prime the ordinary decode into cache at scroll (0, 2000), then scroll fully offscreen
    // back to (0, 0) and acknowledge Frame A so Frame A's boxes have the photo offscreen.
    assert!(p.scroll_to(stage, (0., 2000.)).is_some());
    for _ in 0..4 {
        if let Some(frame) = p.display_frame() {
            assert!(p.display_complete(&frame));
        }
        p.wait_images(Duration::from_secs(30));
    }
    assert!(p.images.bitmaps.contains_key(&photo));
    assert!(p.scroll_to(stage, (0., 0.)).is_some());
    let frame_a = p.display_frame().expect("frame A");
    assert!(p.display_complete(&frame_a));
    assert!(
        !p.images.wanted(photo) && !p.images.bitmaps.contains_key(&photo) && !p.images.has_parts(),
        "photo must be fully offscreen in Frame A"
    );
    // Scroll from fully offscreen in Frame A to a new uncached photo region in Frame B.
    assert!(p.scroll_to(stage, (0., 3600.)).is_some());
    let frame_b = p.display_frame().expect("frame B");
    assert!(
        p.images.bitmaps.contains_key(&photo) && p.images.has_parts(),
        "frame B's post-paint sync must attach ordinary lease and ask for frame B's crop"
    );
    // Syncing images before Frame B is acknowledged must preserve B's visibility, ordinary
    // lease, and crop instead of reading Frame A's offscreen box (`visible = false`).
    assert_eq!(p.sync_images(), None);
    assert!(
        p.images.bitmaps.contains_key(&photo) && p.images.has_parts(),
        "pre-ack sync_images must not clear Frame B's ordinary lease or cancel Frame B's crop"
    );
    assert!(p.display_complete(&frame_b));
    p.wait_images(Duration::from_secs(30));
    if let Some(frame_c) = p.display_frame() {
        assert!(p.display_complete(&frame_c));
    }
    let crop = p.images.bitmaps[&photo].crop();
    assert!(
        !crop.whole() && crop.full.width == 4000 && p.images.shows_part(),
        "frame C must paint the 4,000 px crop after acknowledgement, got {crop:?}"
    );
}

#[test]
fn a_photo_that_paints_nothing_asks_for_no_part() {
    // Under `visibility: hidden` or `opacity: 0` its ordinary decode loads,
    // as before; a part of it would hold bytes no frame draws.
    for paints_nothing in [r#"visibility="hidden""#, "opacity=0"] {
        let app = format!(
            r#"component App
  view
    column overflow="hidden" width="100%" height="100%"
      image "photo.png" testId="photo" width=3200 height=2400 flex-shrink=0 {paints_nothing}
"#
        );
        let assets = AssetsDir::new();
        assets.png(4000, 3000);
        let mut p = assets.boot(&app, 1.);
        for _ in 0..4 {
            if p.dirty() {
                p.frame();
            }
            p.wait_images(Duration::from_secs(30));
        }
        p.frame();
        let photo = named(&p, "photo");
        let bitmap = &p.images.bitmaps[&photo];
        assert!(
            bitmap.crop().whole() && bitmap.width() == 2048,
            "{paints_nothing}"
        );
        assert!(!p.images.has_parts(), "{paints_nothing}");
    }
}
