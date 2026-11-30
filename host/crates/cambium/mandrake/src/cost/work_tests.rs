// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;
use cambium_rootstock::{
    NativeGpuWork, NativeWorkAttribution, NativeWorkCall, NativeWorkCallKind, NativeWorkPacket,
    NativeWorkSpan, NativeWorkerWork, NodeId,
};

#[test]
fn layout_work_serializes_on_its_attempt_and_excludes_unpresented_work_from_totals() {
    let mut costs = Costs::default();
    costs.begin("layout").unwrap();
    let node = NodeId::try_from_raw((1 << NodeId::LOCAL_BITS) | 7).unwrap();
    let mut submit = FrameProfile {
        native_pending: true,
        restyled_elements: 11,
        ..Default::default()
    };
    submit.layout_work.cause = RelayoutCause::Structure;
    submit.layout_work.cause_node = Some(node);
    submit.layout_work.borrowed.route = BorrowedLayoutRoute::ScrollBatch;
    submit.layout_work.borrowed.splice_refusal = Some(BoxSpliceRefusal::ForeignChild);
    submit.layout_work.borrowed.entering_roots = 2;
    submit.layout_work.borrowed.leaving_roots = 3;
    submit.layout_work.borrowed.identity_box_visits = 5;
    submit.layout_work.borrowed.positioned_box_visits = 9;
    submit.layout_work.borrowed.copied_boxes = 6;
    submit.layout_work.borrowed.rewritten_slots = 8;
    submit.layout_work.borrowed.formatted_fragments = 7;
    submit.layout_work.leaf_geometry_node_visits = 19;
    costs
        .observe_attempt(
            0,
            Some(submit),
            Totals::default(),
            false,
            true,
            false,
            false,
        )
        .unwrap();
    costs
        .observe_attempt(0, None, Totals::default(), false, true, false, false)
        .unwrap();
    let mut presented = FrameProfile::default();
    presented.layout_work.cause = RelayoutCause::Viewport;
    presented.layout_work.full_fragments = 13;
    presented.layout_work.leaf_geometry_node_visits = 23;
    presented.layout_work.interaction_layouts = 1;
    presented.layout_work.interaction_fragments = 17;
    costs
        .observe(1, Some(presented), Totals::default(), false, true, false)
        .unwrap();
    costs.end().unwrap();

    let report = costs.report();
    let phase = &report["phases"][0];
    let samples = phase["samples"].as_array().unwrap();
    let submit = &samples[0];
    assert_eq!(submit["presented"], false);
    assert_eq!(submit["layout_cause"], "structure");
    assert_eq!(submit["layout_cause_node"], node.raw());
    assert_eq!(submit["layout_attempt"], "ScrollBatch");
    assert_eq!(submit["box_splice_refusal"], "ForeignChild");
    let missing = samples[1].as_object().unwrap();
    assert_eq!(missing["valid"], false);
    assert_eq!(missing["layout_cause"], "unchanged");
    assert_eq!(missing["layout_attempt"], "NotAttempted");
    assert!(!missing.contains_key("layout_cause_node"));
    assert!(!missing.contains_key("box_splice_refusal"));
    for (key, expected) in [
        ("layout_entering_roots", 2),
        ("layout_leaving_roots", 3),
        ("layout_identity_box_visits", 5),
        ("layout_positioned_box_visits", 9),
        ("layout_copied_boxes", 6),
        ("layout_rewritten_slots", 8),
        ("layout_local_formatted_fragments", 7),
        ("restyled_elements", 11),
    ] {
        assert_eq!(submit["counts"][key], expected, "{key}");
        assert_eq!(missing["counts"][key], 0, "{key}");
        assert_eq!(phase["eligible_counter_totals"][key], 0, "{key}");
    }
    let presented = &samples[2];
    assert_eq!(presented["presented"], true);
    assert_eq!(presented["layout_cause"], "viewport");
    let geometry_visits = "layout_leaf_geometry_node_visits";
    assert_eq!(submit["counts"][geometry_visits], 19);
    assert_eq!(missing["counts"][geometry_visits], 0);
    for (key, expected) in [
        ("layout_full_output_fragments", 13),
        (geometry_visits, 23),
        ("layout_interaction_passes", 1),
        ("layout_interaction_output_fragments", 17),
    ] {
        assert_eq!(presented["counts"][key], expected, "{key}");
        assert_eq!(phase["eligible_counter_totals"][key], expected, "{key}");
    }
}

#[test]
fn raw_work_stays_with_its_batch_and_current_callback_without_repeating_ui_cpu() {
    let mut costs = Costs::default();
    costs.begin("work").unwrap();
    let work = NativeWorkAttribution {
        packet: Some(NativeWorkPacket {
            host: 3,
            generation: 5,
            batch_id: 7,
            proposed_sequence: 9,
        }),
        current_call: Some(NativeWorkCall {
            kind: NativeWorkCallKind::Submit,
            span: NativeWorkSpan::from_nanos(11_000, Some(0)),
        }),
        submission_call: Some(NativeWorkSpan::from_nanos(11_000, Some(0))),
        ..Default::default()
    };
    let mut profile = FrameProfile {
        native_work: work,
        native_pending: true,
        native_submit_us: 10,
        total_us: 10,
        ..Default::default()
    };
    costs
        .observe_attempt(
            0,
            Some(profile),
            Totals::default(),
            false,
            true,
            true,
            false,
        )
        .unwrap();
    profile.native_pending = false;
    profile.native_collect_us = 20;
    profile.a11y_us = 2;
    profile.native_work.current_call = Some(NativeWorkCall {
        kind: NativeWorkCallKind::Collect,
        span: NativeWorkSpan::from_nanos(22_000, Some(5_000)),
    });
    profile.native_work.worker = Some(NativeWorkerWork {
        batch_id: 7,
        core_generation: 5,
        gpu: NativeGpuWork {
            batch_id: 7,
            ..Default::default()
        },
        total: Some(NativeWorkSpan::from_nanos(80_000, None)),
        ..Default::default()
    });
    costs
        .observe_attempt(1, Some(profile), Totals::default(), false, true, true, true)
        .unwrap();
    costs.end().unwrap();
    let report = costs.report();
    let samples = report["phases"][0]["samples"].as_array().unwrap();
    let submit = &samples[0]["native_work"];
    let collect = &samples[1]["native_work"];
    assert_eq!(submit["packet"], collect["packet"]);
    assert_eq!(submit["packet"]["batch_id"], 7);
    assert_eq!(submit["current_call"]["kind"], "submit");
    assert_eq!(collect["current_call"]["kind"], "collect");
    assert_eq!(submit["current_call"]["span"]["thread_cpu_ns"], 0);
    assert_eq!(collect["current_call"]["span"]["thread_cpu_ns"], 5_000);
    assert!(submit["worker"].is_null());
    assert!(collect["worker"]["total"]["thread_cpu_ns"].is_null());
    assert!(collect["worker"]["gpu"]["recording_commands_ns"].is_null());
    assert_eq!(
        report["observed_ui_thread_us"], 32,
        "R5 callback ledger retains its meaning"
    );
}

#[test]
fn absent_attribution_is_null_and_invalid_cpu_is_not_reported_as_zero() {
    let mut costs = Costs::default();
    costs.begin("availability").unwrap();
    costs
        .observe(
            1,
            Some(FrameProfile::default()),
            Totals::default(),
            false,
            true,
            false,
        )
        .unwrap();
    let mut profile = FrameProfile::default();
    profile.native_work.current_call = Some(NativeWorkCall {
        kind: NativeWorkCallKind::Collect,
        span: NativeWorkSpan::from_nanos(10, Some(11)),
    });
    costs
        .observe(2, Some(profile), Totals::default(), false, true, false)
        .unwrap();
    costs.end().unwrap();
    let report = costs.report();
    let samples = report["phases"][0]["samples"].as_array().unwrap();
    assert!(samples[0].as_object().unwrap().contains_key("native_work"));
    assert!(samples[0]["native_work"].is_null());
    let invalid = &samples[1]["native_work"]["current_call"]["span"];
    assert!(invalid["thread_cpu_ns"].is_null());
    assert!(invalid["non_cpu_residual_ns"].is_null());
    assert_eq!(invalid["rejected_thread_cpu_ns"], 11);
}
