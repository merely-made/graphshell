// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;

fn controls() -> SurfaceControls {
    SurfaceControls {
        revision: "r1".into(),
        controls: vec![
            SurfaceControl {
                id: "layout".into(),
                label: "Layout".into(),
                group: "layout".into(),
                kind: SurfaceControlKind::Choice {
                    options: vec![
                        SurfaceControlOption { id: "grid".into(), label: "Grid".into() },
                        SurfaceControlOption { id: "spiral".into(), label: "Spiral".into() },
                    ],
                    selected: Some("grid".into()),
                },
            },
            SurfaceControl {
                id: "labels".into(),
                label: "Labels".into(),
                group: "layout".into(),
                kind: SurfaceControlKind::Toggle { on: true },
            },
            SurfaceControl {
                id: "fit".into(),
                label: "Fit".into(),
                group: "layout".into(),
                kind: SurfaceControlKind::Action,
            },
        ],
    }
}

fn submit(revision: &str, id: &str, value: &str) -> SurfaceControlSubmission {
    SurfaceControlSubmission { revision: revision.into(), id: id.into(), value: value.into() }
}

#[test]
fn a_current_submission_is_admitted_as_the_value_its_control_takes() {
    let list = controls();
    assert_eq!(
        list.admit(&submit("r1", "layout", "spiral")),
        Ok(SurfaceControlValue::Choose("spiral".into()))
    );
    assert_eq!(list.admit(&submit("r1", "labels", "off")), Ok(SurfaceControlValue::Set(false)));
    assert_eq!(list.admit(&submit("r1", "labels", "on")), Ok(SurfaceControlValue::Set(true)));
    assert_eq!(list.admit(&submit("r1", "fit", "")), Ok(SurfaceControlValue::Press));
}

#[test]
fn a_submission_against_another_revision_is_refused_as_stale() {
    let list = controls();
    assert_eq!(list.admit(&submit("r0", "layout", "grid")), Err(STALE_CONTROLS.to_owned()));
    assert_eq!(list.admit(&submit("", "fit", "")), Err(STALE_CONTROLS.to_owned()));
}

#[test]
fn an_unknown_control_or_a_value_it_does_not_take_is_refused() {
    let list = controls();
    assert!(list.admit(&submit("r1", "missing", "")).is_err());
    assert!(list.admit(&submit("r1", "layout", "hexagon")).is_err());
    assert!(list.admit(&submit("r1", "layout", "")).is_err());
    assert!(list.admit(&submit("r1", "labels", "maybe")).is_err());
    assert!(list.admit(&submit("r1", "fit", "now")).is_err());
}