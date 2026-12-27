use super::*;

#[test]
fn zoom_at_keeps_the_anchor_world_point_fixed() {
    let mut canvas = Canvas::new();
    canvas.camera.offset = (100.0, 50.0);
    canvas.camera.zoom = 1.0;
    let anchor = (200.0, 80.0);
    let world = |o: &Canvas| {
        (
            (anchor.0 - o.camera.offset.0) / o.camera.zoom,
            (anchor.1 - o.camera.offset.1) / o.camera.zoom,
        )
    };
    let before = world(&canvas);
    canvas.zoom_at(anchor, 2.0);
    let after = world(&canvas);
    assert!((after.0 - before.0).abs() < 0.01, "anchor world x fixed");
    assert!((after.1 - before.1).abs() < 0.01, "anchor world y fixed");
    assert_eq!(canvas.camera.zoom, 2.0, "zoom applied");
}

#[test]
fn screen_to_world_inverts_the_camera() {
    let mut canvas = Canvas::new();
    canvas.camera.offset = (100.0, 50.0);
    canvas.camera.zoom = 2.0;
    let w = canvas.screen_to_world((300.0, 150.0));
    assert!((w.x - 100.0).abs() < 0.01, "world x = (300-100)/2");
    assert!((w.y - 50.0).abs() < 0.01, "world y = (150-50)/2");
}

#[test]
fn camera_round_trips_and_guards_bad_zoom() {
    let mut canvas = Canvas::new();
    canvas.set_camera(CameraView {
        offset: (123.0, -45.0),
        zoom: 2.5,
    });
    let cv = canvas.camera();
    assert_eq!(cv.offset, (123.0, -45.0));
    assert_eq!(cv.zoom, 2.5);
    canvas.set_camera(CameraView {
        offset: (0.0, 0.0),
        zoom: 0.0,
    });
    assert_eq!(canvas.camera().zoom, 1.0);
}

#[test]
fn resize_keeps_the_viewport_center_world_point_fixed() {
    let mut canvas = Canvas::new();
    canvas.camera.offset = (512.0, 300.0);
    canvas.camera.zoom = 1.5;
    let center_world =
        |o: &Canvas| o.screen_to_world((o.view_w as f32 / 2.0, o.view_h as f32 / 2.0));
    let before = center_world(&canvas);
    canvas.resize(2560, 1504);
    let after = center_world(&canvas);
    assert!(
        (after.x - before.x).abs() < 0.01,
        "center world x fixed across resize"
    );
    assert!(
        (after.y - before.y).abs() < 0.01,
        "center world y fixed across resize"
    );
    assert_eq!(canvas.camera.zoom, 1.5, "resize leaves zoom untouched");
}

#[test]
fn fitting_all_pages_agrees_with_visible_fit_after_orbit() {
    let mut graph = Graph::new();
    let a = graph.add_node("https://first.test".to_string(), PortablePoint::zero());
    let b = graph.add_node("https://second.test".to_string(), PortablePoint::zero());
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(950, 320);
    canvas.camera.yaw = std::f32::consts::FRAC_PI_2;
    canvas.camera.tilt = 0.5;
    canvas.set_physics_paused(true);
    canvas.land_paused_positions(&[
        (a, PortablePoint::new(-1100., 140.)),
        (b, PortablePoint::new(1700., 140.)),
    ]);
    canvas.fit_to_content();
    let all = canvas.camera();
    assert!(canvas.fit_visible());
    assert_eq!(canvas.camera(), all);
    for page in [a, b] {
        let (x, y) = canvas.screen_position_of(page).unwrap();
        assert!((0.0..=950.).contains(&x) && (0.0..=320.).contains(&y));
    }
}
