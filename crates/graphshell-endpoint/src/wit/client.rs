//! Projection RPC qualification. Upstream owns all method names, invocation,
//! dispatch and codecs. Only this private binding knows about explicit release.
use super::{
    SessionCalls, WitServer,
    bindings::{Handler as LocalHandler, Session as LocalSession},
};
use crate::{
    Cross,
    channel::{Serve, Transport, block_on, caller, request},
    values::projections as w,
};
use std::{
    io,
    sync::{Arc, Mutex},
};
use wit_bindgen_wrpc::wrpc_core::{ResourceBorrow, ResourceOwn};
mod generated {
    include!(concat!(env!("OUT_DIR"), "/projection_rpc.rs"));
}
use generated::exports::mere::script::projection_session::*;
use generated::mere::script::projection_session as api;

cross_scenes!(generated::mere::script::scenes);
cross_scores!(generated::mere::script::scores);
cross_projections!(generated::mere::script::projections);

fn cross<V: Cross<T>, T>(v: V) -> T {
    v.cross()
}

struct Service<E, G> {
    server: Arc<Mutex<WitServer<E, G>>>,
    first: u64,
    scope: [u8; 16],
}

impl<E, G> Service<E, G> {
    fn local(&self, raw: &[u8]) -> LocalSession {
        LocalSession(raw.strip_prefix(&self.scope).unwrap_or_default().to_vec())
    }
}

pub(super) fn serve<E, G>(
    server: Arc<Mutex<WitServer<E, G>>>,
    channel: impl Serve,
    first: u64,
) -> io::Result<()>
where
    WitServer<E, G>: LocalHandler + Send + 'static,
{
    let mut scope = [0; 16];
    getrandom::fill(&mut scope).map_err(io::Error::other)?;
    let svc = Arc::new(Service {
        server,
        first,
        scope,
    });
    channel.serve(async |frame| dispatch(&svc, frame).await)
}

async fn dispatch<E, G>(svc: &Arc<Service<E, G>>, frame: &[u8]) -> io::Result<Vec<u8>>
where
    WitServer<E, G>: LocalHandler + Send + 'static,
{
    let mut reply = Vec::new();
    let (header, stream) = request(frame, &mut reply)?;
    let call = generated::handle(svc, &header.instance, &header.name, stream)
        .map_err(|_| io::Error::other("unknown projection call"))?;
    call.await.map_err(io::Error::other)?;
    Ok(reply)
}

impl<E, G> Handler for Arc<Service<E, G>>
where
    WitServer<E, G>: LocalHandler + Send + 'static,
{
    async fn mounts(&self) -> std::io::Result<Result<Vec<String>, Failure>> {
        Ok(cross(self.server.lock().unwrap().mounts()))
    }
    async fn discover(
        &self,
        mount: Option<String>,
    ) -> std::io::Result<Result<EndpointDescriptor, Failure>> {
        Ok(cross(self.server.lock().unwrap().discover(mount)))
    }
    async fn open(
        &self,
        mount: Option<String>,
        req: SessionOpen,
    ) -> std::io::Result<Result<(ResourceOwn<Session>, SessionOpened), Failure>> {
        Ok(self
            .server
            .lock()
            .unwrap()
            .open(mount, cross(req))
            .map(|(s, v)| {
                (
                    ResourceOwn::from([self.scope.as_slice(), &s.0].concat()),
                    cross(v),
                )
            })
            .map_err(cross))
    }
    async fn release(&self, s: ResourceOwn<Session>) -> io::Result<Result<(), Failure>> {
        let handle = self.local(s.as_ref());
        Ok(self
            .server
            .lock()
            .unwrap()
            .release(self.first, handle)
            .cross())
    }
}
impl<E, G> HandlerSession for Arc<Service<E, G>>
where
    WitServer<E, G>: LocalHandler + Send + 'static,
{
    async fn snapshot(
        &self,
        s: ResourceBorrow<Session>,
        a: ProjectionAsk,
    ) -> std::io::Result<Result<Envelope, Failure>> {
        let s = self.local(s.as_ref());
        let result = self.server.lock().unwrap().session_snapshot(&s, cross(a));
        Ok(cross(result))
    }
    async fn fetch(
        &self,
        s: ResourceBorrow<Session>,
        a: ContentHash,
    ) -> std::io::Result<Result<ResourceBytes, Failure>> {
        let s = self.local(s.as_ref());
        let result = self.server.lock().unwrap().session_fetch(&s, cross(a));
        Ok(cross(result))
    }
    async fn chunk(
        &self,
        s: ResourceBorrow<Session>,
        a: ContentHash,
        offset: u64,
        length: u32,
    ) -> std::io::Result<Result<ResourceChunk, Failure>> {
        let s = self.local(s.as_ref());
        let result = self
            .server
            .lock()
            .unwrap()
            .session_chunk(&s, cross(a), offset, length);
        Ok(cross(result))
    }
    async fn resume(
        &self,
        s: ResourceBorrow<Session>,
        a: ResumeAsk,
    ) -> std::io::Result<Result<ResumeReply, Failure>> {
        let s = self.local(s.as_ref());
        let result = self.server.lock().unwrap().session_resume(&s, cross(a));
        Ok(cross(result))
    }
    async fn intent(
        &self,
        s: ResourceBorrow<Session>,
        a: IntentCall,
    ) -> std::io::Result<Result<IntentResult, Failure>> {
        let s = self.local(s.as_ref());
        let result = self.server.lock().unwrap().session_intent(&s, cross(a));
        Ok(cross(result))
    }
    async fn query(
        &self,
        s: ResourceBorrow<Session>,
        a: QueryAsk,
    ) -> std::io::Result<Result<QueryPage, Failure>> {
        let s = self.local(s.as_ref());
        let result = self.server.lock().unwrap().session_query(&s, cross(a));
        Ok(cross(result))
    }
    async fn retained_pages(
        &self,
        s: ResourceBorrow<Session>,
        a: RetainedLimits,
    ) -> std::io::Result<Result<RetainedPages, Failure>> {
        let s = self.local(s.as_ref());
        let result = self
            .server
            .lock()
            .unwrap()
            .session_retained_pages(&s, cross(a));
        Ok(cross(result))
    }
    async fn suspend(&self, s: ResourceBorrow<Session>) -> std::io::Result<Result<(), Failure>> {
        let s = self.local(s.as_ref());
        let result = self.server.lock().unwrap().session_suspend(&s);
        Ok(cross(result))
    }
    async fn take_notice(
        &self,
        s: ResourceBorrow<Session>,
    ) -> std::io::Result<Result<Option<Notice>, Failure>> {
        let s = self.local(s.as_ref());
        let result = self.server.lock().unwrap().session_take_notice(&s);
        Ok(cross(result))
    }
    async fn wait_notice(
        &self,
        s: ResourceBorrow<Session>,
    ) -> std::io::Result<Result<Notice, Failure>> {
        let s = self.local(s.as_ref());
        let result =
            std::future::poll_fn(|cx| self.server.lock().unwrap().session_wait_notice(cx, &s))
                .await;
        Ok(cross(result))
    }
}

/// Blocking adapter for native qualification. One invocation at a time per
/// pipe or IPC endpoint. The provider can still serve concurrent invocations
/// from separate streams of a binding without locking across a pending wait.
pub struct Calls<T>(T);
impl<T: Transport> Calls<T> {
    pub fn new(transport: T) -> Self {
        Self(transport)
    }
}
fn lost(e: impl std::fmt::Display) -> w::Failure {
    w::Failure::Disconnected(e.to_string())
}

impl<T: Transport> SessionCalls for Calls<T> {
    type Session = ResourceOwn<api::Session>;
    fn mounts(&mut self) -> Result<Vec<String>, w::Failure> {
        let c = caller(&mut self.0);
        cross(block_on(api::mounts(c)).map_err(lost)?)
    }
    fn discover(&mut self, m: Option<&str>) -> Result<w::EndpointDescriptor, w::Failure> {
        let c = caller(&mut self.0);
        cross(block_on(api::discover(c, m)).map_err(lost)?)
    }
    fn open(
        &mut self,
        m: Option<&str>,
        req: w::SessionOpen,
    ) -> Result<(Self::Session, w::SessionOpened), w::Failure> {
        let c = caller(&mut self.0);
        match block_on(api::open(c, m, &cross(req))).map_err(lost)? {
            Ok((s, o)) => Ok((s, cross(o))),
            Err(f) => Err(cross(f)),
        }
    }
    fn close(&mut self, s: Self::Session) -> Result<(), w::Failure> {
        let c = caller(&mut self.0);
        cross(block_on(api::release(c, &s)).map_err(lost)?)
    }
    fn snapshot(
        &mut self,
        s: &Self::Session,
        a: w::ProjectionAsk,
    ) -> Result<w::Envelope, w::Failure> {
        let arg = cross(a);
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::snapshot(c, &s, &arg)).map_err(lost)?)
    }
    fn fetch(
        &mut self,
        s: &Self::Session,
        a: w::ContentHash,
    ) -> Result<w::ResourceBytes, w::Failure> {
        let arg = cross(a);
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::fetch(c, &s, &arg)).map_err(lost)?)
    }
    fn chunk(
        &mut self,
        s: &Self::Session,
        a: w::ContentHash,
        offset: u64,
        length: u32,
    ) -> Result<w::ResourceChunk, w::Failure> {
        let arg = cross(a);
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::chunk(c, &s, &arg, offset, length)).map_err(lost)?)
    }
    fn resume(&mut self, s: &Self::Session, a: w::ResumeAsk) -> Result<w::ResumeReply, w::Failure> {
        let arg = cross(a);
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::resume(c, &s, &arg)).map_err(lost)?)
    }
    fn intent(
        &mut self,
        s: &Self::Session,
        a: w::IntentCall,
    ) -> Result<w::IntentResult, w::Failure> {
        let arg = cross(a);
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::intent(c, &s, &arg)).map_err(lost)?)
    }
    fn query(&mut self, s: &Self::Session, a: w::QueryAsk) -> Result<w::QueryPage, w::Failure> {
        let arg = cross(a);
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::query(c, &s, &arg)).map_err(lost)?)
    }
    fn retained_pages(
        &mut self,
        s: &Self::Session,
        a: w::RetainedLimits,
    ) -> Result<w::RetainedPages, w::Failure> {
        let arg = cross(a);
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::retained_pages(c, &s, &arg)).map_err(lost)?)
    }
    fn suspend(&mut self, s: &Self::Session) -> Result<(), w::Failure> {
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::suspend(c, &s)).map_err(lost)?)
    }
    fn take_notice(&mut self, s: &Self::Session) -> Result<Option<w::Notice>, w::Failure> {
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::take_notice(c, &s)).map_err(lost)?)
    }
    fn wait_notice(&mut self, s: &Self::Session) -> Result<w::Notice, w::Failure> {
        let s = s.as_borrow();
        let c = caller(&mut self.0);
        cross(block_on(api::Session::wait_notice(c, &s)).map_err(lost)?)
    }
    fn poll_wait(
        &mut self,
        session: &Self::Session,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<w::Notice, w::Failure>>> {
        std::task::Poll::Ready(Some(self.wait_notice(session)))
    }
}

#[cfg(all(test, feature = "wit-testkit"))]
mod tests;
