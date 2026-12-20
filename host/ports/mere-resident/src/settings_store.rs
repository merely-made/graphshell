use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use kernel::permissions::Permission;
use serde::{Deserialize, Serialize};

pub const SETTINGS_FILENAME: &str = "settings.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptPermissionPrefs {
    #[serde(default)]
    pub log: Option<Permission>,
    #[serde(default)]
    pub document: Option<Permission>,
    #[serde(default)]
    pub net: Option<Permission>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedSettings {
    pub script_permissions: ScriptPermissionPrefs,
    pub crawl_scope: Option<String>,
    pub crawl_depth: Option<u32>,
    pub crawl_sitemap: Option<bool>,
    pub crawl_max_pages: Option<usize>,
    pub capture_consent: Option<String>,
    pub retention_keep_n: Option<usize>,
}

const OLD_KEYS: [&str; 11] = [
    "tab_cap",
    "theme_id",
    "theme_mode",
    "shellbar_edge",
    "shellbar_hidden",
    "disabled_engines",
    "document_typography",
    "ui_zoom",
    "startup_unlock_mode",
    "snapshot_idle_refresh",
    "snapshot_byte_cap_mb",
];

pub fn settings_path(session_dir: &Path) -> PathBuf {
    session_dir.join(SETTINGS_FILENAME)
}

pub fn save_settings(session_dir: &Path, settings: &PersistedSettings) -> io::Result<()> {
    let target = settings_path(session_dir);
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    muniment::atomic_file::write_bytes_with_backup(&target, json.as_bytes())
}

pub fn load_settings(session_dir: &Path) -> io::Result<Option<PersistedSettings>> {
    let path = settings_path(session_dir);
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if let Some(object) = value.as_object()
        && OLD_KEYS.iter().any(|key| object.contains_key(*key))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} is in an old form this build does not read (application or device \
                 settings inside the session sidecar); it is left as it is",
                path.display()
            ),
        ));
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

pub fn settings_exist(session_dir: &Path) -> bool {
    settings_path(session_dir).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_session_dir(label: &str) -> PathBuf {
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("mere-settings-test-{label}-{pid}-{nanos}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = temp_session_dir("round-trip");
        let original = PersistedSettings {
            script_permissions: ScriptPermissionPrefs {
                log: None,
                document: Some(Permission::Deny),
                net: Some(Permission::Allow),
            },
            crawl_scope: None,
            crawl_depth: None,
            crawl_sitemap: None,
            crawl_max_pages: None,
            capture_consent: None,
            retention_keep_n: None,
        };
        save_settings(&dir, &original).unwrap();
        let restored = load_settings(&dir)
            .unwrap()
            .expect("settings file should be present");
        assert_eq!(restored, original);
        assert_eq!(restored.script_permissions.document, Some(Permission::Deny));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_returns_none_when_no_file() {
        let dir = temp_session_dir("no-file");
        assert!(load_settings(&dir).unwrap().is_none());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exists_reflects_save_state() {
        let dir = temp_session_dir("exists");
        assert!(!settings_exist(&dir));
        save_settings(&dir, &PersistedSettings::default()).unwrap();
        assert!(settings_exist(&dir));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_overwrites_atomically_with_no_tmp_left() {
        let dir = temp_session_dir("overwrite");
        save_settings(
            &dir,
            &PersistedSettings {
                script_permissions: ScriptPermissionPrefs::default(),
                crawl_scope: None,
                crawl_depth: None,
                crawl_sitemap: None,
                crawl_max_pages: None,
                capture_consent: None,
                retention_keep_n: None,
            },
        )
        .unwrap();
        save_settings(
            &dir,
            &PersistedSettings {
                script_permissions: ScriptPermissionPrefs::default(),
                crawl_scope: None,
                crawl_depth: Some(24),
                crawl_sitemap: None,
                crawl_max_pages: None,
                capture_consent: None,
                retention_keep_n: None,
            },
        )
        .unwrap();
        let restored = load_settings(&dir).unwrap().unwrap();
        assert_eq!(restored.crawl_depth, Some(24));
        let tmp = settings_path(&dir).with_extension("json.tmp");
        assert!(!tmp.exists(), "no leftover tmp from the atomic write");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_field_takes_its_default() {
        let dir = temp_session_dir("default-field");
        fs::write(settings_path(&dir), "{}").unwrap();
        let restored = load_settings(&dir).unwrap().unwrap();
        assert_eq!(restored, PersistedSettings::default());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_old_sidecar_is_refused_by_name_and_left_alone() {
        let dir = temp_session_dir("old-form");
        let old = r#"{ "tab_cap": 7, "startup_unlock_mode": "locked", "crawl_depth": 4 }"#;
        fs::write(settings_path(&dir), old).unwrap();
        let error = load_settings(&dir).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        let message = error.to_string();
        assert!(message.contains(&settings_path(&dir).display().to_string()), "{message}");
        assert!(message.contains("old form"), "{message}");
        assert_eq!(fs::read_to_string(settings_path(&dir)).unwrap(), old);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn malformed_json_returns_invalid_data_error() {
        let dir = temp_session_dir("malformed");
        fs::write(settings_path(&dir), "{ not json").unwrap();
        match load_settings(&dir) {
            Err(e) => assert_eq!(e.kind(), io::ErrorKind::InvalidData),
            Ok(_) => panic!("expected malformed JSON to fail parsing"),
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn settings_path_composition() {
        let dir = PathBuf::from("/tmp/mere-test");
        assert_eq!(settings_path(&dir), dir.join("settings.json"));
    }
}
