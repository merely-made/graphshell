use serde::Serialize;

use super::super::*;
use super::to::{persisted_node, persisted_shown_resource};

const STEP_BYTES: usize = 64 << 10;

struct Pieces<'a, R> {
    bytes: Vec<u8>,
    rested: usize,
    rest: &'a R,
}

impl<R: AsyncFn()> Pieces<'_, R> {
    fn name(&mut self, name: &str) {
        let before = if self.bytes.is_empty() { "{\"" } else { ",\"" };
        self.bytes.extend_from_slice(before.as_bytes());
        self.bytes.extend_from_slice(name.as_bytes());
        self.bytes.extend_from_slice(b"\":");
    }

    fn field(&mut self, name: &str, value: &impl Serialize) -> serde_json::Result<()> {
        self.name(name);
        serde_json::to_writer(&mut self.bytes, value)
    }

    async fn list(
        &mut self,
        name: &str,
        items: impl Iterator<Item = impl Serialize>,
    ) -> serde_json::Result<()> {
        self.name(name);
        self.bytes.push(b'[');
        for (at, item) in items.enumerate() {
            if at > 0 {
                self.bytes.push(b',');
            }
            serde_json::to_writer(&mut self.bytes, &item)?;
            self.rest_if_due().await;
        }
        self.bytes.push(b']');
        Ok(())
    }

    async fn rest_if_due(&mut self) {
        if self.bytes.len() - self.rested >= STEP_BYTES {
            self.rested = self.bytes.len();
            (self.rest)().await;
        }
    }
}

impl Graph {
    pub async fn snapshot_json_at(
        &self,
        timestamp_secs: u64,
        rest: &impl AsyncFn(),
    ) -> serde_json::Result<Vec<u8>> {
        let frame = self.snapshot_frame(timestamp_secs);
        let mut json = Pieces {
            bytes: Vec::new(),
            rested: 0,
            rest,
        };
        let nodes = self.nodes().map(|(_, node)| persisted_node(node));
        json.list("nodes", nodes).await?;
        json.name("edges");
        json.bytes.push(b'[');
        for (at, edge) in self.edges_as_json(rest).await?.iter().enumerate() {
            if at > 0 {
                json.bytes.push(b',');
            }
            json.bytes.extend_from_slice(edge);
        }
        json.bytes.push(b']');
        json.field("import_records", &frame.import_records)?;
        json.field("timestamp_secs", &frame.timestamp_secs)?;
        json.field("fields", &frame.fields)?;
        json.field("couplings", &frame.couplings)?;
        json.field("navigation", &frame.navigation)?;
        json.rest_if_due().await;
        let records = self
            .resources
            .resource_nodes()
            .filter_map(|resource| self.resources.resource_record(resource.id()));
        json.list("resources", records).await?;
        let edges = self
            .resource_pairs()
            .into_iter()
            .flat_map(|(from, to)| self.persisted_resource_edges_between(from, to));
        json.list("resource_edges", edges).await?;
        let shown = self.shown_resources.iter().map(persisted_shown_resource);
        json.list("shown_resources", shown).await?;
        json.field("assertion_schema", &frame.assertion_schema)?;
        json.bytes.push(b'}');
        Ok(json.bytes)
    }

    async fn edges_as_json(&self, rest: &impl AsyncFn()) -> serde_json::Result<Vec<Vec<u8>>> {
        let mut encoded = Vec::new();
        let mut since = 0;
        for edge in self.persisted_edges() {
            let bytes = serde_json::to_vec(&edge)?;
            since += bytes.len();
            encoded.push(bytes);
            if since >= STEP_BYTES {
                since = 0;
                rest().await;
            }
        }
        encoded.sort_unstable();
        rest().await;
        Ok(encoded)
    }
}
