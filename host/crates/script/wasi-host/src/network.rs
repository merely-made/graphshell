//! What a run may reach. Sockets and HTTP requests are separate grants, and
//! neither one confers the other.
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;
use std::sync::{Arc, Mutex, PoisonError};

use url::{Host, Position, Url};
use wasmtime_wasi::sockets::SocketAddrUse;
use wasmtime_wasi_http::Error as HttpError;

use crate::http::Uri;

/// Network access for one run. The default is none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Network {
    pub tcp: Sockets,
    pub udp: Sockets,
    /// Origins the run may send HTTP requests to.
    pub requests: Vec<Origin>,
}

impl Network {
    /// Each grant in words, for whoever is asked to allow them.
    #[must_use]
    pub fn grants(&self) -> Vec<String> {
        fn said(what: &str, grants: &[impl fmt::Display]) -> Option<String> {
            let grants: Vec<_> = grants.iter().map(ToString::to_string).collect();
            (!grants.is_empty()).then(|| format!("{what} {}", grants.join(", ")))
        }
        let Self { tcp, udp, requests } = self;
        [
            said("TCP calls to", &tcp.remote),
            said("TCP answers on", &tcp.local),
            said("UDP to", &udp.remote),
            said("UDP answers on", &udp.local),
            said("HTTP requests to", requests),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sockets {
    /// Peers the run may call, and the names it may look up to find them.
    pub remote: Vec<Reach>,
    /// Addresses on this machine the run may answer on, whoever calls.
    pub local: Vec<Reach>,
}

/// A host and a port, either of them `*` for any: `example.com:443`, `[::1]:*`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    host: Option<Host>,
    port: Option<u16>,
}

/// A web origin: `https://example.com` or `http://127.0.0.1:8080`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin(url::Origin);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Malformed(String);

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Malformed {}

impl FromStr for Reach {
    type Err = Malformed;

    fn from_str(text: &str) -> Result<Self, Malformed> {
        let malformed = || Malformed(format!("{text:?} is not HOST:PORT, with * for any"));
        let (host, port) = text.rsplit_once(':').ok_or_else(malformed)?;
        let host = match host {
            "*" => None,
            host => Some(Host::parse(host).map_err(|_| malformed())?),
        };
        let port = match port {
            "*" => None,
            port => Some(port.parse().map_err(|_| malformed())?),
        };
        Ok(Self { host, port })
    }
}

impl fmt::Display for Reach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.host {
            Some(host) => write!(f, "{host}:")?,
            None => f.write_str("*:")?,
        }
        match self.port {
            Some(port) => write!(f, "{port}"),
            None => f.write_str("*"),
        }
    }
}

impl FromStr for Origin {
    type Err = Malformed;

    fn from_str(text: &str) -> Result<Self, Malformed> {
        Url::parse(text)
            .ok()
            .filter(|url| {
                matches!(url.scheme(), "http" | "https") && url[Position::BeforePath..] == *"/"
            })
            .filter(|url| url.username().is_empty() && url.password().is_none())
            .map(|url| Self(url.origin()))
            .ok_or_else(|| Malformed(format!("{text:?} is not an http or https origin")))
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.ascii_serialization())
    }
}

/// The canonical spelling of a host name. An address is not one.
pub(crate) fn domain(text: &str) -> Option<String> {
    match Host::parse(text).ok()? {
        Host::Domain(name) => Some(name),
        Host::Ipv4(_) | Host::Ipv6(_) => None,
    }
}

/// The grants of one run, with the addresses its own lookups have found.
#[derive(Clone)]
pub(crate) struct Policy(Arc<Terms>);

struct Terms {
    network: Network,
    found: Mutex<Vec<(String, IpAddr)>>,
}

impl Policy {
    pub fn new(network: Network) -> Self {
        Self(Arc::new(Terms {
            network,
            found: Mutex::default(),
        }))
    }

    pub fn network(&self) -> &Network {
        &self.0.network
    }

    fn covers(&self, grants: &[Reach], address: SocketAddr) -> bool {
        let ip = address.ip().to_canonical();
        grants.iter().any(|reach| {
            reach.port.is_none_or(|port| port == address.port())
                && match &reach.host {
                    None => true,
                    Some(Host::Ipv4(granted)) => ip == IpAddr::V4(*granted),
                    Some(Host::Ipv6(granted)) => ip == IpAddr::V6(*granted).to_canonical(),
                    Some(Host::Domain(name)) => self
                        .0
                        .found
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .contains(&(name.clone(), ip)),
                }
        })
    }

    pub fn allows(&self, address: SocketAddr, what: SocketAddrUse) -> bool {
        let Network { tcp, udp, .. } = self.network();
        // A socket that calls out first takes any free port on this machine.
        let any_free_port = address.ip().is_unspecified() && address.port() == 0;
        let binds = |of: &Sockets| {
            self.covers(&of.local, address) || (any_free_port && !of.remote.is_empty())
        };
        match what {
            SocketAddrUse::TcpBind => binds(tcp),
            SocketAddrUse::TcpListen => self.covers(&tcp.local, address),
            SocketAddrUse::TcpAccept => !tcp.local.is_empty(),
            SocketAddrUse::TcpConnect => self.covers(&tcp.remote, address),
            SocketAddrUse::UdpBind => binds(udp),
            SocketAddrUse::UdpSend => self.covers(&udp.remote, address),
            SocketAddrUse::UdpReceive => !udp.local.is_empty() || self.covers(&udp.remote, address),
        }
    }

    /// Whether a grant names this [`domain`].
    pub fn may_look_up(&self, name: &str) -> bool {
        let Network { tcp, udp, .. } = self.network();
        let mut remote = tcp.remote.iter().chain(&udp.remote);
        remote.any(|reach| match &reach.host {
            None => true,
            Some(Host::Domain(granted)) => granted == name,
            Some(Host::Ipv4(_) | Host::Ipv6(_)) => false,
        })
    }

    pub fn found(&self, name: &str, addresses: impl IntoIterator<Item = IpAddr>) {
        let mut found = self.0.found.lock().unwrap_or_else(PoisonError::into_inner);
        for address in addresses {
            let pair = (name.to_owned(), address.to_canonical());
            if !found.contains(&pair) {
                found.push(pair);
            }
        }
    }

    /// The address to send a request to, as the parser that judged it wrote it.
    pub fn admit(&self, uri: &Uri) -> Result<Uri, HttpError> {
        let malformed = || HttpError::HttpRequestUriInvalid;
        let (Some(scheme), Some(authority)) = (uri.scheme(), uri.authority()) else {
            return Err(malformed());
        };
        let url = Url::parse(&format!("{scheme}://{authority}/")).map_err(|_| malformed())?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(malformed());
        }
        let origin = Origin(url.origin());
        if !self.network().requests.contains(&origin) {
            return Err(HttpError::HttpRequestDenied);
        }
        let mut parts = uri.clone().into_parts();
        let authority = &url[Position::BeforeHost..Position::AfterPort];
        parts.authority = Some(authority.parse().map_err(|_| malformed())?);
        Uri::from_parts(parts).map_err(|_| malformed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(tcp_remote: &[&str], tcp_local: &[&str], requests: &[&str]) -> Policy {
        let reach = |of: &[&str]| of.iter().map(|text| text.parse().unwrap()).collect();
        Policy::new(Network {
            tcp: Sockets {
                remote: reach(tcp_remote),
                local: reach(tcp_local),
            },
            udp: Sockets::default(),
            requests: requests.iter().map(|text| text.parse().unwrap()).collect(),
        })
    }

    fn at(address: &str) -> SocketAddr {
        address.parse().unwrap()
    }

    #[test]
    fn a_grant_reads_and_writes_the_same_way() {
        for text in ["example.com:443", "127.0.0.1:*", "[::1]:80", "*:*"] {
            assert_eq!(text.parse::<Reach>().unwrap().to_string(), text);
        }
        assert_eq!(
            "EXAMPLE.com:1".parse::<Reach>().unwrap().to_string(),
            "example.com:1"
        );
        for text in [
            "example.com",
            ":80",
            "a b:80",
            "example.com:99999",
            "http://x:80",
        ] {
            assert!(text.parse::<Reach>().is_err(), "{text}");
        }
        for text in [
            "https://example.com",
            "http://127.0.0.1:8080",
            "http://[::1]",
        ] {
            assert_eq!(text.parse::<Origin>().unwrap().to_string(), text);
        }
        for text in [
            "example.com",
            "ftp://x",
            "http://x/path",
            "http://u@x",
            "http://x?q",
        ] {
            assert!(text.parse::<Origin>().is_err(), "{text}");
        }
    }

    #[test]
    fn grants_are_said_in_words() {
        assert!(Network::default().grants().is_empty());
        let web = policy(&["a.example:443", "*:53"], &[], &["https://b.example"]);
        assert_eq!(
            web.network().grants(),
            [
                "TCP calls to a.example:443, *:53",
                "HTTP requests to https://b.example",
            ]
        );
    }

    #[test]
    fn nothing_is_reachable_without_a_grant() {
        let none = policy(&[], &[], &[]);
        for what in [
            SocketAddrUse::TcpBind,
            SocketAddrUse::TcpListen,
            SocketAddrUse::TcpAccept,
            SocketAddrUse::TcpConnect,
            SocketAddrUse::UdpBind,
            SocketAddrUse::UdpSend,
            SocketAddrUse::UdpReceive,
        ] {
            assert!(!none.allows(at("0.0.0.0:0"), what), "{what:?}");
            assert!(!none.allows(at("127.0.0.1:80"), what), "{what:?}");
        }
        assert!(!none.may_look_up("example.com"));
        let to = Uri::from_static("http://example.com/");
        assert!(matches!(none.admit(&to), Err(HttpError::HttpRequestDenied)));
    }

    #[test]
    fn calling_out_does_not_permit_answering() {
        let calls = policy(&["127.0.0.1:80"], &[], &[]);
        assert!(calls.allows(at("127.0.0.1:80"), SocketAddrUse::TcpConnect));
        assert!(!calls.allows(at("127.0.0.1:81"), SocketAddrUse::TcpConnect));
        assert!(!calls.allows(at("127.0.0.2:80"), SocketAddrUse::TcpConnect));
        assert!(calls.allows(at("0.0.0.0:0"), SocketAddrUse::TcpBind));
        assert!(!calls.allows(at("127.0.0.1:80"), SocketAddrUse::TcpBind));
        assert!(!calls.allows(at("0.0.0.0:0"), SocketAddrUse::TcpListen));
        assert!(!calls.allows(at("127.0.0.1:9"), SocketAddrUse::TcpAccept));
        assert!(!calls.allows(at("127.0.0.1:80"), SocketAddrUse::UdpSend));
    }

    #[test]
    fn a_name_reaches_only_what_its_own_lookup_found() {
        let named = policy(&["example.com:443"], &[], &[]);
        assert_eq!(domain("Example.COM").as_deref(), Some("example.com"));
        assert_eq!(domain("192.0.2.7"), None);
        assert!(named.may_look_up("example.com"));
        assert!(!named.may_look_up("other.com"));
        let address = at("192.0.2.7:443");
        assert!(!named.allows(address, SocketAddrUse::TcpConnect));
        named.found("example.com", [address.ip()]);
        assert!(named.allows(address, SocketAddrUse::TcpConnect));
        assert!(named.allows(at("[::ffff:192.0.2.7]:443"), SocketAddrUse::TcpConnect));
        assert!(!named.allows(at("192.0.2.7:80"), SocketAddrUse::TcpConnect));
    }

    #[test]
    fn a_request_grant_is_one_origin_and_opens_no_socket() {
        let web = policy(&[], &[], &["http://127.0.0.1:8080", "https://example.com"]);
        let admit = |to: &str| web.admit(&to.parse().unwrap()).map(|uri| uri.to_string());
        assert_eq!(
            admit("http://127.0.0.1:8080/a?b").unwrap(),
            "http://127.0.0.1:8080/a?b"
        );
        assert_eq!(
            admit("http://127.1:8080/").unwrap(),
            "http://127.0.0.1:8080/"
        );
        assert_eq!(
            admit("https://EXAMPLE.com:443/x").unwrap(),
            "https://example.com/x"
        );
        for to in [
            "http://127.0.0.1/",
            "http://example.com/",
            "https://sub.example.com/",
        ] {
            assert!(
                matches!(admit(to), Err(HttpError::HttpRequestDenied)),
                "{to}"
            );
        }
        assert!(matches!(
            admit("https://user@example.com/"),
            Err(HttpError::HttpRequestUriInvalid)
        ));
        assert!(!web.allows(at("127.0.0.1:8080"), SocketAddrUse::TcpConnect));
        assert!(!web.may_look_up("example.com"));
    }
}
