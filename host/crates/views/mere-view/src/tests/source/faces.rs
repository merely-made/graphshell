use super::*;
use cartography::canvas::{
    saved_faces::{FaceProvider, ImagePixels},
    scene_host::find_scene,
};
use kernel::{
    graph::fixtures::GraphFixtures,
    types::{ImageRef, ImageRole},
};
use paint_list_api::{ImageResource, PaintCmd};
use sprigging::{ColorF, Leaf, PaintCx, Size};
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
#[path = "nested.rs"]
mod nested;

const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAGElEQVR4nGP8ukjtPwMDAwPT6omPQTQDADloBN/FOtaNAAAAAElFTkSuQmCC";

struct Pictures;

fn solid(rgba: [u8; 4]) -> ImagePixels {
    ImagePixels {
        width: 1,
        height: 1,
        data: Arc::new(rgba.to_vec()),
    }
}

impl FaceProvider for Pictures {
    fn favicon(&self, image: &ImageRef) -> Option<ImagePixels> {
        assert_eq!(image, &ImageRef::new([7; 32], 1, 1));
        Some(solid([16, 224, 72, 255]))
    }

    fn custom(&self, member: Uuid, kind: &str) -> Option<ImagePixels> {
        assert_eq!((member, kind), (id(3), "portrait"));
        Some(solid([230, 24, 64, 255]))
    }
}

fn front(choices: [&str; 3], sprite: &str) -> Host {
    let mut graph = session_graph();
    let key = graph.get_node_by_id(id(2)).unwrap().0;
    assert!(graph.set_node_image(key, ImageRole::Favicon, ImageRef::new([7; 32], 1, 1)));
    let mut scene = find_scene(graph.facets(), &graph, None).unwrap().unwrap();
    scene.cartography = scene
        .cartography
        .with_sprites([(id(1), sprite.to_owned())])
        .with_faces(
            (1..=3)
                .zip(choices)
                .map(|(n, choice)| (id(n), choice.to_owned())),
        );
    let mut facets = graph.facets().clone();
    cartography::saved_scene::write_saved_scene(&mut facets, id(99), &scene);
    graph.install_facets(facets).unwrap();
    let mut source = GraphSource::new(graph, 1, true);
    source.faces = Some(Arc::new(Pictures));
    Host::new(
        MereViewModel {
            graph: source.graph_model(),
            source: Some(source),
            layout: SAVED_SCENE_LAYOUT.into(),
            ..Default::default()
        },
        800,
        600,
    )
}

fn painted(host: &Host) -> (Vec<PaintCmd>, Vec<ImageResource>) {
    let mut leaf = tier_view(host).paint_leaf(|_| ColorF::new(0.2, 0.3, 0.4, 1.));
    let mut commands = Vec::new();
    let mut cx = PaintCx::new(
        &mut commands,
        Size {
            width: host.width as f32,
            height: host.height as f32,
        },
    );
    leaf.paint(&mut cx);
    let images = cx.images().to_vec();
    let keys = commands.iter().filter_map(|cmd| match cmd {
        PaintCmd::DrawImage(item) => Some(item.image_key),
        _ => None,
    });
    assert!(keys.eq(images.iter().map(|image| image.key)));
    (commands, images)
}

#[test]
fn saved_faces_follow_provider_lifetime_without_changing_the_saved_choice() {
    let mut host = front(["sprite", "favicon", "portrait"], PNG);
    let swatch = tier_view(&host).swatch();
    // Another consumer can also enable Cartography's image decoder.
    let expected = painted(&front(["sprite", "bare", "bare"], PNG)).1.len();
    #[cfg(feature = "front-images")]
    assert_eq!(expected, 1);
    for present in [true, false, true] {
        host.model.source.as_mut().unwrap().faces =
            present.then(|| Arc::new(Pictures) as Arc<dyn FaceProvider>);
        for _ in 0..2 {
            let (_, images) = painted(&host);
            assert_eq!(images.len(), expected + if present { 2 } else { 0 });
            if expected > 0 {
                assert_eq!((images[0].width, images[0].height), (2, 2));
            }
            if present {
                assert_eq!(*images[expected].data, [16, 224, 72, 255]);
                assert_eq!(*images[expected + 1].data, [230, 24, 64, 255]);
            }
            assert_eq!(tier_view(&host).swatch(), swatch);
        }
    }
    let graph = &host.model.source.as_ref().unwrap().graph;
    let saved = find_scene(graph.facets(), graph, None).unwrap().unwrap();
    assert_eq!(
        saved
            .cartography
            .face_iter()
            .map(|(_, s)| s)
            .collect::<Vec<_>>(),
        ["sprite", "favicon", "portrait"]
    );
}

#[test]
fn a_change_of_provider_does_not_interrupt_a_pan() {
    use cambium::PointerPhase::*;
    let mut host = front(["bare", "favicon", "portrait"], PNG);
    assert_eq!(painted(&host).1.len(), 2);
    host.view
        .apply(MereViewEvent::CameraPointer(Down, (75., 80.)));
    host.view
        .apply(MereViewEvent::CameraPointer(Move, (125., 80.)));
    let panned = host.view.camera_bookmark().unwrap();
    host.model.source.as_mut().unwrap().faces = None;
    assert!(painted(&host).1.is_empty());
    assert_eq!(host.view.camera_bookmark().unwrap(), panned);
    host.view
        .apply(MereViewEvent::CameraPointer(Move, (145., 80.)));
    assert_ne!(host.view.camera_bookmark().unwrap(), panned);
}

#[test]
fn explicit_bare_beats_a_sprite_and_missing_faces_do_not_derive() {
    let bare = painted(&front(["bare"; 3], PNG));
    let missing = painted(&front(
        ["sprite", "sprite", "favicon"],
        "data:image/png;base64,broken",
    ));
    let derived = painted(&front(["derived", "bare", "bare"], PNG));
    assert!(bare.1.is_empty() && missing.1.is_empty() && derived.1.is_empty());
    assert_eq!(format!("{:?}", bare.0), format!("{:?}", missing.0));
    assert!(derived.0.len() > bare.0.len());
}
