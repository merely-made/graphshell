// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! [`sheets`](super::sheets) and vector-sheet's sheet.

use vector_sheet as d;

use super::convert::{Convert, cases, record};
use super::sheets as w;

cases!(w::FillRule = d::FillRule { NonZero, EvenOdd });
cases!(w::Role = d::Role { Ink, Accent, Muted });
record!(w::Paint = d::Paint { role, alpha });
cases!(w::Cap = d::Cap { Butt, Round, Square });
cases!(w::Join = d::Join { Miter, Round, Bevel });
cases!(w::Anchor = d::Anchor { Start, Middle, End });
cases!(w::Face = d::Face { Reading, Mono });

const fn point(x: f32, y: f32) -> w::Point {
    w::Point { x, y }
}

impl Convert<w::Seg> for d::Seg {
    fn convert(self) -> Result<w::Seg, String> {
        Ok(match self {
            Self::Move(x, y) => w::Seg::Move(point(x, y)),
            Self::Line(x, y) => w::Seg::Line(point(x, y)),
            Self::Quad(cx, cy, x, y) => w::Seg::Quad(w::Quad {
                control: point(cx, cy),
                to: point(x, y),
            }),
            Self::Cubic(ax, ay, bx, by, x, y) => w::Seg::Cubic(w::Cubic {
                first: point(ax, ay),
                second: point(bx, by),
                to: point(x, y),
            }),
            Self::Close => w::Seg::Close,
        })
    }
}

impl Convert<d::Seg> for w::Seg {
    fn convert(self) -> Result<d::Seg, String> {
        Ok(match self {
            Self::Move(p) => d::Seg::Move(p.x, p.y),
            Self::Line(p) => d::Seg::Line(p.x, p.y),
            Self::Quad(q) => d::Seg::Quad(q.control.x, q.control.y, q.to.x, q.to.y),
            Self::Cubic(c) => d::Seg::Cubic(
                c.first.x, c.first.y, c.second.x, c.second.y, c.to.x, c.to.y,
            ),
            Self::Close => d::Seg::Close,
        })
    }
}

impl Convert<w::Op> for d::Op {
    fn convert(self) -> Result<w::Op, String> {
        Ok(match self {
            Self::Fill { path, rule, paint } => w::Op::Fill(w::Fill {
                path: path.segs.convert()?,
                rule: rule.convert()?,
                paint: paint.convert()?,
            }),
            Self::Stroke {
                path,
                width,
                cap,
                join,
                paint,
            } => w::Op::Stroke(w::Stroke {
                path: path.segs.convert()?,
                width,
                cap: cap.convert()?,
                join: join.convert()?,
                paint: paint.convert()?,
            }),
            Self::Text {
                x,
                y,
                size,
                text,
                anchor,
                face,
                paint,
            } => w::Op::Text(w::Text {
                x,
                y,
                size,
                text,
                anchor: anchor.convert()?,
                face: face.convert()?,
                paint: paint.convert()?,
            }),
        })
    }
}

impl Convert<d::Op> for w::Op {
    fn convert(self) -> Result<d::Op, String> {
        Ok(match self {
            Self::Fill(fill) => d::Op::Fill {
                path: d::Path {
                    segs: fill.path.convert()?,
                },
                rule: fill.rule.convert()?,
                paint: fill.paint.convert()?,
            },
            Self::Stroke(stroke) => d::Op::Stroke {
                path: d::Path {
                    segs: stroke.path.convert()?,
                },
                width: stroke.width,
                cap: stroke.cap.convert()?,
                join: stroke.join.convert()?,
                paint: stroke.paint.convert()?,
            },
            Self::Text(text) => d::Op::Text {
                x: text.x,
                y: text.y,
                size: text.size,
                text: text.text,
                anchor: text.anchor.convert()?,
                face: text.face.convert()?,
                paint: text.paint.convert()?,
            },
        })
    }
}

impl Convert<w::Sheet> for d::VectorSheet {
    fn convert(self) -> Result<w::Sheet, String> {
        Ok(w::Sheet {
            width: self.width,
            height: self.height,
            ops: self.ops.convert()?,
        })
    }
}

/// Refuses a sheet its host should not paint.
impl Convert<d::VectorSheet> for w::Sheet {
    fn convert(self) -> Result<d::VectorSheet, String> {
        let sheet = d::VectorSheet {
            width: self.width,
            height: self.height,
            ops: self.ops.convert()?,
        };
        sheet.validate().map_err(|e| e.to_string())?;
        Ok(sheet)
    }
}
