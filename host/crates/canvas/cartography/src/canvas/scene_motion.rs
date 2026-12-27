//! What a stage and the arrangement permissions mean for a scene whose items a
//! `sceneshifter::Shifter` moves. The shifter knows neither.

use seiche::catalog::LawSources;
use seiche::{Axes, ForceSetDescriptor, LawInputsData, Role};

use super::actions::{self, AdvertisedAction, ArrangementAction, PermittedActions};
use super::dynamics_spec::{BindError, BoundRoot, DynamicsSpec, bind};

const SCHEDULE_ON_A_SCENE: &str =
    "a scene runs a law or a composition; the canvas drives a schedule's stages";

/// The forces a stage asks for. The shifter fills in the nodes, links and groups.
///
/// # Errors
///
/// When the stage does not bind, or is a schedule, whose stages only the canvas can drive.
pub fn scene_forces(stage: &DynamicsSpec) -> Result<ForceSetDescriptor, BindError> {
    let bound = bind(stage)?;
    let (law, composition, overlays) = match bound.root {
        BoundRoot::Law { law, overlays } => (law, None, overlays),
        BoundRoot::Composed {
            law,
            composition,
            overlays,
        } => (law, Some(composition), overlays),
        BoundRoot::Schedule(_) => {
            return Err(BindError::Unbound {
                place: "root".into(),
                reason: SCHEDULE_ON_A_SCENE.into(),
            });
        },
    };
    Ok(ForceSetDescriptor {
        law,
        composition,
        overlays,
        sources: LawSources {
            kind: bound.sources.kind,
            groups: bound.sources.groups,
            mass: bound.sources.mass,
            depth: bound.sources.depth,
            focus: None,
            seed: bound.seed,
        },
        inputs: LawInputsData::default(),
        contact_cutoff: None,
    })
}

/// What a viewer may do with an item that plays this role, for its menu and its keyboard move.
pub fn scene_actions(
    role: Role,
    encoded: Axes,
    permitted: &PermittedActions,
) -> Vec<AdvertisedAction> {
    let mut advertised = Vec::new();
    if permitted.allows(ArrangementAction::Drag) && role != Role::Pinned {
        advertised.push(ArrangementAction::Drag.advertise(actions::board_drag(role, encoded)));
    }
    if permitted.allows(ArrangementAction::Pin) {
        advertised.push(ArrangementAction::Pin.advertise(actions::BOARD_PIN));
    }
    advertised
}
