//! A valid device-only session may rely on a private app file instead of
//! a Mere body. Do not publish its path or present it as a portable take.
use super::*;
use catchment::MereBlobRef;
use mere_records::keyed::Records;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::resident_mere) const PRACTICE: &str = "Sync blocked: Woodshed keeps a recording on this device. Open Woodshed, then choose Import copies… in the Mere viewer to identify the affected Sets and review portable excerpts.";
pub(in crate::resident_mere) const TAKE: &str =
    "Sync blocked: a take needs audio from the original Woodshed or Hocket library. With that app open, choose Import copies… in the Mere viewer to review the recordings.";
pub(in crate::resident_mere) const LISTENING: &str = "Sync blocked: Redshank needs the original recording or voice note to make this library portable.";
// This is the on-disk Woodshed practice-media part size, not a download policy.
const CHUNK: u64 = 16 * 1024 * 1024;

fn address(value: &Value) -> Result<MereBlobRef, String> {
    serde_json::from_value(value.clone()).map_err(|_| DAMAGED.to_string())
}

pub(super) struct Wave {
    hash: blake3::Hash,
    bytes: u64,
    index: MereBlobRef,
    parts: BTreeMap<[u8; 32], MereBlobRef>,
}

impl Wave {
    pub(super) async fn verify(&self, local: &local_media::LocalMedia) -> Result<(), String> {
        let index = local.read(&self.index).await.map_err(|_| DAMAGED)?;
        let mut hasher = blake3::Hasher::new();
        let mut used = BTreeSet::new();
        let mut left = self.bytes;
        for id in index.chunks_exact(32) {
            let id: [u8; 32] = id.try_into().expect("one full digest");
            used.insert(id);
            let reference = self.parts.get(&id).ok_or(DAMAGED)?;
            let bytes = local.read(reference).await.map_err(|_| DAMAGED)?;
            if bytes.len() as u64 != left.min(CHUNK) || reference.content != id {
                return Err(DAMAGED.into());
            }
            hasher.update(&bytes);
            left -= bytes.len() as u64;
        }
        if left != 0 || used.len() != self.parts.len() || hasher.finalize() != self.hash {
            return Err(DAMAGED.into());
        }
        Ok(())
    }
}

fn waves(records: &Records) -> Result<Vec<Wave>, String> {
    if records
        .0
        .get("practice/loop_captures")
        .and_then(|m| m.get("takes"))
        .and_then(Value::as_array)
        .is_some_and(|takes| !takes.is_empty())
    {
        return Err(PRACTICE.into());
    }
    let mut roots = BTreeMap::new();
    for (_, record) in records.of("working-set").chain(records.of("saved-set")) {
        let Some(phrase) = record
            .pointer("/entry/set/wav_phrase")
            .filter(|p| !p.is_null())
        else {
            continue;
        };
        let name = phrase["wav_blake3"].as_str().ok_or(PRACTICE)?;
        let bytes = phrase["wav_bytes"].as_u64().ok_or(PRACTICE)?;
        if roots.insert(name, bytes).is_some_and(|n| n != bytes) {
            return Err(DAMAGED.into());
        }
    }
    let mut checks = vec![];
    for (name, bytes) in roots {
        let key = format!("practice-media/{name}");
        let hash = blake3::Hash::from_hex(name).map_err(|_| DAMAGED)?;
        let index = address(records.0.get(&key).ok_or(PRACTICE)?)?;
        let prefix = format!("{key}/");
        let mut parts = BTreeMap::new();
        for (k, v) in records
            .0
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
        {
            let id = blake3::Hash::from_hex(&k[prefix.len()..]).map_err(|_| DAMAGED)?;
            parts.insert(*id.as_bytes(), address(v)?);
        }
        if bytes <= CHUNK {
            if hash.as_bytes() != &index.content || index.bytes != bytes || !parts.is_empty() {
                return Err(DAMAGED.into());
            }
        } else {
            if index.bytes != 32 * bytes.div_ceil(CHUNK) || parts.is_empty() {
                return Err(DAMAGED.into());
            }
            checks.push(Wave {
                hash,
                index,
                bytes,
                parts,
            });
        }
    }
    Ok(checks)
}

fn takes(records: &Records) -> Result<(), String> {
    for (_, header) in records.of("recording") {
        let phrases = header
            .pointer("/session/phrases")
            .and_then(Value::as_object)
            .ok_or(TAKE)?;
        for phrase in phrases.values() {
            let id: [u8; 32] = serde_json::from_value(phrase["media"].clone()).map_err(|_| TAKE)?;
            let key = format!("recording-media/{}", blake3::Hash::from_bytes(id).to_hex());
            if !records.0.contains_key(&key) {
                return Err(TAKE.into());
            }
        }
    }
    Ok(())
}

fn listening(records: &Records) -> Result<(), String> {
    let voices: BTreeMap<_, _> = records
        .of("voice")
        .filter_map(|(_, r)| Some((r["of"].as_str()?, &r["value"])))
        .collect();
    for (id, item) in records.of("item") {
        let source = &item["value"]["source"];
        match source["kind"].as_str() {
            Some("enclosure") => (),
            Some("host_blob") => {
                let name = source["id"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("kept-audio:"))
                    .ok_or(LISTENING)?;
                let audio = records.0.get(&format!("audio/{id}")).ok_or(LISTENING)?;
                if audio["of"] != item["of"]
                    || blake3::Hash::from_bytes(address(&audio["value"])?.content)
                        .to_hex()
                        .as_str()
                        != name
                {
                    return Err(LISTENING.into());
                }
            },
            _ => return Err(LISTENING.into()),
        }
    }
    for (_, note) in records.of("note") {
        let body = &note["value"]["body"];
        if body["kind"] == "audio" {
            let id = body["blob_id"].as_str().ok_or(LISTENING)?;
            let media = address(voices.get(id).ok_or(LISTENING)?)?;
            if id.strip_prefix("voice:")
                != Some(blake3::Hash::from_bytes(media.content).to_hex().as_str())
            {
                return Err(LISTENING.into());
            }
        }
    }
    Ok(())
}

pub(super) fn inventory(domain: &str, graph: &kernel::graph::Graph) -> Result<Vec<Wave>, String> {
    match domain {
        "music" => {
            let practice = references::PRACTICE.read(graph)?;
            takes(&practice)?;
            takes(&references::RECORDER.read(graph)?)?;
            return waves(&practice);
        },
        "listening" => listening(&references::LISTENING.read(graph)?)?,
        _ => (),
    }
    Ok(vec![])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source() -> (tempfile::TempDir, local_media::LocalMedia) {
        let root = tempfile::tempdir().unwrap();
        let keys = ReservoirCustody::fixture(PersonaId::new());
        let media = local_media::LocalMedia::new(root.path(), &keys, MereId(uuid::Uuid::new_v4()));
        (root, media)
    }

    #[tokio::test]
    async fn a_private_wav_path_or_a_missing_take_is_not_a_portable_library() {
        let (_dir, media) = source();
        let mut held = Records::default();
        let body = media.stage(b"synthetic file bytes").await.unwrap();
        let hash = blake3::Hash::from_bytes(body.content).to_hex().to_string();
        held.0.insert(
            "saved-set/a".into(),
            json!({"entry":{"set":{"wav_phrase":{"wav_bytes":body.bytes,"wav_blake3":hash}}}}),
        );
        assert!(matches!(waves(&held), Err(s) if s == PRACTICE));
        held.0.insert(format!("practice-media/{hash}"), json!(body));
        assert!(waves(&held).unwrap().is_empty());
        held.0
            .insert("practice/loop_captures".into(), json!({"takes":[{}]}));
        assert!(waves(&held).is_err());
        held.0.insert(
            "recording/a".into(),
            json!({"session":{"phrases":{"x":{"media":body.content}}}}),
        );
        assert!(takes(&held).is_err());
        held.0
            .insert(format!("recording-media/{hash}"), json!(body));
        takes(&held).unwrap();
    }

    #[tokio::test]
    async fn a_listening_link_is_not_audio_and_a_voice_note_must_be_complete() {
        let (_dir, media) = source();
        let body = media.stage(b"synthetic bytes").await.unwrap();
        let hash = blake3::Hash::from_bytes(body.content).to_hex().to_string();
        let mut held = Records::default();
        held.0.insert(
            "item/a".into(),
            json!({"of":"a","value":{"source":{"kind":"enclosure","url":"https://example.org"}}}),
        );
        listening(&held).unwrap();
        held.0.insert(
            "item/a".into(),
            json!({"of":"a","value":{"source":{"kind":"local","path":"unused"}}}),
        );
        assert!(listening(&held).is_err());
        held.0.insert("item/a".into(), json!({"of":"a","value":{"source":{"kind":"host_blob","id":format!("kept-audio:{hash}")}}}));
        assert!(listening(&held).is_err());
        held.0
            .insert("audio/a".into(), json!({"of":"a","value":body}));
        listening(&held).unwrap();
        let id = format!("voice:{hash}");
        held.0.insert(
            "note/n".into(),
            json!({"of":"n","value":{"body":{"kind":"audio","blob_id":id}}}),
        );
        assert!(listening(&held).is_err());
        held.0.insert(
            format!("voice/voice%3A{hash}"),
            json!({"of":id,"value":body}),
        );
        listening(&held).unwrap();
    }

    #[tokio::test]
    async fn a_part_index_does_not_authorize_unlisted_files() {
        let (_dir, media) = source();
        let repeated = vec![7; CHUNK as usize];
        let mut hasher = blake3::Hasher::new();
        hasher.update(&repeated);
        hasher.update(&repeated);
        let part = media.stage(&repeated).await.unwrap();
        let mut wave = Wave {
            hash: hasher.finalize(),
            bytes: CHUNK * 2,
            index: media.stage(&part.content.repeat(2)).await.unwrap(),
            parts: Default::default(),
        };
        assert!(wave.verify(&media).await.is_err());
        wave.parts.insert(part.content, part);
        wave.verify(&media).await.unwrap();
        let extra = media.stage(b"not a referenced part").await.unwrap();
        wave.parts.insert(extra.content, extra);
        assert!(wave.verify(&media).await.is_err());
    }
}
