use super::*;
use netrender::{Scene, SceneFragment};
use paint_list_api::{DeviceIntSize, PaintList};
use paint_list_render::{CompositeLayer, composite_paint_layers};
// On the browser host, generic sans-serif alone can resolve to an empty
// family. Name the same registered face used for canvas titles.
const STYLE: &str = "\
    .board-title { position: absolute; margin: 0; padding: 0 7px; box-sizing: border-box; \
      font-family: var(--tabard-font-interface, IBM Plex Sans), sans-serif; font-size: 13px; line-height: 16px; \
      color: #f1efe5; overflow: hidden; white-space: nowrap; }";

/// One reusable text system per host, independent of the number of source parts.
#[derive(Default)]
pub struct Labels {
    text: BoardText,
    labels: Vec<(String, String, BoardRect)>,
}
impl Labels {
    pub fn register_font(&mut self, bytes: Vec<u8>) {
        self.text.register_font(bytes)
    }
    pub fn add(&mut self, scene: &mut Scene, r: BoardRect, label: &str, color: [f32; 4]) {
        scene.push_rect(r.x, r.y, r.x + r.width, r.y + r.height, color);
        self.labels.push((
            self.labels.len().to_string(),
            label.chars().take(180).collect(),
            r,
        ));
    }
    pub fn paint(&mut self, scene: &mut Scene, map: &DocumentMap) {
        self.paint_source(scene, map, None)
    }
    pub fn paint_source(
        &mut self,
        scene: &mut Scene,
        map: &DocumentMap,
        source: Option<(&crate::canvas::Canvas, uuid::Uuid)>,
    ) {
        let area = map.bounds;
        if !map.arrangement.mixed {
            scene.push_rect(
                area.x,
                area.y,
                area.x + area.width,
                area.y + area.height,
                [0.042, 0.075, 0.102, 0.96],
            );
        }
        for row in &map.rows {
            let selected = map.selected.iter().any(|t| {
                t.part == row.target.part
                    && (t.inclusion.is_empty() || t.inclusion == row.place.path)
            });
            let marker = if row.recursive {
                "↩"
            } else if row.open {
                "−"
            } else if row.nested {
                "+"
            } else {
                "·"
            };
            let part = map.part(&row.target);
            let kind = part
                .and_then(|p| p.roles.first())
                .map_or_else(|| part.map_or("", |p| p.kind.as_str()), |r| r.name.as_str());
            let image = match map.arrangement.mark {
                Mark::Favicon => source.and_then(|(c, key)| c.document_image(key, false)),
                Mark::Card if part.is_some_and(|p| p.kind == "raster") => {
                    source.and_then(|(c, key)| c.document_image(key, true))
                },
                _ => None,
            };
            let title = match map.arrangement.mark {
                Mark::Emblem => format!("{marker}  {kind}"),
                Mark::Favicon if image.is_some() => format!("       {marker} {}", row.label),
                Mark::Favicon => format!("{marker}  {kind}  {}", row.label),
                Mark::Card if image.is_some() => format!("       {marker} {}", row.label),
                Mark::Card => format!(
                    "{marker}  {}",
                    part.and_then(|p| p.text.as_deref()).unwrap_or(&row.label)
                ),
                Mark::Context => format!("{marker}  {kind}   /   {}", row.label),
            };
            let r = row.rect;
            self.add(
                scene,
                r,
                &title,
                if selected {
                    [0.07, 0.35, 0.36, 1.]
                } else {
                    [0.13, 0.19, 0.25, 1.]
                },
            );
            if let Some((key, data)) = image {
                let size = (r.height - 6.).min(r.width - 6.).clamp(2., 24.);
                scene.push_image(
                    r.x + 4.,
                    r.y + 3.,
                    r.x + 4. + size,
                    r.y + 3. + size,
                    key,
                    data,
                );
            }
            if selected {
                scene.push_rect(r.x, r.y, r.x + 3., r.y + r.height, [0.33, 0.89, 0.75, 1.]);
            }
        }
        for (row, r) in map.context_cards() {
            let body = map
                .part(&row.target)
                .and_then(|p| p.text.as_deref())
                .unwrap_or(&row.label);
            self.add(scene, r, body, [0.14, 0.26, 0.30, 1.]);
        }
    }
    pub fn finish(&mut self, scene: &mut Scene, width: u32, height: u32) -> Result<(), String> {
        if self.labels.is_empty() {
            return Ok(());
        }
        let titles = self.text.labels(&self.labels, width, height, STYLE);
        self.labels.clear();
        if let Some(titles) = titles {
            let layer = CompositeLayer {
                commands: titles.commands(),
                fonts: titles.fonts(),
                images: titles.images(),
            };
            let rendered =
                composite_paint_layers(DeviceIntSize::new(width as i32, height as i32), &[layer])
                    .map_err(|e| format!("{e:?}"))?;
            scene.append_fragment(SceneFragment::from_scene(rendered.scene));
        }
        Ok(())
    }
}
