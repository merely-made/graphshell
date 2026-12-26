use std::sync::Arc;

#[cfg(feature = "proxy-script")]
use genet_proxies::ScriptProxies;
use genet_proxies::{Exceptions, SystemProxies};
use netfetcher::wire::network::{
    Finding, Hop, NameFinder, NetworkChoice, ProxyFinder, is_this_computer,
};
use netfetcher::wire::private_names::PrivateNames;
use netfetcher::{ProxyFault, WireError};
use pandect::{NetworkSettings, ProxyChoice};
use url::Url;

pub use genet_proxies::{FixedProxies, SystemSettings, read_proxy};

pub const RUNS_SCRIPTS: bool = cfg!(feature = "proxy-script");

pub fn network_choice(settings: &NetworkSettings) -> NetworkChoice {
    let names = settings.names.on.then(|| names(settings));
    NetworkChoice {
        proxies: proxies(settings, names.clone()),
        names,
        offline: settings.offline,
    }
}

pub fn read_proxy_script(text: &str) -> Option<Url> {
    let text = text.trim();
    if let Ok(url) = Url::from_file_path(text) {
        return Some(url);
    }
    let url = Url::parse(text).ok()?;
    matches!(url.scheme(), "http" | "https" | "file").then_some(url)
}

pub fn read_name_service(text: &str) -> Option<Url> {
    let text = text.trim();
    let text = text.strip_suffix("{?dns}").unwrap_or(text);
    let url = match text.contains("://") {
        true => Url::parse(text).ok()?,
        false => {
            let mut url = Url::parse(&format!("https://{text}")).ok()?;
            if url.path() == "/" {
                url.set_path("/dns-query");
            }
            url
        },
    };
    let is_private = url.scheme() == "https" || (url.scheme() == "http" && is_this_computer(&url));
    is_private.then_some(url)
}

struct Unusable(WireError);

impl ProxyFinder for Unusable {
    fn hops<'a>(&'a self, _url: &'a Url) -> Finding<'a, Result<Vec<Hop>, WireError>> {
        Box::pin(async { Err(self.0.clone()) })
    }
}

impl NameFinder for Unusable {
    fn addresses<'a>(
        &'a self,
        _host: &'a str,
    ) -> Finding<'a, Result<Vec<std::net::IpAddr>, WireError>> {
        Box::pin(async { Err(self.0.clone()) })
    }
}

fn names(settings: &NetworkSettings) -> Arc<dyn NameFinder> {
    let typed = &settings.names.service;
    let found = read_name_service(typed).and_then(|service| {
        PrivateNames::over(service, proxies(settings, None), settings.names.or_system).ok()
    });
    match found {
        Some(names) => Arc::new(names),
        None => Arc::new(Unusable(WireError::NamesSilent(format!("{typed:?}")))),
    }
}

fn proxies(
    settings: &NetworkSettings,
    names: Option<Arc<dyn NameFinder>>,
) -> Option<Arc<dyn ProxyFinder>> {
    match settings.proxy {
        ProxyChoice::None => None,
        ProxyChoice::System => Some(Arc::new(SystemProxies::new(names))),
        ProxyChoice::Fixed => Some(fixed(settings)),
        ProxyChoice::Script => Some(script(settings, names)),
    }
}

fn fixed(settings: &NetworkSettings) -> Arc<dyn ProxyFinder> {
    let typed = &settings.fixed;
    let read = |text: &str| {
        read_proxy(text)
            .ok_or_else(|| WireError::Proxy(format!("{text:?}"), ProxyFault::Unreadable))
    };
    let secure = match typed.for_https.trim() {
        "" => Ok(None),
        text => read(text).map(Some),
    };
    match (read(&typed.address), secure) {
        (Ok(proxy), Ok(secure)) => Arc::new(FixedProxies {
            secure,
            ..FixedProxies::for_all(proxy, Exceptions::read(&typed.except))
        }),
        (Err(why), _) | (_, Err(why)) => Arc::new(Unusable(why)),
    }
}

#[cfg(feature = "proxy-script")]
fn script(settings: &NetworkSettings, names: Option<Arc<dyn NameFinder>>) -> Arc<dyn ProxyFinder> {
    let typed = &settings.script;
    let direct = || Arc::new(FixedProxies::default()) as Arc<dyn ProxyFinder>;
    let otherwise = typed.or_direct.then(direct);
    let found = read_proxy_script(&typed.address)
        .ok_or_else(|| format!("{:?} is not a whole address", typed.address))
        .and_then(|address| ScriptProxies::new(address, names, otherwise.clone()));
    match (found, otherwise) {
        (Ok(script), _) => Arc::new(script),
        (Err(_), Some(direct)) => direct,
        (Err(why), None) => Arc::new(Unusable(WireError::ProxyScript(why))),
    }
}

#[cfg(not(feature = "proxy-script"))]
fn script(_: &NetworkSettings, _: Option<Arc<dyn NameFinder>>) -> Arc<dyn ProxyFinder> {
    let why = "this application was built without a script engine for it".to_owned();
    Arc::new(Unusable(WireError::ProxyScript(why)))
}

#[cfg(test)]
mod tests;
