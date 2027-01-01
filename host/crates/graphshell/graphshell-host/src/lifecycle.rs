use chirograph::{
    CachePolicy, IntentInvocation, IntentResult, ProjectionSession, Revision, SceneEpoch,
    SessionStatus,
};
use graphshell_client::ClientState;
use insigne::delegation::SignedDelegationCertificate;
use notochord::{
    AdmittedPrincipal, AdmittedSession, AuthorityLapse, RequestedAction, RetainedAuthority,
    RevocationLedger,
};

use crate::admission::{CONNECT_ACTION, PROJECTION_SERVICE};

pub fn projection_session(principal: &AdmittedPrincipal) -> ProjectionSession {
    use base64::Engine;
    ProjectionSession(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(principal.session_id))
}

pub fn score_path(score: &str) -> String {
    format!("{PROJECTION_SERVICE}/{score}")
}

pub type Lapse = AuthorityLapse;

fn lapse_status(lapse: Lapse) -> SessionStatus {
    match lapse {
        AuthorityLapse::Expired { .. } => SessionStatus::Expired,
        AuthorityLapse::Revoked => SessionStatus::Revoked,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScoreDenial {
    Lapsed(Lapse),
    NotCovered { score: String },
}

#[derive(Clone, Debug)]
pub struct SessionAuthority {
    session: ProjectionSession,
    retained: RetainedAuthority,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmittedEndpointContext {
    session: ProjectionSession,
    subject: [u8; 32],
    application: Option<String>,
    #[cfg(feature = "native")]
    declaration: Option<ostiary::declaration::AppDeclaration>,
    action: Option<RequestedAction>,
}

impl AdmittedEndpointContext {
    pub fn new(session: ProjectionSession, subject: [u8; 32]) -> Self {
        Self {
            session,
            subject,
            application: None,
            #[cfg(feature = "native")]
            declaration: None,
            action: None,
        }
    }

    pub fn with_action(mut self, action: RequestedAction) -> Self {
        self.action = Some(action);
        self
    }

    /// Names who is behind the session, where its own keys stand for the host and not for them.
    pub fn with_subject(mut self, subject: [u8; 32]) -> Self {
        self.subject = subject;
        self
    }

    /// A broker may project several owners through one route. Retain the
    /// declaration presented at admission to bound every nested read.
    #[cfg(feature = "native")]
    pub fn with_declaration(mut self, declaration: ostiary::declaration::AppDeclaration) -> Self {
        self.declaration = Some(declaration);
        self
    }

    #[cfg(feature = "native")]
    pub fn declaration(&self) -> Option<&ostiary::declaration::AppDeclaration> {
        self.declaration.as_ref()
    }

    pub fn with_application(mut self, application: impl Into<String>) -> Self {
        self.application = Some(application.into());
        self
    }

    pub fn session(&self) -> &ProjectionSession {
        &self.session
    }

    pub fn subject(&self) -> [u8; 32] {
        self.subject
    }

    pub fn application(&self) -> Option<&str> {
        self.application.as_deref()
    }

    pub fn action(&self) -> Option<&RequestedAction> {
        self.action.as_ref()
    }
}

pub trait BindAdmittedSession: Sized {
    fn bind_admitted_session(self, context: &AdmittedEndpointContext) -> Self;
}

impl SessionAuthority {
    pub fn retain_admitted<S>(session: &AdmittedSession<S>) -> Self {
        Self {
            session: projection_session(&session.principal),
            retained: RetainedAuthority::from_admitted(session),
        }
    }

    pub fn retain(principal: AdmittedPrincipal, chain: Vec<SignedDelegationCertificate>) -> Self {
        Self {
            session: projection_session(&principal),
            retained: RetainedAuthority::new(principal, chain),
        }
    }

    pub fn session(&self) -> &ProjectionSession {
        &self.session
    }

    pub fn principal(&self) -> &AdmittedPrincipal {
        self.retained.principal()
    }

    pub fn endpoint_context(&self) -> AdmittedEndpointContext {
        AdmittedEndpointContext::new(self.session.clone(), self.principal().subject)
            .with_action(self.principal().action.clone())
    }

    pub fn deadline_ms(&self) -> Option<u64> {
        self.retained.deadline_ms()
    }

    pub fn lapse(&self, ledger: &RevocationLedger, now_ms: u64) -> Option<Lapse> {
        self.retained.lapse(ledger, now_ms)
    }

    pub fn status(&self, ledger: &RevocationLedger, now_ms: u64) -> SessionStatus {
        self.lapse(ledger, now_ms)
            .map_or(SessionStatus::Live, lapse_status)
    }

    pub fn authorize_score(
        &self,
        ledger: &RevocationLedger,
        now_ms: u64,
        score: &str,
    ) -> Result<(), ScoreDenial> {
        if let Some(lapse) = self.lapse(ledger, now_ms) {
            return Err(ScoreDenial::Lapsed(lapse));
        }
        let path = score_path(score);
        let covered = self.retained.covers(&path, CONNECT_ACTION, now_ms);
        if covered {
            Ok(())
        } else {
            Err(ScoreDenial::NotCovered {
                score: score.to_string(),
            })
        }
    }
}

pub fn adjudicate_intent(
    authority: &SessionAuthority,
    ledger: &RevocationLedger,
    now_ms: u64,
    invocation: &IntentInvocation,
    current_epoch: SceneEpoch,
    current_revision: Revision,
) -> IntentResult {
    if invocation.session != *authority.session() {
        return IntentResult::Rejected {
            reason: "intent names a session this authority does not admit".to_string(),
        };
    }
    if let Some(lapse) = authority.lapse(ledger, now_ms) {
        return IntentResult::Rejected {
            reason: match lapse {
                Lapse::Expired { at_ms } => format!("session authority expired at {at_ms}"),
                Lapse::Revoked => "session authority was revoked".to_string(),
            },
        };
    }
    if invocation.observed_epoch != current_epoch
        || invocation.observed_revision != current_revision
    {
        return IntentResult::stale(current_epoch, current_revision);
    }
    IntentResult::Accepted
}

pub fn apply_lapse(client: &mut ClientState, session: &ProjectionSession, lapse: Lapse) -> bool {
    let purge = client
        .mounted(session)
        .is_some_and(|mounted| purges_on(&mounted.cache_policy));
    if purge {
        client.forget_session(session);
    } else {
        match lapse {
            Lapse::Expired { .. } => client.mark_expired(session),
            Lapse::Revoked => client.mark_revoked(session),
        }
    }
    purge
}

fn purges_on(policy: &CachePolicy) -> bool {
    policy.purge_on_revocation
}

#[cfg(test)]
mod tests;
