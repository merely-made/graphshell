use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};

use bytes::Bytes;
use muniment::Backend;
use serde::Serialize;
use site_model::PublishedSnapshotV1;
use site_model::generate::{
    Asset, BuildOptions, BuildRequest, HtmlContainer, HtmlTemplate, OutputFormat,
};
use site_model::remembered::EvidenceScope;
use site_model::site_log::{
    SiteLogHistory, SiteLogHistoryError, SiteLogLimits, SiteLogTrust, VerifiedEdition,
};

pub(crate) const STYLESHEET: &str = "assets/page.css";
pub(crate) const STYLE: &str = "body{max-width:42rem;margin:2rem auto;padding:0 1rem;\
font:1.05rem/1.6 system-ui,sans-serif}pre{overflow-x:auto}\
img{max-width:100%}footer{margin-top:3rem;font-size:.8rem;opacity:.75}\
@media(prefers-color-scheme:dark){body{background:#161616;color:#e6e6e6}a{color:#8ab4f8}}";

#[derive(Debug, thiserror::Error)]
pub enum ShelfError {
    #[error("release refused: {0}")]
    Refused(#[from] SiteLogHistoryError),
    #[error("release cannot be written as HTML: {0}")]
    Html(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Statement {
    pub log: String,
    pub release: String,
    pub sequence: u32,
    pub snapshot_blake3: String,
    pub published_ms: u64,
    pub checked_ms: u64,
    pub checked_against: &'static str,
    pub checked_by: &'static str,
    pub editions: &'static str,
    pub snapshot: &'static str,
    pub changed_in_translation: Vec<String>,
}

pub struct Shelved {
    pub statement: Statement,
    pub pages: BTreeMap<String, Bytes>,
    pub editions: Bytes,
    pub snapshot: Bytes,
}

pub struct Shelf<B> {
    backend: B,
    sites: RwLock<BTreeMap<[u8; 32], Arc<Shelved>>>,
}

pub(crate) fn hex(bytes: &[u8; 32]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn footer(verified: &VerifiedEdition, log: &str) -> String {
    format!(
        "This gateway checked these pages against edition {} of the publisher's log {log}. \
         Your browser has not checked them itself. The evidence is at release.json.",
        verified.edition.seq_num,
    )
}

fn html(
    snapshot: &PublishedSnapshotV1,
    footer: String,
) -> Result<(BTreeMap<String, Bytes>, Vec<String>), String> {
    let mut options = BuildOptions::new(OutputFormat::Html);
    options.reject_loss = false;
    options.relative_links = true;
    options.stylesheet = Some(STYLESHEET.into());
    options.html_template = Some(HtmlTemplate {
        container: HtmlContainer::Main,
        banner: String::new(),
        footer,
    });
    let mut request = BuildRequest::from_native(snapshot, options)?;
    request.assets.insert(
        STYLESHEET.into(),
        Asset {
            media_type: "text/css".into(),
            bytes: STYLE.into(),
        },
    );
    let site = request.build()?;
    let changed = site
        .diagnostics
        .iter()
        .map(|note| format!("{}: {}", note.page, note.message))
        .collect();
    let pages = site
        .pages
        .into_iter()
        .map(|(name, page)| (name, Bytes::from(page.bytes)))
        .collect();
    Ok((pages, changed))
}

impl<B: Backend + Clone + Sync> Shelf<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            sites: RwLock::default(),
        }
    }

    pub async fn put(
        &self,
        log: [u8; 32],
        editions: Vec<u8>,
        snapshot: Vec<u8>,
        at_ms: u64,
    ) -> Result<Arc<Shelved>, ShelfError> {
        let history = SiteLogHistory::new(
            self.backend.clone(),
            SiteLogTrust { log_key: log },
            SiteLogLimits::default(),
        );
        let verified = history.verify(&editions, &snapshot, at_ms).await?;
        let name = hex(&log);
        let (pages, changed) =
            html(&verified.snapshot, footer(&verified, &name)).map_err(ShelfError::Html)?;
        let shelved = Arc::new(Shelved {
            statement: Statement {
                log: name,
                release: hex(&verified.edition.id.0),
                sequence: verified.edition.seq_num,
                snapshot_blake3: hex(&verified.edition.body.content.digest()),
                published_ms: verified.edition.body.provenance.created_ms,
                checked_ms: verified.evaluated_at_ms,
                checked_against: match verified.scope {
                    EvidenceScope::SuppliedHistoryOnly => "supplied_history_only",
                    EvidenceScope::SuppliedAndRememberedHistory => "supplied_and_remembered_history",
                },
                checked_by: "this gateway, not your browser",
                editions: "editions.bin",
                snapshot: "snapshot.json",
                changed_in_translation: changed,
            },
            pages,
            editions: editions.into(),
            snapshot: snapshot.into(),
        });
        self.sites
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(log, shelved.clone());
        Ok(shelved)
    }

    #[must_use]
    pub fn get(&self, log: &[u8; 32]) -> Option<Arc<Shelved>> {
        let sites = self.sites.read().unwrap_or_else(PoisonError::into_inner);
        sites.get(log).cloned()
    }

    pub fn keep_only(&self, wanted: impl Fn(&[u8; 32]) -> bool) {
        let mut sites = self.sites.write().unwrap_or_else(PoisonError::into_inner);
        sites.retain(|log, _| wanted(log));
    }
}
