use super::*;
use genet_livery::{Device, LiveryDocument, StyleSet};
use genet_render_host::RenderCore;
use layout_dom_api::{LayoutDomMut, QualName};
use paint_list_api::{DeviceIntSize, PaintList};
use paint_list_render::{CompositeLayer, composite_paint_layers};
use scenery::paint::{
    PaintStyle, PresentedFrame, Resources, SceneLooks, SlotContent, StandardPainter, paint_view,
};
use scenery::{
    ChildEvent, Gestures, Input, Key, MeasuredMarks, PlainMarks, Refusal, SceneView, SlotAnswer,
    SlotAsk, SlotSizing, SlotWish, Slots, ViewId, ViewInput, ViewRequest,
};
use sceno::{
    Footprint, InstanceId, ProjectedItem, Representation, Scene, Size2, SourceRef, Transform2, Vec2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot};

const CARD: InstanceId = InstanceId(0);
const WIDTH: u32 = 720;
const HEIGHT: u32 = 540;

fn scene() -> (SceneSnapshot, SceneView) {
    let mut scene = Scene::new();
    let source =
        sceno::SourceInterner::for_scene(&scene).intern(&mut scene, SourceRef::new("page", "test"));
    scene.items.push(ProjectedItem {
        source,
        space: Scene::WORLD,
        transform: Transform2::translation(360., 270.),
        footprint: Footprint::Rect {
            size: Size2::new(610., 190.),
        },
        representation: Representation::LivePane,
        layer: 0,
        visible: true,
        hit: None,
        channels: vec![],
    });
    let snap = SceneSnapshot::from_dense(SceneEpoch(1), Revision(1), scene).unwrap();
    let mut view = SceneView::new(
        ViewId::mint(),
        Size2::new(WIDTH as f32, HEIGHT as f32),
        Default::default(),
    );
    view.present(&ViewInput::new(snap.epoch, snap.revision, &snap.tables));
    (snap, view)
}

// A real scrollable Genet document. Genet owns both the leaf's offsets
// and the scroll transform. The saved graph below owns its own camera.
struct Page {
    document: LiveryDocument<ScriptedDom>,
    leaf: NodeId,
    graph: Host,
}

impl Page {
    fn new() -> Self {
        let qual = |name: &str| QualName::new(None, Namespace::from(""), LocalName::from(name));
        let mut dom = ScriptedDom::new();
        let root = dom.create_element(qual("div"));
        dom.append_child(dom.document(), root);
        let leaf = dom.create_element(qual("custom-leaf"));
        dom.set_attribute(leaf, qual("key"), "7");
        dom.append_child(root, leaf);
        let style = StyleSet::cambium(&[
            "div { display:block; height:640px; background:#102245; padding-top:20px; } custom-leaf { display:block; width:100%; height:440px; }",
        ]);
        Self {
            document: LiveryDocument::new(dom, style, Device::screen(610., 190.)),
            leaf,
            graph: front(["derived", "favicon", "portrait"], PNG),
        }
    }

    fn fill(&mut self, ask: &SlotAsk) -> SlotAnswer<SlotContent> {
        let Size2 { w, h } = ask.allocation;
        let mut list = self.document.frame(w as u32, h as u32).unwrap();
        let [_, top, width, height] = self.document.content_rect(self.leaf).unwrap();
        let host = &mut self.graph;
        host.view.canvas_only = true;
        host.width = width as u32;
        host.height = height as u32;
        host.view.lay_out(&host.model, host.width, host.height);
        assert_eq!(tier_view(host).graph_size(), (host.width, host.height));
        let mut leaves = sprigging::LeafRegistry::new();
        let leaf = tier_view(host).paint_leaf(|_| ColorF::new(0.32, 0.54, 0.84, 1.));
        leaves.insert(7, Box::new(leaf));
        let mut rendered = sprigging::RenderedLeaves::new();
        leaves.render_into(|_| Some(Size { width, height }), &mut rendered);
        let mut images = list.images().to_vec();
        list.splice_host_leaf_slots(
            |key| rendered.commands_with_images(key, &mut images),
            |_| None,
        );
        let resources = Resources {
            fonts: list.fonts().to_vec(),
            images,
        };
        let frame =
            PresentedFrame::of_commands(list.commands().to_vec(), Some(Arc::new(resources)));
        SlotAnswer::Content {
            content: SlotContent::Frame(Arc::new(frame)),
            measured: Some(Size2::new(width, top + height)),
        }
    }
}

fn capture(
    core: &RenderCore,
    snap: &SceneSnapshot,
    view: &SceneView,
    slots: &Slots<SlotContent>,
    name: &str,
) -> image::RgbaImage {
    let style = PaintStyle::default();
    let looks = SceneLooks {
        tables: &snap.tables,
        style: &style,
        marks: None,
    };
    let mut painter = StandardPainter::new(view, &snap.tables, &style, &looks);
    let frame = paint_view(view, Some(slots), &mut painter);
    let layers: Vec<_> = frame
        .paint_layers()
        .map(|(commands, fonts, images)| CompositeLayer {
            commands,
            fonts,
            images,
        })
        .collect();
    let scene = composite_paint_layers(DeviceIntSize::new(WIDTH as i32, HEIGHT as i32), &layers)
        .unwrap()
        .scene;
    let (texture, _) = core.rasterize_scaled(
        &scene,
        WIDTH,
        HEIGHT,
        netrender::ColorLoad::Clear(wgpu::Color::WHITE),
        1.,
    );
    let pixels = core.read_rgba8_texture(&texture, WIDTH, HEIGHT).unwrap();
    let image = image::RgbaImage::from_vec(WIDTH, HEIGHT, pixels.rgba).unwrap();
    if let Some(dir) = std::env::var_os("SHARED_VIEW_DIR") {
        image
            .save(std::path::Path::new(&dir).join(format!("nested-{name}.png")))
            .unwrap();
    }
    image
}

fn green(pixel: [u8; 4]) -> bool {
    pixel == [16, 224, 72, 255]
}
fn red(pixel: [u8; 4]) -> bool {
    pixel == [230, 24, 64, 255]
}

#[test]
#[ignore = "native Genet and Netrender device"]
fn saved_scene_in_a_document_on_a_scene() {
    let core = RenderCore::boot(netrender::NetrenderOptions {
        enable_vello: true,
        tile_cache_size: Some(64),
        ..Default::default()
    })
    .unwrap();
    let (snap, mut view) = scene();
    let mut page = Page::new();
    let mut slots = Slots::new(0, Default::default());
    let mut wish = SlotWish::new(CARD);
    slots.refresh(&view, &[wish], &mut |ask: &SlotAsk| page.fill(ask));
    let slot = slots.slot(&view, CARD).unwrap();
    assert_eq!(slot.allocation, Size2::new(610., 190.));
    assert_eq!(slots.measured(view.id(), snap.epoch, CARD), None);
    let image = capture(&core, &snap, &view, &slots, "assigned");
    assert!(image.enumerate_pixels().all(|(x, y, p)| {
        p.0 == [255; 4] || ((54..666).contains(&x) && (174..366).contains(&y))
    }));
    let [x, y, w, h] = page.document.content_rect(page.leaf).unwrap();
    assert_eq!([w, h], [610., 440.]);
    let (mx, my) = tier_view(&page.graph).swatch().projected_positions()[1].1;
    let at = slot.to_view.apply(Vec2::new(x + mx, y + my));
    assert!(green(image.get_pixel(at.x as u32, at.y as u32).0), "{at:?}");
    assert!(
        !image.pixels().any(|p| red(p.0)),
        "the lower face leaked out"
    );
    let mut gestures = Gestures::new(Default::default());
    let wheel = Input::Wheel {
        at,
        delta: Vec2::new(0., 30.),
        held: Default::default(),
    };
    let handled = gestures
        .handle(view.stamp(), &wheel, &view, &slots)
        .unwrap();
    let [
        ViewRequest::Child {
            slot: target,
            event:
                ChildEvent::Input(Input::Wheel {
                    at: local, delta, ..
                }),
        },
    ] = handled.requests[..]
    else {
        panic!("{handled:?}")
    };
    assert_eq!(slot.slot, target);
    assert_eq!(
        page.document.node_under_pointer(local.x, local.y),
        Some(page.leaf)
    );
    let before = page.graph.view.camera_bookmark().unwrap();
    assert!(page.document.scroll_by(0., delta.y));
    slots.refresh(&view, &[wish], &mut |ask: &SlotAsk| page.fill(ask));
    assert_eq!(
        page.document.content_rect(page.leaf).unwrap()[1],
        y - delta.y
    );
    let shifted = capture(&core, &snap, &view, &slots, "scrolled");
    assert!(green(
        shifted.get_pixel(at.x as u32, (at.y - delta.y) as u32).0
    ));
    assert_eq!(page.graph.view.camera_bookmark().unwrap(), before);
    assert!(page.document.scroll_by(0., -delta.y));
    page.graph.view.apply(MereViewEvent::CameraZoom(
        (local.x - x, local.y - y),
        -delta.y,
    ));
    assert!(page.graph.view.camera_bookmark().unwrap().zoom > before.zoom);
    page.graph.view.restore_camera(before);

    wish.sizing = SlotSizing::Measured;
    wish.offer = Some(Size2::new(590., 500.));
    let change = slots.refresh(&view, &[wish], &mut |ask: &SlotAsk| page.fill(ask));
    assert_eq!(change.resized, [CARD]);
    let marks = MeasuredMarks {
        marks: &PlainMarks,
        slots: &slots,
        settings: *view.settings(),
        view: view.id(),
        epoch: snap.epoch,
    };
    view.present(&ViewInput {
        marks: &marks,
        ..ViewInput::new(snap.epoch, snap.revision, &snap.tables)
    });
    slots.refresh(&view, &[wish], &mut |ask: &SlotAsk| page.fill(ask));
    let active = slots.slot(&view, CARD).unwrap();
    assert_eq!(active.allocation, Size2::new(590., 460.));
    let open = capture(&core, &snap, &view, &slots, "measured");
    assert!(open.pixels().any(|p| red(p.0)) && open.pixels().any(|p| green(p.0)));
    let key = |key| Input::Key {
        key,
        held: Default::default(),
    };
    for input in [key(Key::Next), key(Key::Activate)] {
        gestures
            .handle(view.stamp(), &input, &view, &slots)
            .unwrap();
    }
    assert_eq!(gestures.entered(), Some(active.slot));
    let next = gestures
        .handle(view.stamp(), &key(Key::Next), &view, &slots)
        .unwrap();
    assert!(
        matches!(next.requests[..],[ViewRequest::Child{slot,event:ChildEvent::Input(Input::Key{key:Key::Next,..})}] if slot==active.slot)
    );

    let at = active.to_view.apply(Vec2::new(47., 71.));
    let down = Input::Down {
        pointer: 1,
        kind: scenery::PointerKind::Mouse,
        button: scenery::Button::Left,
        at,
        held: Default::default(),
        time: 0,
    };
    let pressed = gestures.handle(view.stamp(), &down, &view, &slots).unwrap();
    assert!(matches!(pressed.requests[..],[ViewRequest::Child{slot,..}] if slot==active.slot));
    // Losing capture while authorised notifies the current binding exactly once.
    let lost = gestures.cancel();
    assert!(lost.contains(&ViewRequest::Child {
        slot: active.slot,
        event: ChildEvent::Cancel,
    }));
    assert!(gestures.cancel().is_empty());
    assert!(!gestures.is_pressed());
    gestures
        .handle(view.stamp(), &key(Key::Activate), &view, &slots)
        .unwrap();
    let again = gestures.handle(view.stamp(), &down, &view, &slots).unwrap();
    assert!(matches!(again.requests[..], [ViewRequest::Child{slot,..}] if slot == active.slot));
    let closed = slots.refresh(&view, &[wish], &mut |_: &SlotAsk| {
        SlotAnswer::Refused(Refusal::Withdrawn)
    });
    assert_eq!(closed.ended, [active.slot]);
    assert!(!slots.accepts(active.slot) && slots.slot_at(&view, at).is_none());
    assert!(!slots.take_measure(active.slot, Size2::new(20., 10.)));
    let denied = capture(&core, &snap, &view, &slots, "withdrawn");
    assert!(!denied.pixels().any(|p| red(p.0) || green(p.0)));
    let movement = Input::Move {
        pointer: 1,
        at,
        held: Default::default(),
    };
    // Withdrawal is stricter: even a cancel must not be sent to refused content.
    let release = Input::Up {
        pointer: 1,
        at,
        held: Default::default(),
        time: 10,
    };
    for input in [movement, release, wheel, key(Key::Next)] {
        let handled = gestures
            .handle(view.stamp(), &input, &view, &slots)
            .unwrap();
        assert!(
            !handled
                .requests
                .iter()
                .any(|r| matches!(r, ViewRequest::Child { .. }))
        );
    }
    assert_eq!(gestures.entered(), None);
    assert!(!gestures.is_pressed());
    slots.refresh(&view, &[wish], &mut |ask: &SlotAsk| page.fill(ask));
    assert_ne!(active.slot, slots.slot(&view, CARD).unwrap().slot);
    assert!(!slots.accepts(active.slot));
    assert!(!slots.take_measure(active.slot, Size2::new(20., 10.)));
}
