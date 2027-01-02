use std::collections::BTreeSet;
use std::fmt;

use sceno::{SCORE_VERSION, Score, ScoreVersionError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{
    ContentHash, PresentationManifest, ProjectionSnapshot, SceneSnapshot, Sha256NamedInformation,
};

pub const PROJECTION_CAPTURE_VERSION: u16 = 1;

pub const PROJECTION_CAPTURE_V2: u16 = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectionCaptureV1 {
    pub version: u16,
    pub scene: SceneSnapshot,
    #[serde(default)]
    pub presentation: PresentationManifest,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureAuthorityV1 {
    pub adapter: String,
    pub schema: String,
    pub sha256: Sha256NamedInformation,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectionCaptureV2 {
    pub version: u16,
    pub scene: SceneSnapshot,
    #[serde(default)]
    pub presentation: PresentationManifest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<Score>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority: Option<CaptureAuthorityV1>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectionCaptureError {
    UnsupportedVersion { found: u16 },
    InvalidScene(String),
    InvalidPresentation(String),
    NewerScore(ScoreVersionError),
    GenerationMismatch { score: u64, authority: u64 },
    MissingPresentationResource(ContentHash),
    Decode(String),
    Encode(String),
}

impl fmt::Display for ProjectionCaptureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedVersion { found } => {
                write!(formatter, "unsupported projection-capture version {found}")
            },
            Self::InvalidScene(error) => write!(formatter, "invalid projection capture: {error}"),
            Self::InvalidPresentation(error) => {
                write!(
                    formatter,
                    "invalid projection-capture presentation: {error}"
                )
            },
            Self::NewerScore(error) => write!(formatter, "projection capture score: {error}"),
            Self::GenerationMismatch { score, authority } => write!(
                formatter,
                "projection capture score generation {score} differs from its authority's \
                 {authority}"
            ),
            Self::MissingPresentationResource(resource) => write!(
                formatter,
                "projection capture resource {resource} is unavailable"
            ),
            Self::Decode(error) => {
                write!(formatter, "could not decode projection capture: {error}")
            },
            Self::Encode(error) => {
                write!(formatter, "could not encode projection capture: {error}")
            },
        }
    }
}

impl std::error::Error for ProjectionCaptureError {}

trait CaptureWire: Serialize + DeserializeOwned {
    const VERSION: u16;

    fn presentation(&self) -> &PresentationManifest;

    fn validate(&self) -> Result<(), ProjectionCaptureError>;
}

impl CaptureWire for ProjectionCaptureV1 {
    const VERSION: u16 = PROJECTION_CAPTURE_VERSION;

    fn presentation(&self) -> &PresentationManifest {
        &self.presentation
    }

    fn validate(&self) -> Result<(), ProjectionCaptureError> {
        require_version(self.version, Self::VERSION)?;
        if self
            .presentation
            .offers
            .values()
            .flatten()
            .any(|o| o.semantics.actions.has_links())
        {
            return Err(ProjectionCaptureError::InvalidPresentation(
                "capture cannot represent semantic links".into(),
            ));
        }
        validate_scene(&self.scene)?;
        crate::validate_presentation(&self.scene, &self.presentation)
            .map_err(|error| ProjectionCaptureError::InvalidPresentation(error.to_string()))
    }
}

impl CaptureWire for ProjectionCaptureV2 {
    const VERSION: u16 = PROJECTION_CAPTURE_V2;

    fn presentation(&self) -> &PresentationManifest {
        &self.presentation
    }

    fn validate(&self) -> Result<(), ProjectionCaptureError> {
        require_version(self.version, Self::VERSION)?;
        if self
            .presentation
            .offers
            .values()
            .flatten()
            .any(|o| o.semantics.actions.has_links())
        {
            return Err(ProjectionCaptureError::InvalidPresentation(
                "capture cannot represent semantic links".into(),
            ));
        }
        validate_scene(&self.scene)?;
        crate::validate_presentation(&self.scene, &self.presentation)
            .map_err(|error| ProjectionCaptureError::InvalidPresentation(error.to_string()))?;
        if let Some(score) = &self.score
            && score.version > SCORE_VERSION
        {
            return Err(ProjectionCaptureError::NewerScore(ScoreVersionError {
                found: score.version,
                reader: SCORE_VERSION,
            }));
        }
        if let (Some(score), Some(authority)) = (&self.score, &self.authority)
            && score.generation != authority.generation
        {
            return Err(ProjectionCaptureError::GenerationMismatch {
                score: score.generation,
                authority: authority.generation,
            });
        }
        Ok(())
    }
}

fn require_version(found: u16, expected: u16) -> Result<(), ProjectionCaptureError> {
    (found == expected)
        .then_some(())
        .ok_or(ProjectionCaptureError::UnsupportedVersion { found })
}

fn validate_scene(scene: &SceneSnapshot) -> Result<(), ProjectionCaptureError> {
    scene
        .validate()
        .map_err(|error| ProjectionCaptureError::InvalidScene(format!("{error:?}")))
}

fn presentation_resources(presentation: &PresentationManifest) -> BTreeSet<ContentHash> {
    presentation
        .offers
        .values()
        .flatten()
        .map(|offer| offer.resource)
        .collect()
}

fn verify_resources<C: CaptureWire>(
    capture: &C,
    mut available: impl FnMut(ContentHash) -> bool,
) -> Result<(), ProjectionCaptureError> {
    capture.validate()?;
    for resource in presentation_resources(capture.presentation()) {
        if !available(resource) {
            return Err(ProjectionCaptureError::MissingPresentationResource(
                resource,
            ));
        }
    }
    Ok(())
}

fn encode<C: CaptureWire>(capture: &C) -> Result<Vec<u8>, ProjectionCaptureError> {
    capture.validate()?;
    serde_json::to_vec(capture).map_err(|error| ProjectionCaptureError::Encode(error.to_string()))
}

fn declared_version(bytes: &[u8]) -> Result<u16, ProjectionCaptureError> {
    #[derive(Deserialize)]
    struct Declared {
        version: u16,
    }
    serde_json::from_slice::<Declared>(bytes)
        .map(|declared| declared.version)
        .map_err(|error| ProjectionCaptureError::Decode(error.to_string()))
}

fn decode_exact<C: CaptureWire>(bytes: &[u8]) -> Result<C, ProjectionCaptureError> {
    require_version(declared_version(bytes)?, C::VERSION)?;
    let capture = serde_json::from_slice::<C>(bytes)
        .map_err(|error| ProjectionCaptureError::Decode(error.to_string()))?;
    capture.validate()?;
    Ok(capture)
}

fn content_address<C: CaptureWire>(capture: &C) -> Result<ContentHash, ProjectionCaptureError> {
    Ok(ContentHash::of(&encode(capture)?))
}

impl ProjectionCaptureV1 {
    pub fn from_projection(snapshot: &ProjectionSnapshot) -> Result<Self, ProjectionCaptureError> {
        let capture = Self {
            version: PROJECTION_CAPTURE_VERSION,
            scene: snapshot.scene.clone(),
            presentation: snapshot.presentation.clone(),
        };
        capture.validate()?;
        Ok(capture)
    }

    pub fn presentation_resources(&self) -> BTreeSet<ContentHash> {
        presentation_resources(&self.presentation)
    }

    pub fn validate(&self) -> Result<(), ProjectionCaptureError> {
        CaptureWire::validate(self)
    }

    pub fn verify_resources(
        &self,
        available: impl FnMut(ContentHash) -> bool,
    ) -> Result<(), ProjectionCaptureError> {
        verify_resources(self, available)
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProjectionCaptureError> {
        encode(self)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProjectionCaptureError> {
        decode_exact(bytes)
    }

    pub fn content_address(&self) -> Result<ContentHash, ProjectionCaptureError> {
        content_address(self)
    }
}

impl From<ProjectionCaptureV1> for ProjectionCaptureV2 {
    fn from(capture: ProjectionCaptureV1) -> Self {
        Self {
            version: PROJECTION_CAPTURE_V2,
            scene: capture.scene,
            presentation: capture.presentation,
            score: None,
            authority: None,
        }
    }
}

impl ProjectionCaptureV2 {
    pub fn presentation_resources(&self) -> BTreeSet<ContentHash> {
        presentation_resources(&self.presentation)
    }

    pub fn validate(&self) -> Result<(), ProjectionCaptureError> {
        CaptureWire::validate(self)
    }

    pub fn verify_resources(
        &self,
        available: impl FnMut(ContentHash) -> bool,
    ) -> Result<(), ProjectionCaptureError> {
        verify_resources(self, available)
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProjectionCaptureError> {
        encode(self)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProjectionCaptureError> {
        match declared_version(bytes)? {
            PROJECTION_CAPTURE_VERSION => {
                decode_exact::<ProjectionCaptureV1>(bytes).map(Self::from)
            },
            _ => decode_exact(bytes),
        }
    }

    pub fn content_address(&self) -> Result<ContentHash, ProjectionCaptureError> {
        content_address(self)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sceno::{Arrangement, Scene, Spiral};

    use super::*;
    use crate::{
        BoundsRelationship, PresentationCapability, PresentationCodec, PresentationKey,
        PresentationOffer, PresentationSemantics, Revision, SceneEpoch, SemanticRole,
    };

    fn presentation() -> PresentationManifest {
        PresentationManifest {
            bindings: Vec::new(),
            offers: BTreeMap::from([(
                PresentationKey("fixture:scene".to_string()),
                vec![PresentationOffer {
                    codec: PresentationCodec::PortableCardV1,
                    resource: ContentHash::of(b"captured presentation"),
                    byte_size: 21,
                    requires: PresentationCapability::PortableCard,
                    semantics: PresentationSemantics {
                        label: "Captured fixture".to_string(),
                        role: SemanticRole::Graphic,
                        bounds: BoundsRelationship::FitWithinFootprint,
                        actions: Vec::new(),
                    },
                }],
            )])
            .into(),
        }
    }

    fn v1() -> ProjectionCaptureV1 {
        ProjectionCaptureV1 {
            version: PROJECTION_CAPTURE_VERSION,
            scene: SceneSnapshot::from_dense(SceneEpoch(9), Revision(4), Scene::new())
                .expect("fixture scene is valid"),
            presentation: presentation(),
        }
    }

    fn score(generation: u64) -> Score {
        let mut score = Score::new(Arrangement::Spiral(Spiral::default()));
        score.generation = generation;
        score
    }

    fn authority(generation: u64) -> CaptureAuthorityV1 {
        CaptureAuthorityV1 {
            adapter: "fixture.adapter".to_string(),
            schema: "fixture.authority/v1".to_string(),
            sha256: Sha256NamedInformation::of(b"authority bytes"),
            generation,
        }
    }

    fn v2() -> ProjectionCaptureV2 {
        ProjectionCaptureV2 {
            score: Some(score(7)),
            authority: Some(authority(7)),
            ..ProjectionCaptureV2::from(v1())
        }
    }

    #[test]
    fn v2_round_trips_with_score_and_authority() {
        let capture = v2();
        let bytes = capture.encode().expect("encodes");
        let restored = ProjectionCaptureV2::decode(&bytes).expect("decodes");
        assert_eq!(restored, capture);
        assert_eq!(
            restored.content_address().expect("address"),
            ContentHash::of(&bytes)
        );
        assert_eq!(
            restored.presentation_resources(),
            v1().presentation_resources()
        );
        assert!(restored.verify_resources(|_| true).is_ok());
        assert!(matches!(
            restored.verify_resources(|_| false),
            Err(ProjectionCaptureError::MissingPresentationResource(_))
        ));
        let json: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(
            json["authority"]["sha256"],
            Sha256NamedInformation::of(b"authority bytes").to_string(),
            "the authority digest travels as an RFC 6920 name"
        );
    }

    #[test]
    fn v1_bytes_still_read_as_v1_and_v1_refuses_v2() {
        let bytes = v1().encode().expect("encodes");
        assert_eq!(ProjectionCaptureV1::decode(&bytes).expect("decodes"), v1());
        let v2_bytes = v2().encode().expect("encodes");
        assert_eq!(
            ProjectionCaptureV1::decode(&v2_bytes),
            Err(ProjectionCaptureError::UnsupportedVersion { found: 2 })
        );
    }

    #[test]
    fn v1_lifts_to_v2_without_score_or_authority() {
        let lifted = ProjectionCaptureV2::from(v1());
        assert_eq!(lifted.version, PROJECTION_CAPTURE_V2);
        assert_eq!(lifted.scene, v1().scene);
        assert_eq!(lifted.presentation, v1().presentation);
        assert!(lifted.score.is_none() && lifted.authority.is_none());
        let decoded = ProjectionCaptureV2::decode(&v1().encode().expect("encodes")).expect("lifts");
        assert_eq!(decoded, lifted);
        let bytes = lifted.encode().expect("encodes");
        let json: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        assert!(json.get("score").is_none() && json.get("authority").is_none());
        assert_ne!(
            lifted.content_address().expect("address"),
            v1().content_address().expect("address"),
            "a lifted capture is a new artifact"
        );
    }

    #[test]
    fn generation_mismatch_is_refused() {
        let mismatched = ProjectionCaptureV2 {
            authority: Some(authority(8)),
            ..v2()
        };
        let expected = Err(ProjectionCaptureError::GenerationMismatch {
            score: 7,
            authority: 8,
        });
        assert_eq!(mismatched.validate(), expected);
        assert!(mismatched.encode().is_err());
        let bytes = serde_json::to_vec(&mismatched).expect("raw bytes");
        assert_eq!(ProjectionCaptureV2::decode(&bytes).map(|_| ()), expected);

        for half in [
            ProjectionCaptureV2 {
                score: None,
                ..mismatched.clone()
            },
            ProjectionCaptureV2 {
                authority: None,
                ..mismatched
            },
        ] {
            assert_eq!(half.validate(), Ok(()));
        }
    }

    #[test]
    fn a_score_newer_than_the_reader_is_refused() {
        let mut newer = v2();
        newer.score.as_mut().expect("score").version = SCORE_VERSION + 1;
        assert!(matches!(
            newer.validate(),
            Err(ProjectionCaptureError::NewerScore(ScoreVersionError { found, reader }))
                if found == SCORE_VERSION + 1 && reader == SCORE_VERSION
        ));
        let bytes = serde_json::to_vec(&newer).expect("raw bytes");
        assert!(matches!(
            ProjectionCaptureV2::decode(&bytes),
            Err(ProjectionCaptureError::Decode(_))
        ));
    }

    #[test]
    fn unknown_keys_and_versions_are_refused() {
        let mut json = serde_json::to_value(v2()).expect("json");
        json["trace"] = serde_json::json!([]);
        let bytes = serde_json::to_vec(&json).expect("bytes");
        assert!(matches!(
            ProjectionCaptureV2::decode(&bytes),
            Err(ProjectionCaptureError::Decode(error)) if error.contains("trace")
        ));

        let mut json = serde_json::to_value(v2()).expect("json");
        json["authority"]["record"] = serde_json::json!("x");
        let bytes = serde_json::to_vec(&json).expect("bytes");
        assert!(matches!(
            ProjectionCaptureV2::decode(&bytes),
            Err(ProjectionCaptureError::Decode(error)) if error.contains("record")
        ));

        let mut json = serde_json::to_value(v2()).expect("json");
        json["version"] = serde_json::json!(3);
        let bytes = serde_json::to_vec(&json).expect("bytes");
        assert_eq!(
            ProjectionCaptureV2::decode(&bytes),
            Err(ProjectionCaptureError::UnsupportedVersion { found: 3 })
        );
    }
}
