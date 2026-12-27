//! Authority and storage live here. The browser and native participants
//! use the same command, scoped inventory and preview implementations.
use super::{Data, MAX_TEXT};
use chirograph::ContentHash;
#[cfg(test)]
use chirograph::document::{Reading, Target};
use graphshell_client::remote::parts as wire_parts;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
pub use wire_parts::{
    Action, Anchor, Approval, Association, Attention, Command, Download, INTENT, Item, Key, Member,
    Mode, Permissions, Person, Point, Publication, Relation, SCHEMA, Selection, Terms, View,
    digest, packets,
};
mod state;
mod transfer;
pub(super) use state::{Active, Collection};
pub(super) use transfer::Upload;

impl Data {
    pub fn parts(&self) -> Result<&View, String> {
        self.parts
            .as_ref()
            .filter(|v| v.version == 1)
            .ok_or_else(|| "peer does not support document parts".into())
    }
    fn room(&self) -> Result<wire_parts::Room, String> {
        Ok(wire_parts::Room {
            graph: *self.graph.as_uuid(),
            epoch: self.epoch,
            revision: self.revision,
            parts: self.parts()?.clone(),
        })
    }
    pub fn part_command(&self, action: Action) -> Result<Command, String> {
        self.room()?.part_command(action)
    }
    pub fn preview(
        &self,
        selection: Selection,
        terms: Terms,
        audience: BTreeSet<Person>,
        replaces: Option<Key>,
    ) -> Result<Preview, String> {
        self.room()?
            .preview(selection, terms, audience, replaces)
            .map(Preview)
    }
}

#[derive(Clone, Debug)]
pub struct Preview(wire_parts::Preview);
impl Preview {
    pub fn publication(&self) -> &Publication {
        self.0.publication()
    }
    pub fn confirm(self, current: &Data) -> Result<Command, String> {
        self.0.confirm(&current.room()?)
    }
}

#[cfg(test)]
pub(in crate::coop) mod remote_tests;
#[cfg(test)]
mod tests;
