use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use super::read::Fresh;

const VERSION: u32 = 1;

pub(super) struct Shelf {
    folder: PathBuf,
    index: Index,
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    lists: BTreeMap<String, Held>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Held {
    file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last_modified: Option<String>,
    checked: u64,
}

impl Shelf {
    pub(super) fn open(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let mut index = match fs::read(folder.join("index.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .inspect_err(|error| tracing::warn!(%error, "the filter list index starts over"))
                .ok()
                .filter(|index: &Index| index.version == VERSION)
                .unwrap_or_default(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Index::default(),
            Err(error) => return Err(error),
        };
        index.version = VERSION;
        index.lists.retain(|_, held| {
            Path::new(&held.file).components().count() == 1 && folder.join(&held.file).is_file()
        });
        Ok(Self {
            folder: folder.to_owned(),
            index,
        })
    }

    pub(super) fn held(&self, address: &str) -> Option<&Held> {
        self.index.lists.get(address)
    }

    pub(super) fn text(&self, address: &str) -> Option<String> {
        fs::read_to_string(self.folder.join(&self.held(address)?.file)).ok()
    }

    pub(super) fn checked(&self, address: &str) -> Option<SystemTime> {
        let held = self.held(address)?;
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(held.checked))
    }

    pub(super) fn keep(&mut self, address: &str, fresh: &Fresh, now: SystemTime) -> io::Result<()> {
        let file = match self.held(address) {
            Some(held) => held.file.clone(),
            None => self.free_name(),
        };
        self.write(&file, fresh.text.as_bytes())?;
        let held = Held {
            file,
            etag: fresh.etag.clone(),
            last_modified: fresh.last_modified.clone(),
            checked: seconds(now),
        };
        self.index.lists.insert(address.to_owned(), held);
        self.save()
    }

    pub(super) fn note_checked(&mut self, address: &str, now: SystemTime) -> io::Result<()> {
        if let Some(held) = self.index.lists.get_mut(address) {
            held.checked = seconds(now);
        }
        self.save()
    }

    pub(super) fn keep_only(&mut self, wanted: impl Fn(&str) -> bool) {
        let folder = &self.folder;
        self.index.lists.retain(|address, held| {
            let keeps = wanted(address);
            if !keeps {
                let _ = fs::remove_file(folder.join(&held.file));
            }
            keeps
        });
        if let Err(error) = self.save() {
            tracing::warn!(%error, "the filter list index couldn't be saved");
        }
    }

    fn free_name(&self) -> String {
        let taken = |name: &String| self.index.lists.values().any(|held| held.file == *name);
        (1..)
            .map(|number: u32| format!("{number}.txt"))
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    fn save(&self) -> io::Result<()> {
        self.write("index.json", &serde_json::to_vec_pretty(&self.index)?)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let new = self.folder.join(format!("{name}.new"));
        fs::write(&new, bytes)?;
        fs::rename(new, self.folder.join(name))
    }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}
