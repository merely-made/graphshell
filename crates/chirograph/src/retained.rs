use super::*;

pub const KEEP_ENABLED_INTENT: &str = "retained.enabled/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepEnabledV1 {
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedPagesLimits {
    pub max_pages: u32,
    pub max_bytes: u64,
    pub max_versions: u32,
    pub max_links: u32,
}

pub const RETAINED_PAGES_CEILING: RetainedPagesLimits = RetainedPagesLimits {
    max_pages: 512,
    max_bytes: 256 * 1024,
    max_versions: 8,
    max_links: 4096,
};

pub const RETAINED_PAGES_DEFAULT: RetainedPagesLimits = RetainedPagesLimits {
    max_pages: 128,
    max_bytes: 128 * 1024,
    max_versions: 4,
    max_links: 1024,
};

impl RetainedPagesLimits {
    pub fn effective(self) -> Self {
        let pick = |asked: u64, default: u64, ceiling: u64| {
            if asked == 0 { default } else { asked }.min(ceiling)
        };
        Self {
            max_pages: pick(
                self.max_pages.into(),
                RETAINED_PAGES_DEFAULT.max_pages.into(),
                RETAINED_PAGES_CEILING.max_pages.into(),
            ) as u32,
            max_bytes: pick(
                self.max_bytes,
                RETAINED_PAGES_DEFAULT.max_bytes,
                RETAINED_PAGES_CEILING.max_bytes,
            ),
            max_versions: pick(
                self.max_versions.into(),
                RETAINED_PAGES_DEFAULT.max_versions.into(),
                RETAINED_PAGES_CEILING.max_versions.into(),
            ) as u32,
            max_links: pick(
                self.max_links.into(),
                RETAINED_PAGES_DEFAULT.max_links.into(),
                RETAINED_PAGES_CEILING.max_links.into(),
            ) as u32,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedPagesRequest {
    pub session: ProjectionSession,
    pub limits: RetainedPagesLimits,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetainedKeeping {
    Off,
    On,
    Paused { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedVersionWire {
    pub version: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedPageWire {
    pub id: String,
    pub address: String,
    pub title: Option<String>,
    pub current: String,
    pub versions: Vec<RetainedVersionWire>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedLinkWire {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedUnretainedWire {
    pub id: String,
    pub address: String,
    pub title: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedTruncation {
    pub pages_omitted: u64,
    pub versions_omitted: u64,
    pub links_omitted: u64,
}

impl RetainedTruncation {
    pub fn is_complete(&self) -> bool {
        self.pages_omitted == 0 && self.versions_omitted == 0 && self.links_omitted == 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedPagesResponse {
    pub session: ProjectionSession,
    pub applied: RetainedPagesLimits,
    pub keeping: RetainedKeeping,
    pub pages: Vec<RetainedPageWire>,
    pub links: Vec<RetainedLinkWire>,
    pub unretained: Vec<RetainedUnretainedWire>,
    pub truncated: RetainedTruncation,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_means_default_and_nothing_exceeds_the_ceiling() {
        let defaults = RetainedPagesLimits::default().effective();
        assert_eq!(defaults, RETAINED_PAGES_DEFAULT);
        let greedy = RetainedPagesLimits {
            max_pages: u32::MAX,
            max_bytes: u64::MAX,
            max_versions: u32::MAX,
            max_links: u32::MAX,
        }
        .effective();
        assert_eq!(greedy, RETAINED_PAGES_CEILING);
        let small = RetainedPagesLimits {
            max_pages: 3,
            max_bytes: 10,
            max_versions: 1,
            max_links: 2,
        };
        assert_eq!(small.effective(), small);
    }

    #[test]
    fn a_request_and_a_reply_round_trip_through_the_carrier_envelope() {
        let request = CarrierRequest {
            id: 7,
            body: CarrierRequestBody::RetainedPages(RetainedPagesRequest {
                session: ProjectionSession("mere:graph".into()),
                limits: RetainedPagesLimits::default(),
            }),
        };
        let wire = crate::wire::encode(&request).unwrap();
        assert_eq!(crate::wire::decode::<CarrierRequest>(&wire).unwrap(), request);
        let reply = CarrierResponse {
            id: 7,
            body: Ok(CarrierResponseBody::RetainedPages(Box::new(
                RetainedPagesResponse {
                    session: ProjectionSession("mere:graph".into()),
                    applied: RETAINED_PAGES_DEFAULT,
                    keeping: RetainedKeeping::Paused {
                        reason: "locked".into(),
                    },
                    pages: vec![RetainedPageWire {
                        id: "a".into(),
                        address: "https://example.test/".into(),
                        title: Some("t".into()),
                        current: "v".into(),
                        versions: vec![RetainedVersionWire {
                            version: "v".into(),
                            text: "body".into(),
                        }],
                    }],
                    links: vec![],
                    unretained: vec![],
                    truncated: RetainedTruncation::default(),
                },
            ))),
        };
        let wire = crate::wire::encode(&reply).unwrap();
        assert_eq!(crate::wire::decode::<CarrierResponse>(&wire).unwrap(), reply);
    }

    #[test]
    fn a_full_reply_at_the_ceiling_stays_under_the_native_message_frame() {
        let text = "line of kept page text\n".repeat(12_000);
        let text = &text[..RETAINED_PAGES_CEILING.max_bytes as usize];
        let reply = CarrierResponse {
            id: 1,
            body: Ok(CarrierResponseBody::RetainedPages(Box::new(
                RetainedPagesResponse {
                    session: ProjectionSession("mere:graph".into()),
                    applied: RETAINED_PAGES_CEILING,
                    keeping: RetainedKeeping::On,
                    pages: vec![RetainedPageWire {
                        id: "a".into(),
                        address: "https://example.test/".into(),
                        title: None,
                        current: "v".into(),
                        versions: vec![RetainedVersionWire {
                            version: "v".into(),
                            text: text.to_owned(),
                        }],
                    }],
                    links: vec![],
                    unretained: vec![],
                    truncated: RetainedTruncation::default(),
                },
            ))),
        };
        assert!(serde_json::to_vec(&reply).unwrap().len() < 1024 * 1024);
    }
}
