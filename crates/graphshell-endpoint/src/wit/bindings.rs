//! Object-safe direct provider for native and component hosts. The upstream
//! RPC adapter implements the generated service in terms of this same provider.
pub use crate::values::projections::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session(pub Vec<u8>);

/// Object-safe service contract. Implementations enforce policy at use,
/// including for sessions opened before an authority change.
pub trait Handler {
    /// # Errors
    /// Rejects an invalid request or a snapshot that cannot be sealed within the limit.
    fn session_snapshot(&mut self, this: &Session, ask: ProjectionAsk)
    -> Result<Envelope, Failure>;
    /// # Errors
    /// Returns a service failure for an unavailable or oversized resource.
    fn session_fetch(
        &mut self,
        this: &Session,
        address: ContentHash,
    ) -> Result<ResourceBytes, Failure>;
    /// # Errors
    /// Rejects an invalid range, unavailable content or oversized chunk.
    fn session_chunk(
        &mut self,
        this: &Session,
        address: ContentHash,
        offset: u64,
        length: u32,
    ) -> Result<ResourceChunk, Failure>;
    /// # Errors
    /// Rejects invalid resume state or an oversized response.
    fn session_resume(&mut self, this: &Session, ask: ResumeAsk) -> Result<ResumeReply, Failure>;
    /// # Errors
    /// Returns a service failure if the intent cannot be submitted.
    fn session_intent(&mut self, this: &Session, call: IntentCall)
    -> Result<IntentResult, Failure>;
    /// # Errors
    /// Rejects an unauthorized request or a page outside the value budget.
    fn session_query(&mut self, this: &Session, ask: QueryAsk) -> Result<QueryPage, Failure>;
    /// # Errors
    /// Returns the provider failure if the retained pages cannot be read.
    fn session_retained_pages(
        &mut self,
        this: &Session,
        limits: RetainedLimits,
    ) -> Result<RetainedPages, Failure>;
    /// # Errors
    /// Returns the admission failure if the session has lapsed.
    fn session_suspend(&mut self, this: &Session) -> Result<(), Failure>;
    /// # Errors
    /// Reports session lapse and notice-source failures.
    fn session_take_notice(&mut self, this: &Session) -> Result<Option<Notice>, Failure>;
    fn session_wait_notice(
        &mut self,
        cx: &mut std::task::Context<'_>,
        this: &Session,
    ) -> std::task::Poll<Result<Notice, Failure>>;
    /// # Errors
    /// Rejects a list that exceeds the value budget.
    fn mounts(&mut self) -> Result<Vec<String>, Failure>;
    /// # Errors
    /// Returns a failure if the mount is unknown or the descriptor is too large.
    fn discover(&mut self, mount: Option<String>) -> Result<EndpointDescriptor, Failure>;
    /// # Errors
    /// Refuses an unauthorized session or an invalid or oversized exchange.
    fn open(
        &mut self,
        mount: Option<String>,
        request: SessionOpen,
    ) -> Result<(Session, SessionOpened), Failure>;
    fn drop_session(&mut self, this: Session);
}
