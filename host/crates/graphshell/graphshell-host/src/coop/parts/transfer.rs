use super::*;
use chirograph::{ProjectionSession, ResourceAssembly, ResourceChunkResponse, wire};
use graphshell_client::remote::parts::{MAX_TRANSFER, PACKET_BYTES};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(super) struct Body {
    pub key: Key,
    pub selection: Selection,
    pub bytes: Arc<Vec<u8>>,
    pub hash: ContentHash,
}
impl Body {
    pub(super) fn from_selection(key: Key, selection: Selection) -> Result<Arc<Self>, String> {
        selection.validate()?;
        // Equal pixels under different grants are different addressed resources.
        let bytes = wire::encode(&(key, &selection)).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_TRANSFER {
            return Err("selection exceeds transfer limit".into());
        }
        let hash = ContentHash::of(&bytes);
        Ok(Arc::new(Self {
            key,
            selection,
            bytes: Arc::new(bytes),
            hash,
        }))
    }
}

/// Persist only deposits, in the same atomic protected slot as grants. Lazy
/// copies of the owner state share the immutable body until a write commits.
pub(super) mod deposit {
    use super::*;
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &Option<Arc<Body>>, s: S) -> Result<S::Ok, S::Error> {
        match value {
            None => s.serialize_none(),
            Some(body) => s.serialize_some(&(body.key, &body.selection)),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Arc<Body>>, D::Error> {
        Option::<(Key, Selection)>::deserialize(d)?
            .map(|(key, selection)| Body::from_selection(key, selection))
            .transpose()
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Default)]
pub(in crate::coop) struct Upload {
    current: Option<(ContentHash, u64, ResourceAssembly)>,
}
impl Upload {
    pub(in crate::coop) fn push(
        &mut self,
        packet: ResourceChunkResponse,
        session: &ProjectionSession,
    ) -> Result<Option<Command>, String> {
        if &packet.session != session
            || packet.total_len > MAX_TRANSFER
            || packet.bytes.len() > 2 * PACKET_BYTES as usize
        {
            return Err("invalid part transfer".into());
        }
        if packet.offset == 0 {
            self.current = Some((packet.resource, packet.total_len, ResourceAssembly::new()))
        }
        let (hash, size, mut assembly) =
            self.current.take().ok_or("start transfer at offset zero")?;
        if packet.resource != hash || packet.total_len != size || packet.bytes.is_empty() {
            return Err("part transfer changed".into());
        }
        let Some(bytes) = assembly.accept(&packet).map_err(|e| e.to_string())? else {
            self.current = Some((hash, size, assembly));
            return Ok(None);
        };
        if bytes.len() as u64 != size {
            return Err("part transfer length differs".into());
        }
        wire::decode(&bytes).map(Some).map_err(|e| e.to_string())
    }
}
