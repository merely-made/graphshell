// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The remote session against a scripted board endpoint speaking wire
//! items. The board answers as the real serve loop does: the response, then
//! whatever bells are queued, before the next read.

use std::collections::VecDeque;

use chirograph::{
    ActionFormChoiceV1, ActionFormFieldV1, ActionFormV1, BoundsRelationship, CachePolicy,
    CacheRetention, CarrierFailure, CarrierNotice, CarrierOutput, CarrierRequest,
    CarrierRequestBody, CarrierResponse, CarrierResponseBody, ContentHash, EndpointDescriptor,
    IntentEffect, IntentReference, NativeGlyphV1, PresentationBinding, PresentationCapability,
    PresentationChange, PresentationCodec, PresentationKey, PresentationManifest,
    PresentationOffer, PresentationSemantics, ProjectionDiff, ProjectionOffer, ProjectionRequest,
    ProjectionSnapshot, ProtocolVersion, ResumeReply, SemanticRole, SessionStatus,
};
use sceno::score::{Arrangement, Score};
use sceno::{Footprint, ProjectedItem, Representation, Scene, Size2, SourceRef, Transform2};
use scenotime::{Revision, SceneDiff, SceneEpoch, SceneSnapshot};

use super::*;

const APPEND: &str = "board/append";
const FORBIDDEN: &str = "board/forbidden";
const CHOOSE: &str = "board/choose";

fn profile() -> CapabilityProfile {
    CapabilityProfile::new([PresentationCapability::NativeGlyph])
}

fn action(intent: &str, label: &str, bounded: bool) -> AdvertisedAction {
    AdvertisedAction {
        intent: IntentReference(intent.into()),
        label: label.into(),
        explanation: format!("{label} on the board."),
        payload_schema: format!("{intent}/v1"),
        input_form: bounded.then(|| {
            ActionFormV1::new(format!("{intent}/v1")).with_field(ActionFormFieldV1::choice(
                "colour",
                "Colour",
                [
                    ActionFormChoiceV1::new("red", "Red"),
                    ActionFormChoiceV1::new("blue", "Blue"),
                ],
            ))
        }),
        effect: IntentEffect::Curation,
        icon: None,
    }
}

/// A board of cards that appends on `APPEND` or `CHOOSE`, refuses
/// `FORBIDDEN`, and answers a stale position as stale.
struct Board {
    session: ProjectionSession,
    revision: u64,
    cards: usize,
    notices: VecDeque<CarrierNotice>,
    resume_reply: Option<ResumeReply>,
    /// The verbs answered, in order.
    log: Vec<&'static str>,
}

impl Board {
    fn new() -> Self {
        Self {
            session: ProjectionSession("board:one".into()),
            revision: 1,
            cards: 1,
            notices: VecDeque::new(),
            resume_reply: None,
            log: Vec::new(),
        }
    }

    fn request(&self) -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: self.session.clone(),
            score: Score::new(Arrangement::Spiral(Default::default())),
        }
    }

    fn snapshot(&self) -> ProjectionSnapshot {
        let mut scene = Scene::new();
        let source = scene.intern_source(SourceRef::new("board", "cards"));
        let mut presentation = PresentationManifest::default();
        for index in 0..self.cards {
            scene.items.push(ProjectedItem {
                source,
                space: Scene::WORLD,
                transform: Transform2::translation(140.0 * index as f32, 0.0),
                footprint: Footprint::Rect {
                    size: Size2::new(120.0, 80.0),
                },
                representation: Representation::Glyph,
                layer: 0,
                visible: true,
                hit: None,
                channels: Vec::new(),
            });
            let glyph = serde_json::to_vec(&NativeGlyphV1 {
                label: format!("Card {index}"),
                icon: None,
                color: None,
            })
            .unwrap();
            let key = PresentationKey(format!("card:{index}"));
            presentation.bindings.push(PresentationBinding {
                instance: InstanceId(index as u32),
                key: key.clone(),
            });
            presentation.offers.insert(
                key,
                vec![PresentationOffer {
                    codec: PresentationCodec::NativeGlyphV1,
                    resource: ContentHash::of(&glyph),
                    byte_size: glyph.len() as u64,
                    requires: PresentationCapability::NativeGlyph,
                    semantics: PresentationSemantics {
                        label: format!("Card {index}"),
                        role: SemanticRole::Graphic,
                        bounds: BoundsRelationship::FillFootprint,
                        actions: vec![
                            action(APPEND, "Append a card", false),
                            action(FORBIDDEN, "Forbidden action", false),
                            action(CHOOSE, "Choose a colour", true),
                        ],
                    },
                }],
            );
        }
        ProjectionSnapshot {
            version: ProtocolVersion::V1,
            session: self.session.clone(),
            scene: SceneSnapshot::from_dense(SceneEpoch(1), Revision(self.revision), scene)
                .unwrap(),
            presentation,
            cache_policy: CachePolicy {
                retention: CacheRetention::MemoryOnly,
                expires_at_ms: None,
                purge_on_revocation: true,
            },
        }
    }

    /// Move the board, as the host does natively or for an accepted intent,
    /// and ring the bell.
    fn append(&mut self) {
        self.cards += 1;
        self.revision += 1;
        self.notices.push_back(CarrierNotice {
            session: self.session.clone(),
            epoch: SceneEpoch(1),
            revision: Revision(self.revision),
        });
    }

    fn answer(&mut self, item: &[u8]) -> Vec<Vec<u8>> {
        let request: CarrierRequest = chirograph::wire::decode(item).expect("a request item");
        let body = match request.body {
            CarrierRequestBody::Discover => {
                self.log.push("discover");
                Ok(CarrierResponseBody::Descriptor(EndpointDescriptor {
                    label: "Scripted board".into(),
                    projections: vec![ProjectionOffer {
                        label: "board".into(),
                        request: self.request(),
                    }],
                }))
            },
            CarrierRequestBody::Snapshot(_) => {
                self.log.push("snapshot");
                Ok(CarrierResponseBody::Snapshot(Box::new(self.snapshot())))
            },
            CarrierRequestBody::Intent(invocation) => {
                self.log.push("intent");
                let result = if invocation.observed_revision.0 != self.revision {
                    IntentResult::stale(SceneEpoch(1), Revision(self.revision))
                } else if invocation.intent == FORBIDDEN {
                    IntentResult::Rejected {
                        reason: "forbidden by the board".into(),
                    }
                } else {
                    self.append();
                    IntentResult::Accepted
                };
                Ok(CarrierResponseBody::Intent(result))
            },
            CarrierRequestBody::Resume(request) => {
                self.log.push("resume");
                if let Some(reply) = self.resume_reply.take() {
                    Ok(CarrierResponseBody::Resume(reply))
                } else if request.session == self.session
                    && request.epoch == SceneEpoch(1)
                    && request.revision == Revision(self.revision)
                {
                    Ok(CarrierResponseBody::Resume(ResumeReply::Current(
                        chirograph::ProjectionAck {
                            session: self.session.clone(),
                            epoch: SceneEpoch(1),
                            revision: Revision(self.revision),
                        },
                    )))
                } else {
                    Ok(CarrierResponseBody::Resume(ResumeReply::Snapshot(
                        Box::new(self.snapshot()),
                    )))
                }
            },
            other => Err(CarrierFailure {
                message: format!("unsupported {other:?}"),
            }),
        };
        let mut items = vec![
            chirograph::wire::encode(&CarrierOutput::Response(CarrierResponse {
                id: request.id,
                body,
            }))
            .unwrap(),
        ];
        items.extend(
            self.notices
                .drain(..)
                .map(|notice| chirograph::wire::encode(&CarrierOutput::Notice(notice)).unwrap()),
        );
        items
    }

    fn count(&self, verb: &str) -> usize {
        self.log.iter().filter(|logged| **logged == verb).count()
    }
}

/// Carry every queued item to the board and every answer back until quiet.
fn pump(remote: &mut RemoteSession, board: &mut Board) {
    for _ in 0..64 {
        let outgoing = remote.take_outgoing();
        if outgoing.is_empty() {
            return;
        }
        for item in outgoing {
            for answer in board.answer(&item) {
                remote.on_item(&answer);
            }
        }
    }
    panic!("the session never went quiet");
}

fn mounted() -> (RemoteSession, Board) {
    let mut remote = RemoteSession::new(profile());
    let mut board = Board::new();
    remote.joined();
    pump(&mut remote, &mut board);
    (remote, board)
}

fn offer_diff(
    session: &ProjectionSession,
    base: u64,
    key: &PresentationKey,
    offers: Vec<PresentationOffer>,
) -> ProjectionDiff {
    ProjectionDiff {
        version: ProtocolVersion::V1,
        session: session.clone(),
        scene: SceneDiff {
            base_engine: None,
            engine_revision: None,
            epoch: SceneEpoch(1),
            base: Revision(base),
            revision: Revision(base + 1),
            operations: Vec::new(),
        },
        presentation: vec![PresentationChange::ReplaceOffers {
            key: key.clone(),
            offers,
        }],
        status: None,
    }
}

fn send_diffs(remote: &mut RemoteSession, board: &mut Board, diffs: Vec<ProjectionDiff>) {
    let scene = &diffs.last().unwrap().scene;
    board.revision = scene.revision.0;
    let notice = CarrierOutput::Notice(CarrierNotice {
        session: board.session.clone(),
        epoch: scene.epoch,
        revision: scene.revision,
    });
    board.resume_reply = Some(ResumeReply::Diffs(diffs));
    remote.on_item(&chirograph::wire::encode(&notice).unwrap());
    pump(remote, board);
}

fn cards(remote: &RemoteSession) -> usize {
    remote
        .mounted()
        .map_or(0, |mounted| mounted.scene.tables.items.len())
}

fn index_of(remote: &RemoteSession, intent: &str) -> usize {
    remote
        .actions()
        .iter()
        .position(|(_, action)| action.intent.0 == intent)
        .expect("the intent is advertised")
}

#[test]
fn joining_discovers_then_mounts() {
    let mut remote = RemoteSession::new(profile());
    let mut board = Board::new();
    remote.joined();
    assert!(remote.in_flight(), "discovery is on the wire");
    assert_eq!(remote.pending(), Some(RemoteOp::Discover));
    pump(&mut remote, &mut board);
    assert_eq!(remote.status(), "open");
    assert_eq!(remote.revision(), Some(1));
    assert_eq!(cards(&remote), 1);
    assert!(!remote.in_flight());
    assert_eq!(remote.label(), "Remote projection · 1 objects · revision 1");
    assert_eq!(
        remote.selection(),
        ("Scripted board".into(), "board:one".into())
    );
    assert_eq!(remote.card_labels(), vec!["Card 0".to_string()]);
    let events = remote.take_events();
    assert_eq!(
        events,
        vec![
            "remote-joined",
            "remote-done Some(Discover)",
            "remote-done Some(Mount)"
        ]
    );
}

#[test]
fn actions_are_one_per_intent_not_one_per_card() {
    let (mut remote, mut board) = mounted();
    remote.invoke_action(index_of(&remote, APPEND));
    pump(&mut remote, &mut board);
    assert_eq!(cards(&remote), 2);
    let actions = remote.actions();
    assert_eq!(actions.len(), 3, "two cards, three intents: {actions:?}");
    assert!(actions.iter().all(|(target, _)| *target == InstanceId(0)));
}

#[test]
fn an_accepted_intent_polls_and_the_bell_resumes_with_a_snapshot() {
    let (mut remote, mut board) = mounted();
    remote.take_events();
    remote.invoke_action(index_of(&remote, APPEND));
    assert_eq!(remote.form.status, "Invoking · Append a card");
    assert!(remote.in_flight());
    pump(&mut remote, &mut board);
    assert_eq!(remote.form.status, "Accepted · 1 invocation(s)");
    assert_eq!(
        remote.form.draft, None,
        "an answered intent closes its draft"
    );
    assert_eq!(remote.revision(), Some(2));
    assert_eq!(cards(&remote), 2);
    assert_eq!(remote.last_resume(), "updated · 1 → 2");
    assert!(!remote.in_flight());
    let events = remote.take_events();
    assert!(
        events.contains(&"remote-bell revision 2".to_string()),
        "{events:?}"
    );
    assert_eq!(board.count("resume"), 1);
    assert_eq!(
        board.count("discover"),
        2,
        "discovery, then the poll after acceptance"
    );
}

#[test]
fn a_wire_resume_exposes_final_labels_for_its_exact_base() {
    let (mut remote, mut board) = mounted();
    let snapshot_generation = remote.snapshot_generation();
    let session = board.session.clone();
    let key = PresentationKey("card:0".into());
    let mut offers = remote.mounted().unwrap().presentation.offers[&key].clone();
    assert!(remote.accepted_label_update().is_none());

    offers[0].semantics.label = "Intermediate".into();
    let first = offer_diff(&session, 1, &key, offers.clone());
    offers[0].semantics.label = "Final label".into();
    offers[0].resource = ContentHash::of(b"Final label payload");
    offers[0].byte_size = 19;
    let second = offer_diff(&session, 2, &key, offers.clone());
    send_diffs(&mut remote, &mut board, vec![first, second]);

    assert_eq!(remote.revision(), Some(3));
    assert_eq!(remote.snapshot_generation(), snapshot_generation);
    assert_eq!(board.count("snapshot"), 1, "only the original mount");
    let update = remote.accepted_label_update().unwrap();
    assert_eq!(update.session, session);
    assert_eq!(update.epoch, SceneEpoch(1));
    assert_eq!((update.base, update.revision), (Revision(1), Revision(3)));
    assert_eq!(update.changes.len(), 1);
    assert_eq!(update.changes[0].instance, InstanceId(0));
    assert_eq!(update.changes[0].board_label(), "Final label");
    assert_eq!(
        update.changes[0].card_label(remote.profile()),
        "Final label"
    );

    offers[0].semantics.role = SemanticRole::Article;
    let role_change = offer_diff(&session, 3, &key, offers);
    send_diffs(&mut remote, &mut board, vec![role_change]);
    assert_eq!(remote.revision(), Some(4));
    assert!(remote.accepted_label_update().is_none());
}

#[test]
fn accepted_labels_cover_shared_keys_with_ordered_capability_fallback() {
    let mut board = Board::new();
    board.cards = 2;
    let session = board.session.clone();
    let key = PresentationKey("card:0".into());
    let mut snapshot = board.snapshot();
    snapshot.presentation.bindings[1].key = key.clone();
    let offers = snapshot.presentation.offers.get_mut(&key).unwrap();
    let mut portable = offers[0].clone();
    portable.codec = PresentationCodec::PortableCardV1;
    portable.requires = PresentationCapability::PortableCard;
    offers.insert(0, portable);
    let mut offers = offers.clone();

    let mut client = ClientState::default();
    client.apply_snapshot(snapshot).unwrap();
    offers[0].semantics.label = "Portable label".into();
    offers[1].semantics.label = "Native label".into();
    let diff = offer_diff(&session, 1, &key, offers.clone());
    client.apply_diff(&diff).unwrap();

    let update = client.accepted_label_update(&session).unwrap();
    assert_eq!(update.changes.len(), 2);
    for (index, change) in update.changes.iter().enumerate() {
        assert_eq!(change.instance, InstanceId(index as u32));
        assert_eq!(change.board_label(), "Portable label");
        assert_eq!(change.card_label(&profile()), "Native label");
        assert_eq!(
            change.card_label(&CapabilityProfile::default()),
            "Portable label"
        );
    }

    let accepted = update.clone();
    client.apply_diff(&diff).unwrap();
    assert_eq!(client.accepted_label_update(&session), Some(&accepted));

    offers[0].semantics.label = "Uncommitted label".into();
    let prefix = offer_diff(&session, 2, &key, offers.clone());
    offers[0].requires = PresentationCapability::Image;
    let invalid = offer_diff(&session, 3, &key, offers);
    assert!(
        client
            .apply_resume(&session, ResumeReply::Diffs(vec![prefix, invalid]))
            .is_err()
    );
    assert_eq!(client.accepted_label_update(&session), Some(&accepted));
    assert_eq!(
        client.acknowledgement(&session).unwrap().revision,
        Revision(2)
    );

    board.revision = 2;
    client.apply_snapshot(board.snapshot()).unwrap();
    assert!(client.accepted_label_update(&session).is_none());
}

#[test]
fn a_rejected_intent_resnapshots_and_rings_no_bell() {
    let (mut remote, mut board) = mounted();
    let snapshot_generation = remote.snapshot_generation();
    remote.take_events();
    remote.invoke_action(index_of(&remote, FORBIDDEN));
    pump(&mut remote, &mut board);
    assert_eq!(
        remote.form.status,
        "Rejected · forbidden by the board · revision after 1"
    );
    assert_eq!(remote.revision(), Some(1));
    assert_ne!(remote.snapshot_generation(), snapshot_generation);
    assert_eq!(cards(&remote), 1);
    assert_eq!(
        board.count("snapshot"),
        2,
        "the mount, then the measurement"
    );
    assert!(
        !remote
            .take_events()
            .iter()
            .any(|event| event.starts_with("remote-bell"))
    );
    assert!(!remote.in_flight());
}

#[test]
fn a_same_revision_resume_snapshot_advances_the_snapshot_generation() {
    let (mut remote, mut board) = mounted();
    let generation = remote.snapshot_generation();
    let mut snapshot = board.snapshot();
    let key = PresentationKey("card:0".into());
    snapshot.presentation.offers.get_mut(&key).unwrap()[0]
        .semantics
        .label = "Replacement label".into();
    board.resume_reply = Some(ResumeReply::Snapshot(Box::new(snapshot)));
    let notice = CarrierOutput::Notice(CarrierNotice {
        session: board.session.clone(),
        epoch: SceneEpoch(1),
        revision: Revision(2),
    });
    remote.on_item(&chirograph::wire::encode(&notice).unwrap());
    pump(&mut remote, &mut board);

    assert_eq!(remote.revision(), Some(1));
    assert_ne!(remote.snapshot_generation(), generation);
    assert_eq!(remote.card_labels(), ["Replacement label"]);
    assert!(remote.accepted_label_update().is_none());
}

#[test]
fn a_bounded_action_waits_for_its_values() {
    let (mut remote, mut board) = mounted();
    remote.invoke_action(index_of(&remote, CHOOSE));
    assert_eq!(remote.form.status, "Choose values · Choose a colour");
    assert!(
        remote.take_outgoing().is_empty(),
        "nothing is sent for a form"
    );
    assert!(!remote.in_flight());

    remote.form.choose("colour", "green");
    assert!(
        remote.form.status.starts_with("Choose values ·"),
        "{}",
        remote.form.status
    );
    remote.form.choose("colour", "red");
    assert_eq!(remote.form.status, "Selected colour");
    remote.submit_draft();
    pump(&mut remote, &mut board);
    assert_eq!(remote.form.status, "Accepted · 1 invocation(s)");
    assert_eq!(cards(&remote), 2);
}

#[test]
fn an_incomplete_draft_is_refused_locally_and_stays_open() {
    let (mut remote, _board) = mounted();
    remote.invoke_action(index_of(&remote, CHOOSE));
    remote.submit_draft();
    assert!(remote.take_outgoing().is_empty(), "nothing is sent");
    assert!(
        remote.form.status.starts_with("Choose required values ·"),
        "{}",
        remote.form.status
    );
    assert_eq!(remote.status(), "open", "the link is not at fault");
    assert!(remote.form.draft.is_some(), "the draft stays open");
    assert_eq!(remote.form.count, 0, "nothing was invoked");
    assert_eq!(remote.pending(), None);
}

#[test]
fn a_stale_position_is_answered_as_stale_and_the_bell_still_resumes() {
    let (mut remote, mut board) = mounted();
    remote.invoke_action(index_of(&remote, CHOOSE));
    remote.form.choose("colour", "blue");
    // The board moves while the form is open; its bell has not arrived.
    board.append();
    remote.submit_draft();
    pump(&mut remote, &mut board);
    assert_eq!(remote.form.status, "Stale · host at 2 · reopen the action");
    assert_eq!(
        remote.revision(),
        Some(2),
        "the bell after the answer resumed"
    );
    assert!(!remote.in_flight());
}

#[test]
fn reconnect_keeps_the_mount_and_resumes_the_missed_change_with_a_snapshot() {
    let (mut remote, mut board) = mounted();
    remote.invoke_action(index_of(&remote, APPEND));
    pump(&mut remote, &mut board);
    assert_eq!(remote.revision(), Some(2));
    remote.take_events();

    remote.disconnect();
    remote.disconnect(); // Repeated terminal requests leave the retained core safe.
    assert_eq!(remote.status(), "disconnecting");
    assert!(remote.in_flight(), "the close has not landed");
    assert!(!remote.driver().is_awaiting());
    remote.channel_closed();
    assert_eq!(remote.status(), "disconnected");
    assert!(!remote.in_flight());

    // The host moves on without us.
    board.append();
    remote.reconnecting();
    assert_eq!(remote.status(), "reconnecting");
    assert!(remote.in_flight());
    remote.set_status("rejoining: challenge, admission");
    remote.rejoined();
    assert_eq!(remote.rejoins(), 1);
    pump(&mut remote, &mut board);
    assert_eq!(remote.status(), "open");
    assert_eq!(remote.revision(), Some(3));
    assert_eq!(cards(&remote), 3);
    assert_eq!(remote.last_resume(), "updated · 2 → 3");
    assert_eq!(
        board.count("snapshot"),
        1,
        "the mount was kept, never re-taken"
    );
    assert!(!remote.in_flight());
    let events = remote.take_events();
    assert!(
        events.contains(&"remote-rejoined".to_string()),
        "{events:?}"
    );
    assert!(
        events.contains(&"remote-bell revision 3".to_string()),
        "{events:?}"
    );
}

#[test]
fn reconnect_confirms_an_unchanged_retained_session_as_live() {
    let (mut remote, mut board) = mounted();
    let session = remote.session().unwrap().clone();
    remote.disconnect();
    remote.channel_closed();

    remote.reconnecting();
    remote.rejoined();
    pump(&mut remote, &mut board);

    assert_eq!(remote.status(), "open");
    assert_eq!(remote.revision(), Some(1));
    assert_eq!(
        remote.client().unwrap().mounted(&session).unwrap().status,
        SessionStatus::Live
    );
    assert!(!remote.in_flight());
    assert_eq!(
        board.count("resume"),
        1,
        "rediscovery is followed by checked resume"
    );
    assert_eq!(
        board.count("snapshot"),
        1,
        "Current needs no replacement snapshot"
    );
}

#[test]
fn transport_termination_clears_wire_work_and_keeps_the_scene_disconnected() {
    let (mut remote, _board) = mounted();
    let session = remote.session().unwrap().clone();
    remote.invoke_action(index_of(&remote, APPEND));
    assert!(remote.driver().is_awaiting());
    assert_eq!(
        remote.outbox.len(),
        1,
        "the request is queued for the old channel"
    );
    remote.on_item(
        &chirograph::wire::encode(&CarrierOutput::Notice(CarrierNotice {
            session: session.clone(),
            epoch: SceneEpoch(1),
            revision: Revision(2),
        }))
        .unwrap(),
    );
    assert_eq!(remote.driver().queued_notices(), 1);

    remote.channel_closed();
    remote.channel_closed(); // Terminal cleanup is idempotent.
    assert!(!remote.in_flight());
    assert_eq!(remote.pending(), None);
    assert!(!remote.driver().core().unwrap().is_awaiting());
    assert_eq!(remote.driver().queued_notices(), 0);
    let mounted = remote.client().unwrap().mounted(&session).unwrap();
    assert_eq!(mounted.status, SessionStatus::Disconnected);
    assert!(
        !mounted.scene.tables.items.is_empty(),
        "the retained scene remains visible"
    );
    assert!(
        remote.take_outgoing().is_empty(),
        "old transport work was discarded"
    );

    // The same retained core can rediscover on a new link and return to live.
    let mut board = Board::new();
    remote.reconnecting();
    remote.rejoined();
    pump(&mut remote, &mut board);
    assert_eq!(remote.status(), "open");
    assert_eq!(
        remote.client().unwrap().mounted(&session).unwrap().status,
        SessionStatus::Live
    );
}

#[test]
fn a_transport_failure_clears_driver_work_and_disconnects_the_mount() {
    let (mut remote, _board) = mounted();
    let session = remote.session().unwrap().clone();
    remote.invoke_action(index_of(&remote, APPEND));
    assert!(remote.driver().is_awaiting());
    remote.link_failed("connection reset");
    assert!(!remote.in_flight());
    assert_eq!(remote.pending(), None);
    assert_eq!(remote.status(), "error: connection reset");
    let mounted = remote.client().unwrap().mounted(&session).unwrap();
    assert_eq!(mounted.status, SessionStatus::Disconnected);
    assert!(!mounted.scene.tables.items.is_empty());

    // The sender closes the channel after reporting its failure; the receive
    // pump's reasonless close callback must not replace that first diagnosis.
    remote.channel_closed();
    assert_eq!(remote.status(), "error: connection reset");
    assert!(!remote.in_flight());
    assert_eq!(
        remote.client().unwrap().mounted(&session).unwrap().status,
        SessionStatus::Disconnected
    );
}

#[test]
fn a_reconnected_transport_can_report_a_new_failure() {
    let (mut remote, _board) = mounted();
    remote.link_failed("first connection reset");
    remote.channel_closed();
    assert_eq!(remote.status(), "error: first connection reset");

    remote.reconnecting();
    remote.rejoined();
    let mut board = Board::new();
    pump(&mut remote, &mut board);
    assert_eq!(remote.status(), "open");

    remote.link_failed("second connection reset");
    remote.channel_closed();
    assert_eq!(remote.status(), "error: second connection reset");
    assert!(!remote.in_flight());
}

#[test]
fn a_channel_the_host_closed_is_named_as_such() {
    let (mut remote, _board) = mounted();
    remote.channel_closed();
    assert_eq!(remote.status(), "closed: the host closed the channel");
}

#[test]
fn a_nudge_reports_the_hosts_revision_or_its_failure() {
    let (mut remote, _board) = mounted();
    remote.take_events();
    remote.nudging();
    assert!(remote.in_flight());
    remote.nudged(Ok("3\n".into()));
    assert!(!remote.in_flight());
    assert_eq!(remote.form.status, "Nudged · host at revision 3");
    assert_eq!(
        remote.take_events(),
        vec!["remote-nudge", "remote-nudged revision 3"]
    );
    remote.nudging();
    remote.nudged(Err("503".into()));
    assert_eq!(remote.status(), "error: nudge: 503");
}

#[test]
fn an_unreadable_item_fails_the_operation_in_flight() {
    let mut remote = RemoteSession::new(profile());
    remote.joined();
    remote.take_outgoing();
    remote.on_item(b"{not cbor");
    assert!(remote.status().starts_with("error:"), "{}", remote.status());
    assert!(remote.form.status.starts_with("Failed · remote:"));
    assert_eq!(remote.pending(), None);
    assert!(
        remote
            .take_events()
            .iter()
            .any(|event| event.starts_with("remote-error"))
    );
}

#[test]
fn nothing_is_invoked_before_a_mount() {
    let mut remote = RemoteSession::new(profile());
    remote.invoke_action(0);
    assert_eq!(remote.form.status, "Failed · no remote action #0");
    remote.submit_draft();
    assert_eq!(
        remote.form.status,
        "Failed · no remote action draft target is open"
    );
    assert!(remote.take_outgoing().is_empty());
}

#[test]
fn the_first_bounded_form_opens_from_any_client() {
    let (remote, _board) = mounted();
    let mut form = ActionForm::new("Ready");
    form.open_first_bounded(
        remote.client().unwrap(),
        remote.session().unwrap(),
        &profile(),
    );
    assert_eq!(form.status, "Choose values · Choose a colour");
    assert_eq!(form.target.as_ref().unwrap().observed_revision, Revision(1));
}

/// The viewer's own actions (dynamics grammar plan, F64): listed beside the
/// endpoint's on each card, carried out by the host's handler with nothing
/// written for the endpoint, even under an intent the endpoint also
/// advertises; an unlisted intent or unknown card is refused unhandled. The
/// control: the endpoint's own action of that intent does go on the wire,
/// so the check would see carrier traffic.
#[test]
fn local_actions_are_listed_and_run_by_the_host_never_the_carrier() {
    struct Viewer {
        invoked: Vec<(InstanceId, String, Option<String>)>,
    }
    impl LocalActions for Viewer {
        fn actions(&self, item: &crate::LocalActionTarget<'_>) -> Vec<AdvertisedAction> {
            if item.instance == InstanceId(0) {
                vec![
                    action(APPEND, "Append here", false),
                    action("viewer/pin", "Pin", false),
                ]
            } else {
                Vec::new()
            }
        }
        fn invoke(
            &mut self,
            item: &crate::LocalActionTarget<'_>,
            action: &AdvertisedAction,
        ) -> bool {
            self.invoked.push((
                item.instance,
                action.intent.0.clone(),
                item.source.map(|source| source.adapter.clone()),
            ));
            true
        }
    }
    let (mut remote, mut board) = mounted();
    let mut viewer = Viewer {
        invoked: Vec::new(),
    };
    let tree = remote.accessibility_tree_with(&viewer).expect("mounted");
    let card = &tree.children[0];
    let local: Vec<_> = card
        .local_actions
        .iter()
        .map(|a| a.intent.0.as_str())
        .collect();
    assert_eq!(local, [APPEND, "viewer/pin"]);
    assert!(
        card.actions.iter().any(|a| a.intent.0 == APPEND),
        "the endpoint's own"
    );
    assert!(
        remote
            .accessibility_tree_with(&crate::NoLocalActions)
            .is_some_and(|tree| tree.children[0].local_actions.is_empty()),
        "without a host, no local actions"
    );

    assert_eq!(
        remote.invoke_local(InstanceId(0), &IntentReference(APPEND.into()), &mut viewer),
        Ok(true)
    );
    assert!(
        remote.take_outgoing().is_empty(),
        "nothing written for the endpoint"
    );
    assert!(!remote.in_flight());
    assert_eq!(
        viewer.invoked,
        [(InstanceId(0), APPEND.to_string(), Some("board".into()))]
    );
    assert_eq!(cards(&remote), 1, "the endpoint did not append");
    assert_eq!(
        remote.invoke_local(
            InstanceId(0),
            &IntentReference("viewer/drag".into()),
            &mut viewer
        ),
        Err(LocalActionError::NotListed)
    );
    assert_eq!(
        remote.invoke_local(
            InstanceId(7),
            &IntentReference("viewer/pin".into()),
            &mut viewer
        ),
        Err(LocalActionError::UnknownItem)
    );
    assert_eq!(viewer.invoked.len(), 1, "refusals call no handler");

    // The control: the endpoint's own APPEND is written, and appends.
    remote.invoke_action(index_of(&remote, APPEND));
    assert!(remote.in_flight(), "on the wire");
    pump(&mut remote, &mut board);
    assert_eq!(cards(&remote), 2);
}

/// A second draft submitted while the first awaits its answer is refused by
/// the core before anything is sent. The adapter keeps owning the first
/// operation, so all three layers still agree and the first answer completes.
#[test]
fn a_refused_draft_leaves_the_adapters_pending_as_it_was() {
    let (mut remote, mut board) = mounted();
    remote.invoke_action(index_of(&remote, APPEND));
    assert_eq!(remote.pending(), Some(RemoteOp::Invoke));
    assert_eq!(remote.form.count, 1);
    remote.take_events();

    remote.submit_draft();
    assert_eq!(remote.pending(), Some(RemoteOp::Invoke));
    assert_eq!(remote.status(), "open", "the link is not at fault");
    assert!(
        remote.form.status.contains("awaiting"),
        "{}",
        remote.form.status
    );
    assert_eq!(remote.form.count, 1, "the refused draft was not sent");
    assert_eq!(remote.take_events().len(), 1, "one error line, no resume");

    pump(&mut remote, &mut board);
    assert_eq!(board.count("intent"), 1);
    assert_eq!(remote.form.status, "Accepted · 1 invocation(s)");
    assert_eq!(cards(&remote), 2);
    assert!(!remote.in_flight());
}

/// A query endpoint, as graphshell-host's `QueryEndpoint` answers: no
/// projections, and pages of one granted query's rows.
fn query_answer(item: &[u8], granted: &str, rows: &[chirograph::QueryRow]) -> Vec<u8> {
    let request: CarrierRequest = chirograph::wire::decode(item).expect("a request item");
    let body = match request.body {
        CarrierRequestBody::Discover => Ok(CarrierResponseBody::Descriptor(EndpointDescriptor {
            label: "Mere query".into(),
            projections: Vec::new(),
        })),
        CarrierRequestBody::Query(query) if query.query == granted => {
            let mut query = query;
            query.max_bytes = 40;
            chirograph::QueryResponse::page(&query, vec!["s".into()], rows)
                .map(|page| CarrierResponseBody::Query(Box::new(page)))
                .map_err(|error| CarrierFailure {
                    message: error.to_string(),
                })
        },
        _ => Err(CarrierFailure {
            message: "query is not enabled by this invitation".into(),
        }),
    };
    chirograph::wire::encode(&CarrierOutput::Response(CarrierResponse {
        id: request.id,
        body,
    }))
    .unwrap()
}

#[test]
fn a_querying_session_discovers_then_reads_every_page_instead_of_mounting() {
    let rows: Vec<chirograph::QueryRow> = (0..9)
        .map(|i| vec![Some(format!("urn:row:{i}"))])
        .collect();
    let mut remote = RemoteSession::querying(profile(), "SELECT ?s {}");
    remote.joined();
    let mut pages = 0;
    for _ in 0..64 {
        let outgoing = remote.take_outgoing();
        if outgoing.is_empty() {
            break;
        }
        for item in outgoing {
            let request: CarrierRequest = chirograph::wire::decode(&item).unwrap();
            pages += usize::from(matches!(request.body, CarrierRequestBody::Query(_)));
            remote.on_item(&query_answer(&item, "SELECT ?s {}", &rows));
        }
    }
    let read = remote.query_read().expect("a querying session");
    assert!(read.done, "{}", remote.status());
    assert_eq!(read.rows, rows);
    assert_eq!(read.variables, vec!["s".to_string()]);
    assert!(pages > 1, "nine rows in 40-byte pages need several");
    assert!(remote.status().starts_with("answered"), "{}", remote.status());
}

#[test]
fn a_query_the_endpoint_refuses_fails_the_session_visibly() {
    let mut remote = RemoteSession::querying(profile(), "SELECT * { ?s ?p ?o }");
    remote.joined();
    for _ in 0..8 {
        for item in remote.take_outgoing() {
            remote.on_item(&query_answer(&item, "SELECT ?s {}", &[]));
        }
    }
    assert!(!remote.query_read().unwrap().done);
    assert!(remote.status().contains("not enabled"), "{}", remote.status());
}

#[test]
fn a_query_page_for_another_session_stops_before_its_rows_are_published() {
    let mut remote = RemoteSession::querying(profile(), "q");
    remote.joined();
    let discover = remote.take_outgoing().pop().unwrap();
    remote.on_item(&query_answer(&discover, "q", &[]));
    let item = remote.take_outgoing().pop().unwrap();
    let bytes = query_answer(&item, "q", &[vec![Some("one".into())]]);
    let mut output: CarrierOutput = chirograph::wire::decode(&bytes).unwrap();
    let CarrierOutput::Response(response) = &mut output else {
        panic!("expected a reply")
    };
    let Ok(CarrierResponseBody::Query(page)) = &mut response.body else {
        panic!("expected a page")
    };
    page.session = chirograph::ProjectionSession("another".into());
    remote.on_item(&chirograph::wire::encode(&output).unwrap());
    let read = remote.query_read().unwrap();
    assert!(read.rows.is_empty());
    assert!(!read.done);
    assert!(remote.take_outgoing().is_empty());
    assert!(remote.status().contains("another session"));
}

#[test]
fn a_reconnected_query_starts_with_an_empty_prefix() {
    let mut remote = RemoteSession::querying(profile(), "q");
    remote.joined();
    for rows in [[vec![Some("first".into())]], [vec![Some("new".into())]]] {
        for _ in 0..4 {
            for item in remote.take_outgoing() {
                remote.on_item(&query_answer(&item, "q", &rows));
            }
        }
        let read = remote.query_read().unwrap();
        assert!(read.done, "{}", remote.status());
        assert_eq!(read.rows.as_slice(), &rows);
        remote.channel_closed();
        remote.joined();
    }
}
