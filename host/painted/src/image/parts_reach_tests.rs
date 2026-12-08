//! How far a part reaches: to the picture's own pixels at the painter's
//! texture side, down every size sharper than the ordinary decode, and into
//! a decode an ordinary picture holds (#3221).
use super::*;

#[test]
fn a_long_picture_is_cut_at_the_largest_size_within_the_bytes() {
    // A panorama at its own pixels behind a 3,000×700 clip: in these bytes a
    // part fits only far below the size it is drawn, and is still sharper
    // than the ordinary decode.
    let b = stub_png(64000, 1000);
    let h = png_decode::inspect(&mut std::io::Cursor::new(&b), b.len() as u64).unwrap();
    let want = ([[0., 3000. / 64000.], [0., 0.7]], 64000);
    let available = 9_633_792;
    let plan = fitted(h, want, 2048, 16384, available).expect("a part within the bytes");
    assert!(plan.peak_bytes() <= available && sharper(long(plan.full()), 2048, 64000));
    // No size sharper than the ordinary decode fits: none.
    assert!(fitted(h, want, 2048, 16384, 1 << 16).is_none());
}

#[test]
fn a_picture_whose_width_shows_at_the_texture_side_is_cut_at_its_own_pixels() {
    let (g, _w, mut i) = iso(assets(vec![], stub_png(16384, 1024)));
    i.backend.session.set_budget(256 * 1024 * 1024);
    // All of its width shows, and 700 rows.
    let stage = (16384., 700.);
    let mut k = tree(&[(1, "long.png", (13600., 850.))]);
    let part = |i: &mut Images, k: &Kernel| {
        place(i, k, &[1], stage);
        while i.backend.prepare() {}
        for _ in 0..3 {
            place(i, k, &[1], stage);
            while deliver(&g, i) {}
            i.poll();
            paint(i, k, &[1], stage);
        }
        assert!(i.shows_part());
        i.views[&1].sharp.held.as_ref().expect("a part").key()
    };
    assert_eq!(cut(&part(&mut i, &k)), 13600);
    resize(&mut k, 1, (16384., 1024.));
    let key = part(&mut i, &k);
    assert!(cut(&key) == 16384 && long(key.pixels) <= 16384, "{key:?}");
}

#[test]
fn a_zoomed_picture_shares_a_larger_decode_an_ordinary_view_holds() {
    let named = vec![("photo.png", stub_png(2800, 2100))];
    let (g, _w, mut i) = iso(assets(named, stub_png(8, 8)));
    // The ordinary decodes fit, a part of what shows of view 1 does not.
    i.backend.session.set_budget(40 * 1024 * 1024);
    let stage = (2400., 1800.);
    let mut k = tree(&[
        (1, "photo.png", (1600., 1200.)),
        (2, "photo.png", (2800., 2100.)),
    ]);
    let mut pix = StyleProps::default().with_rows(|r| {
        r.image_rendering = ImageRendering::Pixelated;
    });
    pix.mask.set(Sid::ImageRendering);
    let patch = Box::new(pix);
    apply(&mut k, &[Op::SetStyle { id: 2, patch }]);
    place(&mut i, &k, &[1, 2], stage);
    while i.backend.prepare() {}
    for _ in 0..3 {
        place(&mut i, &k, &[1, 2], stage);
        while deliver(&g, &i) {}
        i.poll();
    }
    let pixelated = i.views[&2].lease.as_ref().expect("its decode").key();
    assert!(pixelated.crop.whole() && pixelated.pixels == px(2800, 2100));
    let subscriptions = i.stats().subscriptions;
    // View 1 zoomed to the photo's own pixels: drawn from view 2's decode.
    resize(&mut k, 1, (2800., 2100.));
    place(&mut i, &k, &[1, 2], stage);
    let held = i.views[&1].sharp.held.as_ref().map(RasterLease::key);
    assert_eq!(held, Some(pixelated));
    assert!(i.views[&1].sharp.asked.is_none() && g.next_decode().is_none());
    assert_eq!(i.stats().subscriptions, subscriptions);
    paint(&mut i, &k, &[1, 2], stage);
    assert!(i.shows_part());
}
