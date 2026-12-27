use std::time::Instant;

use euclid::default::Point2D;

use super::*;
use crate::canvas::frame_profile::CanvasFrameProfile;

const SPACING: f32 = 64.0;
const VIEW: (u32, u32) = (1280, 800);

fn grid_width(pages: usize) -> usize {
    (pages as f64).sqrt().ceil().max(1.0) as usize
}

fn linked_grid(pages: usize, links: usize) -> (Canvas, Vec<NodeKey>) {
    let width = grid_width(pages);
    let mut graph = Graph::new();
    let mut keys: Vec<NodeKey> = Vec::with_capacity(pages);
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    for index in 0..pages {
        let key = graph.add_node(
            format!("https://data{}.example/item/{index}", index % 97),
            PortablePoint::zero(),
        );
        for _ in 0..links.min(index) {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let roll = (state >> 33) as usize;
            let back = match roll % 10 {
                0 => 1 + roll / 10 % index,
                1..=5 => 1 + roll / 10 % 6,
                _ => (width + roll / 10 % 7).saturating_sub(3),
            };
            graph.assert_relation(keys[index - back.clamp(1, index)], key, hyperlink());
        }
        keys.push(key);
    }
    let places: Vec<(NodeKey, PortablePoint)> = keys
        .iter()
        .enumerate()
        .map(|(index, &key)| {
            let nudge = |salt: usize| ((index * salt) % 17) as f32 - 8.0;
            let at = PortablePoint::new(
                (index % width) as f32 * SPACING + nudge(7),
                (index / width) as f32 * SPACING + nudge(11),
            );
            (key, at)
        })
        .collect();
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(VIEW.0, VIEW.1);
    canvas.set_physics_paused(true);
    canvas.land_paused_positions(&places);
    canvas.set_physics_paused(false);
    canvas.park_physics();
    canvas.fit_visible();
    canvas.cursor_moved(-10_000.0, -10_000.0);
    (canvas, keys)
}

fn look_from(canvas: &mut Canvas, zoom: f32) {
    canvas.fit_visible();
    let middle = (VIEW.0 as f32 / 2.0, VIEW.1 as f32 / 2.0);
    let centre = canvas.world_point_at(middle);
    canvas.camera.zoom = zoom;
    canvas.camera.offset = (middle.0 - centre.0 * zoom, middle.1 - centre.1 * zoom);
}

fn on_screen(canvas: &Canvas) -> usize {
    canvas.body_scratch.len()
}

#[test]
fn element_and_table_work_is_bounded_by_what_is_on_screen() {
    let (mut canvas, keys) = linked_grid(2_000, 3);
    canvas.frame(VIEW.0, VIEW.1);
    canvas.frame(VIEW.0, VIEW.1);
    assert_eq!(on_screen(&canvas), 2_000);
    let builds = canvas.looks.builds();
    let elements = canvas.node_tier.dom.len();
    canvas.camera.offset.0 += 5.0;
    canvas.frame(VIEW.0, VIEW.1);
    look_from(&mut canvas, 1.0);
    let (scene, _) = canvas.frame(VIEW.0, VIEW.1);
    assert!((100..600).contains(&on_screen(&canvas)));
    let near = scene.ops.len();
    assert_eq!(canvas.looks.builds(), builds);
    assert_eq!(canvas.node_tier.dom.len(), elements);
    assert!(canvas.node_tier.assigner.len() <= canvas.max_dom_gnodes());
    assert!(near < 4_000, "{near} operations for a close view");
    canvas.select_only(keys[1_000]);
    canvas.frame(VIEW.0, VIEW.1);
    assert_eq!(canvas.looks.builds(), builds);
}

fn profiled(canvas: &mut Canvas, clock: Instant, step: &mut u32) -> CanvasFrameProfile {
    *step += 1;
    canvas
        .frame_profiled_at(
            VIEW.0,
            VIEW.1,
            seiche::TICK_DURATION * *step,
            ElapsedStepConfig::default(),
            || clock.elapsed().as_secs_f64() * 1e3,
        )
        .2
}

fn report(label: &str, pages: usize, mut runs: Vec<CanvasFrameProfile>) {
    runs.sort_by(|a, b| a.total_ms().total_cmp(&b.total_ms()));
    let middle = &runs[runs.len() / 2];
    let stages: Vec<String> = CanvasFrameProfile::STAGES
        .iter()
        .zip(middle.stage_ms)
        .filter(|(_, ms)| *ms >= 0.05)
        .map(|(name, ms)| format!("{name} {ms:.2}"))
        .collect();
    println!(
        "{pages:>7} {label:<22} {:>9.3} ms  on screen {:>6}  commands {:>6}  {}",
        middle.total_ms(),
        middle.visible_nodes,
        middle.paint_commands_after_cull,
        stages.join(", ")
    );
}

fn table(canvas: &mut Canvas, keys: &[NodeKey], path: &str) {
    let clock = Instant::now();
    let mut step = 0;
    let pages = keys.len();
    let named = |label: &str| format!("{path} {label}");
    report(&named("first"), pages, vec![profiled(canvas, clock, &mut step)]);
    let smallest_face = canvas.min_face_side_px() * 1.1 / canvas.node_size(keys[0]);
    for (place, zoom) in [("", None), ("busy ", Some(smallest_face)), ("near ", Some(1.0))] {
        if let Some(zoom) = zoom {
            look_from(canvas, zoom);
        }
        for _ in 0..3 {
            profiled(canvas, clock, &mut step);
        }
        let still = (0..9).map(|_| profiled(canvas, clock, &mut step)).collect();
        report(&named(&format!("{place}still")), pages, still);
        let mut way = 1.0;
        let pans = (0..9)
            .map(|_| {
                way = -way;
                canvas.camera.offset.0 += 3.0 * way;
                canvas.camera.offset.1 += 5.0 * way;
                profiled(canvas, clock, &mut step)
            })
            .collect();
        report(&named(&format!("{place}pan")), pages, pans);
        let mut zoomed = 1.0;
        let zooms = (0..9)
            .map(|_| {
                zoomed = if zoomed > 1.0 { 1.0 / 1.01 } else { 1.01 };
                canvas.camera.zoom *= zoomed;
                profiled(canvas, clock, &mut step)
            })
            .collect();
        report(&named(&format!("{place}zoom")), pages, zooms);
        let picks = (0..9)
            .map(|round| {
                canvas.select_only(keys[(pages / 2 + round * 7) % pages]);
                profiled(canvas, clock, &mut step)
            })
            .collect();
        report(&named(&format!("{place}select")), pages, picks);
        canvas.clear_selection();
    }
    let moves = (0..5)
        .map(|round| {
            let nudge = if round % 2 == 0 { 2.0 } else { -2.0 };
            let moved = keys
                .iter()
                .map(|&key| {
                    let at = canvas.view.position_of(key).unwrap();
                    (key, Point2D::new(at.x + nudge, at.y))
                })
                .collect();
            canvas.physics.seed(moved);
            canvas.park_physics();
            profiled(canvas, clock, &mut step)
        })
        .collect();
    report(&named("near all moving"), pages, moves);
}

fn edits(canvas: &mut Canvas, keys: &[NodeKey], path: &str) {
    let clock = Instant::now();
    let mut step = 1_000_000;
    let pages = keys.len();
    let mut round = 0;
    let mut timed = |label: &str, edit: &mut dyn FnMut(&mut Canvas, usize)| {
        let (mut costs, mut frames, mut totals) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..3 {
            round += 1;
            let started = Instant::now();
            edit(canvas, round);
            canvas.park_physics();
            costs.push(started.elapsed().as_secs_f64() * 1e3);
            frames.push(profiled(canvas, clock, &mut step));
            // Keep each edit and its own frame paired. The sum of two
            // independent medians need not be the median interaction.
            totals.push(started.elapsed().as_secs_f64() * 1e3);
        }
        costs.sort_by(f64::total_cmp);
        totals.sort_by(f64::total_cmp);
        let label = format!("{path} {label}");
        println!("{pages:>7} {:<22} {:>9.3} ms", format!("{label} + frame"), totals[1]);
        println!("{pages:>7} {label:<22} {:>9.3} ms", costs[1]);
        report(&format!("{label}, frame"), pages, frames);
    };
    timed("new title", &mut |canvas, round| {
        let member = canvas.graph.get_node(keys[pages / 3 + round]).unwrap().id;
        assert!(canvas.set_node_title_for(member, format!("Title {round}")));
    });
    timed("new page", &mut |canvas, round| {
        open_page(canvas, keys[pages / 2 + round], round);
    });
}

fn open_page(canvas: &mut Canvas, from: NodeKey, round: usize) {
    assert!(canvas.ingest_graph(|graph| {
        let page = graph.add_node(
            format!("https://new.example/{round}"),
            PortablePoint::zero(),
        );
        graph.assert_relation(from, page, hyperlink());
        true
    }));
}

fn sizes() -> Vec<usize> {
    let sizes = std::env::var("CARTOGRAPHY_SCALE_SIZES").unwrap_or("1000,10000".into());
    sizes
        .split(',')
        .filter_map(|size| size.trim().parse().ok())
        .collect()
}

#[test]
#[ignore = "repeats one step for a profiler; CARTOGRAPHY_SCALE_STEP is still, select, look or page"]
fn repeat_one_step() {
    let step = std::env::var("CARTOGRAPHY_SCALE_STEP").unwrap_or("page".into());
    let (mut canvas, keys) = linked_grid(sizes()[0], 3);
    canvas.set_graph_grammar(true);
    look_from(&mut canvas, 1.0);
    canvas.frame(VIEW.0, VIEW.1);
    let started = Instant::now();
    let mut round = 0;
    while started.elapsed() < std::time::Duration::from_secs(12) {
        round += 1;
        let page = keys[(keys.len() / 2 + round * 7) % keys.len()];
        match step.as_str() {
            "select" => canvas.select_only(page),
            "page" => open_page(&mut canvas, page, round),
            "look" => canvas.set_node_size(canvas.graph.get_node(page).unwrap().id, 50.0),
            _ => {},
        }
        canvas.park_physics();
        canvas.frame(VIEW.0, VIEW.1);
    }
    let each = started.elapsed().as_secs_f64() * 1e3 / round as f64;
    println!("{step}: {round} rounds, {each:.2} ms each");
}

#[test]
#[ignore = "a release table; CARTOGRAPHY_SCALE_SIZES names the sizes"]
fn frame_cost_by_map_size() {
    measure_maps(false);
}

#[test]
#[ignore = "same release table with adaptive detail enabled"]
fn adaptive_frame_cost_by_map_size() {
    measure_maps(true);
}

fn measure_maps(adaptive: bool) {
    println!("adaptive_detail={adaptive}");
    for pages in sizes() {
        let started = Instant::now();
        let (mut canvas, keys) = linked_grid(pages, 3);
        canvas.set_graph_grammar(true);
        canvas.set_adaptive_detail(adaptive);
        println!("{pages:>7} built in {:.0} ms", started.elapsed().as_secs_f64() * 1e3);
        table(&mut canvas, &keys, "paint");
        edits(&mut canvas, &keys, "paint");
        #[cfg(feature = "gpu-nodes")]
        if let Ok(handles) = netrender::boot() {
            // Edits add pages. Repeat the same input on a pristine map.
            let (mut canvas, keys) = linked_grid(pages, 3);
            canvas.set_graph_grammar(true);
            canvas.set_adaptive_detail(adaptive);
            canvas.set_gpu_node_device(Some(crate::canvas::gpu_node_device_for(&handles)));
            canvas.set_gpu_node_tier(true);
            canvas.fit_visible();
            table(&mut canvas, &keys, "gpu");
            edits(&mut canvas, &keys, "gpu");
        }
    }
}

#[test]
fn adaptive_detail_keeps_individual_picks_links_and_full_faces_for_focus() {
    for tiered in [false, true] {
        let (mut canvas, keys) = linked_grid(100, 3);
        canvas.node_tier.forced = tiered;
        canvas.set_graph_grammar(true);
        let color = [249, 3, 47, 255];
        canvas.set_derived_face_palette(DerivedFacePalette::new([color; 8]));
        let face = color.map(|c| f32::from(c) / 255.0);
        let icons = |canvas: &mut Canvas| {
            let (scene, _) = canvas.frame(VIEW.0, VIEW.1);
            scene.iter_shapes().filter(|s| s.fill_color == Some(face)).count()
        };
        let zoom = canvas.min_face_side_px() * 1.1 / canvas.node_size(keys[0]);
        look_from(&mut canvas, zoom);
        assert!(!canvas.adaptive_detail());
        let full = icons(&mut canvas);
        assert!(full >= keys.len());
        let links = canvas.held_links();
        canvas.set_adaptive_detail(true);
        assert_eq!(icons(&mut canvas), 0);
        assert_eq!(on_screen(&canvas), keys.len());
        assert!(std::sync::Arc::ptr_eq(&links, &canvas.held_links()));
        for &key in &keys {
            let point = canvas.screen_position_of(key).unwrap();
            assert_eq!(canvas.pick_at(point), Some(key));
        }
        let key = keys[44];
        let (x, y) = canvas.screen_position_of(key).unwrap();
        canvas.cursor_moved(x, y);
        let one = icons(&mut canvas);
        assert!(one > 0 && one < full);
        canvas.pointer_down(PointerButton::Left, x, y);
        canvas.pointer_up(PointerButton::Left, x, y);
        assert_eq!(canvas.first_selected(), Some(key));
        canvas.cursor_moved(-100., -100.);
        look_from(&mut canvas, zoom * 0.5);
        assert_eq!(icons(&mut canvas), one, "focus survives the icon cutoff");
        let other = canvas.member_of(keys[45]).unwrap();
        canvas.set_member_foreground_pin(other, true);
        assert!(icons(&mut canvas) > one, "a second pinned item keeps its own face");
        canvas.set_member_foreground_pin(other, false);
        assert!(std::sync::Arc::ptr_eq(&links, &canvas.held_links()));
        look_from(&mut canvas, zoom * 2.0);
        assert!(icons(&mut canvas) >= keys.len());
        look_from(&mut canvas, zoom);
        canvas.set_adaptive_detail(false);
        assert_eq!(icons(&mut canvas), full);
    }
}

#[test]
fn simplifying_a_favicon_defers_only_its_pixels_until_the_item_has_focus() {
    use kernel::types::{ImageRef, ImageRole};
    let (mut canvas, keys) = linked_grid(100, 3);
    let key = keys[50];
    let icon = ImageRef::new([92; 32], 2, 2);
    assert!(canvas.ingest_graph(|graph| graph.set_node_image(key, ImageRole::Favicon, icon)));
    canvas.park_physics();
    canvas.set_adaptive_detail(true);
    let zoom = canvas.min_face_side_px() * 1.1 / canvas.node_size(key);
    look_from(&mut canvas, zoom);
    canvas.frame(VIEW.0, VIEW.1);
    assert!(canvas.take_image_requests().is_empty());
    assert_eq!(canvas.node_face(key), Face::Favicon);
    let target = canvas.map_scene.primary(key).unwrap();
    canvas.map_scene.focus_item(target);
    canvas.frame(VIEW.0, VIEW.1);
    assert_eq!(canvas.take_image_requests(), vec![icon]);
    canvas.register_resolved_image(icon.digest, vec![230; 16], 2, 2);
    let (scene, _) = canvas.frame(VIEW.0, VIEW.1);
    assert!(scene.ops.iter().any(|op| matches!(op, netrender::SceneOp::Image(_))));
}

#[test]
fn adaptive_detail_respects_the_existing_size_and_crowding_controls() {
    let (mut canvas, keys) = linked_grid(25, 1);
    let zoom = canvas.min_face_side_px() * 1.1 / canvas.node_size(keys[0]);
    canvas.set_adaptive_detail(true);
    canvas.set_derived_face_palette(DerivedFacePalette::new([[255, 0, 0, 255]; 8]));
    look_from(&mut canvas, zoom);
    let count = |canvas: &mut Canvas| {
        let (scene, _) = canvas.frame(VIEW.0, VIEW.1);
        scene.iter_shapes().filter(|s| s.fill_color == Some([1., 0., 0., 1.])).count()
    };
    let roomy = count(&mut canvas);
    canvas.set_max_dom_gnodes(4);
    let crowded = count(&mut canvas);
    canvas.set_min_dom_side_px(canvas.min_face_side_px());
    let detailed = count(&mut canvas);
    assert!(roomy >= keys.len());
    assert_eq!(crowded, 0);
    assert_eq!(detailed, roomy);
}
