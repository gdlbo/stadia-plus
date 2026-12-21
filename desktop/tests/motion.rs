#![cfg(feature = "gui")]
//! The shared smoothing helpers glide to new samples instead of stepping.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{self, Platform, WindowAdapter};

slint::slint! {
    import { SmoothAxis, SmoothLevel } from "../shared/ui/motion.slint";

    export component Probe inherits Window {
        in property <float> axis;
        in property <float> level;
        out property <float> axis-value: axis-motion.value;
        out property <float> level-value: level-motion.value;
        axis-motion := SmoothAxis { target: root.axis; }
        level-motion := SmoothLevel { target: root.level; }
    }
}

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
fn analog_values_glide_to_each_sample_and_settle() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(Cell::new(Duration::ZERO));
    platform::set_platform(Box::new(TestPlatform {
        window,
        clock: clock.clone(),
    }))
    .unwrap();
    let ui = Probe::new().unwrap();
    let advance = |millis: u64| {
        clock.set(clock.get() + Duration::from_millis(millis));
        platform::update_timers_and_animations();
    };
    advance(1);
    // Properties animate from their first evaluated value, as when first painted.
    assert_eq!(ui.get_axis_value(), 0.0);
    assert_eq!(ui.get_level_value(), 0.0);

    ui.set_axis(1.0);
    ui.set_level(1.0);
    advance(1);
    advance(30);
    let (axis, level) = (ui.get_axis_value(), ui.get_level_value());
    assert!(axis > 0.05 && axis < 0.95, "axis is in flight: {axis}");
    assert!(level > 0.05 && level < 0.95, "level is in flight: {level}");
    advance(400);
    assert_eq!(ui.get_axis_value(), 1.0);
    assert_eq!(ui.get_level_value(), 1.0);

    // Releasing glides back instead of snapping.
    ui.set_axis(0.0);
    ui.set_level(0.0);
    advance(1);
    advance(30);
    assert!(ui.get_axis_value() > 0.05, "axis settles back smoothly");
    advance(400);
    assert_eq!(ui.get_axis_value(), 0.0);
    assert_eq!(ui.get_level_value(), 0.0);

    // Out-of-range samples are clamped.
    ui.set_axis(3.0);
    ui.set_level(-2.0);
    advance(400);
    assert_eq!(ui.get_axis_value(), 1.0);
    assert_eq!(ui.get_level_value(), 0.0);
}
