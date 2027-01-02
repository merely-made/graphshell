//! Device-local addresses for the picker. A choice names a home but never
//! authorizes a read, changes a declaration or creates a partition.
use super::client::Client;
use catchment::HomeId;
use personae::PersonaId;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// A stable item or workspace identity supplied by its owner, not its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opening<'a> {
    Existing(&'a str),
    New,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Location {
    pub persona: PersonaId,
    pub home: HomeId,
}

pub fn book(app: &str, persona: PersonaId) -> Book {
    let root = std::env::var_os("MERE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(crate::settings::default_app_dir);
    Book::new(&root, app, persona)
}

pub fn workspace(
    app: &str,
    persona: PersonaId,
    key: &str,
    selected: Option<Location>,
) -> Result<Location, String> {
    let book = book(app, persona);
    let chosen = match selected {
        Some(location) => Some(location),
        None => book.saved(Opening::Existing(key))?,
    };
    book.resolve(Opening::New, chosen)
}

impl Location {
    pub fn route(self, domain: &str) -> Result<ostiary::app_admission::AppRouteId, String> {
        crate::domain_client::DomainClient::route_in(domain, self.persona, self.home)
    }

    pub fn personal(persona: PersonaId) -> Self {
        Self {
            persona,
            home: HomeId::personal(persona),
        }
    }

    pub fn is_personal(self) -> bool {
        Self::personal(self.persona) == self
    }

    /// For an already persona-scoped base keep legacy caches where they were. Additional homes never
    /// reuse the default's local bodies, lookups or pending operations.
    pub fn local_path(self, legacy: impl AsRef<Path>) -> PathBuf {
        if self.is_personal() {
            legacy.as_ref().into()
        } else {
            legacy.as_ref().join("meres").join(self.home.0.to_string())
        }
    }
}

#[derive(Clone, Debug)]
pub struct Choices {
    pub persona: PersonaId,
    pub homes: Vec<(HomeId, String)>,
}

impl Choices {
    pub fn confirm(&self, location: Location) -> Result<Location, String> {
        if self.persona != location.persona
            || !self.homes.iter().any(|(id, _)| *id == location.home)
        {
            return Err("This Mere is unavailable. Choose an accessible Mere or reopen the original persona.".into());
        }
        Ok(location)
    }
}

impl Client {
    /// Read the same admitted connection used for the home offers. Do not
    /// infer a persona from a name or from whichever home is listed first.
    pub async fn locations(&mut self) -> Result<Choices, String> {
        let cards = self.0.read_cards().await.map_err(err)?;
        let mut ids = cards
            .iter()
            .filter(|c| c.card.title == "Reservoir")
            .flat_map(|c| &c.card.values)
            .filter(|v| v.label == "Persona");
        let persona = ids
            .next()
            .ok_or("Resident persona not disclosed")?
            .value
            .parse()
            .map_err(err)?;
        if ids.next().is_some() {
            return Err("Ambiguous resident persona".into());
        }
        Ok(Choices {
            persona: PersonaId(persona),
            homes: self.choices().await?,
        })
    }
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[derive(Clone, Debug)]
pub struct Book {
    directory: PathBuf,
    persona: PersonaId,
}

impl Book {
    /// Root is local to this device. Hash app and item keys so paths and
    /// titles never become filenames. Only opaque home IDs are saved.
    pub fn new(root: &Path, application: &str, persona: PersonaId) -> Self {
        let app = Uuid::new_v5(persona.as_uuid(), application.as_bytes());
        Self {
            directory: root.join("mere-choices-v1").join(app.to_string()),
            persona,
        }
    }

    fn key(&self, opening: Opening<'_>) -> Result<PathBuf, String> {
        let name = match opening {
            Opening::New => "default".into(),
            Opening::Existing("") => return Err("Missing item identity".into()),
            Opening::Existing(item) => {
                Uuid::new_v5(self.persona.as_uuid(), item.as_bytes()).to_string()
            },
        };
        Ok(self.directory.join(name))
    }

    pub fn saved(&self, opening: Opening<'_>) -> Result<Option<Location>, String> {
        let value = match std::fs::read_to_string(self.key(opening)?) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            other => other.map_err(err)?,
        };
        let id = Uuid::parse_str(&value).map_err(|_| "Unreadable saved Mere choice")?;
        if id.is_nil() {
            return Err("Invalid saved Mere choice".into());
        }
        Ok(Some(Location {
            persona: self.persona,
            home: HomeId(id),
        }))
    }

    /// An existing unmarked item predates selection. It stays personal.
    /// A changed default only affects new items.
    pub fn resolve(
        &self,
        opening: Opening<'_>,
        selected: Option<Location>,
    ) -> Result<Location, String> {
        let location = match selected {
            Some(given) => given,
            None => self
                .saved(opening)?
                .unwrap_or_else(|| Location::personal(self.persona)),
        };
        if location.persona != self.persona || location.home.0.is_nil() {
            return Err("Invalid location for this persona".into());
        }
        Ok(location)
    }

    /// Save an explicitly chosen default or an item after the owner
    /// confirms the open. Never silently substitute another location.
    pub fn remember(&self, opening: Opening<'_>, location: Location) -> Result<(), String> {
        use std::io::Write;
        let key = self.key(opening.clone())?;
        self.resolve(opening, Some(location))?;
        std::fs::create_dir_all(&self.directory).map_err(err)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.directory).map_err(err)?;
        write!(file, "{}", location.home.0).map_err(err)?;
        file.as_file().sync_all().map_err(err)?;
        file.persist(key).map_err(err)?;
        Ok(())
    }
}

/// Device-local pointer only. Never attach, ensure, or infer authority
/// from a pointer; an offline cache remains subject to its own checks.
pub fn offline(file: &Path) -> Result<Option<Location>, String> {
    let text = match std::fs::read_to_string(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other.map_err(err)?,
    };
    let bad = "Invalid offline Mere address";
    let [schema, persona, home]: [String; 3] = serde_json::from_str(&text).map_err(|_| bad)?;
    let id = |s: &str| Uuid::parse_str(s).ok().filter(|id| !id.is_nil()).ok_or(bad);
    if schema != "mere.local-location/v1" {
        return Err(bad.into());
    }
    Ok(Some(Location {
        persona: PersonaId::from_uuid(id(&persona)?),
        home: HomeId(id(&home)?),
    }))
}

pub fn remember_offline(file: &Path, location: Location) -> Result<(), String> {
    let parent = file
        .parent()
        .ok_or("Expected a device-local settings path")?;
    if location.persona.as_uuid().is_nil() || location.home.0.is_nil() {
        return Err("Invalid location".into());
    }
    std::fs::create_dir_all(parent).map_err(err)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
    serde_json::to_writer(
        &mut tmp,
        &[
            "mere.local-location/v1".to_owned(),
            location.persona.as_uuid().to_string(),
            location.home.0.to_string(),
        ],
    )
    .map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist(file).map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retained_addresses_do_not_follow_default_changes_or_cross_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let p = PersonaId::new();
        let private = Location {
            persona: p,
            home: HomeId(Uuid::new_v4()),
        };
        let item = Opening::Existing("workspace/../../private document");
        let book = Book::new(tmp.path(), "knot", p);
        book.remember(Opening::New, private).unwrap();
        assert_eq!(book.resolve(Opening::New, None), Ok(private));
        assert!(book.resolve(item.clone(), None).unwrap().is_personal());
        book.remember(item.clone(), private).unwrap();
        book.remember(Opening::New, Location::personal(p)).unwrap();
        let again = Book::new(tmp.path(), "knot", p);
        assert_eq!(again.resolve(item.clone(), None), Ok(private));
        assert!(
            Book::new(tmp.path(), "other", p)
                .saved(item.clone())
                .unwrap()
                .is_none()
        );
        let other = Book::new(tmp.path(), "knot", PersonaId::new());
        assert!(other.saved(item.clone()).unwrap().is_none());
        assert!(other.remember(item.clone(), private).is_err());
        let choices = Choices {
            persona: p,
            homes: vec![(HomeId::personal(p), "Notes".into())],
        };
        assert!(choices.confirm(private).is_err());
        std::fs::write(book.key(item.clone()).unwrap(), "unknown").unwrap();
        assert!(book.resolve(item, None).is_err());
    }
}
