use super::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Edit {
    Bind(PresentationBinding),
    Unbind {
        instance: InstanceId,
    },
    ReplaceOffers {
        key: PresentationKey,
        #[serde(deserialize_with = "budget::table")]
        offers: Vec<Row>,
    },
    RemoveOffers {
        key: PresentationKey,
    },
    InvalidateResource {
        resource: ContentHash,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    descriptions: Descriptions,
    #[serde(deserialize_with = "budget::table")]
    edits: Vec<Edit>,
}
#[derive(Serialize)]
struct Out<'a> {
    version: ProtocolVersion,
    session: &'a ProjectionSession,
    scene: &'a SceneDiff,
    vocabulary: Changes,
    status: &'a Option<SessionStatus>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    version: ProtocolVersion,
    session: ProjectionSession,
    scene: SceneDiff,
    #[serde(default, deserialize_with = "present")]
    presentation: Option<Vec<PresentationChange>>,
    #[serde(default, deserialize_with = "present")]
    vocabulary: Option<Changes>,
    status: Option<SessionStatus>,
}

pub(crate) fn encode_diff(s: &ProjectionDiff) -> ResultOf<cbor_core::Value<'static>> {
    if !s.version.supported() {
        return Err(bad("unsupported projection version"));
    }
    if s.version != ProtocolVersion::V1_4 {
        return envelope::value(s);
    }
    let mut b = Builder::default();
    let mut edits = Vec::with_capacity(s.presentation.len());
    use PresentationChange as C;
    for change in &s.presentation {
        edits.push(match change {
            C::Bind(binding) => Edit::Bind(binding.clone()),
            C::Unbind { instance } => Edit::Unbind {
                instance: *instance,
            },
            C::ReplaceOffers { key, offers } => Edit::ReplaceOffers {
                key: key.clone(),
                offers: b.rows(offers)?,
            },
            C::RemoveOffers { key } => Edit::RemoveOffers { key: key.clone() },
            C::InvalidateResource { resource } => Edit::InvalidateResource {
                resource: *resource,
            },
        })
    }
    envelope::value(&Out {
        version: s.version,
        session: &s.session,
        scene: &s.scene,
        vocabulary: Changes {
            descriptions: b.finish()?,
            edits,
        },
        status: &s.status,
    })
}

pub(crate) fn decode_diff(bytes: &[u8], limits: &mut budget::Meter) -> ResultOf<ProjectionDiff> {
    let Input {
        version,
        session,
        scene,
        presentation,
        vocabulary,
        status,
    } = limits.decode(bytes.len(), || envelope::strict(bytes))?;
    let presentation = match (version, presentation, vocabulary) {
        (ProtocolVersion::V1_4, None, Some(changes)) => {
            use PresentationChange as C;
            let mut reader = Reader::new(changes.descriptions, limits)?;
            let mut out = Vec::with_capacity(changes.edits.len());
            for edit in changes.edits {
                out.push(match edit {
                    Edit::Bind(binding) => C::Bind(binding),
                    Edit::Unbind { instance } => C::Unbind { instance },
                    Edit::ReplaceOffers { key, offers } => C::ReplaceOffers {
                        key,
                        offers: reader.rows(offers)?,
                    },
                    Edit::RemoveOffers { key } => C::RemoveOffers { key },
                    Edit::InvalidateResource { resource } => C::InvalidateResource { resource },
                })
            }
            reader.finish()?;
            out
        },
        (v, Some(old), None) if v.supported() && v != ProtocolVersion::V1_4 => old,
        _ => return Err(bad("diff shape disagrees with version")),
    };
    Ok(ProjectionDiff {
        version,
        session,
        scene,
        presentation,
        status,
    })
}
