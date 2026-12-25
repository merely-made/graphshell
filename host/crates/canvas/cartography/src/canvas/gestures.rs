use super::CameraView;
use super::camera_host::CameraHost;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelUse {
    Page,
    Zoom,
    Pan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WheelMode {
    #[default]
    Zoom,
    Pan,
    Page,
}

impl WheelMode {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "zoom" => Ok(Self::Zoom),
            "pan" => Ok(Self::Pan),
            "page" => Ok(Self::Page),
            _ => Err(format!(
                "Unknown graph wheel mode {value:?}; choose zoom, pan or page"
            )),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Zoom => "zoom",
            Self::Pan => "pan",
            Self::Page => "page",
        }
    }
}

pub fn wheel_use(mode: WheelMode, ctrl: bool, meta: bool) -> WheelUse {
    if ctrl || meta {
        WheelUse::Zoom
    } else {
        match mode {
            WheelMode::Zoom => WheelUse::Zoom,
            WheelMode::Pan => WheelUse::Pan,
            WheelMode::Page => WheelUse::Page,
        }
    }
}

pub fn wheel_zoom<H: CameraHost>(host: &mut H, at: (f32, f32), dy: f32) {
    host.wheel_zoom_px(at, -dy);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchUse {
    Page,
    Drag,
    TwoFinger,
}

pub fn touch_use(fingers: usize, on_node: bool) -> TouchUse {
    match (fingers, on_node) {
        (0 | 1, false) => TouchUse::Page,
        (0 | 1, true) => TouchUse::Drag,
        _ => TouchUse::TwoFinger,
    }
}

pub type Fingers = [(f32, f32); 2];

fn centre(fingers: Fingers) -> (f32, f32) {
    (
        (fingers[0].0 + fingers[1].0) * 0.5,
        (fingers[0].1 + fingers[1].1) * 0.5,
    )
}

fn spread(fingers: Fingers) -> f32 {
    (fingers[0].0 - fingers[1].0).hypot(fingers[0].1 - fingers[1].1)
}

pub fn two_finger<H: CameraHost>(host: &mut H, from: Fingers, to: Fingers) {
    let before = host.camera();
    let (old_spread, new_spread) = (spread(from), spread(to));
    let scale = if old_spread > 1.0 && new_spread > 1.0 {
        new_spread / old_spread
    } else {
        1.0
    };
    let (low, high) = host.zoom_range();
    host.set_camera(CameraView {
        zoom: (before.zoom * scale).clamp(low, high),
        ..before
    });
    let zoom = host.camera().zoom;
    let (old_centre, new_centre) = (centre(from), centre(to));
    let world = (
        (old_centre.0 - before.offset.0) / before.zoom,
        (old_centre.1 - before.offset.1) / before.zoom,
    );
    host.set_camera(CameraView {
        offset: (new_centre.0 - world.0 * zoom, new_centre.1 - world.1 * zoom),
        zoom,
    });
    host.set_view_follow(false);
}

pub const PAN_GLIDE: f32 = 1.0 / (1.0 - 0.85);

pub fn pan_at_once<H: CameraHost>(host: &mut H, dx: f32, dy: f32) {
    let camera = host.camera();
    host.set_camera(CameraView {
        offset: (
            camera.offset.0 + dx * PAN_GLIDE,
            camera.offset.1 + dy * PAN_GLIDE,
        ),
        ..camera
    });
    host.set_view_follow(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Canvas;

    fn world_at(canvas: &Canvas, at: (f32, f32)) -> (f32, f32) {
        let view = canvas.camera();
        (
            (at.0 - view.offset.0) / view.zoom,
            (at.1 - view.offset.1) / view.zoom,
        )
    }

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn the_wheel_preference_preserves_modified_zoom_in_every_mode() {
        for (mode, plain) in [
            (WheelMode::Zoom, WheelUse::Zoom),
            (WheelMode::Pan, WheelUse::Pan),
            (WheelMode::Page, WheelUse::Page),
        ] {
            assert_eq!(wheel_use(mode, false, false), plain);
            for (ctrl, meta) in [(true, false), (false, true), (true, true)] {
                assert_eq!(wheel_use(mode, ctrl, meta), WheelUse::Zoom);
            }
        }
        assert_eq!(WheelMode::default(), WheelMode::Zoom);
        assert!(WheelMode::parse("unknown").is_err());
    }

    #[test]
    fn a_wheel_zoom_keeps_the_point_under_the_pointer() {
        let mut canvas = Canvas::new();
        canvas.resize(800, 600);
        let at = (200.0, 150.0);
        let before = world_at(&canvas, at);
        let zoom = canvas.camera().zoom;
        wheel_zoom(&mut canvas, at, -40.0);
        assert!(canvas.camera().zoom > zoom, "wheeling up enlarges");
        assert!(close(world_at(&canvas, at), before));
        let enlarged = canvas.camera().zoom;
        wheel_zoom(&mut canvas, at, 40.0);
        assert!(canvas.camera().zoom < enlarged, "wheeling down reduces");
        assert!(close(world_at(&canvas, at), before));
    }

    #[test]
    fn one_finger_is_the_pages_unless_it_holds_a_node() {
        assert_eq!(touch_use(1, false), TouchUse::Page);
        assert_eq!(touch_use(1, true), TouchUse::Drag);
        assert_eq!(touch_use(2, false), TouchUse::TwoFinger);
        assert_eq!(touch_use(2, true), TouchUse::TwoFinger);
    }

    #[test]
    fn two_fingers_pan_and_pinch_about_their_centre() {
        let mut canvas = Canvas::new();
        canvas.set_camera(CameraView {
            offset: (130.0, -40.0),
            zoom: 1.0,
        });
        let from = [(300.0, 300.0), (400.0, 300.0)];
        let held = world_at(&canvas, (350.0, 300.0));
        let to = [(280.0, 300.0), (480.0, 300.0)];
        two_finger(&mut canvas, from, to);
        assert!((canvas.camera().zoom - 2.0).abs() < 1e-4);
        assert!(close(world_at(&canvas, (380.0, 300.0)), held));
        let zoom = canvas.camera().zoom;
        let offset = canvas.camera().offset;
        two_finger(
            &mut canvas,
            [(0.0, 0.0), (100.0, 0.0)],
            [(10.0, 20.0), (110.0, 20.0)],
        );
        assert_eq!(canvas.camera().zoom, zoom);
        assert!(close(
            canvas.camera().offset,
            (offset.0 + 10.0, offset.1 + 20.0)
        ));
    }

    #[test]
    fn a_pinch_past_the_range_keeps_the_held_point() {
        let mut canvas = Canvas::new();
        let from = [(100.0, 100.0), (110.0, 100.0)];
        let held = world_at(&canvas, (105.0, 100.0));
        two_finger(&mut canvas, from, [(0.0, 100.0), (1000.0, 100.0)]);
        let zoom = canvas.camera().zoom;
        assert!(zoom < 100.0, "the canvas clamps the zoom");
        assert!(close(world_at(&canvas, (500.0, 100.0)), held));
    }

    #[test]
    fn a_pan_at_once_covers_the_glide() {
        let mut canvas = Canvas::new();
        let before = canvas.camera().offset;
        pan_at_once(&mut canvas, -42.0, 0.0);
        let after = canvas.camera().offset;
        assert!((after.0 - (before.0 - 42.0 * PAN_GLIDE)).abs() < 1e-3);
        assert_eq!(after.1, before.1);
    }
}
