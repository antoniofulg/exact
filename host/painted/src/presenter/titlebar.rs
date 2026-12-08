use super::*;
use exact_kernel::{AppRegion, StyleId};

impl<D: DataSource> Presenter<D> {
    /// Whether the loaded plan provides app-region styling for an overlay.
    pub fn uses_window_drag_regions(&self) -> bool {
        self.host.runner().plan().bindings.iter().any(|binding| {
            binding.kind == exact_plan::BindingKind::Style
                && binding.id == StyleId::AppRegion as u16
        })
    }

    /// Classify a native window drag using the last painted pointer geometry.
    /// The window procedure may call this while it owns the window's input.
    pub fn window_drag_hit(&self, x: f32, y: f32) -> bool {
        if !self.display.contains(x, y)
            || self.shape_surface_open()
            || !self.alerts.is_empty()
            || self.menu.is_some()
            || self.sheet_open()
        {
            return false;
        }
        let Some(id) = self.painted_hit_with_region(&self.boxes, x, y, PaintHit::Published, true)
        else {
            return false;
        };
        let mut cursor = Some(id);
        while let Some(node) = cursor.and_then(|id| self.host.kernel().node(id)) {
            if node.style.mask.has(StyleId::AppRegion) {
                return node.style.app_region == AppRegion::Drag;
            }
            cursor = node.parent;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_kernel::Rect;

    #[test]
    fn a_control_inside_the_title_bar_keeps_its_mouse_input() {
        let plan = crate::test_plan(
            r#"component App
  state picked = false
  action choose
    picked = true
  view
    column width=240 height=80
      row width="env(titlebar-area-width, 0px)" height=64 margin-top="env(titlebar-area-y, 0px)" app-region="drag"
        box width=70 height=32 app-region="no-drag"
          button "Choose" press=choose width=70 height=32 -exact-hit-slop-right=8
"#,
        );
        let (mut presenter, error) = Presenter::boot_with_fixture_fonts(
            &plan,
            (),
            (240., 80.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        assert!(presenter.uses_window_drag_regions());

        let kernel = presenter.host_mut().runner_mut().kernel_mut();
        let env = kernel
            .env()
            .with_titlebar_area(Some(Rect::new(0., 4., 150., 32.)));
        kernel.set_env(env).unwrap();
        assert_eq!(presenter.resize(240., 80.), None);
        presenter.frame();

        assert!(!presenter.window_drag_hit(10., 20.));
        assert!(!presenter.window_drag_hit(75., 20.));
        assert!(presenter.window_drag_hit(100., 20.));
        assert!(presenter.window_drag_hit(100., 48.));
        assert!(!presenter.window_drag_hit(160., 20.));
        assert!(!presenter.window_drag_hit(100., 2.));
    }
}

#[cfg(test)]
#[test]
fn an_inline_drag_exclusion_needs_no_press_handler() {
    let plan = crate::test_plan(
        r#"component App
  view
    text app-region="drag" font-size=18
      text "Blocked" app-region="no-drag" testId="blocked"
      text " Drag" testId="drag"
"#,
    );
    let (mut presenter, error) = Presenter::boot_with_fixture_fonts(
        &plan,
        (),
        (240., 80.),
        1.,
        PathBuf::new(),
        PainterChoice::Cpu,
    )
    .unwrap();
    assert!(error.is_none(), "{error:?}");
    presenter.frame();
    let center = |name| {
        let kernel = presenter.host.kernel();
        let view = kernel
            .node_by_key(kernel.find_by_test_id(name)[0])
            .unwrap()
            .id;
        presenter.inline_box(view).unwrap().center()
    };
    let (x, y) = center("blocked");
    assert!(!presenter.window_drag_hit(x, y));
    let (x, y) = center("drag");
    assert!(presenter.window_drag_hit(x, y));
}
