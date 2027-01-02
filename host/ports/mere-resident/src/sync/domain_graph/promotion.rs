//! A file address participates in some owners' immutable revision hashes.
//! Carry a second, mesh-readable locator with the signed edit instead of
//! overwriting that address. Only accepted revisions can install locators.
use super::{references::originals, *};
use catchment::{MereBlobRef, MereId};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Binding {
    pub local: MereBlobRef,
    pub mesh: MereBlobRef,
}

#[derive(Clone, Default)]
pub(crate) struct Bindings(Arc<BTreeMap<[u8; 32], Binding>>);

impl Binding {
    pub(crate) fn verify(&self, mere: MereId, device: [u8; 32]) -> Result<(), String> {
        if self.local.mere != mere
            || self.mesh.mere != mere
            || self.local.origin_device != [0; 32]
            || device == [0; 32]
            || self.mesh.origin_device != device
            || self.local.content != self.mesh.content
            || self.local.bytes != self.mesh.bytes
            || self.mesh.sealed_bytes == 0
        {
            return Err("The transferred body does not match its source and writer.".into());
        }
        Ok(())
    }
}

impl Bindings {
    pub(crate) fn files(&self) -> impl Iterator<Item = &MereBlobRef> {
        self.0.values().map(|b| &b.mesh)
    }

    pub(crate) fn put(&mut self, binding: Binding) -> Result<(), String> {
        if let Some(old) = self.0.get(&binding.local.transport) {
            if old != &binding {
                return Err("Conflicting transfers for the same device body.".into());
            }
        } else {
            Arc::make_mut(&mut self.0).insert(binding.local.transport, binding);
        }
        Ok(())
    }

    pub(crate) fn resolve<'a>(
        &'a self,
        reference: &'a MereBlobRef,
    ) -> Result<&'a MereBlobRef, String> {
        if reference.origin_device != [0; 32] {
            return Ok(reference);
        }
        self.0
            .get(&reference.transport)
            .filter(|b| &b.local == reference)
            .map(|b| &b.mesh)
            .ok_or_else(|| "The owner has not transferred this device body.".into())
    }

    pub(super) fn for_edit(
        &self,
        protection: &DomainProtection,
        graph: &Graph,
        known: &Self,
    ) -> Result<Vec<Binding>, String> {
        let record = &protection.record;
        let mut added = vec![];
        for local in originals(record.domain.as_str(), record.id, graph)?.into_values() {
            if known.resolve(&local).is_err() {
                let mesh = self.resolve(&local)?.clone();
                added.push(Binding { local, mesh });
            }
        }
        Ok(added)
    }
}

pub(super) struct Transfers {
    pub domain: String,
    pub mere: MereId,
    pub bindings: Arc<Vec<Binding>>,
}

impl Transfers {
    pub(super) fn verify(&self, graph: &Graph) -> Result<(), String> {
        let mut slots = originals(&self.domain, self.mere, graph)?;
        for pair in self.bindings.iter() {
            if slots.remove(&pair.local.transport).as_ref() != Some(&pair.local) {
                return Err("A transfer must identify a body in this revision.".into());
            }
        }
        Ok(())
    }
}

impl<B: Backend + Clone + Send + Sync + 'static> GraphReplica<B> {
    pub(crate) fn transferred(&self) -> Bindings {
        self.folded().history.transferred.clone()
    }

    pub(super) fn extend(
        &self,
        view: &mut DomainView,
        history: &mut History,
        read: &BTreeMap<RevisionId, DomainOperation>,
    ) -> Result<(), String> {
        let entries = history.entries();
        let mut staged = BTreeMap::new();
        view.extend(&self.grammar, entries, |i| {
            let id = &entries[i].operation;
            let op = read.get(id).ok_or("an earlier operation is needed")?;
            let timed = self.opened(op)?;
            let record = &self.protection.record;
            let mut transfers = None;
            if let Some(pairs) = timed.media_v1
                && !pairs.is_empty()
            {
                for pair in &pairs {
                    pair.verify(record.id, op.header.extensions.device)?;
                }
                let bindings = Arc::new(pairs);
                staged.insert(*id, bindings.clone());
                transfers = Some(Transfers {
                    domain: record.domain.as_str().to_owned(),
                    mere: record.id,
                    bindings,
                });
            }
            Ok(LineEdit {
                line: timed.record.line,
                bases: timed.record.bases,
                event: TimedEvent {
                    at_ms: timed.at_ms,
                    judged: self.verdicts.holds(id),
                    event: timed.record.event,
                    transfers,
                },
            })
        })
        .map_err(|e| e.to_string())?;
        for (id, pairs) in staged {
            if view.accepted.contains_key(&id) {
                for pair in Arc::unwrap_or_clone(pairs) {
                    history.transferred.put(pair)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Earlier {
        at_ms: u64,
        record: GraphRecord,
    }

    #[test]
    fn old_reader_refuses_a_transferred_line_at_mint_but_plain_records_are_identical() {
        let line = SessionId::new();
        let mint = || GraphRecord {
            line,
            bases: vec![],
            event: GraphLineEvent::Mint,
        };
        let before = encode_cbor(&Earlier {
            at_ms: 10,
            record: mint(),
        })
        .unwrap();
        let encode = |media_v1| {
            encode_cbor(&TimedRecord {
                at_ms: 10,
                record: mint(),
                media_v1,
            })
            .unwrap()
        };
        assert_eq!(before, encode(None));
        assert!(
            decode_cbor_strict::<TimedRecord, _>(&before[..])
                .unwrap()
                .media_v1
                .is_none()
        );
        let carried = encode(Some(vec![]));
        assert!(decode_cbor_strict::<Earlier, _>(&carried[..]).is_err());
        assert!(decode_cbor_strict::<GraphRecord, _>(&carried[..]).is_err());
        assert!(
            decode_cbor_strict::<TimedRecord, _>(&carried[..])
                .unwrap()
                .media_v1
                .is_some()
        );
    }

    #[test]
    fn a_transfer_cannot_swap_a_body_or_reassign_the_original() {
        let mere = MereId(uuid::Uuid::new_v4());
        let local = MereBlobRef {
            mere,
            origin_device: [0; 32],
            content: [11; 32],
            bytes: 16,
            transport: [9; 32],
            sealed_bytes: 30,
        };
        let mesh = MereBlobRef {
            origin_device: [1; 32],
            transport: [4; 32],
            ..local.clone()
        };
        let mut pair = Binding {
            local: local.clone(),
            mesh: mesh.clone(),
        };
        let check = |pair: &Binding| pair.verify(mere, [1; 32]);
        check(&pair).unwrap();
        assert!(pair.verify(mere, [2; 32]).is_err());
        let transfer = Transfers {
            mere,
            domain: "music".into(),
            bindings: Arc::new(vec![pair.clone()]),
        };
        assert!(transfer.verify(&Graph::new()).is_err());
        let mut all = Bindings::default();
        assert!(all.resolve(&local).is_err());
        all.put(pair.clone()).unwrap();
        assert_eq!(all.resolve(&local).unwrap(), &mesh);
        pair.mesh.transport = [3; 32];
        assert!(all.put(pair.clone()).is_err());
        pair.mesh.bytes += 1;
        assert!(check(&pair).is_err());
        pair.mesh.bytes -= 1;
        pair.mesh.content[0] ^= 1;
        assert!(check(&pair).is_err());
        pair.mesh = mesh;
        pair.mesh.mere = MereId(uuid::Uuid::new_v4());
        assert!(check(&pair).is_err());
        pair.local.bytes += 1;
        assert!(all.resolve(&pair.local).is_err());
    }
}
