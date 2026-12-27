use super::*;
use chirograph::{
    MAX_RESOURCE_CHUNK_BYTES, ProjectionSession, ResourceAssembly, ResourceChunkResponse, wire,
};

pub const PACKET_BYTES: u32 = 32 * 1024;
pub const MAX_TRANSFER: u64 = 128 * 1024 * 1024;

/// A manifest and its authorized bytes travel as one integrity-checked object.
/// CBOR byte strings avoid one intermediate CBOR value per pixel.
pub(super) mod assets {
    use super::*;
    use serde::{Deserializer, Serializer, ser::SerializeMap};
    struct Bytes<'a>(&'a [u8]);
    impl Serialize for Bytes<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_bytes(self.0)
        }
    }
    pub fn serialize<S: Serializer>(
        value: &BTreeMap<String, Vec<u8>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(value.len()))?;
        for (key, body) in value {
            map.serialize_entry(key, &Bytes(body))?;
        }
        map.end()
    }
    struct Owned(Vec<u8>);
    impl<'de> Deserialize<'de> for Owned {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct Visitor;
            impl<'de> serde::de::Visitor<'de> for Visitor {
                type Value = Owned;
                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("asset bytes")
                }
                fn visit_bytes<E: serde::de::Error>(self, b: &[u8]) -> Result<Owned, E> {
                    Ok(Owned(b.to_vec()))
                }
                fn visit_byte_buf<E: serde::de::Error>(self, b: Vec<u8>) -> Result<Owned, E> {
                    Ok(Owned(b))
                }
                fn visit_seq<A: serde::de::SeqAccess<'de>>(
                    self,
                    mut seq: A,
                ) -> Result<Owned, A::Error> {
                    let mut bytes = Vec::new();
                    while let Some(b) = seq.next_element()? {
                        bytes.push(b)
                    }
                    Ok(Owned(bytes))
                }
            }
            d.deserialize_byte_buf(Visitor)
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<BTreeMap<String, Vec<u8>>, D::Error> {
        Ok(BTreeMap::<String, Owned>::deserialize(d)?
            .into_iter()
            .map(|(k, v)| (k, v.0))
            .collect())
    }
}

pub fn packets(
    command: &Command,
    session: ProjectionSession,
) -> Result<impl Iterator<Item = ResourceChunkResponse> + use<>, String> {
    let bytes = wire::encode(command).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_TRANSFER {
        return Err("contribution exceeds transfer limit".into());
    }
    let hash = ContentHash::of(&bytes);
    Ok((0..bytes.len())
        .step_by(PACKET_BYTES as usize)
        .map(move |offset| {
            ResourceChunkResponse::from_slice(
                session.clone(),
                hash,
                &bytes,
                offset as u64,
                PACKET_BYTES,
            )
        }))
}

pub struct Download {
    session: ProjectionSession,
    item: Item,
    assembly: ResourceAssembly,
}
impl Download {
    pub fn new(session: ProjectionSession, item: &Item) -> Result<Self, String> {
        if !item.available || item.bytes == 0 || item.bytes > MAX_TRANSFER {
            return Err("reading unavailable".into());
        }
        Ok(Self {
            session,
            item: item.clone(),
            assembly: ResourceAssembly::new(),
        })
    }
    pub fn next_request(&self) -> chirograph::ResourceChunkRequest {
        chirograph::ResourceChunkRequest {
            session: self.session.clone(),
            resource: self.item.resource,
            offset: self.assembly.received(),
            length: MAX_RESOURCE_CHUNK_BYTES,
        }
    }
    pub fn accept(
        &mut self,
        response: &ResourceChunkResponse,
    ) -> Result<Option<Selection>, String> {
        if response.session != self.session
            || response.resource != self.item.resource
            || response.total_len != self.item.bytes
            || response.bytes.is_empty()
            || response.bytes.len() > 2 * MAX_RESOURCE_CHUNK_BYTES as usize
        {
            return Err("selection resource changed".into());
        }
        let Some(bytes) = self.assembly.accept(response).map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        if bytes.len() as u64 != self.item.bytes {
            return Err("wrong selection length".into());
        }
        let (key, selection): (Key, Selection) = wire::decode(&bytes).map_err(|e| e.to_string())?;
        if key != self.item.key {
            return Err("reading revision differs".into());
        }
        selection.validate()?;
        if selection.credit != self.item.credit {
            return Err("reported attribution differs".into());
        }
        Ok(Some(selection))
    }
}
