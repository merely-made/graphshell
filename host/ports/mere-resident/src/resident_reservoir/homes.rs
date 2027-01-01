//! Recheck the same home on held routes after policy changes. The catalog
//! owns this table. Apps never select a policy by supplying a domain name.
use super::*;
use catchment::{Home, HomeAccess, HomeId, Replication};
use std::collections::BTreeMap;

pub(crate) type Store = ReservoirStore<Protected<RedbBackend>>;
type Entries = BTreeMap<MereId, (MereRecord, Home)>;

#[derive(Clone, Default)]
pub(crate) struct Catalog(Arc<std::sync::RwLock<Entries>>);

impl Catalog {
    pub(super) fn refresh(&self, store: &Store) {
        let mut current = self.0.write().unwrap_or_else(|e| e.into_inner());
        current.clear();
        for home in store.homes() {
            for record in store
                .records_in(home.id)
                .into_iter()
                .flat_map(|r| r.values())
            {
                current.insert(record.id, (record.clone(), home.clone()));
            }
        }
    }

    pub(crate) fn home(&self, record: &MereRecord) -> Result<Home, String> {
        self.0
            .read()
            .map_err(|_| "catalog unavailable")?
            .get(&record.id)
            .filter(|(known, _)| known == record)
            .map(|(_, h)| h.clone())
            .ok_or_else(|| "record does not belong to this reservoir".into())
    }

    pub(crate) fn guard(&self, record: &MereRecord) -> Result<Access, String> {
        self.home(record)?;
        Ok(Access(self.clone(), record.id))
    }
}

#[derive(Clone)]
pub(crate) struct Access(Catalog, MereId);

impl Access {
    pub(crate) fn check(&self, app: &str) -> Result<(), String> {
        if self
            .0
            .0
            .read()
            .map_err(|_| "catalog unavailable")?
            .get(&self.1)
            .is_some_and(|(_, h)| h.access.allows(app))
        {
            Ok(())
        } else {
            Err("home is unavailable for this application".into())
        }
    }
}

impl ResidentReservoir {
    pub(crate) fn catalog(&self) -> Catalog {
        self.shared.catalog.clone()
    }

    pub async fn homes(&self) -> Result<Vec<Home>, String> {
        Ok(self.shared.store().await?.homes().collect())
    }

    /// Trusted owner control, deliberately not an admitted application intent.
    pub async fn create_home(&self, name: String, access: HomeAccess) -> Result<Home, String> {
        let mut store = self.shared.store().await?;
        let home = store.create_home(name, access).await.map_err(err)?;
        self.shared.publish(&store);
        Ok(home)
    }

    /// Compare the owner's preview before changing any permission.
    pub async fn configure_home(
        &self,
        expected: &Home,
        access: HomeAccess,
        replication: Replication,
    ) -> Result<(), String> {
        let mut store = self.shared.store().await?;
        store
            .configure_home(expected, access, replication)
            .await
            .map_err(err)?;
        self.shared.publish(&store);
        Ok(())
    }

    pub async fn ensure_in(
        &self,
        routes: &MereRoutes,
        app: &AppId,
        home: HomeId,
        domain: DomainId,
    ) -> Result<MereRecord, String> {
        if routes.persona() != self.persona() {
            return Err("different persona".into());
        }
        let record = self
            .shared
            .enroll(Some(routes), Some(app), home, domain)
            .await?;
        routes.serve(&record).await?;
        Ok(record)
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Debug)]
pub(super) enum Enrollment {
    Custody(String),
    Refused(String),
}

impl From<String> for Enrollment {
    fn from(value: String) -> Self {
        Self::Refused(value)
    }
}
impl From<&str> for Enrollment {
    fn from(value: &str) -> Self {
        Self::Refused(value.to_owned())
    }
}
impl From<Enrollment> for String {
    fn from(value: Enrollment) -> Self {
        match value {
            Enrollment::Refused(s) | Enrollment::Custody(s) => s,
        }
    }
}

impl Shared {
    pub(super) fn publish(&self, store: &Store) {
        self.catalog.refresh(store);
        self.changed.notify_one();
        self.revision.fetch_add(1, Ordering::SeqCst);
    }

    pub(super) async fn enroll(
        &self,
        routes: Option<&MereRoutes>,
        app: Option<&AppId>,
        home: HomeId,
        domain: DomainId,
    ) -> Result<MereRecord, Enrollment> {
        let mut store = self.store().await.map_err(Enrollment::Custody)?;
        let allowed = store
            .home(home)
            .is_some_and(|h| app.is_none_or(|a| h.access.allows(a.as_str())));
        if !allowed {
            return Err("home is unavailable for this application".into());
        }
        if let Some(existing) = store.records_in(home).and_then(|r| r.get(&domain))
            && app.is_some_and(|a| !store.allows_record(existing.id, a.as_str()))
        {
            return Err("this application is explicitly denied the mere".into());
        }
        let vault = match routes {
            Some(routes) => routes
                .check_enrollment(domain.as_str())
                .map_err(Enrollment::Custody)?,
            None => None,
        };
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or_default();
        let (record, new) = store
            .ensure_in(home, domain, created, vault)
            .await
            .map_err(err)?;
        if new {
            self.publish(&store)
        }
        Ok(record)
    }
}
