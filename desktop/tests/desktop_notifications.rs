#![cfg(feature = "gui")]
//! Font-independent checks: they compare colours, not glyph positions, so they
//! hold on every platform (the pixel-exact workflow test lives in desktop_ui.rs).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{self, Platform, WindowAdapter};
use slint::{ComponentHandle, LogicalSize, Rgb8Pixel};

slint::include_modules!();

struct TestPlatform {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

#[test]
fn error_snackbar_has_its_own_colour_and_normal_style_returns() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(Cell::new(Duration::ZERO));
    platform::set_platform(Box::new(TestPlatform {
        window: window.clone(),
        clock: clock.clone(),
    }))
    .expect("install test platform");

    let ui = AppWindow::new().expect("create desktop UI");
    ui.show().expect("show desktop UI");
    ui.window().set_size(LogicalSize::new(1000.0, 640.0));

    // Notifications: the error style uses its own container colour. Sampling the
    // dominant colour of the bottom-right corner does not depend on font metrics.
    let dominant = |ui: &AppWindow| {
        let size = ui.window().size();
        let stride = size.width as usize;
        let mut pixels = vec![Rgb8Pixel::default(); stride * size.height as usize];
        for _ in 0..3 {
            clock.set(clock.get() + Duration::from_millis(175));
            platform::update_timers_and_animations();
            ui.window().request_redraw();
            window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, stride);
            });
        }
        let mut counts = std::collections::HashMap::new();
        for y in (size.height as usize - 80)..(size.height as usize - 20) {
            for x in (size.width as usize - 90)..(size.width as usize - 24) {
                let p = pixels[y * stride + x];
                *counts.entry([p.r, p.g, p.b]).or_insert(0u32) += 1;
            }
        }
        counts.into_iter().max_by_key(|(_, n)| *n).unwrap().0
    };
    let idle = dominant(&ui);
    assert!(
        idle == [17, 19, 24] || idle == [24, 27, 34],
        "no snackbar before a notification (got {idle:?})"
    );
    ui.invoke_show_notification("Saved".into());
    let normal = dominant(&ui);
    assert_ne!(normal, idle, "snackbar appears for a notification");
    ui.invoke_show_error_notification("Save failed".into());
    let error = dominant(&ui);
    assert_ne!(error, idle, "error snackbar appears");
    assert_ne!(
        error, normal,
        "error snackbar uses the error container colour"
    );
    ui.invoke_show_notification("Saved".into());
    assert_eq!(dominant(&ui), normal, "normal style returns after an error");
}
