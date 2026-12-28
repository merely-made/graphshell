use paint_list_api::{LayoutPoint, LayoutRect, PaintCmd, PathCommand};

use super::DerivedFacePalette;

pub(super) fn derive(address: &str) -> (Vec<u8>, DecodedIcon) {
    let bytes = pictograph::FaceKey::address(address)
        .derive()
        .expect("pictograph must encode every canonical node address");
    (bytes, DecodedIcon::default())
}

pub(super) fn inset(bounds: LayoutRect) -> LayoutRect {
    let gap = (1.0 - super::FACE_INSET) * 0.5;
    bounds.inflate(-bounds.width() * gap, -bounds.height() * gap)
}

/// Decode the current pictograph detail arm once in a unit square. A
/// camera zoom within that arm only places the paths, as a pan does.
#[derive(Default)]
pub(super) struct DecodedIcon {
    made_for: Option<(DerivedFacePalette, bool, bool)>,
    commands: Vec<PaintCmd>,
}

impl DecodedIcon {
    pub(super) fn draw(
        &mut self,
        file: &[u8],
        palette: DerivedFacePalette,
        bounds: LayoutRect,
        out: &mut Vec<PaintCmd>,
    ) {
        let made_for = (
            palette,
            bounds.width() >= pictograph::TEXT_THRESHOLD,
            bounds.width() >= pictograph::LOD_THRESHOLD,
        );
        if self.made_for != Some(made_for) {
            self.commands = pictograph::flat_icon::commands(
                file,
                &pictograph::palette_from_rgba(palette.colors()),
                bounds.width(),
                LayoutRect::new(LayoutPoint::zero(), LayoutPoint::new(1.0, 1.0)),
            )
            .expect("pictograph output must decode into flat paint-list paths");
            self.made_for = Some(made_for);
        }
        out.extend(self.commands.iter().map(|command| placed(command, bounds)));
    }
}

fn placed(command: &PaintCmd, bounds: LayoutRect) -> PaintCmd {
    let side = bounds.width().min(bounds.height());
    let origin = bounds.center() - LayoutPoint::new(side * 0.5, side * 0.5);
    let place = |p: &mut LayoutPoint| *p = *p * side + origin;
    let mut command = command.clone();
    if let PaintCmd::DrawPath(item) = &mut command {
        item.placement.bounds = bounds;
        for step in &mut item.path.commands {
            match step {
                PathCommand::MoveTo(to) | PathCommand::LineTo(to) => place(to),
                PathCommand::QuadTo { control, to } => {
                    place(control);
                    place(to);
                },
                PathCommand::CurveTo {
                    control1,
                    control2,
                    to,
                } => {
                    place(control1);
                    place(control2);
                    place(to);
                },
                PathCommand::Close => {},
            }
        }
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(commands: &[PaintCmd]) -> Vec<LayoutPoint> {
        let mut points = Vec::new();
        for command in commands {
            let PaintCmd::DrawPath(item) = command else {
                panic!("an icon is made of paths")
            };
            points.extend([item.placement.bounds.min, item.placement.bounds.max]);
            for step in &item.path.commands {
                match *step {
                    PathCommand::MoveTo(to) | PathCommand::LineTo(to) => points.push(to),
                    PathCommand::QuadTo { control, to } => points.extend([control, to]),
                    PathCommand::CurveTo {
                        control1,
                        control2,
                        to,
                    } => points.extend([control1, control2, to]),
                    PathCommand::Close => {},
                }
            }
        }
        points
    }

    #[test]
    fn a_kept_icon_draws_where_a_fresh_one_would() {
        let mut icon = DecodedIcon::default();
        for (seed, side, height, x) in [
            (1, 8.0, 8.0, 3.0),
            (1, 13.9, 13.9, 90.0),
            (1, 14.0, 14.0, 90.0),
            (1, 24.0, 36.0, 3.0),
            (1, 24.0, 24.0, 90.0),
            (2, 24.0, 24.0, 3.0),
            (2, 32.0, 32.0, 3.0),
            (2, 71.0, 45.0, 3.0),
        ] {
            let file = pictograph::FaceKey::address("mere://note/moved".to_owned())
                .derive()
                .unwrap();
            let palette = DerivedFacePalette::new([[seed, 9, 9, 255]; 8]);
            let bounds = LayoutRect::new(
                LayoutPoint::new(x, 40.0),
                LayoutPoint::new(x + side, 40.0 + height),
            );
            let mut kept = Vec::new();
            icon.draw(&file, palette, bounds, &mut kept);
            let fresh = pictograph::flat_icon::commands(
                &file,
                &pictograph::palette_from_rgba(palette.colors()),
                side,
                bounds,
            )
            .unwrap();
            assert_eq!(kept.len(), fresh.len());
            assert_eq!(points(&kept).len(), points(&fresh).len());
            for (a, b) in points(&kept).into_iter().zip(points(&fresh)) {
                assert!((a - b).length() < 1e-3, "{a:?} {b:?}");
            }
            for (a, b) in kept.iter().zip(&fresh) {
                let (PaintCmd::DrawPath(a), PaintCmd::DrawPath(b)) = (a, b) else {
                    unreachable!()
                };
                assert_eq!(format!("{:?}", a.fill), format!("{:?}", b.fill));
            }
        }
    }
}
