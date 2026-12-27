use crate::canvas::underlay::canvas_paint_list_empty;
use euclid::default::Point2D;
use genet_scripted_dom::NodeId as DomNodeId;
use kernel::geometry::PortablePoint;
use kernel::graph::NodeKey;
use layout_dom_api::LayoutDomMut;
use netrender::Scene;
use paint_list_api::{
    AlphaType, ColorF, CommonPlacement, DeviceIntSize, ExtendMode, GradientStop, IdNamespace,
    ImageItem, ImageKey, ImageRendering, ImageResource, LayoutPoint, LayoutRect, LayoutSize,
    LayoutTransform, PaintCmd, PaintList, PathCommand, PathData, PathItem, RadialGradientItem,
    RadialGradientPayload, RectItem, StrokeCap, StrokeJoin, StrokeStyle, TransformKind,
    TransformSpec,
};
use paint_list_render::{CompositeLayer, composite_paint_layers};
use seiche::NodeCollider;

use super::build::{
    background_cmds, bridge_ring_overlay, community_ring_overlay, field_overlay, hide_box,
    marquee_rect_cmds, qual, set_class, set_style,
};
use super::face_icon::DecodedIcon;
use super::fold_projection::FoldProjection;
use super::{Canvas, FACE_INSET, Face, NodeShape, NodeState, PAN_DECAY};
use bodies::ScreenBody;

fn place_fold_badges(
    dom: &mut genet_scripted_dom::ScriptedDom,
    stage: DomNodeId,
    pool: &mut Vec<(DomNodeId, DomNodeId, String)>,
    badges: &[((f32, f32), String)],
) {
    while pool.len() < badges.len() {
        let badge = dom.create_element(qual("div"));
        dom.set_attribute(badge, qual("class"), "gbadge");
        let text = dom.create_text("");
        dom.append_child(badge, text);
        dom.append_child(stage, badge);
        pool.push((badge, text, String::new()));
    }
    for (index, (badge, text, shown)) in pool.iter_mut().enumerate() {
        let Some(((x, y), wanted)) = badges.get(index) else {
            set_style(dom, *badge, "display: none;");
            continue;
        };
        if shown != wanted {
            dom.set_text_content(*text, wanted);
            *shown = wanted.clone();
        }
        set_style(
            dom,
            *badge,
            &format!(
                "transform: translate({}px, {}px); z-index: 2147483000;",
                x - FOLD_BADGE_HALF.0,
                y - FOLD_BADGE_HALF.1
            ),
        );
    }
}

const FOLD_BADGE_HALF: (f32, f32) = (12.0, 9.0);

impl Canvas {
    pub fn last_translation_error(&self) -> Option<paint_list_render::TranslationError> {
        self.last_translation_error
    }

    pub fn frame(&mut self, w: u32, h: u32) -> (Scene, bool) {
        self.reset_frame_time();
        self.frame_observed(w, h, None, &mut super::frame_profile::Unprofiled)
    }

    pub fn frame_profiled(
        &mut self,
        w: u32,
        h: u32,
        now_ms: impl FnMut() -> f64,
    ) -> (Scene, bool, super::CanvasFrameProfile) {
        self.reset_frame_time();
        let mut observer = super::frame_profile::Profiled::new(now_ms);
        let (scene, moving) = self.frame_observed(w, h, None, &mut observer);
        (scene, moving, observer.profile)
    }

    fn append_face(
        &mut self, item: &ScreenBody, crowded: bool, face_cmds: &mut Vec<PaintCmd>,
        face_images: &mut Vec<ImageResource>,
    ) {
        use super::node_looks::marks;
        let mut minimum = self.min_face_side_px();
        if self.adaptive_detail() {
            if item.has(marks::FIRST) || self.map_scene.has_focus(item.instance) {
                minimum = 0.0;
            } else if crowded {
                minimum = minimum.max(self.min_dom_side_px());
            }
        }
        if item.side_px() < minimum {
            return;
        }
        let Some(key) = self.map_scene.page(item.instance) else { return };
        let Some(face) = self.map_face(item.instance) else {return};
        let inset = (1.0 - FACE_INSET) * 0.5;
        let bounds = item.bounds.inflate(-item.bounds.width()*inset, -item.bounds.height()*inset);
        if face == Face::Derived {
            let Some(node) = self.graph.get_node(key) else {
                return;
            };
            let address = node.url();
            let file = match self.derived_face_cache.get_mut(address) {
                Some(file) => file,
                None => {
                    let bytes = pictograph::FaceKey::address(address)
                        .derive()
                        .expect("pictograph must encode every canonical node address");
                    self.derived_face_cache
                        .entry(address.to_owned())
                        .or_insert((bytes, DecodedIcon::default()))
                }
            };
            file.1
                .draw(&file.0, self.derived_face_palette, bounds, face_cmds);
            return;
        }
        if face != Face::Favicon {
            return;
        }
        let Some(favicon) = self
            .graph
            .get_node(key)
            .and_then(|node| node.favicon().copied())
        else {
            return;
        };
        if !self.resolved_images.touch(&favicon.digest) {
            self.request_image(favicon);
            return;
        }
        let Some((rgba, fav_w, fav_h)) = self.resolved_images.peek(&favicon.digest) else {
            return;
        };
        if rgba.is_empty() || fav_w == 0 || fav_h == 0 {
            return;
        }
        let img_key = ImageKey::new(IdNamespace(0), face_images.len() as u32);
        face_images.push(ImageResource {
            key: img_key,
            width: fav_w,
            height: fav_h,
            data: rgba.clone(),
        });
        face_cmds.push(PaintCmd::DrawImage(ImageItem {
            placement: CommonPlacement::new(bounds),
            image_key: img_key,
            image_rendering: ImageRendering::Auto,
            alpha_type: AlphaType::Alpha,
            color: ColorF {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        }));
    }

    fn append_stem(item: &ScreenBody, stem_cmds: &mut Vec<PaintCmd>) {
        let body = item.body;
        if body.ground_anchor.y - body.center.y < 0.5 {
            return;
        }
        let (gx, gy) = (body.ground_anchor.x, body.ground_anchor.y);
        stem_cmds.push(PaintCmd::DrawRect(RectItem {
            placement: CommonPlacement::new(LayoutRect::new(
                LayoutPoint::new(gx - 1.0, body.center.y),
                LayoutPoint::new(gx + 1.0, gy),
            )),
            color: ColorF {
                r: 0.5,
                g: 0.55,
                b: 0.66,
                a: 0.5,
            },
        }));
    }

    fn scene_body_layers(&self) -> (Vec<PaintCmd>, Vec<PaintCmd>, Vec<ImageResource>) {
        let mut scene_cmds: Vec<PaintCmd> = Vec::new();
        let mut scene_sprite_cmds: Vec<PaintCmd> = Vec::new();
        let mut scene_sprite_images: Vec<ImageResource> = Vec::new();
        for body in self.view.scene_bodies() {
            if let Some(handle) = &body.sprite {
                if let Some((rgba, iw, ih)) = self.scene_sprite_textures.get(handle) {
                    if !rgba.is_empty() && *iw > 0 && *ih > 0 {
                        let (cx, cy) = self
                            .camera
                            .to_screen(PortablePoint::new(body.position.x, body.position.y));
                        let r = (scene_body_half(&body.collider) * self.camera.zoom).max(1.0);
                        let img_key =
                            ImageKey::new(IdNamespace(2), scene_sprite_images.len() as u32);
                        scene_sprite_images.push(ImageResource {
                            key: img_key,
                            width: *iw,
                            height: *ih,
                            data: rgba.clone(),
                        });
                        scene_sprite_cmds.push(PaintCmd::PushTransform(TransformSpec {
                            origin: LayoutPoint::new(cx, cy),
                            transform: LayoutTransform::rotation(
                                0.0,
                                0.0,
                                1.0,
                                euclid::Angle::radians(body.rotation),
                            ),
                            kind: TransformKind::Standard,
                        }));
                        scene_sprite_cmds.push(PaintCmd::DrawImage(ImageItem {
                            placement: CommonPlacement::new(LayoutRect::new(
                                LayoutPoint::new(-r, -r),
                                LayoutPoint::new(r, r),
                            )),
                            image_key: img_key,
                            image_rendering: ImageRendering::Auto,
                            alpha_type: AlphaType::Alpha,
                            color: ColorF {
                                r: 1.0,
                                g: 1.0,
                                b: 1.0,
                                a: 1.0,
                            },
                        }));
                        scene_sprite_cmds.push(PaintCmd::PopTransform);
                        continue;
                    }
                }
            }
            let polygon: Option<Vec<(f32, f32)>> = match &body.collider {
                NodeCollider::Ball { .. } => None,
                NodeCollider::Square { half } | NodeCollider::RoundedSquare { half, .. } => {
                    Some(vec![
                        (-half, -half),
                        (*half, -half),
                        (*half, *half),
                        (-half, *half),
                    ])
                },
                NodeCollider::Hull { points, .. } if points.len() >= 3 => Some(points.clone()),
                NodeCollider::Hull { .. } => None,
            };
            match polygon {
                Some(corners) => {
                    let (s, c) = body.rotation.sin_cos();
                    let mut commands = Vec::with_capacity(corners.len() + 1);
                    let (mut min_x, mut min_y, mut max_x, mut max_y) =
                        (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                    for (i, &(lx, ly)) in corners.iter().enumerate() {
                        let wx = body.position.x + (lx * c - ly * s);
                        let wy = body.position.y + (lx * s + ly * c);
                        let (sx, sy) = self.camera.to_screen(PortablePoint::new(wx, wy));
                        min_x = min_x.min(sx);
                        min_y = min_y.min(sy);
                        max_x = max_x.max(sx);
                        max_y = max_y.max(sy);
                        let p = LayoutPoint::new(sx, sy);
                        commands.push(if i == 0 {
                            PathCommand::MoveTo(p)
                        } else {
                            PathCommand::LineTo(p)
                        });
                    }
                    commands.push(PathCommand::Close);
                    scene_cmds.push(PaintCmd::DrawPath(PathItem {
                        placement: CommonPlacement::new(LayoutRect::new(
                            LayoutPoint::new(min_x, min_y),
                            LayoutPoint::new(max_x, max_y),
                        )),
                        path: PathData { commands },
                        fill: Some(ColorF::new(0.42, 0.55, 0.85, 0.40)),
                        stroke: Some(StrokeStyle {
                            color: ColorF::new(0.64, 0.75, 0.98, 0.7),
                            width: 1.5,
                            cap: StrokeCap::Round,
                            join: StrokeJoin::Round,
                            dash: None,
                        }),
                    }));
                },
                None => {
                    let radius = match &body.collider {
                        NodeCollider::Ball { radius } => *radius,
                        NodeCollider::Hull { fallback, .. } => *fallback,
                        _ => continue,
                    };
                    let (cx, cy) = self
                        .camera
                        .to_screen(PortablePoint::new(body.position.x, body.position.y));
                    let r = (radius * self.camera.zoom).max(1.0);
                    let rect = LayoutRect::new(
                        LayoutPoint::new(cx - r, cy - r),
                        LayoutPoint::new(cx + r, cy + r),
                    );
                    scene_cmds.push(PaintCmd::DrawRadialGradient(RadialGradientItem {
                        placement: CommonPlacement::new(rect),
                        gradient: RadialGradientPayload {
                            center: LayoutPoint::new(cx, cy),
                            radius: LayoutSize::new(r, r),
                            extend_mode: ExtendMode::Clamp,
                            stops: vec![
                                GradientStop {
                                    offset: 0.0,
                                    color: ColorF::new(0.54, 0.66, 0.94, 0.32),
                                },
                                GradientStop {
                                    offset: 0.55,
                                    color: ColorF::new(0.44, 0.57, 0.87, 0.18),
                                },
                                GradientStop {
                                    offset: 1.0,
                                    color: ColorF::new(0.42, 0.55, 0.85, 0.0),
                                },
                            ],
                        },
                        tile_size: LayoutSize::new(2.0 * r, 2.0 * r),
                        tile_spacing: LayoutSize::zero(),
                    }));
                },
            }
        }
        (scene_cmds, scene_sprite_cmds, scene_sprite_images)
    }

    fn fluid_cmds(&self) -> Vec<PaintCmd> {
        let mut fluid_cmds: Vec<PaintCmd> = Vec::new();
        let fr = self.view.fluid_radius();
        for p in self.view.fluid_particles() {
            let (cx, cy) = self.camera.to_screen(PortablePoint::new(p.x, p.y));
            let r = (fr * 2.2 * self.camera.zoom).max(1.5);
            let rect = LayoutRect::new(
                LayoutPoint::new(cx - r, cy - r),
                LayoutPoint::new(cx + r, cy + r),
            );
            fluid_cmds.push(PaintCmd::DrawRadialGradient(RadialGradientItem {
                placement: CommonPlacement::new(rect),
                gradient: RadialGradientPayload {
                    center: LayoutPoint::new(cx, cy),
                    radius: LayoutSize::new(r, r),
                    extend_mode: ExtendMode::Clamp,
                    stops: vec![
                        GradientStop {
                            offset: 0.0,
                            color: ColorF::new(0.30, 0.62, 0.95, 0.5),
                        },
                        GradientStop {
                            offset: 1.0,
                            color: ColorF::new(0.30, 0.62, 0.95, 0.0),
                        },
                    ],
                },
                tile_size: LayoutSize::new(2.0 * r, 2.0 * r),
                tile_spacing: LayoutSize::zero(),
            }));
        }
        fluid_cmds
    }
}

fn scene_body_half(collider: &NodeCollider) -> f32 {
    match collider {
        NodeCollider::Ball { radius } => *radius,
        NodeCollider::Square { half } | NodeCollider::RoundedSquare { half, .. } => *half,
        NodeCollider::Hull { points, fallback } => points
            .iter()
            .map(|&(x, y)| x.abs().max(y.abs()))
            .fold(*fallback, f32::max),
    }
}

#[cfg(test)]
#[path = "frame/tests.rs"]
mod tests;

#[path = "frame/bodies.rs"]
pub(crate) mod bodies;
#[path = "frame/body_paint.rs"]
pub(crate) mod body_paint;
#[path = "frame/gnode.rs"]
mod gnode;
#[path = "frame/pin_mark.rs"]
mod pin_mark;
#[path = "frame/route_mark.rs"]
mod route_mark;
pub use route_mark::RouteEmphasis;
#[path = "frame/labels.rs"]
pub(crate) mod labels;
#[path = "frame/stack.rs"]
mod stack;
#[path = "frame/render_loop.rs"]
mod render_loop;
