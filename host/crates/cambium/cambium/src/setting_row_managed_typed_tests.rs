/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use mere_surface_api::settings::{SettingColor, SettingLength, SettingLengthUnit};

use super::*;

fn textbox(dom: &DomHandle, runner: &Runner) -> NodeId {
    find_attr(&dom.borrow(), runner.root(), "role", "textbox").unwrap()
}

#[test]
fn an_unset_colour_row_records_only_a_whole_colour() {
    let (dom, mut runner) = runner_for(spec(SettingControl::Color, SettingValue::Unset));
    let session = runner.state().session.as_ref().unwrap().clone();
    let input = textbox(&dom, &runner);

    type_text(&mut runner, input, "#17");
    assert_eq!(session.snapshot().draft_value, SettingValue::Unset);
    assert_eq!(session.snapshot().phase, SettingRowPhase::Clean);

    type_text(&mut runner, input, "232b");
    assert_eq!(
        session.snapshot().draft_value,
        SettingValue::Color(SettingColor::opaque(0x17, 0x23, 0x2b))
    );
    assert_eq!(session.snapshot().phase, SettingRowPhase::Dirty);
}

#[test]
fn a_length_row_takes_its_first_unit_and_refuses_what_the_control_does_not_admit() {
    let control = SettingControl::Length {
        min: Some(0.0),
        max: Some(40.0),
        step: None,
        units: vec![SettingLengthUnit::Px],
    };
    let (dom, mut runner) = runner_for(spec(control, SettingValue::Unset));
    let session = runner.state().session.as_ref().unwrap().clone();
    let input = textbox(&dom, &runner);

    type_text(&mut runner, input, "12");
    assert_eq!(
        session.snapshot().draft_value,
        SettingValue::Length(SettingLength {
            value: 12.0,
            unit: SettingLengthUnit::Px
        })
    );

    type_text(&mut runner, input, "0");
    assert_eq!(
        session.snapshot().draft_value,
        SettingValue::Unset,
        "120px is over the range, so the row reads as its baseline"
    );
}
