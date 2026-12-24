use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use smolweb_gateway::admission::Limits;
use smolweb_gateway::network::Reach;
use smolweb_gateway::read::ReadPolicy;
use smolweb_gateway::service::{Gateway, ServiceConfig};
use smolweb_gateway::trust::BoundedTrust;
use tokio::net::TcpListener;

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    listen: String,
    client_header: Option<String>,
    allow_private_networks: bool,
    connections: usize,
    reads: usize,
    reads_per_site: usize,
    reads_per_client_per_minute: u32,
    max_body_bytes: usize,
    timeout_seconds: u64,
    certificates: usize,
    reticulum: Option<SocketAddr>,
}

impl Default for Settings {
    fn default() -> Self {
        let (limits, read) = (Limits::default(), ReadPolicy::default());
        Self {
            listen: "127.0.0.1:8965".into(),
            client_header: None,
            allow_private_networks: false,
            connections: 256,
            reads: limits.total,
            reads_per_site: limits.per_origin,
            reads_per_client_per_minute: limits.per_client_per_minute,
            max_body_bytes: read.max_body_bytes,
            timeout_seconds: read.timeout.as_secs(),
            certificates: 50_000,
            reticulum: None,
        }
    }
}

fn settings(path: Option<&Path>) -> Result<Settings, String> {
    let Some(path) = path else {
        return Ok(Settings::default());
    };
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let path = std::env::args_os().nth(1);
    let settings = settings(path.as_deref().map(Path::new))?;
    let gateway = Arc::new(Gateway::new(
        ServiceConfig {
            client_header: settings.client_header,
            limits: Limits {
                total: settings.reads,
                per_origin: settings.reads_per_site,
                per_client_per_minute: settings.reads_per_client_per_minute,
                ..Limits::default()
            },
            connections: settings.connections,
            read: ReadPolicy {
                reach: if settings.allow_private_networks {
                    Reach::AnyNetwork
                } else {
                    Reach::PublicInternet
                },
                max_body_bytes: settings.max_body_bytes,
                timeout: std::time::Duration::from_secs(settings.timeout_seconds),
                reticulum: settings.reticulum,
                ..ReadPolicy::default()
            },
        },
        Arc::new(BoundedTrust::new(settings.certificates)),
    ));
    let listener = TcpListener::bind(&settings.listen)
        .await
        .map_err(|error| format!("{}: {error}", settings.listen))?;
    println!("listening on {}", settings.listen);
    gateway
        .serve(listener)
        .await
        .map_err(|error| error.to_string())
}
