//! Status items where the host places them (`top/status.rs`, LLP 1133.025
//! D4): the button leaves the page, its menu opens in the host's window and
//! chooses there, Exit ends it when the host asks (D7), and
//! its image is drawn for the host's icon.
use super::*;
use std::path::PathBuf;

const TRAY: &str = r#"component App
  state log = ""
  state on = false
  action open
    log = `${log}open `
  action toggle
    on = not on
  action ping
    log = `${log}ping `
  view
    column
      button id="tray" -exact-menu="status" aria-label="Snap" popovertarget="menu"
        image "symbol:star"
      button testId="plain" -exact-menu="status" press=ping
        text "Ping"
      column id="menu" popover="auto" role="menu" aria-label="Snap"
        button testId="open" press=open
          text "Open Snap"
        button testId="toggle" role="menuitemcheckbox" aria-checked=on press=toggle
          text "Start at Login"
        hr
        button testId="off" disabled=true press=open
          text "Unavailable"
      text testId="after" "after"
"#;

fn boot(source: &str) -> Presenter<()> {
    boot_at(source, PathBuf::new())
}

fn boot_at(source: &str, assets: PathBuf) -> Presenter<()> {
    let (mut p, error) = Presenter::boot_with(
        &crate::test_plan(source),
        (),
        (300., 400.),
        1.,
        assets,
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    p.serve_overlays();
    p.frame();
    p
}

fn named(p: &Presenter<()>, name: &str) -> ViewId {
    let k = p.host.kernel();
    let key = k.find_by_test_id(name).first().copied().or_else(|| {
        let found = k.preorder_where(&k.roots(), |_, props| props.str(PropId::Id) == Some(name));
        found.first().and_then(|id| k.node(*id)).map(|n| n.key)
    });
    k.node_by_key(key.unwrap()).unwrap().id
}

fn slot(p: &Presenter<()>, name: &str) -> exact_plan::Value {
    p.host.runner().slot(name).unwrap().clone()
}

fn titles(p: &Presenter<()>) -> Vec<String> {
    let shown = p.surface().expect("a surface is open");
    shown.plan.rows().map(|row| row.title.clone()).collect()
}

/// Pointer down and up at row `index`'s middle, in the menu's own points.
fn click_row(p: &mut Presenter<()>, index: usize) {
    let (x, y, w, h) = p.surface().unwrap().targets[index].rect;
    let now = p.host.now();
    p.status_menu_pointer(0, x + w / 2., y + h / 2., now);
    p.status_menu_pointer(1, x + w / 2., y + h / 2., now);
}

#[test]
fn each_status_button_is_an_item_with_its_label_image_press_and_menu() {
    let p = boot(TRAY);
    let items = p.status_items();
    let tray = named(&p, "tray");
    let image = p.host.kernel().node(tray).unwrap().children()[0];
    assert_eq!(
        items,
        [
            StatusItem {
                node: tray,
                name: Some("tray".into()),
                label: "Snap".into(),
                disabled: false,
                press: false,
                menu: true,
                image: Some(image),
            },
            StatusItem {
                node: named(&p, "plain"),
                name: Some("plain".into()),
                label: "Ping".into(),
                disabled: false,
                press: true,
                menu: false,
                image: None,
            },
        ]
    );
    // With neither `id` nor `testId`, no name keeps its place.
    let unnamed = boot(&TRAY.replace(r#"button testId="plain" "#, "button "));
    assert_eq!(unnamed.status_items()[1].name, None);
}

#[test]
fn a_placed_status_button_takes_no_room_in_the_page() {
    let mut p = boot(TRAY);
    let after = named(&p, "after");
    let before = p.box_of(after).unwrap().rect.1;
    p.place_status_items();
    p.frame();
    let placed = p.box_of(after).unwrap().rect.1;
    assert!(placed < before, "{placed} under {before}");
    assert!(p.box_of(named(&p, "tray")).is_none_or(|b| b.rect.3 == 0.));
    assert_eq!(p.status_items().len(), 2, "still the host's to place");
}

#[test]
fn a_status_menu_opens_in_its_own_window_and_a_row_chosen_there_presses() {
    let mut p = boot(TRAY);
    p.place_status_items();
    p.frame();
    let tray = named(&p, "tray");
    let now = p.host.now();
    assert!(p.open_status_menu(tray, (1920., 1040.), false, false, now));
    let menu = p.status_menu().expect("open in the host's window");
    assert_eq!(titles(&p), ["Open Snap", "Start at Login", "Unavailable"]);
    let pixels = p.status_menu_pixels(1.5).unwrap().unwrap();
    assert_eq!(
        (pixels.width(), pixels.height()),
        (
            (menu.size.0 * 1.5).round() as u32,
            (menu.size.1 * 1.5).round() as u32
        )
    );
    click_row(&mut p, 0);
    assert!(p.status_menu().is_none(), "a choice closes it");
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("open "));

    // A row's state is read again while the menu is open.
    let now = p.host.now();
    assert!(p.open_status_menu(tray, (1920., 1040.), false, false, now));
    let serial = p.status_menu().unwrap().serial;
    click_row(&mut p, 1);
    assert_eq!(slot(&p, "on"), exact_plan::Value::Bool(true));
    let now = p.host.now();
    assert!(p.open_status_menu(tray, (1920., 1040.), false, false, now));
    assert!(p.status_menu().unwrap().serial > serial);
    assert!(p.surface().unwrap().plan.rows().nth(1).unwrap().checked);

    // The page's window is outside it: a press there dismisses it, and
    // presses nothing of the page.
    let now = p.host.now();
    assert!(p.overlay_at(0, (10., 10.), Some((1, "mouse")), now));
    assert!(p.status_menu().is_none());
}

#[test]
fn a_status_menu_opened_from_the_keyboard_focuses_its_first_row() {
    let mut p = boot(TRAY);
    let tray = named(&p, "tray");
    let now = p.host.now();
    assert!(p.open_status_menu(tray, (1920., 1040.), false, true, now));
    assert_eq!(p.top.open.as_ref().unwrap().focused, Some(0));
    p.status_menu_key("Enter", now);
    assert!(p.status_menu().is_none());
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("open "));
    assert!(p.open_status_menu(tray, (1920., 1040.), false, true, now));
    p.status_menu_key("Escape", now);
    assert!(p.status_menu().is_none());
    assert!(p.open_status_menu(tray, (1920., 1040.), false, false, now));
    p.dismiss_status_menu(now);
    assert!(p.status_menu().is_none());
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("open "));
}

#[test]
fn a_status_menu_ends_with_exit_when_its_host_asks() {
    let mut p = boot(TRAY);
    let tray = named(&p, "tray");
    let now = p.host.now();
    assert!(p.open_status_menu(tray, (1920., 1040.), true, false, now));
    assert_eq!(
        titles(&p),
        ["Open Snap", "Start at Login", "Unavailable", "Exit"]
    );
    assert!(!p.take_status_exit());
    click_row(&mut p, 3);
    assert!(p.status_menu().is_none());
    assert!(p.take_status_exit(), "the host's to end");
    assert!(!p.take_status_exit());
    assert_eq!(slot(&p, "log"), exact_plan::Value::from(""));

    let removed = TRAY.replace(
        "    column\n",
        "    column -exact-menu-remove=\"status-quit\"\n",
    );
    let mut p = boot(&removed);
    let tray = named(&p, "tray");
    let now = p.host.now();
    assert!(p.open_status_menu(tray, (1920., 1040.), true, false, now));
    assert_eq!(titles(&p), ["Open Snap", "Start at Login", "Unavailable"]);
}

/// Home and End reach the host's own Exit row, which no node of the page
/// stands for, as they reach the page's rows.
#[test]
fn home_and_end_in_a_status_menu_reach_its_exit_row() {
    let mut p = boot(TRAY);
    let tray = named(&p, "tray");
    let now = p.host.now();
    assert!(p.open_status_menu(tray, (1920., 1040.), true, true, now));
    p.status_menu_key("End", now);
    assert_eq!(p.top.open.as_ref().unwrap().focused, Some(3));
    p.status_menu_key("Home", now);
    assert_eq!(p.top.open.as_ref().unwrap().focused, Some(0));
    p.status_menu_key("End", now);
    p.status_menu_key("Enter", now);
    assert!(p.status_menu().is_none());
    assert!(p.take_status_exit());
}

/// A tray menu declared in a `display: none` box shows all its rows, and
/// Home reaches the first that no `aria-disabled` holds, not Exit alone.
#[test]
fn home_in_a_status_menu_declared_out_of_the_page_reaches_its_rows() {
    let mut p = boot(
        r#"component App
  state log = ""
  action open
    log = "open"
  view
    column
      button id="tray" -exact-menu="status" aria-label="Snap" popovertarget="menu"
        image "symbol:star"
      column display="none"
        column id="menu" popover="auto" role="menu" aria-label="Snap"
          button aria-disabled="true" press=open
            text "Held"
          button press=open
            text "Open Snap"
"#,
    );
    let tray = named(&p, "tray");
    let now = p.host.now();
    assert!(p.open_status_menu(tray, (1920., 1040.), true, true, now));
    p.status_menu_key("End", now);
    assert_eq!(p.top.open.as_ref().unwrap().focused, Some(2));
    p.status_menu_key("Home", now);
    assert_eq!(p.top.open.as_ref().unwrap().focused, Some(1));
    p.status_menu_key("Enter", now);
    p.run_commands(|| ());
    assert!(!p.take_status_exit());
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("open"));
}

#[test]
fn a_status_buttons_press_runs_without_a_menu() {
    let mut p = boot(TRAY);
    let plain = named(&p, "plain");
    let now = p.host.now();
    assert!(!p.open_status_menu(plain, (1920., 1040.), true, false, now));
    p.status_press(plain, now, true);
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("ping "));

    // Pointer tray selection (NIN_SELECT) reports detail 1 and empty device at (0, 0);
    // keyboard tray selection (NIN_KEYSELECT) reports detail 0 and empty device.
    const RECORD: &str = r#"component App
  state log = ""
  action hit(e: MouseEvent)
    log = `${log}${e.detail}:${e.pointerType}:${e.clientX},${e.clientY};`
  view
    column
      button -exact-menu="status" id="tray" press=hit testId="plain"
        text "Tray"
"#;
    let mut p = boot(RECORD);
    let plain = named(&p, "plain");
    let now = p.host.now();
    p.status_press(plain, now, true);
    p.status_press(plain, now + 10., false);
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("1::0,0;0::0,0;"));
}

#[test]
fn a_status_menu_exposes_unchecked_items_and_keyboard_focus() {
    use crate::presenter::access::flag;
    let mut p = boot(TRAY);
    let tray = named(&p, "tray");
    assert!(p.open_status_menu(tray, (800., 600.), true, true, 0.));
    p.reader_access(1., true);
    let toggle = p
        .access_told()
        .iter()
        .find(|n| n.name == "Start at Login")
        .unwrap();
    assert_ne!(toggle.flags & flag::CHECKABLE, 0);
    assert_eq!(toggle.flags & flag::CHECKED, 0);
    let toggle_id = toggle.id;
    let first = p
        .access_told()
        .iter()
        .find(|n| n.name == "Open Snap")
        .unwrap()
        .id;
    assert_eq!(p.access_focus(), Some(first));
    p.status_menu_key("s", 0.5);
    p.reader_access(1., true);
    assert_eq!(p.access_focus(), Some(toggle_id));
    p.status_menu_key("ArrowUp", 0.75);
    p.status_menu_key("ArrowDown", 1.);
    p.reader_access(1., true);
    let toggle = p
        .access_told()
        .iter()
        .find(|n| n.name == "Start at Login")
        .unwrap()
        .id;
    assert_eq!(p.access_focus(), Some(toggle));
    assert!(p.access_act(toggle, crate::presenter::access::act::CLICK, 0., 2.));
    assert!(p.status_menu().is_none());
    assert_eq!(slot(&p, "on"), exact_plan::Value::Bool(true));
}

#[test]
fn a_status_img_uses_its_decoded_pixels_at_the_requested_icon_size() {
    let mut p = boot(&TRAY.replace("symbol:star", "status.png"));
    let image = p.status_items()[0].image.unwrap();
    let mut pixels = Pixmap::new(8, 4).unwrap();
    pixels.fill(tiny_skia::Color::from_rgba8(220, 40, 20, 255));
    let gate = exact_raster::Gate::new();
    let charge = gate
        .session()
        .reserve_allocation(8 * 4 * 4)
        .unwrap()
        .charge();
    p.images.bitmaps.insert(
        image,
        std::sync::Arc::new(crate::image::Bitmap::new(pixels, (8, 4), charge)),
    );
    for (side, scale) in [(16, 1.), (20, 1.25)] {
        let icon = p
            .status_icon(image, side, scale, false)
            .expect("img supplies the icon")
            .unwrap();
        assert_eq!((icon.width(), icon.height()), (side, side));
        assert!(icon.pixel(side / 2, side / 2).unwrap().red() > 200);
        assert_eq!(icon.pixel(0, 0).unwrap().alpha(), 0, "aspect ratio is kept");
    }
}

#[test]
fn a_status_items_symbol_is_drawn_in_the_taskbars_text_colour() {
    let svg = r#"component App
  view
    column
      button id="drawn" -exact-menu="status" aria-label="Drawn"
        svg viewBox="0 0 10 10" width=10 height=10
          rect x=0 y=0 width=10 height=10 fill="currentColor"
"#;
    for (source, name) in [(TRAY, "tray"), (svg, "drawn")] {
        let mut p = boot(source);
        let image = p.status_items()[0].image.unwrap();
        assert_eq!(p.status_items()[0].node, named(&p, name));
        for dark in [true, false] {
            let pixmap = p.status_icon(image, 24, 1.5, dark).unwrap().unwrap();
            assert_eq!((pixmap.width(), pixmap.height()), (24, 24), "{name}");
            let inked: Vec<_> = (pixmap.pixels().iter())
                .filter(|px| px.alpha() > 200)
                .map(|px| px.demultiply().red())
                .collect();
            assert!(!inked.is_empty(), "{name}: something is drawn");
            let light = inked.iter().filter(|r| **r > 128).count();
            assert_eq!(
                light > inked.len() / 2,
                dark,
                "{name}: light ink on a dark taskbar, dark on a light one"
            );
        }
    }
}

#[test]
fn a_placed_status_img_loads_without_a_box_and_reloads_at_the_new_dpi() {
    let assets = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("exact-status-img-{}", std::process::id()));
    std::fs::create_dir_all(&assets).unwrap();
    let mut png = Pixmap::new(64, 32).unwrap();
    png.fill(tiny_skia::Color::from_rgba8(20, 220, 40, 255));
    png.save_png(assets.join("status.png")).unwrap();
    let mut p = boot_at(&TRAY.replace("symbol:star", "status.png"), assets.clone());
    p.place_status_items();
    p.frame();
    let image = p.status_items()[0].image.unwrap();
    for (side, scale) in [(20, 1.25), (16, 1.)] {
        p.sync_status_images(&[(image, side)]);
        p.wait_images(std::time::Duration::from_secs(10));
        let icon = p.status_icon(image, side, scale, false).unwrap().unwrap();
        assert_eq!((icon.width(), icon.height()), (side, side));
        assert!(icon.pixel(side / 2, side / 2).unwrap().green() > 200);
    }
    std::fs::remove_dir_all(assets).unwrap();
}

#[test]
fn a_css_hidden_status_img_decodes_while_projected_and_stops_when_unprojected() {
    let assets = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("exact-status-hidden-img-{}", std::process::id()));
    std::fs::create_dir_all(&assets).unwrap();
    let mut png = Pixmap::new(64, 32).unwrap();
    png.fill(tiny_skia::Color::from_rgba8(20, 220, 40, 255));
    png.save_png(assets.join("status.png")).unwrap();
    let source = TRAY.replace(
        "image \"symbol:star\"",
        "image \"status.png\" display=\"none\"",
    );
    let mut p = boot_at(&source, assets.clone());
    p.place_status_items();
    p.frame();
    let image = p.status_items()[0].image.unwrap();

    p.sync_status_images(&[(image, 24)]);
    p.wait_images(std::time::Duration::from_secs(10));
    let icon = p.status_icon(image, 24, 1., false).unwrap().unwrap();
    assert_eq!((icon.width(), icon.height()), (24, 24));
    assert!(icon.pixel(12, 12).unwrap().green() > 200);

    // Removing the status projection drops the destination: bitmap goes cold and no decode remains owed.
    p.sync_status_images(&[]);
    p.wait_images(std::time::Duration::from_secs(10));
    assert!(!p.images().bitmaps.contains_key(&image));
    assert!(!p.images().pending());
    assert!(!p.images().pending_shown());
    std::fs::remove_dir_all(assets).unwrap();
}

#[test]
fn status_submenus_expose_expansion_and_return_to_their_parent() {
    use crate::presenter::access::{act, flag};
    let source = TRAY.replace("        hr", "        button testId=\"more\" popovertarget=\"more-menu\"\n          text \"More\"\n        hr")
        .replace("      text testId=\"after\" \"after\"", "      column id=\"more-menu\" popover=\"auto\" role=\"menu\" aria-label=\"More\"\n        button press=ping\n          text \"Ping\"");
    let mut p = boot(&source);
    let tray = named(&p, "tray");
    for (forward, back) in [("ArrowRight", "ArrowLeft"), ("Enter", "Escape")] {
        assert!(p.open_status_menu(tray, (800., 600.), true, true, 0.));
        p.reader_access(1., true);
        let more = p.access_told().iter().find(|n| n.name == "More").unwrap();
        assert_ne!(more.flags & flag::EXPANDABLE, 0);
        let more_id = more.id;
        assert!(p.access_focus_node(more_id, 0.));
        p.status_menu_key(forward, 1.);
        assert_eq!(titles(&p), ["Ping"]);
        p.reader_access(1., true);
        let expanded = p.access_told().iter().find(|n| n.id == more_id);
        assert!(expanded.is_some(), "the expanded item's provider survives");
        assert_ne!(expanded.unwrap().flags & flag::EXPANDED, 0);
        let ping = p.access_told().iter().find(|n| n.name == "Ping").unwrap();
        assert_eq!(ping.parent, more_id);
        assert_eq!(
            p.access_focus(),
            Some(ping.id),
            "{forward} focuses the submenu"
        );
        p.status_menu_key(back, 2.);
        p.reader_access(1., true);
        assert_eq!(p.access_focus(), Some(more_id));
        assert!(p.access_told().iter().any(|n| n.name == "Exit"));
        let exit = p
            .access_told()
            .iter()
            .find(|n| n.name == "Exit")
            .unwrap()
            .id;
        assert!(p.access_act(exit, act::CLICK, 0., 3.));
        assert!(p.take_status_exit());
    }
    assert!(p.open_status_menu(tray, (800., 600.), true, true, 4.));
    p.status_menu_key("m", 5.);
    p.status_menu_key("Enter", 6.);
    p.status_menu_key("Enter", 7.);
    assert!(p.status_menu().is_none());
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("ping "));
}

#[test]
fn status_menu_tree_and_invoke_serve_host_rendered_menus_without_inert_surface() {
    let source = TRAY
        .replace(
            "        hr",
            "        button testId=\"more\" popovertarget=\"more-menu\"\n          text \"More\"\n        hr",
        )
        .replace(
            "      text testId=\"after\" \"after\"",
            "      column id=\"more-menu\" popover=\"auto\" role=\"menu\" aria-label=\"More\"\n        button testId=\"sub\" press=ping\n          text \"Ping Sub\"",
        );
    let mut p = boot(&source);
    let tray = named(&p, "tray");
    let tree = p.status_menu_tree(tray, Some("Quit")).expect("menu tree");
    assert!(
        p.status_menu().is_none(),
        "reading the tree opens no detached modal surface"
    );

    // Items, checkable state, submenu children, separator, disabled item, and host Quit row.
    let StatusMenuEntry::Item {
        action: open_action,
        label,
        enabled,
        ..
    } = &tree[0]
    else {
        panic!("expected Open Snap item: {tree:?}");
    };
    assert_eq!(label, "Open Snap");
    assert!(*enabled);
    let open_action = *open_action;

    let StatusMenuEntry::Item {
        action: toggle_action,
        checkable,
        checked,
        ..
    } = &tree[1]
    else {
        panic!("expected checkable toggle: {tree:?}");
    };
    assert!(*checkable && !*checked);
    let toggle_action = *toggle_action;

    let StatusMenuEntry::Item {
        label: more_label,
        children,
        ..
    } = &tree[2]
    else {
        panic!("expected More submenu: {tree:?}");
    };
    assert_eq!(more_label, "More");
    let StatusMenuEntry::Item {
        action: sub_action,
        label: sub_label,
        ..
    } = &children[0]
    else {
        panic!("expected Ping Sub child: {children:?}");
    };
    assert_eq!(sub_label, "Ping Sub");
    let sub_action = *sub_action;

    assert_eq!(tree[3], StatusMenuEntry::Separator);
    let StatusMenuEntry::Item {
        action: off_action,
        enabled: off_enabled,
        ..
    } = &tree[4]
    else {
        panic!("expected disabled item: {tree:?}");
    };
    assert!(!*off_enabled);
    let off_action = *off_action;

    assert_eq!(tree[5], StatusMenuEntry::Separator);
    let StatusMenuEntry::Item {
        action: quit_action,
        label: quit_label,
        ..
    } = &tree[6]
    else {
        panic!("expected Quit item: {tree:?}");
    };
    assert_eq!(*quit_action, StatusMenuAction::Quit);
    assert_eq!(quit_label, "Quit");

    // Invoking live leaf items dispatches their actions; disabled and stale actions are dropped.
    assert!(p.status_menu_invoke(tray, open_action, 1.));
    assert!(p.status_menu_invoke(tray, toggle_action, 2.));
    assert!(p.status_menu_invoke(tray, sub_action, 3.));
    assert!(
        !p.status_menu_invoke(tray, off_action, 4.),
        "disabled item refused"
    );
    assert!(
        !p.status_menu_invoke(tray, StatusMenuAction::Node(9999, 9999), 5.),
        "stale key refused"
    );
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("open ping "));
    assert_eq!(slot(&p, "on"), exact_plan::Value::Bool(true));
    let updated = p.status_menu_tree(tray, Some("Quit")).unwrap();
    let StatusMenuEntry::Item { checked, .. } = &updated[1] else {
        panic!()
    };
    assert!(*checked, "tree reflects updated checked state");

    assert!(p.status_menu_invoke(tray, StatusMenuAction::Quit, 6.));
    assert!(p.take_status_exit());

    // status-quit omits the host Quit row and refuses Quit invocation.
    let no_quit = TRAY.replace(
        "    column\n",
        "    column -exact-menu-remove=\"status-quit\"\n",
    );
    let mut p2 = boot(&no_quit);
    let tray2 = named(&p2, "tray");
    let tree2 = p2.status_menu_tree(tray2, Some("Quit")).unwrap();
    assert!(!tree2.iter().any(|e| matches!(
        e,
        StatusMenuEntry::Item {
            action: StatusMenuAction::Quit,
            ..
        }
    )));
    assert!(!p2.status_menu_invoke(tray2, StatusMenuAction::Quit, 1.));
}

#[test]
fn detached_status_menu_pointer_ignores_main_window_pointer_kind_and_dismissal_clears_press() {
    let mut p = boot(TRAY);
    let tray = named(&p, "tray");
    // Input A: last main-window input was Touch; press down in detached tray flyout,
    // switch main window to Mouse, move and release in flyout -> row click succeeds.
    p.set_pointer_kind(PointerKind::Touch);
    assert!(p.open_status_menu(tray, (400., 600.), true, false, 1.));
    let (x, y, w, h) = p.surface().unwrap().targets[0].rect;
    let (cx, cy) = (x + w / 2., y + h / 2.);
    p.status_menu_pointer(0, cx, cy, 2.);
    assert_eq!(p.pointer_kind(), PointerKind::Touch);
    p.set_pointer_kind(PointerKind::Mouse);
    p.status_menu_pointer(2, cx + 1., cy, 3.);
    p.status_menu_pointer(1, cx + 1., cy, 4.);
    assert!(p.surface().is_none());
    assert!(!p.overlay_pointer_held());
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("open "));

    // Input B: press down in detached tray flyout while main window is Touch, then dismiss
    // via `dismiss_status_menu` -> `top.overlay.pressed` must be cleared so subsequent
    // main-window Mouse scrollbar/pointer releases are never blocked.
    p.set_pointer_kind(PointerKind::Touch);
    assert!(p.open_status_menu(tray, (400., 600.), true, false, 10.));
    let (x, y, w, h) = p.surface().unwrap().targets[0].rect;
    p.status_menu_pointer(0, x + w / 2., y + h / 2., 11.);
    assert!(p.overlay_pointer_held());
    p.dismiss_status_menu(12.);
    assert!(p.surface().is_none());
    assert!(!p.overlay_pointer_held());
}

#[test]
fn a_status_button_targeting_a_manual_popover_keeps_its_tray_menu() {
    let manual_tray = TRAY.replace(r#"popover="auto""#, r#"popover="manual""#);
    let mut p = boot(&manual_tray);
    let tray = named(&p, "tray");
    assert!(
        p.status_items()[0].menu,
        "status button targeting popover=\"manual\" must still expose a tray menu"
    );
    let tree = p
        .status_menu_tree(tray, Some("Quit"))
        .expect("status_menu_tree must return Some for popover=\"manual\" menu");
    let StatusMenuEntry::Item { action, label, .. } = &tree[0] else {
        panic!("expected Open Snap row: {tree:?}");
    };
    assert_eq!(label, "Open Snap");
    assert!(p.status_menu_invoke(tray, *action, 1.));
    assert_eq!(slot(&p, "log"), exact_plan::Value::from("open "));

    assert!(
        p.open_status_menu(tray, (300., 400.), true, false, 2.),
        "open_status_menu must open popover=\"manual\" tray flyout"
    );
    assert!(p.surface().is_some());
    p.dismiss_status_menu(3.);
    assert!(
        p.surface().is_none(),
        "detached manual status menu must still dismiss as a tray flyout"
    );

    // By contrast, a non-status page button targeting a manual menu stays an authored popover.
    let page_manual = TRAY
        .replace(r#" -exact-menu="status""#, "")
        .replace(r#"popover="auto""#, r#"popover="manual""#);
    let mut p_page = boot(&page_manual);
    p_page.tap(named(&p_page, "tray")).unwrap();
    p_page.run_commands(|| ());
    p_page.frame();
    assert!(
        p_page.surface().is_none(),
        "page popover=\"manual\" menu must not open as a shell surface"
    );
    assert_eq!(p_page.alert_roots().len(), 1);
}

/// A status item's menu is the host's own in any `popover` state: it opens
/// in its window beside an open page menu or a desktop's manual select,
/// which comes back when it closes, and again while it is open.
#[test]
fn a_status_menu_opens_in_any_state_beside_any_surface() {
    for state in ["auto", "hint", "manual"] {
        let source = format!(
            r#"component App
  state picked = "a"
  state log = ""
  action ping
    log = `${{log}}ping `
  action choose(v: string)
    picked = v
  action showManual
    showPopover("msel")
  view
    column
      button id="tray" -exact-menu="status" aria-label="Snap" popovertarget="menu"
        image "symbol:star"
      column id="menu" popover="{state}" role="menu" aria-label="Snap"
        button testId="open" press=ping
          text "Open Snap"
      button testId="page-open" popovertarget="page-menu"
        text "Page"
      button testId="show-manual" press=showManual
        text "Show"
      column id="page-menu" popover="auto" role="menu"
        button testId="page-row" press=ping popovertarget="page-menu" popovertargetaction="hide"
          text "Page row"
      select id="msel" popover="manual" value=picked change=choose
        option "Alpha" value="a"
        option "Beta" value="b"
"#
        );
        let mut p = boot(&source);
        let (tray, menu, msel) = (named(&p, "tray"), named(&p, "menu"), named(&p, "msel"));
        let tap = |p: &mut Presenter<()>, name: &str| {
            p.tap(named(p, name)).unwrap();
            p.run_commands(|| ());
            p.frame();
        };
        tap(&mut p, "page-open");
        assert_eq!(p.surface().map(|s| s.node), Some(named(&p, "page-menu")));
        assert!(
            p.open_status_menu(tray, (300., 400.), true, false, 1.),
            "{state}"
        );
        assert_eq!(p.surface().map(|s| s.node), Some(menu), "{state}");
        assert!(p.alert_roots().is_empty(), "{state}");
        assert!(
            p.open_status_menu(tray, (300., 400.), true, false, 2.),
            "{state}"
        );
        assert!(p.status_menu().is_some(), "{state}");
        p.dismiss_status_menu(3.);
        assert!(p.surface().is_none(), "{state}");

        tap(&mut p, "show-manual");
        assert_eq!(p.surface().map(|s| s.node), Some(msel), "{state}");
        assert!(
            p.open_status_menu(tray, (300., 400.), true, false, 4.),
            "{state}"
        );
        assert_eq!(p.surface().map(|s| s.node), Some(menu), "{state}");
        p.dismiss_status_menu(5.);
        assert_eq!(p.surface().map(|s| s.node), Some(msel), "{state}");
    }
}
