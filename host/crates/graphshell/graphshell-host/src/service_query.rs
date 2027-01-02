//! Local permissions. Never put these in a query document, export or invitation.
use mere::acquire::remote::{Grant, Method, Request};
use mere::dataset::IndexedRead;
use mere::query::{self, FederatedOptions, FederatedStep};
use oxrdf::{NamedNode, Variable};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Permissions(BTreeMap<String, BTreeSet<String>>);

fn grant(address: &str) -> Result<Grant, String> {
    let url = url::Url::parse(address).map_err(|e| e.to_string())?;
    if url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("Use an HTTP(S) endpoint without credentials or a fragment".into());
    }
    Grant::new(NamedNode::new(address.to_owned()).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

impl Permissions {
    pub fn from_flags(servers: Vec<String>, bindings: Vec<String>) -> Result<Self, String> {
        let mut permissions = Self::default();
        for address in servers {
            permissions.allow(&address)?;
        }
        for binding in bindings {
            let (variable, address) = binding.split_once('=').ok_or("expected VARIABLE=URL")?;
            permissions.share(address, variable)?;
        }
        Ok(permissions)
    }

    pub fn allow(&mut self, address: &str) -> Result<(), String> {
        grant(address)?;
        self.0.entry(address.to_owned()).or_default();
        Ok(())
    }

    pub fn share(&mut self, address: &str, name: &str) -> Result<(), String> {
        let name = name.strip_prefix('?').unwrap_or(name);
        Variable::new(name.to_owned()).map_err(|e| e.to_string())?;
        self.0
            .get_mut(address)
            .ok_or("sharing values requires an endpoint grant")?
            .insert(name.to_owned());
        Ok(())
    }

    pub fn revoke(&mut self, address: &str, variable: Option<&str>) {
        if let Some(name) = variable {
            if let Some(values) = self.0.get_mut(address) {
                values.remove(name);
            }
        } else {
            self.0.remove(address);
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = (&String, &BTreeSet<String>)> {
        self.0.iter()
    }

    pub fn start(
        &self,
        data: IndexedRead,
        text: &str,
        timeout: Duration,
    ) -> Result<FederatedStep, String> {
        let mut options = FederatedOptions::default();
        options.query.limits.time = Some(timeout);
        for (server, values) in self.entries() {
            let names = values
                .iter()
                .map(|v| Variable::new(v.clone()))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            options.grants.push(grant(server)?.with_values(names));
        }
        query::sparql_federated_on(data, text, options).map_err(|e| e.to_string())
    }

    /// Only the engine produces these form requests. A grant is not a general HTTP capability.
    pub fn check(&self, request: &Request) -> Result<(), String> {
        let address = request.endpoint.as_str();
        let endpoint = url::Url::parse(address).map_err(|error| error.to_string())?;
        if !self.0.contains_key(address)
            || request.method != Method::Post
            || url::Url::parse(&request.url).ok().as_ref() != Some(&endpoint)
        {
            return Err("request does not match a granted SERVICE endpoint".into());
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn execute(
        &self,
        data: IndexedRead,
        text: &str,
        timeout: Duration,
    ) -> Result<query::Federated, String> {
        use mere::acquire::remote::Response;
        use std::io::Read;
        let started = std::time::Instant::now();
        let mut next = self.start(data, text, timeout)?;
        loop {
            let pending = match next {
                FederatedStep::Ready(result) => return Ok(result),
                FederatedStep::Needs(pending) => pending,
            };
            let mut left = pending.bytes_left().unwrap_or(usize::MAX);
            let mut answers = Vec::new();
            for request in pending.requests() {
                self.check(request)?;
                if left == 0 {
                    return Err("SERVICE response budget exhausted".into());
                }
                let remaining = timeout
                    .checked_sub(started.elapsed())
                    .filter(|d| !d.is_zero())
                    .ok_or("SERVICE deadline reached")?;
                let agent: ureq::Agent = ureq::Agent::config_builder()
                    .max_redirects(0)
                    .http_status_as_error(false)
                    .proxy(None)
                    .timeout_global(Some(remaining))
                    .build()
                    .into();
                let mut send = agent.post(&request.url);
                if let Some(content) = request.content_type {
                    send = send.header("Content-Type", content);
                }
                if let Some(accept) = &request.accept {
                    send = send.header("Accept", accept);
                }
                let response = send
                    .send(request.body.as_slice())
                    .map_err(|e| e.to_string())
                    .and_then(|mut received| {
                        let status = received.status().as_u16();
                        let content_type = received
                            .headers()
                            .get("Content-Type")
                            .and_then(|h| h.to_str().ok())
                            .map(str::to_owned);
                        let mut body = Vec::new();
                        received
                            .body_mut()
                            .as_reader()
                            .take(left.saturating_add(1) as u64)
                            .read_to_end(&mut body)
                            .map_err(|e| e.to_string())?;
                        left = left.saturating_sub(body.len());
                        Ok(Response {
                            status,
                            content_type,
                            body,
                            location: None,
                        })
                    });
                answers.push(response);
            }
            next = pending.resume(answers).map_err(|e| e.to_string())?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_endpoint_is_granted_and_revocation_clears_shared_values() {
        let server = "https://data.example/query";
        let mut permissions = Permissions::default();
        assert!(permissions.share(server, "value").is_err());
        for address in [
            "file:///tmp/test",
            "https://data.example/#query",
            "https://user:pass@data.example/",
        ] {
            assert!(permissions.allow(address).is_err());
        }
        permissions.allow(server).unwrap();
        assert!(permissions.share(server, "?not a variable").is_err());
        assert!(permissions.entries().next().unwrap().1.is_empty());
        permissions.share(server, "?value").unwrap();
        let data = mere::dataset::IndexedDataset::from_quads(std::iter::empty());
        let query = "SELECT ?value { SERVICE <https://data.example/query> { ?value ?p ?o } }";
        let step = permissions
            .start(
                IndexedRead::asserted(data, mere::dataset::View::Live),
                query,
                Duration::from_secs(5),
            )
            .unwrap();
        let FederatedStep::Needs(pending) = step else {
            panic!("expected a prepared request")
        };
        let request = pending.requests().next().unwrap();
        permissions.check(request).unwrap();
        let mut redirected = request.clone();
        redirected.url.push_str("/elsewhere");
        assert!(permissions.check(&redirected).is_err());
        permissions.revoke(server, Some("value"));
        assert!(permissions.entries().next().unwrap().1.is_empty());
        permissions.check(request).unwrap();
        permissions.share(server, "value").unwrap();
        permissions.revoke(server, None);
        assert!(permissions.check(request).is_err());
        permissions.allow(server).unwrap();
        assert!(permissions.entries().next().unwrap().1.is_empty());
    }
}
