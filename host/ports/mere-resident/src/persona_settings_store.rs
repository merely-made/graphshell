use std::path::{Path, PathBuf};
use std::{fs, io};

use muniment::{Backend, JsonSlots, StoreError};
use serde::{Deserialize, Serialize};

use incipit_session::memory_levels::EvictionPolicy;
use sporran::PERSONAS_DIR;
use pandect::PersonaId;

pub const PERSONA_SETTINGS_DIR: &str = "settings";

pub const PERSONA_UI_FILENAME: &str = "ui.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonaSettings {
    #[serde(default)]
    pub menu_actions: Option<Vec<String>>,
    #[serde(default)]
    pub command_usage: std::collections::BTreeMap<String, u32>,
    #[serde(default)]
    pub eviction_policy: EvictionPolicy,
    #[serde(default)]
    pub session_count: u64,
    #[serde(default = "default_browsing_idle_gap_minutes")]
    pub browsing_idle_gap_minutes: u64,
}

pub const DEFAULT_BROWSING_IDLE_GAP_MINUTES: u64 = 30;

fn default_browsing_idle_gap_minutes() -> u64 {
    DEFAULT_BROWSING_IDLE_GAP_MINUTES
}

impl Default for PersonaSettings {
    fn default() -> Self {
        Self {
            menu_actions: None,
            command_usage: Default::default(),
            eviction_policy: Default::default(),
            session_count: 0,
            browsing_idle_gap_minutes: DEFAULT_BROWSING_IDLE_GAP_MINUTES,
        }
    }
}

impl PersonaSettings {
    pub fn browsing_idle_gap_ms(&self) -> u64 {
        self.browsing_idle_gap_minutes.saturating_mul(60_000)
    }
}

pub fn persona_settings_dir(data_root: &Path, persona: PersonaId) -> PathBuf {
    data_root
        .join(PERSONAS_DIR)
        .join(persona.as_uuid().to_string())
        .join(PERSONA_SETTINGS_DIR)
}

pub fn persona_settings_path(data_root: &Path, persona: PersonaId) -> PathBuf {
    persona_settings_dir(data_root, persona).join(PERSONA_UI_FILENAME)
}

fn persona_settings_key(persona: PersonaId) -> String {
    format!(
        "{PERSONAS_DIR}/{}/{PERSONA_SETTINGS_DIR}/{PERSONA_UI_FILENAME}",
        persona.as_uuid()
    )
}

pub async fn record_launch<B: Backend>(
    slots: &JsonSlots<B>,
    persona: PersonaId,
) -> Result<u64, StoreError> {
    Ok(record_launch_settings(slots, persona).await?.session_count)
}

pub async fn record_launch_settings<B: Backend>(
    slots: &JsonSlots<B>,
    persona: PersonaId,
) -> Result<PersonaSettings, StoreError> {
    let key = persona_settings_key(persona);
    let mut settings: PersonaSettings = slots.load(&key).await?.unwrap_or_default();
    settings.session_count = settings.session_count.saturating_add(1);
    let bytes = serde_json::to_vec_pretty(&settings)
        .map_err(|error| StoreError::Codec(error.to_string()))?;
    slots.backend().put(&key, &bytes).await?;
    Ok(settings)
}

pub fn load_persona_settings(
    data_root: &Path,
    persona: PersonaId,
) -> io::Result<Option<PersonaSettings>> {
    let path = persona_settings_path(data_root, persona);
    match fs::read_to_string(&path) {
        Ok(text) => {
            let settings = serde_json::from_str(&text)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            Ok(Some(settings))
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn save_persona_settings(
    data_root: &Path,
    persona: PersonaId,
    settings: &PersonaSettings,
) -> io::Result<()> {
    let target = persona_settings_path(data_root, persona);
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    muniment::atomic_file::write_bytes_with_backup(&target, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use uuid::Uuid;

    fn temp_data_root(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "mere-persona-settings-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn fixture_persona() -> PersonaId {
        PersonaId(Uuid::from_u128(0x9999))
    }

    #[test]
    fn path_composes_under_personas_settings_root() {
        let path = persona_settings_path(Path::new("/data"), fixture_persona());
        let expected = Path::new("/data")
            .join("personas")
            .join(fixture_persona().as_uuid().to_string())
            .join("settings")
            .join("ui.json");
        assert_eq!(path, expected);
    }

    #[test]
    fn load_returns_none_when_no_file() {
        let root = temp_data_root("none");
        assert!(
            load_persona_settings(&root, fixture_persona())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn save_then_load_round_trips_menu_actions() {
        let root = temp_data_root("round-trip");
        let original = PersonaSettings {
            menu_actions: Some(vec![
                "add_node".into(),
                "open_splits".into(),
                "settings".into(),
            ]),
            command_usage: [("settings".to_string(), 4u32), ("back".to_string(), 9u32)]
                .into_iter()
                .collect(),
            eviction_policy: EvictionPolicy::KeepDays(90),
            session_count: 7,
            browsing_idle_gap_minutes: 45,
        };
        save_persona_settings(&root, fixture_persona(), &original).unwrap();
        let restored = load_persona_settings(&root, fixture_persona())
            .unwrap()
            .expect("settings file should be present");
        assert_eq!(restored, original);
        assert_eq!(
            restored.eviction_policy,
            EvictionPolicy::KeepDays(90),
            "the policy persists"
        );
        assert_eq!(restored.session_count, 7, "the launch counter persists");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn browsing_idle_gap_defaults_to_thirty_minutes_and_rides_the_launch_read() {
        let older: PersonaSettings = serde_json::from_str(r#"{"session_count": 3}"#).unwrap();
        assert_eq!(older.browsing_idle_gap_minutes, 30);
        assert_eq!(older.browsing_idle_gap_ms(), 30 * 60 * 1000);
        pollster::block_on(async {
            let slots = JsonSlots::new(muniment::MemoryBackend::new());
            let key = persona_settings_key(fixture_persona());
            let edited = PersonaSettings {
                browsing_idle_gap_minutes: 5,
                ..PersonaSettings::default()
            };
            slots.save(&key, &edited).await.unwrap();
            let read = record_launch_settings(&slots, fixture_persona()).await.unwrap();
            assert_eq!((read.session_count, read.browsing_idle_gap_ms()), (1, 300_000));
        });
    }

    #[test]
    fn record_launch_counts_each_boot_and_keeps_the_other_settings() {
        pollster::block_on(async {
            let slots = JsonSlots::new(muniment::MemoryBackend::new());
            let key = persona_settings_key(fixture_persona());
            let curated = PersonaSettings {
                menu_actions: Some(vec!["add_node".into(), "settings".into()]),
                ..PersonaSettings::default()
            };
            slots.save(&key, &curated).await.unwrap();
            assert_eq!(record_launch(&slots, fixture_persona()).await.unwrap(), 1);
            assert_eq!(record_launch(&slots, fixture_persona()).await.unwrap(), 2);
            let stored: PersonaSettings = slots.load(&key).await.unwrap().unwrap();
            assert_eq!(stored.session_count, 2);
            assert_eq!(stored.menu_actions, curated.menu_actions);
            let other = PersonaId(Uuid::from_u128(0x7777));
            assert_eq!(
                record_launch(&slots, other).await.unwrap(),
                1,
                "per persona"
            );
        });
    }

    #[test]
    fn record_launch_reads_and_writes_the_file_the_path_store_does() {
        pollster::block_on(async {
            let root = temp_data_root("record-launch");
            async fn launch(root: &Path) -> u64 {
                let slots = JsonSlots::new(muniment::DirectoryBackend::open(root).unwrap());
                record_launch(&slots, fixture_persona()).await.unwrap()
            }
            assert_eq!(launch(&root).await, 1);
            let stored = load_persona_settings(&root, fixture_persona())
                .unwrap()
                .expect("the slot is the path store's file");
            assert_eq!(stored.session_count, 1);
            let edited = PersonaSettings {
                session_count: 9,
                ..stored
            };
            save_persona_settings(&root, fixture_persona(), &edited).unwrap();
            assert_eq!(launch(&root).await, 10);
            let _ = fs::remove_dir_all(&root);
        });
    }
}
