//! Ortet's file owner, mounted in Graphshell. The source never crosses
//! the application door except for the exact bytes in an approved grant.
use domain_store::live::{self, Command, Decision, Edits, Material};
use genet_source_owner::{ByteGrant, ByteSplice, LocalSourceOwner, Source, SourceFileKey};
use ostiary::declaration::{AppDeclaration, NamePattern};
use std::{ops::Range, path::Path, sync::Arc};
mod window;
pub(super) use window::run;
type Changes = Vec<(u32, u64, u64, Vec<u8>)>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn splices(edits: &Changes) -> impl Iterator<Item = ByteSplice<'_>> {
    edits.iter().map(|(window, start, end, data)| ByteSplice {
        window: *window,
        bytes: *start..*end,
        replacement: data,
    })
}

struct File {
    owner: LocalSourceOwner,
    key: SourceFileKey,
    undo: Vec<Arc<[u8]>>,
    redo: Vec<Arc<[u8]>>,
}
impl File {
    fn open(path: &Path) -> Result<Self, String> {
        let mut owner = LocalSourceOwner::default();
        let key = owner.open(path).map_err(err)?;
        Ok(Self {
            owner,
            key,
            undo: vec![],
            redo: vec![],
        })
    }
    fn view(&self) -> Source<'_> {
        self.owner.working(self.key).expect("open source")
    }
    fn grant(&self, range: Range<usize>) -> Result<ByteGrant, String> {
        self.owner
            .grant_bytes(self.key, std::iter::once(range).collect())
            .map_err(err)
    }
    fn preview(&self, grant: &ByteGrant, edits: &Changes) -> Result<Vec<u8>, String> {
        if edits.is_empty() {
            return Err("There are no byte edits.".into());
        }
        let patch = self.owner.check_bytes(grant, splices(edits)).map_err(err)?;
        let original = self.view();
        let r = &grant.ranges()[0];
        let following = original.bytes.len() - r.end;
        let applied = patch.apply(original).map_err(err)?;
        if !applied.changed() {
            return Err("The selection is unchanged.".into());
        }
        let after = applied.into_bytes();
        Ok(after[r.start..after.len() - following].to_vec())
    }
    fn install(&mut self, grant: &ByteGrant, edits: &Changes) -> Result<(), String> {
        self.preview(grant, edits)?;
        let before = self.view().bytes.into();
        self.owner.apply_bytes(grant, splices(edits)).map_err(err)?;
        self.undo.push(before);
        self.redo.clear();
        Ok(())
    }
    fn history(&mut self, redo: bool) -> Result<(), String> {
        let old = self.view();
        let (revision, before) = (old.revision, Arc::<[u8]>::from(old.bytes));
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let bytes = from.last().ok_or("Nothing to restore.")?.clone();
        self.owner.edit(self.key, revision, bytes).map_err(err)?;
        from.pop();
        to.push(before);
        Ok(())
    }
    fn save(&mut self) -> Result<(), String> {
        let base = self.owner.durable_revision(self.key).ok_or("File closed")?;
        let staged = self
            .owner
            .snapshot(self.key, base)
            .map_err(err)?
            .stage()
            .map_err(err)?;
        self.owner.commit(staged).map_err(err)?;
        Ok(())
    }
}
struct Offer {
    owner: live::Owner,
    grant: ByteGrant,
    request: Option<live::Request>,
    proposal: Option<Changes>,
    approved: bool,
}
impl Offer {
    fn share(grant: ByteGrant, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let owner = live::Owner::share(
            ostiary::app_admission::configured_app_endpoint(),
            "ortet-source",
            AppDeclaration {
                routes: vec![NamePattern::exact("reservoir")],
                ..Default::default()
            },
            "Selected source bytes".into(),
            Material::Bytes(grant.windows().map(<[u8]>::to_vec).collect()),
            wake,
        )?;
        Ok(Self {
            owner,
            grant,
            request: None,
            proposal: None,
            approved: false,
        })
    }
    fn ready(&self, file: &File) -> bool {
        self.approved
            && self
                .proposal
                .as_ref()
                .is_some_and(|edits| file.preview(&self.grant, edits).is_ok())
    }
    fn answer(&mut self, file: &File, allow: bool) -> Result<&'static str, String> {
        let request = self.request.take().ok_or("Request withdrawn")?;
        let status = if !allow {
            Err("Declined. Draft unchanged.")
        } else if !request.is_live() || self.grant.revision() != file.view().revision {
            Err("This offer expired.")
        } else {
            match &request.command {
                Command::Read => Ok("Shared these bytes for this review."),
                Command::Review(Edits::Bytes(edits))
                    if file.preview(&self.grant, edits).is_ok() =>
                {
                    self.proposal = Some(edits.clone());
                    self.approved = true;
                    Ok("Approved. Waiting for the other owners.")
                },
                _ => Err("Not a valid byte proposal."),
            }
        };
        request.reply(match &status {
            Ok(_) => Decision::Yes,
            Err(why) => Decision::Refused((*why).into()),
        });
        status.map_err(str::to_owned)
    }
    fn poll(&mut self, file: &mut File) -> Result<Option<&'static str>, String> {
        let Some(r) = self.owner.poll() else {
            return Ok(None);
        };
        match &r.command {
            Command::Closed(reason) => Err(reason.clone()),
            Command::Read => {
                self.request = Some(r);
                Ok(None)
            },
            Command::Review(Edits::Bytes(edits)) if file.preview(&self.grant, edits).is_ok() => {
                self.request = Some(r);
                Ok(None)
            },
            Command::Check if self.ready(file) => {
                r.reply(Decision::Yes);
                Ok(None)
            },
            Command::Apply if self.ready(file) && r.is_live() => {
                let result = file.install(&self.grant, self.proposal.as_ref().expect("approved"));
                r.reply(if result.is_ok() {
                    Decision::Applied
                } else {
                    Decision::Stale
                });
                result.map(|()| Some("Changed the draft. Save writes the file."))
            },
            _ => {
                r.reply(Decision::Stale);
                Err("Offer changed or proposal outside selected bytes.".into())
            },
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_working_copy_refuses_stale_ranges_and_external_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source");
        std::fs::write(&path, b"a\xffcd").unwrap();
        let mut f = File::open(&path).unwrap();
        let grant = f.grant(1..3).unwrap();
        assert!(f.preview(&grant, &vec![(0, 0, 3, vec![])]).is_err());
        assert!(f.preview(&grant, &vec![(1, 0, 1, vec![])]).is_err());
        let changes = vec![(0, 0, 1, b"bc".to_vec())];
        assert_eq!(f.preview(&grant, &changes).unwrap(), b"bcc");
        f.install(&grant, &changes).unwrap();
        assert_eq!(f.view().bytes, b"abccd");
        assert!(f.install(&grant, &changes).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"a\xffcd");
        f.history(false).unwrap();
        assert_eq!(f.view().bytes, b"a\xffcd");
        assert!(f.install(&grant, &changes).is_err());
        f.history(true).unwrap();
        f.save().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"abccd");
        f.history(false).unwrap();
        std::fs::write(&path, b"external").unwrap();
        assert!(f.save().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"external");
    }
}
