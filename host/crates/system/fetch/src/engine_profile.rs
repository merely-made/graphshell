use std::path::{Path, PathBuf};

use pandect::{GraphId, GraphSessionManifest, PERSONAS_DIR, PersonaId, SESSIONS_DIR, SessionId};
use serde::{Deserialize, Serialize};

pub const ENGINE_PROFILE_KEY: &str = "engine_profile";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineProfileBinding {
    #[default]
    PersonaScoped,
    SessionScoped,
    GraphScoped,
}

pub fn engine_profile_binding(manifest: &GraphSessionManifest) -> EngineProfileBinding {
    manifest
        .extension_get(ENGINE_PROFILE_KEY)
        .unwrap_or_default()
}

pub fn set_engine_profile_binding(
    manifest: &mut GraphSessionManifest,
    binding: EngineProfileBinding,
) {
    if binding == EngineProfileBinding::default() {
        manifest.extension.remove(ENGINE_PROFILE_KEY);
    } else {
        manifest
            .extension_set(ENGINE_PROFILE_KEY, &binding)
            .expect("a binding serializes");
    }
}

pub const ENGINE_PROFILES_DIR: &str = "engine-profiles";

pub const GRAPHS_DIR: &str = "graphs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineProfileScope {
    Persona,
    Session,
    Graph,
}

impl From<EngineProfileBinding> for EngineProfileScope {
    fn from(binding: EngineProfileBinding) -> Self {
        match binding {
            EngineProfileBinding::PersonaScoped => Self::Persona,
            EngineProfileBinding::SessionScoped => Self::Session,
            EngineProfileBinding::GraphScoped => Self::Graph,
        }
    }
}

pub fn engine_profile_path(
    data_root: &Path,
    persona_id: PersonaId,
    engine_id: &str,
    scope: EngineProfileScope,
    session_id: Option<SessionId>,
    graph_id: Option<GraphId>,
) -> Option<PathBuf> {
    match scope {
        EngineProfileScope::Persona => Some(
            data_root
                .join(PERSONAS_DIR)
                .join(persona_id.as_uuid().to_string())
                .join(ENGINE_PROFILES_DIR)
                .join(engine_id),
        ),
        EngineProfileScope::Session => {
            let session_id = session_id?;
            Some(
                data_root
                    .join(SESSIONS_DIR)
                    .join(session_id.as_uuid().to_string())
                    .join(ENGINE_PROFILES_DIR)
                    .join(engine_id),
            )
        },
        EngineProfileScope::Graph => {
            let session_id = session_id?;
            let graph_id = graph_id?;
            Some(
                data_root
                    .join(SESSIONS_DIR)
                    .join(session_id.as_uuid().to_string())
                    .join(GRAPHS_DIR)
                    .join(graph_id.as_uuid().to_string())
                    .join(ENGINE_PROFILES_DIR)
                    .join(engine_id),
            )
        },
    }
}

pub fn engine_profile_path_for_session(
    data_root: &Path,
    manifest: &GraphSessionManifest,
    engine_id: &str,
    graph_id: Option<GraphId>,
) -> Option<PathBuf> {
    let scope = EngineProfileScope::from(engine_profile_binding(manifest));
    let session_id = Some(manifest.session_id);
    let graph_id = graph_id.or(match scope {
        EngineProfileScope::Graph => Some(manifest.root_graph_id),
        _ => None,
    });
    engine_profile_path(
        data_root,
        manifest.persona_id,
        engine_id,
        scope,
        session_id,
        graph_id,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use uuid::Uuid;

    fn fixture_persona() -> PersonaId {
        PersonaId(Uuid::from_u128(0x1111))
    }

    fn fixture_session() -> SessionId {
        SessionId(Uuid::from_u128(0x2222))
    }

    fn fixture_graph() -> GraphId {
        GraphId(Uuid::from_u128(0x3333))
    }

    #[test]
    fn persona_scope_composes_under_personas_root() {
        let root = Path::new("/data");
        let path = engine_profile_path(
            root,
            fixture_persona(),
            "scrying.web",
            EngineProfileScope::Persona,
            None,
            None,
        )
        .unwrap();
        let expected = root
            .join("personas")
            .join(fixture_persona().as_uuid().to_string())
            .join("engine-profiles")
            .join("scrying.web");
        assert_eq!(path, expected);
    }

    #[test]
    fn session_scope_composes_under_sessions_root() {
        let root = Path::new("/data");
        let path = engine_profile_path(
            root,
            fixture_persona(),
            "scrying.web",
            EngineProfileScope::Session,
            Some(fixture_session()),
            None,
        )
        .unwrap();
        let expected = root
            .join("sessions")
            .join(fixture_session().as_uuid().to_string())
            .join("engine-profiles")
            .join("scrying.web");
        assert_eq!(path, expected);
    }

    #[test]
    fn graph_scope_composes_under_graphs_subdir() {
        let root = Path::new("/data");
        let path = engine_profile_path(
            root,
            fixture_persona(),
            "scrying.web",
            EngineProfileScope::Graph,
            Some(fixture_session()),
            Some(fixture_graph()),
        )
        .unwrap();
        let expected = root
            .join("sessions")
            .join(fixture_session().as_uuid().to_string())
            .join("graphs")
            .join(fixture_graph().as_uuid().to_string())
            .join("engine-profiles")
            .join("scrying.web");
        assert_eq!(path, expected);
    }

    #[test]
    fn session_scope_without_session_id_returns_none() {
        let path = engine_profile_path(
            Path::new("/data"),
            fixture_persona(),
            "scrying.web",
            EngineProfileScope::Session,
            None,
            None,
        );
        assert!(path.is_none());
    }

    #[test]
    fn graph_scope_without_session_id_returns_none() {
        let path = engine_profile_path(
            Path::new("/data"),
            fixture_persona(),
            "scrying.web",
            EngineProfileScope::Graph,
            None,
            Some(fixture_graph()),
        );
        assert!(path.is_none());
    }

    #[test]
    fn graph_scope_without_graph_id_returns_none() {
        let path = engine_profile_path(
            Path::new("/data"),
            fixture_persona(),
            "scrying.web",
            EngineProfileScope::Graph,
            Some(fixture_session()),
            None,
        );
        assert!(path.is_none());
    }

    #[test]
    fn binding_maps_to_scope_in_all_three_cases() {
        assert_eq!(
            EngineProfileScope::from(EngineProfileBinding::PersonaScoped),
            EngineProfileScope::Persona
        );
        assert_eq!(
            EngineProfileScope::from(EngineProfileBinding::SessionScoped),
            EngineProfileScope::Session
        );
        assert_eq!(
            EngineProfileScope::from(EngineProfileBinding::GraphScoped),
            EngineProfileScope::Graph
        );
    }

    #[test]
    fn convenience_wrapper_routes_through_manifest_fields() {
        let mut manifest = GraphSessionManifest::new(fixture_session(), fixture_graph());
        manifest.persona_id = fixture_persona();
        let path =
            engine_profile_path_for_session(Path::new("/data"), &manifest, "scrying.web", None)
                .unwrap();
        let expected_persona = Path::new("/data")
            .join("personas")
            .join(fixture_persona().as_uuid().to_string())
            .join("engine-profiles")
            .join("scrying.web");
        assert_eq!(path, expected_persona);

        set_engine_profile_binding(&mut manifest, EngineProfileBinding::SessionScoped);
        let path =
            engine_profile_path_for_session(Path::new("/data"), &manifest, "scrying.web", None)
                .unwrap();
        let expected_session = Path::new("/data")
            .join("sessions")
            .join(fixture_session().as_uuid().to_string())
            .join("engine-profiles")
            .join("scrying.web");
        assert_eq!(path, expected_session);

        set_engine_profile_binding(&mut manifest, EngineProfileBinding::GraphScoped);
        let path =
            engine_profile_path_for_session(Path::new("/data"), &manifest, "scrying.web", None)
                .unwrap();
        let expected_graph = Path::new("/data")
            .join("sessions")
            .join(fixture_session().as_uuid().to_string())
            .join("graphs")
            .join(fixture_graph().as_uuid().to_string())
            .join("engine-profiles")
            .join("scrying.web");
        assert_eq!(path, expected_graph);
    }

    #[test]
    fn engine_id_segment_is_used_verbatim() {
        let root = Path::new("/data");
        let path = engine_profile_path(
            root,
            fixture_persona(),
            "wry.web",
            EngineProfileScope::Persona,
            None,
            None,
        )
        .unwrap();
        assert!(path.ends_with(Path::new("engine-profiles/wry.web")));
    }

    #[test]
    fn a_pre_split_manifest_is_refused_by_name() {
        let legacy = format!(
            r#"{{
                "schema_version": 1,
                "session_id": "{}",
                "root_graph_id": "{}",
                "created_at": {{ "secs_since_epoch": 0, "nanos_since_epoch": 0 }},
                "updated_at": {{ "secs_since_epoch": 0, "nanos_since_epoch": 0 }},
                "engine_profile": "GraphScoped"
            }}"#,
            fixture_session().as_uuid(),
            fixture_graph().as_uuid(),
        );
        let refusal = serde_json::from_str::<GraphSessionManifest>(&legacy).unwrap_err();
        assert_eq!(
            refusal.to_string(),
            format!(
                "in an old form this build does not read ({})",
                pandect::manifest::HOST_FIELDS_AT_TOP_LEVEL
            )
        );
    }

    #[test]
    fn extension_binding_round_trips_and_reset_omits_the_default() {
        let mut manifest = GraphSessionManifest::new(fixture_session(), fixture_graph());
        set_engine_profile_binding(&mut manifest, EngineProfileBinding::GraphScoped);
        let bytes = serde_json::to_vec(&manifest).unwrap();
        let mut manifest: GraphSessionManifest = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            engine_profile_binding(&manifest),
            EngineProfileBinding::GraphScoped
        );
        set_engine_profile_binding(&mut manifest, EngineProfileBinding::PersonaScoped);
        assert!(manifest.extension.is_empty(), "the default is not stored");
    }
}
