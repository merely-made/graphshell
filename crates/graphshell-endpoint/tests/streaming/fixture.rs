use chirograph::{
    BoundsRelationship, ContentHash, PresentationCapability, PresentationCodec, PresentationKey,
    PresentationOffer, PresentationSemantics, ProjectionSnapshot, SemanticRole, envelope,
};
use graphshell_endpoint::wit::{MAX_VALUE, testkit::FixtureEndpoint};
use graphshell_endpoint::{ProjectionCatalog, ProjectionSource};
use std::io;
use std::pin::Pin;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::oneshot;
use wit_bindgen_wrpc::{
    bytes::Bytes,
    futures::{Stream, StreamExt, stream},
    wrpc_core::{InvokeError, Listener, ServeError},
};

use crate::generated;
#[path = "guard.rs"]
mod guard;
use generated::exports::test::bounded::keyframes::Handler;
pub(crate) use generated::test::bounded::keyframes as api;
pub(crate) use guard::bounded;

pub(crate) const CHUNK: usize = 16 * 1024;
type Body = Pin<Box<dyn Stream<Item = Bytes> + Send>>;
type Completion = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

#[derive(Clone)]
pub(crate) struct Source {
    pub(crate) sealed: Bytes,
    pub(crate) paced: bool,
    pub(crate) refuse: bool,
    pub(crate) produced: Arc<AtomicUsize>,
}
impl Handler for Source {
    async fn read(&self) -> io::Result<(Body, Completion)> {
        let (end, done) = oneshot::channel();
        let source = self.clone();
        let body = stream::unfold((source, end), |(mut src, end)| async move {
            if src.sealed.is_empty() {
                let _ = end.send(src.refuse);
                return None;
            }
            if src.paced {
                tokio::task::yield_now().await;
            }
            let bytes = src.sealed.split_to(CHUNK.min(src.sealed.len()));
            src.produced.fetch_add(bytes.len(), Ordering::Relaxed);
            Some((bytes, (src, end)))
        });
        let completion = async move {
            match done.await {
                Ok(false) => Ok(()),
                _ => Err("refused at end".into()),
            }
        };
        Ok((Box::pin(body), Box::pin(completion)))
    }
}

// Use a large label to hit the byte budget exactly without taking a
// dependency on a graph renderer. The enclosing keyframe and its digest
// are minted and verified by Chirograph, not re-created by the RPC adapter.
pub(crate) fn sealed() -> Bytes {
    labelled(MAX_VALUE)
}

pub(crate) fn labelled(label_bytes: usize) -> Bytes {
    let mut endpoint = FixtureEndpoint::default();
    let request = endpoint.describe().projections.remove(0).request;
    let mut snapshot = endpoint.snapshot(request).unwrap();
    snapshot.presentation.offers.insert(
        PresentationKey("card".into()),
        vec![PresentationOffer {
            codec: PresentationCodec::PortableCardV1,
            resource: ContentHash::of(b"card"),
            byte_size: 4,
            requires: PresentationCapability::PortableCard,
            semantics: PresentationSemantics {
                label: "a".repeat(label_bytes),
                role: SemanticRole::Article,
                bounds: BoundsRelationship::FitWithinFootprint,
                actions: vec![],
            },
        }],
    );
    envelope::seal(&snapshot).unwrap().into()
}

pub(crate) fn source(sealed: Bytes) -> Source {
    Source {
        sealed,
        paced: true,
        refuse: false,
        produced: Arc::default(),
    }
}

pub(crate) async fn serve(
    source: Source,
    rx: impl AsyncRead + Unpin + Send,
    tx: impl AsyncWrite + Unpin + Send,
) -> Result<(), ServeError> {
    let mut listener = Listener::new(tx, rx);
    let (header, call) = listener.accept().await.unwrap().unwrap();
    generated::handle(&source, &header.instance, &header.name, call)
        .ok()
        .unwrap()
        .await
}

// No bytes leave private staging before all three futures succeed.
pub(crate) async fn stage(
    host: &chirograph::budget::Budget,
    mut body: Body,
    completion: Completion,
    io: impl Future<Output = Result<(), InvokeError>>,
    expected: usize,
    limit: usize,
    public: Option<(chirograph::ProjectionSession, chirograph::ProtocolVersion)>,
) -> Result<chirograph::budget::Reserved<Vec<u8>>, &'static str> {
    let lease = host.reserve(expected).map_err(|_| "budget")?;
    let drain = async {
        if expected > limit {
            return Err("budget");
        }
        let mut staged = Vec::new();
        staged.try_reserve_exact(expected).map_err(|_| "budget")?;
        while let Some(chunk) = body.next().await {
            if chunk.is_empty() || chunk.len() > CHUNK || chunk.len() > limit - staged.len() {
                return Err("budget");
            }
            if chunk.len() > expected - staged.len() {
                return Err("length");
            }
            staged.extend_from_slice(&chunk);
        }
        Ok(staged)
    };
    let (staged, (), ()) = tokio::try_join!(
        drain,
        async { completion.await.map_err(|_| "refusal") },
        async { io.await.map_err(|_| "wire") }
    )?;
    if staged.len() != expected {
        return Err("length");
    }
    let limits = chirograph::budget::Limits::for_input(expected);
    let snapshot = host
        .open::<ProjectionSnapshot>(&staged, limits)
        .map_err(|_| "envelope")?;
    if public.is_some_and(|(session, version)| {
        session != snapshot.session || version != snapshot.version
    }) {
        return Err("session");
    }
    Ok(lease.hold(staged))
}
