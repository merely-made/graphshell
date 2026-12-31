use std::net::SocketAddr;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    Onion,
    I2p,
    Clearnet,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HttpListenerPolicyV1 {
    pub version: u8,
    pub listen: SocketAddr,
    #[serde(default)]
    pub public: bool,
    #[serde(default = "default_connections")]
    pub connections: usize,
}

const fn default_connections() -> usize {
    128
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PolicyError {
    #[error("unsupported web listener version")]
    Version,
    #[error("{0} is reachable from other machines; set `public` to allow that")]
    NotPublic(SocketAddr),
    #[error("a web listener needs between 1 and 4096 connections")]
    Connections,
}

impl HttpListenerPolicyV1 {
    #[must_use]
    pub fn loopback(port: u16) -> Self {
        Self {
            version: 1,
            listen: ([127, 0, 0, 1], port).into(),
            public: false,
            connections: default_connections(),
        }
    }

    pub fn check(&self) -> Result<(), PolicyError> {
        if self.version != 1 {
            return Err(PolicyError::Version);
        }
        if !self.public && !self.listen.ip().is_loopback() {
            return Err(PolicyError::NotPublic(self.listen));
        }
        if !(1..=4096).contains(&self.connections) {
            return Err(PolicyError::Connections);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Observer {
    ThisGateway,
    ReadersNetwork,
    TorEntryRelay,
    TorRelays,
    I2pFirstHop,
    I2pRouters,
    Publisher,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Sight {
    pub who: Observer,
    pub sees: &'static str,
}

const ONION: &[Sight] = &[
    Sight {
        who: Observer::ThisGateway,
        sees: "which pages are read and when, but not the reader's address",
    },
    Sight {
        who: Observer::ReadersNetwork,
        sees: "that the reader uses Tor, and how much",
    },
    Sight {
        who: Observer::TorEntryRelay,
        sees: "the reader's address, but not which site is read",
    },
    Sight {
        who: Observer::TorRelays,
        sees: "encrypted traffic, and that this onion address is in use",
    },
    Sight {
        who: Observer::Publisher,
        sees: "nothing about the reader",
    },
];

const CLEARNET: &[Sight] = &[
    Sight {
        who: Observer::ThisGateway,
        sees: "the reader's address, which pages are read and when",
    },
    Sight {
        who: Observer::ReadersNetwork,
        sees: "this gateway's address, and the pages too if the connection is not HTTPS",
    },
    Sight {
        who: Observer::Publisher,
        sees: "nothing about the reader",
    },
];

const I2P: &[Sight] = &[
    Sight {
        who: Observer::ThisGateway,
        sees: "which pages are read and when, and the reader's I2P destination, but not their IP address",
    },
    Sight {
        who: Observer::ReadersNetwork,
        sees: "that the reader uses I2P, how much traffic flows, and HTTPS reseeds on first start",
    },
    Sight {
        who: Observer::I2pFirstHop,
        sees: "the reader's IP address, not which destination or page is read",
    },
    Sight {
        who: Observer::I2pRouters,
        sees: "layered tunnel traffic, and that this I2P destination publishes a lease set when online",
    },
    Sight {
        who: Observer::Publisher,
        sees: "nothing about the reader",
    },
];

impl Route {
    #[must_use]
    pub const fn observers(self) -> &'static [Sight] {
        match self {
            Self::Onion => ONION,
            Self::I2p => I2P,
            Self::Clearnet => CLEARNET,
        }
    }
}
