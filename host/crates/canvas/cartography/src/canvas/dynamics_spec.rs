use std::collections::{BTreeMap, HashMap};

use kernel::graph::NodeKey;
pub use seiche::Observable;
pub use seiche::spec::*;
use seiche::{Admission, Force, Role};

use super::Canvas;
use super::channels::{Channel, ChannelValues};
use super::composition::{GroupSource, PhysicsComposition, PhysicsGrouping};
use super::physics_catalog::{
    LawInputs, LawSources, PhysicsDepthSource, PhysicsKindSource, PhysicsLaw, PhysicsMassSource,
    PhysicsOverlay,
};
use super::schedule::{PhysicsStage, StageStop};

pub struct CanvasCatalog;

impl CanvasCatalog {
    fn nominal() -> LawInputs<'static> {
        let (a, b) = (NodeKey::new(0), NodeKey::new(1));
        let sites = HashMap::from([(a, "a.test".to_string()), (b, "b.test".to_string())]);
        LawInputs::from_parts(vec![a, b], vec![(a, b)], sites)
    }
}

impl SpecCatalog for CanvasCatalog {
    fn preset(&self, id: &str, at: PresetAt) -> Option<Vec<Box<dyn Force>>> {
        let inputs = Self::nominal();
        match at {
            PresetAt::Law => Some(inputs.law_forces(PhysicsLaw::parse(id)?, LawSources::bare())),
            PresetAt::Overlay => {
                Some(vec![inputs.overlay_force(
                    PhysicsOverlay::parse(id)?,
                    LawSources::bare(),
                )])
            },
        }
    }

    fn admits(&self, law: &str, overlay: &str) -> Option<Admission> {
        Some(PhysicsLaw::parse(law)?.admits(PhysicsOverlay::parse(overlay)?))
    }
}

pub fn derive(spec: &DynamicsSpec) -> Result<Derived, SpecError> {
    spec.derive(&CanvasCatalog)
}

pub const SLOT_KIND: &str = "kind";
pub const SLOT_GROUPS: &str = "groups";
pub const SLOT_MASS: &str = "mass";
pub const SLOT_DEPTH: &str = "depth";
pub const SLOTS: [&str; 4] = [SLOT_KIND, SLOT_GROUPS, SLOT_MASS, SLOT_DEPTH];

#[derive(Clone, Debug, PartialEq)]
pub enum BindError {
    Refused(SpecError),
    Unbound { place: String, reason: String },
}

impl std::fmt::Display for BindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BindError::Refused(error) => error.fmt(f),
            BindError::Unbound { place, reason } => write!(f, "at {place}: {reason}"),
        }
    }
}

impl std::error::Error for BindError {}

fn unbound(place: impl Into<String>, reason: impl Into<String>) -> BindError {
    BindError::Unbound {
        place: place.into(),
        reason: reason.into(),
    }
}

fn runtime_f32(value: f64, place: &str) -> Result<f32, BindError> {
    let runtime = value as f32;
    if !value.is_finite() || !runtime.is_finite() || (value != 0.0 && runtime == 0.0) {
        return Err(unbound(
            place,
            "value cannot be represented by the canvas runtime",
        ));
    }
    Ok(runtime)
}

fn validate_runtime_fields(spec: &DynamicsSpec) -> Result<(), BindError> {
    fn flat_node(node: &Node, place: &str) -> Result<(), BindError> {
        match node {
            Node::Mix { parts, .. } => {
                for (i, part) in parts.iter().enumerate() {
                    if let Node::Preset { weight, .. } = part {
                        runtime_f32(*weight, &format!("{place}.parts[{i}].weight"))?;
                    }
                }
            },
            Node::Grouped { outer, .. } => {
                if let Node::Preset { weight, .. } = outer.as_ref() {
                    runtime_f32(*weight, &format!("{place}.outer.weight"))?;
                }
            },
            Node::Schedule { .. } | Node::Preset { .. } | Node::Raw { .. } => {},
        }
        Ok(())
    }

    match &spec.root {
        Node::Schedule { stages, .. } => {
            for (i, stage) in stages.iter().enumerate() {
                flat_node(&stage.node, &format!("root.stages[{i}].node"))?;
            }
        },
        root => flat_node(root, "root")?,
    }
    if let Some(target) = &spec.target {
        runtime_f32(target.anchored_pull, "target.anchored_pull")?;
    }
    let Realization::Integrate { damping } = spec.realization;
    if let Some(damping) = damping {
        runtime_f32(damping, "realization.damping")?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundSources {
    pub kind: PhysicsKindSource,
    pub groups: PhysicsKindSource,
    pub mass: PhysicsMassSource,
    pub depth: PhysicsDepthSource,
}

impl Default for BoundSources {
    fn default() -> Self {
        Self {
            kind: PhysicsKindSource::Site,
            groups: PhysicsKindSource::Site,
            mass: PhysicsMassSource::Degree,
            depth: PhysicsDepthSource::Roots,
        }
    }
}

impl BoundSources {
    pub fn channels(&self) -> BTreeMap<String, String> {
        [
            (SLOT_KIND, Channel::Kind(self.kind)),
            (SLOT_GROUPS, Channel::Groups(self.groups)),
            (SLOT_MASS, Channel::Mass(self.mass)),
            (SLOT_DEPTH, Channel::Depth(self.depth)),
        ]
        .into_iter()
        .map(|(slot, channel)| (slot.to_string(), channel.id()))
        .collect()
    }
}

pub fn resolve_channels(channels: &BTreeMap<String, String>) -> Result<BoundSources, BindError> {
    let mut sources = BoundSources::default();
    for (slot, id) in channels {
        let place = format!("channels.{slot}");
        if !SLOTS.contains(&slot.as_str()) {
            return Err(unbound(
                place,
                format!("no preset reads a slot named {slot}"),
            ));
        }
        let channel =
            Channel::parse(id).ok_or_else(|| unbound(&place, format!("unknown channel {id}")))?;
        match (slot.as_str(), channel) {
            (SLOT_KIND, Channel::Kind(source)) => sources.kind = source,
            (SLOT_GROUPS, Channel::Groups(source)) => sources.groups = source,
            (SLOT_MASS, Channel::Mass(source)) => sources.mass = source,
            (SLOT_DEPTH, Channel::Depth(source)) => sources.depth = source,
            _ => return Err(unbound(place, format!("the {slot} slot cannot read {id}"))),
        }
    }
    Ok(sources)
}

pub const RAW_SLOT_PAIRS: &str = "pairs";
pub const RAW_SLOT_MASSES: &str = "masses";
pub const RAW_SLOT_KINDS: &str = "kinds";
pub const RAW_SLOT_GROUPS: &str = "groups";
pub const RAW_SLOT_DEPTHS: &str = "depths";
pub const RAW_SLOT_RADII: &str = "radii";
pub const RAW_SLOTS: [&str; 6] = [
    RAW_SLOT_PAIRS,
    RAW_SLOT_MASSES,
    RAW_SLOT_KINDS,
    RAW_SLOT_GROUPS,
    RAW_SLOT_DEPTHS,
    RAW_SLOT_RADII,
];

pub fn raw_input_channel(place: &str, input: &InputSlot<'_>) -> Result<Option<Channel>, BindError> {
    let here = format!("{place}.{}", input.slot);
    if !RAW_SLOTS.contains(&input.slot) {
        return Err(unbound(
            here,
            format!("no raw term reads a slot named {}", input.slot),
        ));
    }
    let Some(id) = input.channel else {
        if input.required {
            return Err(unbound(
                here,
                format!("the {} slot needs a channel", input.slot),
            ));
        }
        return Ok(None);
    };
    let channel =
        Channel::parse(id).ok_or_else(|| unbound(&here, format!("unknown channel {id}")))?;
    let readable = match input.slot {
        RAW_SLOT_MASSES => matches!(channel, Channel::Mass(_)),
        RAW_SLOT_KINDS => matches!(channel, Channel::Kind(_)),
        RAW_SLOT_GROUPS => matches!(channel, Channel::Groups(_)),
        RAW_SLOT_DEPTHS => matches!(channel, Channel::Depth(_)),
        RAW_SLOT_PAIRS => matches!(channel, Channel::Distances | Channel::Edges(_)),
        _ => false,
    };
    if !readable {
        return Err(unbound(
            here,
            format!("the {} slot cannot read {id}", input.slot),
        ));
    }
    Ok(Some(channel))
}

impl Canvas {
    pub fn resolve_raw_input(
        &mut self,
        place: &str,
        input: &InputSlot<'_>,
    ) -> Result<Option<ChannelValues>, BindError> {
        Ok(raw_input_channel(place, input)?.map(|channel| self.channel_values(channel)))
    }
}

fn groups_source(id: &str, place: &str) -> Result<PhysicsKindSource, BindError> {
    match Channel::parse(id) {
        Some(Channel::Groups(source)) => Ok(source),
        Some(_) => Err(unbound(
            place,
            format!("{id} is not a groups channel the canvas partitions by"),
        )),
        None => Err(unbound(place, format!("unknown channel {id}"))),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum BoundRoot {
    Law {
        law: PhysicsLaw,
        overlays: Vec<PhysicsOverlay>,
    },
    Composed {
        law: PhysicsLaw,
        composition: PhysicsComposition,
        overlays: Vec<PhysicsOverlay>,
    },
    Schedule(Vec<PhysicsStage>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoundTarget {
    pub arrangement: String,
    pub anchored_pull: f32,
    pub default_role: Role,
    pub group_source: PhysicsKindSource,
    pub groups: BTreeMap<String, Role>,
    pub items: Vec<(uuid::Uuid, Role)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    pub sources: BoundSources,
    pub seed: u64,
    pub root: BoundRoot,
    pub target: Option<BoundTarget>,
    pub damping: Option<f64>,
}

fn preset_law(node: &Node, place: &str) -> Result<(PhysicsLaw, f64), BindError> {
    match node {
        Node::Preset { id, weight, .. } => PhysicsLaw::parse(id)
            .map(|law| (law, *weight))
            .ok_or_else(|| unbound(place, format!("unknown law preset {id}"))),
        _ => Err(unbound(place, "the canvas runs a law preset here")),
    }
}

fn bound_overlays(node: &Node, place: &str) -> Result<Vec<PhysicsOverlay>, BindError> {
    let mut out: Vec<PhysicsOverlay> = Vec::new();
    for (i, overlay) in node.overlays().iter().enumerate() {
        let here = format!("{place}.overlays[{i}]");
        let Node::Preset { id, .. } = overlay else {
            return Err(unbound(here, "the canvas runs an overlay preset here"));
        };
        let overlay = PhysicsOverlay::parse(id)
            .ok_or_else(|| unbound(&here, format!("unknown overlay preset {id}")))?;
        if !out.contains(&overlay) {
            out.push(overlay);
        }
    }
    Ok(out)
}

fn law_node(law: PhysicsLaw, overlays: &[PhysicsOverlay]) -> Node {
    let mut node = Node::preset(law.id());
    node.overlays_mut()
        .extend(overlays.iter().map(|o| Node::preset(o.id())));
    node
}

pub fn running_node(
    law: PhysicsLaw,
    composition: Option<&PhysicsComposition>,
    overlays: &[PhysicsOverlay],
) -> Result<Node, String> {
    let mut node = match composition {
        None => return Ok(law_node(law, overlays)),
        Some(PhysicsComposition::Mix(laws)) => Node::Mix {
            parts: laws
                .iter()
                .map(|(law, weight)| {
                    let mut part = Node::preset(law.id());
                    if let Node::Preset { weight: w, .. } = &mut part {
                        *w = f64::from(*weight);
                    }
                    part
                })
                .collect(),
            weight: 1.0,
            overlays: Vec::new(),
        },
        Some(PhysicsComposition::Grouped(grouping)) => {
            let GroupSource::Channel(source) = grouping.groups else {
                return Err(
                    "a grouping on a partition the host handed in has no channel id, so \
                            it cannot be saved"
                        .into(),
                );
            };
            let mut outer = Node::preset(grouping.outer.id());
            if let Node::Preset { weight, .. } = &mut outer {
                *weight = f64::from(grouping.outer_weight);
            }
            Node::Grouped {
                partition: Channel::Groups(source).id(),
                outer: Box::new(outer),
                inner: Box::new(Node::preset(grouping.inner.id())),
                weight: 1.0,
                overlays: Vec::new(),
            }
        },
    };
    node.overlays_mut()
        .extend(overlays.iter().map(|o| Node::preset(o.id())));
    Ok(node)
}

pub fn schedule_node(stages: &[PhysicsStage]) -> Result<Node, String> {
    Ok(Node::Schedule {
        stages: stages
            .iter()
            .map(|stage| {
                Ok(Stage {
                    node: running_node(stage.law, stage.composition.as_ref(), &stage.overlays)?,
                    stop: spec_stop(stage.stop),
                    capture: stage.capture,
                })
            })
            .collect::<Result<_, String>>()?,
        weight: 1.0,
        overlays: Vec::new(),
    })
}

#[path = "dynamics_spec/binding.rs"]
mod binding;

use binding::spec_stop;

pub use binding::bind;

pub(crate) use binding::bind_shape;
