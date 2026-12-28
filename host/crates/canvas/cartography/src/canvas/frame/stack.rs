//! The pool is laid out once. Its stage has an identity transform and
//! each visible seat is one transformed subtree, caption included. CSS
//! stack ranks are the indices in SceneView's order, including depth ties.
//! Keep font/image references local to the list that produced them.
use super::*;
use crate::canvas::node_looks::marks;
use std::ops::Range;
#[path = "stack/fronts.rs"]
mod fronts;
use fronts::Fronts;

enum Run {
    Pooled(Range<usize>),
    Direct(Range<usize>),
}

#[derive(Default)]
pub(super) struct Stack {
    runs: Vec<Run>,
    commands: Vec<PaintCmd>,
    images: Vec<ImageResource>,
}

impl Stack {
    pub(super) fn layers<'a>(
        &'a self,
        commands: &'a [PaintCmd],
        pool: &'a impl PaintList,
        layers: &mut Vec<CompositeLayer<'a>>,
    ) {
        for run in &self.runs {
            layers.push(match run {
                Run::Pooled(range) => CompositeLayer {
                    commands: &commands[range.clone()],
                    fonts: pool.fonts(),
                    images: pool.images(),
                },
                Run::Direct(range) => CompositeLayer {
                    commands: &self.commands[range.clone()],
                    fonts: &[],
                    images: &self.images,
                },
            });
        }
    }
}

fn children(commands: &[PaintCmd]) -> Vec<Range<usize>> {
    let mut depth = 0usize;
    let mut start = 0;
    let mut out = Vec::new();
    for (i, command) in commands.iter().enumerate() {
        match command {
            PaintCmd::PushTransform(_) => {
                if depth == 1 {
                    start = i;
                }
                depth += 1;
            },
            PaintCmd::PopTransform => {
                depth = depth.saturating_sub(1);
                if depth == 1 {
                    out.push(start..i + 1);
                }
            },
            _ => {},
        }
    }
    out
}

impl Canvas {
    /// One GPU pass is behind all of the pooled and direct layers.
    /// Promote a body only where it would cover earlier content or its
    /// own stem. Track the emitted face, not the whole GPU body: adjacent
    /// cards can touch and still be drawn together on the GPU.
    fn needs_direct_body(&self, item: &ScreenBody, fronts: &Fronts) -> bool {
        if fronts.is_empty() {
            return false;
        }
        let mut rect = item.bounds;
        if item.has(marks::SELECTED) || item.look.rung == crate::canvas::node_looks::Rung::LivePane
        {
            let reach = self.body_ink(&item.look, item.marks).ring_out * item.body.zoom;
            rect = rect.inflate(reach, reach);
        }
        fronts.intersects(rect)
    }

    pub(super) fn item_stack(
        &mut self,
        bodies: &mut [ScreenBody],
        pool: &[PaintCmd],
        badge_count: usize,
        tiered: bool,
    ) -> Stack {
        let mut stack = Stack::default();
        if self.render_gnodes_as_dom {
            return stack;
        }
        let mut ranges = children(pool);
        let tail = ranges.len().saturating_sub(badge_count);
        let badges = ranges.split_off(tail);
        let mut seats = ranges.into_iter();
        let mut start = 0;
        let mut fronts = Fronts::new(self.view_w, self.view_h);
        let crowded = bodies.len() > self.max_dom_gnodes();
        if !tiered {
            stack.commands.reserve(bodies.len());
        }
        for item in bodies {
            let first = stack.commands.len();
            Self::append_stem(item, &mut stack.commands);
            if item.has(marks::SEATED)
                && let Some(range) = seats.next()
            {
                if start < stack.commands.len() {
                    stack.runs.push(Run::Direct(start..stack.commands.len()));
                    start = stack.commands.len();
                }
                stack.runs.push(Run::Pooled(range));
                if tiered {
                    let reach = self.body_ink(&item.look, item.marks).ring_out * item.body.zoom;
                    fronts.push(item.bounds.inflate(reach, reach));
                    if item.has(marks::LABELLED) {
                        let label = self.map_caption_rect(item, self.caption_scale);
                        fronts.push(LayoutRect::new(
                            label.min.cast_unit(),
                            label.max.cast_unit(),
                        ));
                    }
                }
            } else if !tiered
                || first != stack.commands.len()
                || self.needs_direct_body(item, &fronts)
            {
                if tiered {
                    item.marks |= marks::DIRECT;
                    if let Some(page) = self.map_scene.page(item.instance) {
                        self.looks.mark(page, marks::DIRECT);
                    }
                }
                self.append_body(item, &mut stack.commands);
            }
            self.append_face(item, crowded, &mut stack.commands, &mut stack.images);
            if item.has(marks::KEPT) {
                stack
                    .commands
                    .extend(self.pin_mark_cmds(std::slice::from_ref(item)));
            }
            if tiered
                && let Some(bounds) = stack.commands[first..]
                    .iter()
                    .filter_map(crate::canvas::cull::paint_bounds)
                    .reduce(|a, b| a.union(&b))
            {
                fronts.push(bounds);
            }
        }
        if start < stack.commands.len() {
            stack.runs.push(Run::Direct(start..stack.commands.len()));
        }
        stack.runs.extend(badges.into_iter().map(Run::Pooled));
        stack
    }
}
