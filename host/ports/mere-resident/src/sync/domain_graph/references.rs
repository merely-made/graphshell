//! The media slots in validated native records. A directory listing, a
//! matching word in a note, or even a JSON-shaped address in a text field
//! is not an instruction to send a file.
use catchment::{MereBlobRef, MereId};
use kernel::graph::Graph;
use mere_records::keyed::Vocabulary;
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) type Originals = BTreeMap<[u8; 32], MereBlobRef>;

pub(crate) const PRACTICE: Vocabulary = Vocabulary {
    prefix: "mere://music/woodshed/",
    class: "https://mere.computer/ns/music#PracticeRecord",
    body: "https://mere.computer/ns/music#record",
};
pub(crate) const RECORDER: Vocabulary = Vocabulary {
    prefix: "mere://music/hocket/",
    class: "https://mere.computer/ns/music#RecorderRecord",
    body: "https://mere.computer/ns/music#recorderRecord",
};
pub(crate) const LISTENING: Vocabulary = Vocabulary {
    prefix: "mere://listening/redshank/",
    class: "https://mere.computer/ns/listening#ListeningRecord",
    body: "https://mere.computer/ns/listening#record",
};
const CAMPAIGN: Vocabulary = Vocabulary {
    prefix: "mere://worlds/isocosm/",
    class: "https://mere.computer/ns/worlds#CampaignRecord",
    body: "https://mere.computer/ns/worlds#record",
};
const CONVERSATION: Vocabulary = Vocabulary {
    prefix: "mere://conversations/signalman/",
    class: "https://mere.computer/ns/conversations#ConversationRecord",
    body: "https://mere.computer/ns/conversations#record",
};

pub(crate) fn supported(domain: &str) -> bool {
    matches!(
        domain,
        "projects" | "music" | "listening" | "worlds" | "conversations"
    )
}

fn slot<'a>(domain: &str, key: &str, raw: &'a Value) -> Result<Option<&'a Value>, String> {
    let kind = key.split_once('/').map(|(k, _)| k).unwrap_or("");
    let required = match (domain, kind) {
        ("music", "recording-media" | "practice-media") | ("conversations", "voice") => Some(raw),
        ("listening", "audio" | "voice") => raw.get("value"),
        ("worlds", "part") if raw.get("body").is_some_and(Value::is_null) => return Ok(None),
        ("worlds", "start" | "part") => raw.pointer("/body/reference"),
        ("conversations", "archive") => {
            return Ok(raw.pointer("/station/voice").filter(|v| !v.is_null()));
        },
        _ => return Ok(None),
    };
    Ok(Some(
        required.ok_or("A saved record is missing its media address.")?,
    ))
}

pub(crate) fn originals(domain: &str, mere: MereId, graph: &Graph) -> Result<Originals, String> {
    let mut result = Originals::new();
    let mut include = |reference: MereBlobRef| -> Result<(), String> {
        if reference.mere != mere {
            return Err("A required body belongs to another Mere.".into());
        }
        if let Some(held) = result.insert(reference.transport, reference.clone())
            && held != reference
        {
            return Err("Two records disagree about a required body.".into());
        }
        Ok(())
    };
    let vocabularies: &[Vocabulary] = match domain {
        "projects" => {
            let items = mere_projects::read(graph)?;
            for reference in items.references.values() {
                for body in reference
                    .dependencies
                    .values()
                    .filter_map(|d| d.body.as_ref())
                {
                    include(body.clone())?;
                }
            }
            for draft in items.drafts.values() {
                for file in draft.changes.values().flat_map(|change| change.files()) {
                    include(file.body.clone())?;
                }
            }
            &[]
        },
        "music" => &[PRACTICE, RECORDER],
        "listening" => &[LISTENING],
        "worlds" => &[CAMPAIGN],
        "conversations" => &[CONVERSATION],
        _ => &[],
    };
    for vocabulary in vocabularies {
        for (key, raw) in vocabulary.read(graph)?.0 {
            if let Some(body) = slot(domain, &key, &raw)? {
                include(
                    serde_json::from_value(body.clone())
                        .map_err(|_| "A required body has no usable Mere address.")?,
                )?;
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mere_records::keyed::Records;
    use serde_json::json;
    use uuid::Uuid;

    fn local() -> MereBlobRef {
        MereBlobRef {
            mere: MereId(Uuid::new_v4()),
            origin_device: [0; 32],
            content: [11; 32],
            bytes: 5,
            transport: [9; 32],
            sealed_bytes: 15,
        }
    }

    #[test]
    fn only_the_owners_media_fields_carry_files() {
        let body = local();
        let all = [
            ("music", PRACTICE, "practice-media/a", json!(body)),
            ("music", PRACTICE, "practice-media/a/b", json!(body)),
            ("music", PRACTICE, "recording-media/a", json!(body)),
            ("music", RECORDER, "recording-media/a", json!(body)),
            (
                "listening",
                LISTENING,
                "audio/a",
                json!({"of":"a","value":body}),
            ),
            (
                "listening",
                LISTENING,
                "voice/a",
                json!({"of":"a","value":body}),
            ),
            (
                "worlds",
                CAMPAIGN,
                "start/a/b",
                json!({"body":{"reference":body}}),
            ),
            (
                "worlds",
                CAMPAIGN,
                "part/a/b",
                json!({"body":{"reference":body}}),
            ),
            ("conversations", CONVERSATION, "voice/a", json!(body)),
            (
                "conversations",
                CONVERSATION,
                "archive/a",
                json!({"station":{"voice":body}}),
            ),
        ];
        for (domain, owner, key, value) in all {
            let mut graph = Graph::new();
            let mut records = Records::default();
            records.0.insert("note/not-media".into(), json!(local()));
            records.0.insert(key.into(), value);
            owner.write(&mut graph, &records).unwrap();
            let held = originals(domain, body.mere, &graph).unwrap();
            assert_eq!(held.len(), 1, "{key}");
            assert_eq!(held[&body.transport], body);
            assert!(originals(domain, local().mere, &graph).is_err());
        }
        assert!(
            slot("worlds", "part/a/b", &json!({"body":null}))
                .unwrap()
                .is_none()
        );
        assert!(slot("worlds", "start/a/b", &json!({"body":null})).is_err());
        assert!(
            slot(
                "conversations",
                "archive/a",
                &json!({"station":{"voice":null}})
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn scanning_a_private_project_keeps_its_original_revision() {
        use mere_projects::{Dependency, Members, ProjectReference, Scope};
        let body = local();
        let mut graph = Graph::new();
        let item = ProjectReference {
            project: Uuid::new_v4(),
            name: "Book".into(),
            repository: None,
            scope: Scope::new(None, Members::WholeRoot),
            dependencies: BTreeMap::from([(
                "drawing".into(),
                Dependency {
                    source: "picture".into(),
                    item: "cover".into(),
                    version: "1".into(),
                    role: "background".into(),
                    body: Some(body.clone()),
                },
            )]),
            forked_from: None,
            follows: Default::default(),
        };
        let version = mere_projects::save_reference(&mut graph, "owner", &item).unwrap();
        let required = originals("projects", body.mere, &graph).unwrap();
        assert_eq!(required[&body.transport], body);
        assert_eq!(
            mere_projects::read(&graph).unwrap().references[&version],
            item
        );
    }
}
