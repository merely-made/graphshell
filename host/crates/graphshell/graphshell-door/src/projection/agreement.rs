//! Check the session contract even for callers using the raw Carrier path.
//! Keep only the expected identity, not a copy of the request or scene.
use chirograph::{
    CarrierRequestBody as Ask, CarrierResponseBody as Reply, ProjectionSession, ProtocolVersion,
};
use ostiary::app_client::AppClientError;

#[derive(Default)]
pub(super) struct Agreement(Option<ProtocolVersion>);

pub(super) enum Expected {
    Open(ProtocolVersion),
    Discover,
    Snapshot(ProjectionSession, ProtocolVersion),
    Resume(ProjectionSession),
    Other,
}

fn invalid(message: &str) -> AppClientError {
    AppClientError::InvalidResponse(message.into())
}

impl Agreement {
    pub(super) fn version(&self) -> ProtocolVersion {
        self.0.unwrap_or(ProtocolVersion::V1)
    }

    pub(super) fn expect(&self, request: &Ask) -> Result<Expected, AppClientError> {
        Ok(match request {
            Ask::Open(o) => Expected::Open(o.version),
            Ask::Discover => Expected::Discover,
            Ask::Snapshot(q) => {
                if self.0.is_some_and(|v| q.version != v)
                    || q.version.common(self.version()) != Some(q.version)
                {
                    return Err(AppClientError::Refused("snapshot outside agreement".into()));
                }
                Expected::Snapshot(q.session.clone(), q.version)
            },
            Ask::Resume(r) => Expected::Resume(r.session.clone()),
            _ => Expected::Other,
        })
    }

    pub(super) fn accept(
        &mut self,
        expected: Expected,
        reply: &Reply,
    ) -> Result<(), AppClientError> {
        match (expected, reply) {
            (Expected::Open(offered), Reply::Opened(opened)) => {
                opened
                    .check_version(offered)
                    .map_err(AppClientError::InvalidResponse)?;
                if self.0.is_some_and(|v| v != opened.version) {
                    return Err(invalid("reopen changed projection version"));
                }
                self.0 = Some(opened.version);
            },
            (Expected::Discover, Reply::Descriptor(d))
                if d.projections.iter().all(|p| {
                    let v = p.request.version;
                    self.0.map_or_else(
                        || v.common(ProtocolVersion::V1) == Some(v),
                        |agreed| v == agreed,
                    )
                }) => {},
            (Expected::Snapshot(session, version), Reply::Snapshot(s))
                if s.session == session && s.version == version => {},
            (Expected::Resume(session), Reply::Resume(r)) if r.agrees(self.version(), &session) => {
            },
            (
                Expected::Other,
                Reply::Opened(_) | Reply::Descriptor(_) | Reply::Snapshot(_) | Reply::Resume(_),
            ) => {
                return Err(invalid("unexpected projection response"));
            },
            (Expected::Other, _) => {},
            _ => return Err(invalid("projection response outside agreement")),
        }
        Ok(())
    }
}
