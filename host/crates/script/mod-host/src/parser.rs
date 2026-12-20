use document_host::mod_loader::InstallRecord;
use inker::{DocumentProvenance, DocumentTrustState, EngineDocument};
use guest_sandbox::GuestStore;
use wasmtime::Engine;

use crate::{Limits, MAX_DIAGNOSTICS, MAX_DOCUMENT_BYTES};

mod world {
    wasmtime::component::bindgen!({
        path: "../wit",
        world: "parser-guest",
        exports: { default: async },
        imports: { default: async },
        with: {
            "mere:script/log": guest_sandbox::log,
            "mere:script/caps": guest_sandbox::caps,
        },
    });
}
use world::exports::mere::script::parser as wit;
use world::ParserGuest;

pub const DOCUMENT_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub span: Option<(u32, u32)>,
    pub message: String,
}

impl Diagnostic {
    pub fn words(&self) -> String {
        match self.span {
            Some((a, b)) => format!("{} {a}..{b}: {}", self.severity.as_str(), self.message),
            None => format!("{}: {}", self.severity.as_str(), self.message),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ParseContext<'a> {
    pub address: &'a str,
    pub engine_id: &'a str,
    pub trust: DocumentTrustState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDocument {
    pub document: EngineDocument,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseFailure {
    Refused(String),
    Trapped(String),
    TooLarge(String),
    BadVersion(u8),
    Malformed(String),
}

impl ParseFailure {
    pub fn drops_instance(&self) -> bool {
        matches!(self, Self::Trapped(_))
    }
}

impl std::fmt::Display for ParseFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(why) => write!(f, "refused: {why}"),
            Self::Trapped(why) => write!(f, "trapped: {why}"),
            Self::TooLarge(why) => write!(f, "too large: {why}"),
            Self::BadVersion(v) => write!(f, "document version {v} is not {DOCUMENT_VERSION}"),
            Self::Malformed(why) => write!(f, "malformed document: {why}"),
        }
    }
}

impl std::error::Error for ParseFailure {}

pub struct ParserHost {
    store: GuestStore<()>,
    bindings: ParserGuest,
}

impl ParserHost {
    pub fn attach_bytes(
        engine: &Engine,
        bytes: &[u8],
        record: Option<&InstallRecord>,
        granted: Vec<String>,
        limits: Limits,
    ) -> wasmtime::Result<Self> {
        let (component, linker) = crate::admit(engine, bytes, record)?;
        let mut store = crate::new_store(engine, granted, limits)?;
        let bindings =
            store.run(|store| ParserGuest::instantiate_async(store, &component, &linker))?;
        Ok(Self { store, bindings })
    }

    pub fn set_tick(&mut self, at: std::time::Duration) {
        self.store.set_tick(at);
    }

    pub fn logs(&self) -> &[String] {
        self.store.logs()
    }

    pub fn describe(&mut self) -> wasmtime::Result<Vec<String>> {
        let parser = self.bindings.mere_script_parser();
        let claim = self.store.run(|store| parser.call_describe(store))?;
        Ok(claim
            .media_types
            .iter()
            .filter_map(|t| crate::normalize_media_type(t))
            .collect())
    }

    pub fn parse(
        &mut self,
        bytes: &[u8],
        media_type: &str,
        ctx: &ParseContext<'_>,
    ) -> Result<ParsedDocument, ParseFailure> {
        if bytes.len() > MAX_DOCUMENT_BYTES {
            return Err(ParseFailure::TooLarge(format!(
                "input is {} bytes; the cap is {MAX_DOCUMENT_BYTES}",
                bytes.len()
            )));
        }
        let media_type = crate::normalize_media_type(media_type).unwrap_or_default();
        let parser = self.bindings.mere_script_parser();
        let result = self
            .store
            .run(|store| parser.call_parse(store, bytes, &media_type))
            .map_err(|trap| ParseFailure::Trapped(crate::first_line(&trap)))?;
        let parsed = result.map_err(ParseFailure::Refused)?;
        let document = decode_document(&parsed.document, ctx)?;
        Ok(ParsedDocument {
            document,
            diagnostics: diagnostics_of(parsed.diagnostics),
        })
    }
}

pub fn decode_document(
    payload: &[u8],
    ctx: &ParseContext<'_>,
) -> Result<EngineDocument, ParseFailure> {
    if payload.len() > MAX_DOCUMENT_BYTES {
        return Err(ParseFailure::TooLarge(format!(
            "the document is {} bytes; the cap is {MAX_DOCUMENT_BYTES}",
            payload.len()
        )));
    }
    let (version, body) = payload
        .split_first()
        .ok_or_else(|| ParseFailure::Malformed("empty payload".into()))?;
    if *version != DOCUMENT_VERSION {
        return Err(ParseFailure::BadVersion(*version));
    }
    let mut document: EngineDocument = cbor_core::DecodeOptions::new()
        .decode(body)
        .map_err(|e| ParseFailure::Malformed(e.to_string()))?
        .deserialized()
        .map_err(|e| ParseFailure::Malformed(e.to_string()))?;
    document.address = ctx.address.to_string();
    document.provenance = DocumentProvenance::for_engine(ctx.engine_id, ctx.address);
    document.trust = ctx.trust;
    Ok(document)
}

fn diagnostics_of(list: Vec<wit::Diagnostic>) -> Vec<Diagnostic> {
    let total = list.len();
    let mut out: Vec<Diagnostic> = list
        .into_iter()
        .take(MAX_DIAGNOSTICS)
        .map(|d| Diagnostic {
            severity: match d.severity {
                wit::Severity::Info => Severity::Info,
                wit::Severity::Warning => Severity::Warning,
                wit::Severity::Error => Severity::Error,
            },
            span: d.span.map(|s| (s.start, s.end)),
            message: d.message,
        })
        .collect();
    if total > MAX_DIAGNOSTICS {
        out.push(Diagnostic {
            severity: Severity::Warning,
            span: None,
            message: format!(
                "the mod emitted {total} diagnostics; the first {MAX_DIAGNOSTICS} are kept"
            ),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> ParseContext<'static> {
        ParseContext { address: "a:1", engine_id: "mod:t", trust: DocumentTrustState::Unknown }
    }

    #[test]
    fn a_payload_is_checked_for_version_shape_and_trailing_bytes() {
        assert!(matches!(decode_document(&[], &ctx()), Err(ParseFailure::Malformed(_))));
        assert_eq!(decode_document(&[2, 0xa0], &ctx()), Err(ParseFailure::BadVersion(2)));
        assert!(matches!(decode_document(&[1, 0xa0], &ctx()), Err(ParseFailure::Malformed(_))));
        let doc = EngineDocument {
            address: "x".into(),
            title: None,
            content_type: "t/u".into(),
            lang: None,
            provenance: DocumentProvenance::default(),
            trust: DocumentTrustState::Trusted,
            diagnostics: vec![],
            navigation: inker::DocumentNavigation::default(),
            blocks: vec![],
        };
        let mut payload = vec![DOCUMENT_VERSION];
        payload.extend(cbor_core::Value::serialized(&doc).unwrap().encode());
        let ok = decode_document(&payload, &ctx()).unwrap();
        assert_eq!((ok.address.as_str(), ok.trust), ("a:1", DocumentTrustState::Unknown));
        payload.push(0);
        assert!(
            matches!(decode_document(&payload, &ctx()), Err(ParseFailure::Malformed(_))),
            "trailing bytes are refused"
        );
    }
}
