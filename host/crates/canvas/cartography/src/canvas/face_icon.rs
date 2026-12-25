use paint_list_api::{LayoutPoint, LayoutRect, LayoutVector2D, PaintCmd, PathCommand};

use super::DerivedFacePalette;

/// One icon's decoded paths at the origin, kept until its size or palette
/// changes.
#[derive(Default)]
pub(super) struct DecodedIcon {
    made_for: Option<(DerivedFacePalette, u32, u32)>,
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
        let made_for = (palette, bounds.width().to_bits(), bounds.height().to_bits());
        if self.made_for != Some(made_for) {
            self.commands = pictograph::flat_icon::commands(
                file,
                &pictograph::palette_from_rgba(palette.colors()),
                bounds.width(),
                LayoutRect::new(
                    LayoutPoint::zero(),
                    LayoutPoint::new(bounds.width(), bounds.height()),
                ),
            )
            .expect("pictograph output must decode into flat paint-list paths");
            self.made_for = Some(made_for);
        }
        let by = bounds.min.to_vector();
        out.extend(self.commands.iter().map(|command| moved(command, by)));
    }
}

fn moved(command: &PaintCmd, by: LayoutVector2D) -> PaintCmd {
    let mut command = command.clone();
    if let PaintCmd::DrawPath(item) = &mut command {
        item.placement.bounds = item.placement.bounds.translate(by);
        for step in &mut item.path.commands {
            match step {
                PathCommand::MoveTo(to) | PathCommand::LineTo(to) => *to += by,
                PathCommand::QuadTo { control, to } => {
                    *control += by;
                    *to += by;
                },
                PathCommand::CurveTo {
                    control1,
                    control2,
                    to,
                } => {
                    *control1 += by;
                    *control2 += by;
                    *to += by;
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
        for (seed, side, x) in [
            (1, 24.0, 3.0),
            (1, 24.0, 90.0),
            (2, 24.0, 3.0),
            (2, 71.0, 3.0),
        ] {
            let file = pictograph::FaceKey::address("mere://note/moved".to_owned())
                .derive()
                .unwrap();
            let palette = DerivedFacePalette::new([[seed, 9, 9, 255]; 8]);
            let bounds = LayoutRect::new(
                LayoutPoint::new(x, 40.0),
                LayoutPoint::new(x + side, 40.0 + side),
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
