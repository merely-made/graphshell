use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheRetention {
    #[default]
    MemoryOnly,
    EncryptedPersistent,
    Exportable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CachePolicy {
    pub retention: CacheRetention,
    pub expires_at_ms: Option<u64>,
    pub purge_on_revocation: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceRequest {
    pub session: ProjectionSession,
    pub resource: ContentHash,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceResponse {
    pub session: ProjectionSession,
    pub resource: ContentHash,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceChunkRequest {
    pub session: ProjectionSession,
    pub resource: ContentHash,
    pub offset: u64,
    pub length: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceChunkResponse {
    pub session: ProjectionSession,
    pub resource: ContentHash,
    pub offset: u64,
    pub total_len: u64,
    pub chunk: ContentHash,
    pub bytes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssemblyError {
    CorruptChunk,
    OutOfOrder { expected: u64, found: u64 },
    WrongResource,
}

impl Default for CachePolicy {
    fn default() -> Self {
        Self {
            retention: CacheRetention::MemoryOnly,
            expires_at_ms: None,
            purge_on_revocation: true,
        }
    }
}

impl fmt::Display for AssemblyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CorruptChunk => write!(formatter, "resource chunk failed its own address"),
            Self::OutOfOrder { expected, found } => {
                write!(formatter, "expected chunk at {expected}, received {found}")
            },
            Self::WrongResource => {
                write!(
                    formatter,
                    "assembled bytes do not match the resource address"
                )
            },
        }
    }
}

impl ResourceResponse {
    pub fn new(session: ProjectionSession, bytes: Vec<u8>) -> Self {
        let resource = ContentHash::of(&bytes);
        Self {
            session,
            resource,
            bytes,
        }
    }

    pub fn has_valid_address(&self) -> bool {
        ContentHash::of(&self.bytes) == self.resource
    }

    pub fn matches_request(&self, request: &ResourceRequest) -> bool {
        self.session == request.session
            && self.resource == request.resource
            && self.has_valid_address()
    }
}

impl ResourceChunkResponse {
    pub fn slice(whole: &ResourceResponse, offset: u64, length: u32) -> Self {
        Self::from_slice(
            whole.session.clone(),
            whole.resource,
            &whole.bytes,
            offset,
            length,
        )
    }

    pub fn from_slice(
        session: ProjectionSession,
        resource: ContentHash,
        whole: &[u8],
        offset: u64,
        length: u32,
    ) -> Self {
        let total_len = whole.len() as u64;
        let start = offset.min(total_len) as usize;
        let want = if length == 0 {
            MAX_RESOURCE_CHUNK_BYTES
        } else {
            length.min(MAX_RESOURCE_CHUNK_BYTES)
        } as usize;
        let end = start.saturating_add(want).min(whole.len());
        let slice = &whole[start..end];
        Self {
            session,
            resource,
            offset: start as u64,
            total_len,
            chunk: ContentHash::of(slice),
            bytes: base64_encode(slice),
        }
    }

    pub fn carrying(
        session: ProjectionSession,
        resource: ContentHash,
        offset: u64,
        total_len: u64,
        chunk: ContentHash,
        bytes: &[u8],
    ) -> Self {
        Self {
            session,
            resource,
            offset,
            total_len,
            chunk,
            bytes: base64_encode(bytes),
        }
    }

    pub fn decode(&self) -> Option<Vec<u8>> {
        let bytes = base64_decode(&self.bytes)?;
        (ContentHash::of(&bytes) == self.chunk).then_some(bytes)
    }

    pub fn is_final(&self, decoded_len: usize) -> bool {
        self.offset.saturating_add(decoded_len as u64) >= self.total_len
    }
}

impl ResourceAssembly {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn received(&self) -> u64 {
        self.bytes.len() as u64
    }

    pub fn accept(
        &mut self,
        response: &ResourceChunkResponse,
    ) -> Result<Option<Vec<u8>>, AssemblyError> {
        let decoded = response.decode().ok_or(AssemblyError::CorruptChunk)?;
        if response.offset != self.received() {
            return Err(AssemblyError::OutOfOrder {
                expected: self.received(),
                found: response.offset,
            });
        }
        self.bytes.extend_from_slice(&decoded);
        if !response.is_final(decoded.len()) {
            return Ok(None);
        }
        if ContentHash::of(&self.bytes) != response.resource {
            return Err(AssemblyError::WrongResource);
        }
        Ok(Some(std::mem::take(&mut self.bytes)))
    }
}
