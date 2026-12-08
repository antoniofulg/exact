use super::*;

#[test]
fn rem_translate_and_active_translate_follow_root_font_size() {
    let mut p = boot_source(
        r##"component App
  state on = false
  action flip
    on = not on
  view
    view width=400 height=200 background-color="#ffffff"
      view press=flip testId="sw" width=100 height=60 background-color="#00ff00" transition="translate 0ms"
        :active
          translate = "calc(1rem - 4px) 0px"
        view width=20 height=20 background-color="#ff0000" testId="thumb" translate=(on ? "calc(1rem - 4px) 0px" : "0px 0px")
      view testId="depth" width=20 height=20 translate="1rem 0px calc(2rem - 6px)"
"##,
    );
    p.frame();
    let id_of = |p: &Presenter<()>, name: &str| {
        let k = p.host().kernel();
        k.node_by_key(k.find_by_test_id(name)[0]).unwrap().id
    };
    let (sw, thumb, depth) = (id_of(&p, "sw"), id_of(&p, "thumb"), id_of(&p, "depth"));

    // Flip on -> thumb moves 12px right at 16px root.
    assert_eq!(p.host.dispatch_at(sw, Event::Press, 0.), None);
    p.frame();
    assert_eq!(p.host().presented(thumb).translate, (12., 0.));
    assert_eq!(p.host().presented(depth).translate, (16., 0.));
    assert_eq!(
        p.host().kernel().node(depth).unwrap().style.translate_z,
        26.
    );
    assert_eq!(pixel(&mut p, 14., 10.), [255, 0, 0]);

    // Hold press -> sw shifts right by 12px, thumb by 12 + 12 = 24px (24..44).
    assert!(p.pointer_down(50., 30., 10.).unwrap());
    p.tick(10.);
    assert_eq!(p.host().presented(sw).press_translate, [12., 0., 0., 0.]);
    assert_eq!(pixel(&mut p, 26., 10.), [255, 0, 0]);

    // Change root font size to 24px while pressed:
    // thumb translate -> 20px, sw press_translate -> 20px (thumb at 40..60), depth -> 24px / z=42px.
    assert_eq!(p.host.set_root_font_size(24.), None);
    p.frame();
    assert_eq!(p.host().presented(thumb).translate, (20., 0.));
    assert_eq!(p.host().presented(sw).press_translate, [20., 0., 0., 0.]);
    assert_eq!(p.host().presented(depth).translate, (24., 0.));
    assert_eq!(
        p.host().kernel().node(depth).unwrap().style.translate_z,
        42.
    );
    assert_eq!(pixel(&mut p, 42., 10.), [255, 0, 0]);
    assert_eq!(pixel(&mut p, 26., 10.), [0, 255, 0]);

    p.pointer_up(50., 30., 20.).unwrap();
}
