use super::*;
use chirograph::{
    KEEP_ENABLED_INTENT, KeepEnabledV1, RetainedKeeping, RetainedPagesRequest,
    RetainedPagesResponse,
};
use eidetic::kept_text::{
    KEEP_PAGES_INTENT, KEEP_SETTING_INTENT, KeepPagesV1, KeepSettingV1, KeepTextPolicy, KeptBatch,
    fetch_record_key, judge, record_kept_pages,
};
use graphshell_host::goal_surface::{GraphFacts, RetainedPages, door as page_door};
use pandect::{KeepPageText, Keeping, RetainedText};

pub(super) fn is_retained_intent(intent: &IntentInvocation) -> bool {
    matches!(
        intent.intent.as_str(),
        KEEP_PAGES_INTENT | KEEP_SETTING_INTENT | KEEP_ENABLED_INTENT
    )
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default()
}

fn wire(keeping: Keeping) -> RetainedKeeping {
    match keeping {
        Keeping::Off => RetainedKeeping::Off,
        Keeping::On => RetainedKeeping::On,
        Keeping::Paused(reason) => RetainedKeeping::Paused { reason },
    }
}

impl MereShared {
    async fn retained(&self) -> Result<&RetainedText<pandect::SealedValues<RedbBackend>>, String> {
        self.retained
            .get_or_init(|| async {
                pandect::open_mere_retained_backend(&self.shared_root, self.persona, self.mere)
                    .map(|backend| {
                        RetainedText::new(
                            self.retained_sealing.values(backend),
                            Arc::clone(&self.retained_sealing.gate),
                        )
                    })
                    .map_err(|error| error.to_string())
            })
            .await
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl MereEndpoint {
    pub(super) fn read_retained(
        &mut self,
        request: RetainedPagesRequest,
    ) -> Result<RetainedPagesResponse, String> {
        if request.session.0 != MERE_GRAPH {
            return Err("retained pages are read for the attached graph session only".into());
        }
        let limits = request.limits.effective();
        let (shared, host) = (Arc::clone(&self.shared), Arc::clone(&self.host));
        run(async move {
            let store = shared.retained().await?;
            let state = store.keeping().await?;
            let paused = matches!(state, Keeping::Paused(_));
            let keeping = wire(state);
            if paused {
                return Ok(page_door::to_wire(
                    &RetainedPages::default(),
                    request.session,
                    limits,
                    keeping,
                ));
            }
            let facts = GraphFacts::read(host.lock().await.graph());
            let pages = RetainedPages::load_bounded(
                "resident",
                store.backend(),
                &facts,
                page_door::bounds(limits),
                false,
            )
            .await?;
            Ok(page_door::to_wire(&pages, request.session, limits, keeping))
        })
    }

    pub(super) fn invoke_retained(
        &mut self,
        intent: IntentInvocation,
    ) -> Result<IntentResult, String> {
        let shared = Arc::clone(&self.shared);
        run(async move {
            let _write = shared.retained_write.lock().await;
            let store = shared.retained().await?;
            let rejected = |reason: String| Ok(IntentResult::Rejected { reason });
            let setting = match intent.intent.as_str() {
                KEEP_SETTING_INTENT => {
                    let asked: KeepSettingV1 =
                        chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
                    Some(KeepPageText {
                        enabled: asked.enabled,
                        max_bytes: asked.max_bytes,
                        excluded_origins: asked.excluded_origins,
                    })
                },
                KEEP_ENABLED_INTENT => {
                    let asked: KeepEnabledV1 =
                        chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
                    if let Keeping::Paused(reason) = store.keeping().await? {
                        return rejected(reason);
                    }
                    let mut setting = store.setting().await?;
                    setting.enabled = asked.enabled;
                    Some(setting)
                },
                _ => None,
            };
            if let Some(setting) = setting {
                return match store.set_setting(setting).await {
                    Ok(()) => Ok(IntentResult::Accepted),
                    Err(reason) => rejected(reason),
                };
            }
            let asked: KeepPagesV1 =
                chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
            let setting = match store.permit_write().await {
                Ok(setting) => setting,
                Err(Keeping::Off) => {
                    return rejected("Keep page text is off for this mere.".into());
                },
                Err(Keeping::On) => unreachable!("permit_write never refuses with On"),
                Err(Keeping::Paused(reason)) => {
                    return rejected(format!("Keeping page text is paused. {reason}"));
                },
            };
            let policy = KeepTextPolicy {
                enabled: true,
                max_bytes: setting.max_bytes,
                excluded_origins: setting.excluded_origins,
            };
            let at_ms = now_ms();
            let mut pages = asked.pages;
            for page in &mut pages {
                page.at_ms = at_ms;
                if let Err(refusal) = judge(&policy, page) {
                    return rejected(refusal.reason().into());
                }
            }
            let summary = record_kept_pages(store.backend(), &KeptBatch { policy, pages }).await;
            if let Some(error) = summary.error {
                return rejected(format!("Page text could not be kept: {error}"));
            }
            let slots = JsonSlots::new(store.backend().clone());
            for fetch in &asked.fetches {
                if let Err(error) = slots
                    .save(
                        &fetch_record_key(&fetch.final_url, fetch.fetched_at_ms),
                        fetch,
                    )
                    .await
                {
                    return rejected(format!("The fetch record could not be kept: {error}"));
                }
            }
            Ok(IntentResult::Accepted)
        })
    }
}
