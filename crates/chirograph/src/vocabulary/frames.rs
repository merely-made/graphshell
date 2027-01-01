use super::*;

// Each key owns a separate row list. Enforce its own count before
// allocation, including on malformed input with too few profile uses.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct Rows(#[serde(deserialize_with = "budget::table")] Vec<Row>);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    descriptions: Descriptions,
    #[serde(deserialize_with = "budget::table")]
    slots: Vec<(PresentationKey, Option<Rows>)>,
    #[serde(deserialize_with = "budget::table")]
    bindings: Vec<(InstanceId, u32)>,
}

#[derive(Serialize)]
struct Out<'a> {
    version: ProtocolVersion,
    session: &'a ProjectionSession,
    scene: &'a SceneSnapshot,
    vocabulary: Frame,
    cache_policy: &'a CachePolicy,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    version: ProtocolVersion,
    session: ProjectionSession,
    #[serde(deserialize_with = "scene::Snapshot::deserialize")]
    scene: SceneSnapshot,
    #[serde(default, deserialize_with = "present")]
    presentation: Option<PresentationManifest>,
    #[serde(default, deserialize_with = "present")]
    vocabulary: Option<Frame>,
    #[serde(default)]
    cache_policy: CachePolicy,
}

impl Frame {
    fn pack(m: &PresentationManifest) -> ResultOf<Self> {
        let mut indices: BTreeMap<_, u32> = m
            .offers
            .keys()
            .chain(m.bindings.iter().map(|b| &b.key))
            .map(|key| (key, 0))
            .collect();
        let mut builder = Builder::default();
        let mut slots = Vec::with_capacity(indices.len());
        for (&key, slot) in &mut indices {
            *slot = u32::try_from(slots.len()).map_err(|_| bad("slot overflow"))?;
            let rows = m
                .offers
                .get(key)
                .map(|offers| builder.rows(offers))
                .transpose()?;
            slots.push((key.clone(), rows.map(Rows)));
        }
        let bindings = m
            .bindings
            .iter()
            .map(|b| (b.instance, indices[&b.key]))
            .collect();
        drop(indices);
        Ok(Self {
            slots,
            bindings,
            descriptions: builder.finish()?,
        })
    }

    fn unpack(self, limits: &mut budget::Meter) -> ResultOf<PresentationManifest> {
        if self.slots.windows(2).any(|p| p[0].0 >= p[1].0) {
            return Err(bad("unsorted or duplicate key"));
        }
        let mut reader = Reader::new(self.descriptions, limits)?;
        let mut used = vec![false; self.slots.len()];
        let mut m = PresentationManifest::default();
        limits.charge(
            self.bindings
                .len()
                .checked_mul(size_of::<PresentationBinding>())
                .ok_or_else(|| bad("binding overflow"))?,
        )?;
        m.bindings
            .try_reserve_exact(self.bindings.len())
            .map_err(|_| bad("binding capacity"))?;
        for (instance, slot) in self.bindings {
            let slot = slot as usize;
            let (key, _) = self.slots.get(slot).ok_or_else(|| bad("bad key slot"))?;
            used[slot] = true;
            limits.charge(key.0.len())?;
            m.bindings.push(PresentationBinding {
                instance,
                key: key.clone(),
            });
        }
        for ((key, rows), bound) in self.slots.into_iter().zip(used) {
            if let Some(rows) = rows {
                m.offers.put(key, reader.rows(rows.0)?);
            } else if !bound {
                return Err(bad("unused empty slot"));
            }
        }
        reader.finish()?;
        Ok(m)
    }
}

pub(crate) fn encode_frame(s: &ProjectionSnapshot) -> ResultOf<cbor_core::Value<'static>> {
    if !s.version.supported() {
        return Err(bad("unsupported projection version"));
    }
    if s.version != ProtocolVersion::V1_4 {
        return envelope::value(s);
    }
    validate_presentation(&s.scene, &s.presentation).map_err(|e| bad(&e.to_string()))?;
    envelope::value(&Out {
        version: s.version,
        session: &s.session,
        scene: &s.scene,
        vocabulary: Frame::pack(&s.presentation)?,
        cache_policy: &s.cache_policy,
    })
}

pub(crate) fn decode_frame(
    bytes: &[u8],
    limits: &mut budget::Meter,
) -> ResultOf<ProjectionSnapshot> {
    let Input {
        version,
        session,
        scene,
        presentation,
        vocabulary,
        cache_policy,
    } = limits.decode(bytes.len(), || envelope::strict(bytes))?;
    let presentation = match (version, presentation, vocabulary) {
        (ProtocolVersion::V1_4, None, Some(frame)) => {
            let m = frame.unpack(limits)?;
            validate_presentation(&scene, &m).map_err(|e| bad(&e.to_string()))?;
            m
        },
        (v, old, None) if v.supported() && v != ProtocolVersion::V1_4 => old.unwrap_or_default(),
        _ => return Err(bad("keyframe shape disagrees with version")),
    };
    Ok(ProjectionSnapshot {
        version,
        session,
        scene,
        presentation,
        cache_policy,
    })
}

// Count a dense table in bounded batches using the canonical encoder.
// The skeleton already accounts for one empty array head. Each chunk
// contributes just its items. No serialized field or tag is guessed.
fn extra<T: Serialize>(values: &[T]) -> ResultOf<usize> {
    let mut n = header(values.len())? - 1;
    for chunk in values.chunks(128) {
        let full = envelope::count(&envelope::value(&chunk)?)?;
        add(
            &mut n,
            full.checked_sub(header(chunk.len())?)
                .ok_or_else(|| bad("table header"))?,
        )?;
    }
    Ok(n)
}

pub(crate) fn frame_size(s: &ProjectionSnapshot) -> ResultOf<usize> {
    if !s.version.supported() {
        return Err(bad("unsupported projection version"));
    }
    let t = &s.scene.tables;
    let mut n = extra(&t.sources)?;
    add(&mut n, extra(&t.items)?)?;
    add(&mut n, extra(&t.item_order)?)?;
    add(&mut n, extra(&t.relations)?)?;
    let scene = SceneSnapshot {
        epoch: s.scene.epoch,
        revision: s.scene.revision,
        engine_revision: s.scene.engine_revision.clone(),
        tables: scenotime::SceneTables {
            sources: vec![],
            items: vec![],
            item_order: vec![],
            relations: vec![],
            spaces: t.spaces.clone(),
            frame: t.frame.clone(),
            backdrops: t.backdrops.clone(),
            relation_constraints: t.relation_constraints.clone(),
            arrangement_order: t.arrangement_order.clone(),
            regions: t.regions.clone(),
            folds: t.folds.clone(),
            bounds: t.bounds,
            generation: t.generation,
            unmet_holds: t.unmet_holds.clone(),
            honored_holds: t.honored_holds.clone(),
        },
    };
    let skeleton = if s.version == ProtocolVersion::V1_4 {
        validate_presentation(&s.scene, &s.presentation).map_err(|e| bad(&e.to_string()))?;
        let mut vocabulary = Frame::pack(&s.presentation)?;
        add(&mut n, extra(&vocabulary.slots)?)?;
        add(&mut n, extra(&vocabulary.bindings)?)?;
        vocabulary.slots.clear();
        vocabulary.bindings.clear();
        match &mut vocabulary.descriptions {
            Descriptions::Inline(ps) => {
                add(&mut n, extra(ps)?)?;
                ps.clear();
            },
            Descriptions::Tables {
                actions,
                profiles,
                uses,
            } => {
                add(&mut n, extra(actions)?)?;
                actions.clear();
                add(&mut n, extra(profiles)?)?;
                profiles.clear();
                add(&mut n, extra(uses)?)?;
                uses.clear();
            },
        }
        envelope::value(&Out {
            version: s.version,
            session: &s.session,
            scene: &scene,
            vocabulary,
            cache_policy: &s.cache_policy,
        })?
    } else {
        add(&mut n, extra(&s.presentation.bindings)?)?;
        add(&mut n, header(s.presentation.offers.len())? - 1)?;
        for (key, offers) in &s.presentation.offers {
            add(&mut n, envelope::count(&envelope::value(key)?)?)?;
            add(&mut n, envelope::count(&envelope::value(offers)?)?)?;
        }
        envelope::value(&ProjectionSnapshot {
            version: s.version,
            session: s.session.clone(),
            scene,
            presentation: Default::default(),
            cache_policy: s.cache_policy.clone(),
        })?
    };
    add(&mut n, envelope::count(&skeleton)?)?;
    Ok(n)
}
