use chirograph::{AdvertisedAction, IntentEffect, IntentReference, PresentationSemantics};
use kernel::address::AddressKind;
use serde::{Deserialize, Serialize};

pub const OPEN_ADDRESS_INTENT: &str = "graphshell.address.open";
pub const OPEN_ADDRESS_SCHEMA: &str = "graphshell.address.open/v1";
pub const SYSTEM_DEFAULT_HANDLER: &str = "system.default";
pub const INSPECT_HANDLER: &str = "graphshell.inspect";
pub const ATTACHED_BROWSER_HANDLER: &str = "browser.attached";

pub fn inspect_handler() -> HandlerOffer {
    let declaration = declared("graphshell:inspect-address");
    HandlerOffer {
        id: INSPECT_HANDLER.into(),
        label: declaration.label.clone(),
        explanation: declaration.meaning.clone(),
        address_kinds: vec![
            AddressKind::Http,
            AddressKind::File,
            AddressKind::Data,
            AddressKind::GraphshellClip,
            AddressKind::Directory,
            AddressKind::Unknown,
        ],
    }
}

pub fn attached_browser_handler() -> HandlerOffer {
    let declaration = declared("graphshell:open-attached");
    HandlerOffer {
        id: ATTACHED_BROWSER_HANDLER.into(),
        label: declaration.label.clone(),
        explanation: declaration.meaning.clone(),
        address_kinds: vec![AddressKind::Http],
    }
}

pub fn local_profile_handlers() -> HandlerRegistry {
    HandlerRegistry::new(vec![inspect_handler(), attached_browser_handler()])
}

pub fn attached_browser_target(address: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(address).map_err(|error| format!("invalid address: {error}"))?;
    if matches!(url.scheme(), "http" | "https") && url.host_str().is_some() {
        Ok(url)
    } else {
        Err(format!(
            "this browser opens web addresses only; {}: needs a reader that is not attached",
            url.scheme()
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceReach {
    Network,
    ThisDevice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceLink {
    pub address: String,
    pub reach: ReferenceReach,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReferenceRefusal {
    Invalid,
    LocalId(String),
    NotALink(String),
}

impl std::fmt::Display for ReferenceRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid => write!(formatter, "the address is not a valid URL"),
            Self::LocalId(scheme) => write!(
                formatter,
                "{scheme}: names something only this store resolves; it is not a shareable link"
            ),
            Self::NotALink(scheme) => {
                write!(
                    formatter,
                    "{scheme}: addresses are content or browser-internal, not links"
                )
            },
        }
    }
}

pub fn prepare_reference(address: &str) -> Result<ReferenceLink, ReferenceRefusal> {
    let url = url::Url::parse(address.trim()).map_err(|_| ReferenceRefusal::Invalid)?;
    let scheme = url.scheme();
    match scheme {
        "mere" | "graphshell" | "verso" | "personae" => {
            return Err(ReferenceRefusal::LocalId(scheme.into()));
        },
        "data" | "javascript" | "blob" | "about" | "view-source" | "filesystem" | "chrome"
        | "chrome-extension" | "moz-extension" | "resource" | "edge" => {
            return Err(ReferenceRefusal::NotALink(scheme.into()));
        },
        _ => {},
    }
    let reach = if scheme == "file" || url.host().is_some_and(|host| is_loopback(&host)) {
        ReferenceReach::ThisDevice
    } else if url.host_str().is_some() {
        ReferenceReach::Network
    } else {
        return Err(ReferenceRefusal::NotALink(scheme.into()));
    };
    Ok(ReferenceLink {
        address: address.trim().into(),
        reach,
    })
}

fn is_loopback(host: &url::Host<&str>) -> bool {
    match host {
        url::Host::Domain(name) => {
            let name = name.trim_end_matches('.');
            name.eq_ignore_ascii_case("localhost")
                || name.to_ascii_lowercase().ends_with(".localhost")
        },
        url::Host::Ipv4(address) => address.is_loopback(),
        url::Host::Ipv6(address) => address.is_loopback(),
    }
}

pub fn web_browser_handler() -> HandlerOffer {
    let declaration = declared("graphshell:open-default");
    HandlerOffer {
        id: SYSTEM_DEFAULT_HANDLER.into(),
        label: declaration.label.clone(),
        explanation: declaration.meaning.clone(),
        address_kinds: vec![AddressKind::Http],
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenAddressV1 {
    pub address: String,
    pub handler: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlerOffer {
    pub id: String,
    pub label: String,
    pub explanation: String,
    pub address_kinds: Vec<AddressKind>,
}

impl HandlerOffer {
    pub fn supports(&self, kind: AddressKind) -> bool {
        self.address_kinds.contains(&kind)
    }

    pub fn intent_id(&self) -> String {
        intent_id(&self.id)
    }

    pub fn advertised_action(&self) -> AdvertisedAction {
        AdvertisedAction {
            intent: IntentReference(self.intent_id()),
            label: self.label.clone(),
            explanation: self.explanation.clone(),
            payload_schema: OPEN_ADDRESS_SCHEMA.to_string(),
            input_form: None,
            effect: IntentEffect::ExternalEffect,
            icon: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HandlerRegistry {
    offers: Vec<HandlerOffer>,
}

/// Offline data travels beside the WIT source; a role is not a command.
pub fn address_declarations() -> &'static hest::declarations::Package {
    static PACKAGE: std::sync::OnceLock<hest::declarations::Package> = std::sync::OnceLock::new();
    PACKAGE.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../../crates/graphshell-endpoint/wit/declarations.json"
        ))
        .expect("checked address declarations")
    })
}

fn declared(id: &str) -> &'static hest::declarations::Declaration {
    address_declarations()
        .declarations
        .iter()
        .find(|d| d.operation.id == id)
        .expect("built-in operation")
}

/// Build the public, offline catalog before admitting any handler.
pub fn address_catalog() -> Result<hest::declarations::Catalog, hest::declarations::Refusal> {
    use hest::declarations::{Catalog, Kind};
    let mut c = Catalog::default();
    c.publish(address_declarations().clone(),"graphshell","graphshell",|s|{
        s.wit.as_deref()==Some("mere:script/projection-session@0.1.0#session.intent")
        && s.subjects.len()==1 && s.subjects[0].kind=="graphshell.address/v1"
        && s.subjects[0].role=="source" && s.subjects[0].min==1 && s.subjects[0].max==Some(1)
        && matches!(&s.kind,Kind::Command{input,result,effect:hest::EffectClass::ExternalEffect,destructive:false}
            if input==OPEN_ADDRESS_SCHEMA && result.as_deref()==Some("mere:script/projections@0.1.0#intent-result"))
    })?;
    Ok(c)
}

impl HandlerOffer {
    fn declaration(&self) -> Option<&'static hest::declarations::Declaration> {
        let id = match self.id.as_str() {
            INSPECT_HANDLER if *self == inspect_handler() => "graphshell:inspect-address",
            SYSTEM_DEFAULT_HANDLER if *self == web_browser_handler() => "graphshell:open-default",
            ATTACHED_BROWSER_HANDLER if *self == attached_browser_handler() => {
                "graphshell:open-attached"
            },
            _ => return None,
        };
        Some(declared(id))
    }
    /// The host supplies its admitted generation. Installs no rights.
    pub fn register(
        &self,
        catalog: &mut hest::declarations::Catalog,
        generation: u64,
    ) -> Result<hest::declarations::Provider, hest::declarations::Refusal> {
        use hest::declarations::{Provider, Refusal, Version};
        let op = self.declaration().ok_or(Refusal::Missing)?;
        let claim = Provider {
            key: self.id.clone(),
            implementation: Version::FIRST,
            generation,
            operation: op.operation.clone(),
            signature: op.signature.clone(),
        };
        catalog.implement(claim.clone())?;
        Ok(claim)
    }
}

impl HandlerRegistry {
    pub fn shared_actions(
        &self,
        kind: AddressKind,
        version: chirograph::ProtocolVersion,
    ) -> chirograph::SharedActions {
        let mut actions = chirograph::SharedActions::from(self.actions_for(kind));
        if version == chirograph::ProtocolVersion::V1_4 {
            for (index, handler) in self.offers_for(kind).enumerate() {
                let Some(op) = handler.declaration() else {
                    continue;
                };
                actions
                    .link(index, op.operation.clone())
                    .expect("qualified owner operation");
            }
        }
        actions
    }
    pub fn new(offers: Vec<HandlerOffer>) -> Self {
        Self { offers }
    }

    pub fn offers_for(&self, kind: AddressKind) -> impl Iterator<Item = &HandlerOffer> {
        self.offers.iter().filter(move |offer| offer.supports(kind))
    }

    pub fn get(&self, id: &str) -> Option<&HandlerOffer> {
        self.offers.iter().find(|offer| offer.id == id)
    }

    pub fn actions_for(&self, kind: AddressKind) -> Vec<AdvertisedAction> {
        self.offers_for(kind)
            .map(HandlerOffer::advertised_action)
            .collect()
    }

    pub fn attach_actions(&self, semantics: &mut PresentationSemantics, kind: AddressKind) {
        semantics.actions.extend(self.actions_for(kind));
    }
}

pub fn intent_id(handler: &str) -> String {
    format!("{OPEN_ADDRESS_INTENT}/{handler}")
}

pub fn handler_from_intent(intent: &str) -> Option<&str> {
    intent
        .strip_prefix(OPEN_ADDRESS_INTENT)
        .and_then(|suffix| suffix.strip_prefix('/'))
        .filter(|handler| !handler.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_keep_the_exact_address_and_name_their_reach() {
        let address = "https://example.org/a/b?utm_source=x&q=1#part";
        let link = prepare_reference(address).unwrap();
        assert_eq!(link.address, address);
        assert_eq!(link.reach, ReferenceReach::Network);
        let gemini = prepare_reference("gemini://example.org/log.gmi").unwrap();
        assert_eq!(gemini.reach, ReferenceReach::Network);
        for local in [
            "http://localhost:8080/x",
            "http://app.localhost/",
            "http://127.0.0.1/",
            "http://[::1]/",
            "file:///Users/me/notes.md",
        ] {
            assert_eq!(
                prepare_reference(local).unwrap().reach,
                ReferenceReach::ThisDevice,
                "{local}"
            );
        }
    }

    #[test]
    fn graph_ids_inline_content_and_internal_schemes_are_not_links() {
        for address in [
            "mere://node/1",
            "graphshell://clip/2",
            "personae://persona/alice",
        ] {
            assert!(matches!(
                prepare_reference(address),
                Err(ReferenceRefusal::LocalId(_))
            ));
        }
        for address in [
            "data:text/plain,hi",
            "javascript:alert(1)",
            "about:blank",
            "chrome-extension://abc/graph.html",
            "mailto:someone@example.org",
        ] {
            assert!(
                matches!(
                    prepare_reference(address),
                    Err(ReferenceRefusal::NotALink(_))
                ),
                "{address}"
            );
        }
        assert_eq!(
            prepare_reference("not a url"),
            Err(ReferenceRefusal::Invalid)
        );
    }

    #[test]
    fn the_attached_browser_opens_web_addresses_only() {
        assert!(attached_browser_target("https://example.org/x?y#z").is_ok());
        for address in [
            "gemini://example.org/",
            "file:///etc/hosts",
            "javascript:alert(1)",
            "about:blank",
        ] {
            assert!(attached_browser_target(address).is_err(), "{address}");
        }
        let offers = local_profile_handlers();
        assert!(offers.get(SYSTEM_DEFAULT_HANDLER).is_none());
        assert!(
            offers
                .get(ATTACHED_BROWSER_HANDLER)
                .unwrap()
                .supports(AddressKind::Http)
        );
        assert!(
            !offers
                .get(ATTACHED_BROWSER_HANDLER)
                .unwrap()
                .supports(AddressKind::Unknown)
        );
    }
}

#[cfg(test)]
#[test]
fn same_role_different_meanings_must_be_admitted_separately() {
    let mut c = address_catalog().unwrap();
    let inspect = inspect_handler();
    let open = web_browser_handler();
    let a = inspect.register(&mut c, 1).unwrap();
    let b = open.register(&mut c, 1).unwrap();
    assert_eq!(a.signature, b.signature);
    assert_ne!(a.operation, b.operation);
    let registry = HandlerRegistry::new(vec![open.clone(), inspect.clone()]);
    let actions = registry.shared_actions(AddressKind::Http, chirograph::ProtocolVersion::V1_4);
    assert!(
        actions
            .verified(0, &c, &a, &inspect.advertised_action())
            .is_none()
    );
    assert!(
        actions
            .verified(1, &c, &a, &inspect.advertised_action())
            .is_some()
    );
    assert!(
        !registry
            .shared_actions(AddressKind::Http, chirograph::ProtocolVersion::V1)
            .has_links()
    );
}
