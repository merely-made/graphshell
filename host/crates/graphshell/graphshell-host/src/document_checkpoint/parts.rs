use super::*;
use eidetic::{Hash, SchemaRef};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceLayout {
    pub entry: String,
    pub required: BTreeMap<String, SchemaRef>,
    pub assets: BTreeMap<String, SchemaRef>,
}

impl SourceLayout {
    fn check(&self, source: &Source, assets: &BTreeMap<String, Part>) -> Result<(), String> {
        source.validate()?;
        if self.entry != source.entry || !self.required.contains_key(&self.entry) {
            return Err("document entry point changed".into());
        }
        for (requirements, parts) in [(&self.required, &source.parts), (&self.assets, assets)] {
            for (role, expected) in requirements {
                if parts.get(role).map(|p| &p.schema) != Some(expected) {
                    return Err(format!("missing or incompatible document member: {role}"));
                }
            }
        }
        Ok(())
    }
}

pub struct DocumentParts<'a> {
    pub revision: &'a Revision,
    pub layout: &'a SourceLayout,
    pub metadata_dirty: bool,
}

pub struct FrozenParts {
    pub source: Source,
    pub baseline: Baseline,
    pub owned_facets: BTreeMap<String, Part>,
    pub assets: BTreeMap<String, Part>,
    pub context: Context,
}

impl Producer for DocumentParts<'_> {
    type ReadOnly = FrozenParts;
    fn snapshot(&self) -> Result<Revision, String> {
        self.layout
            .check(&self.revision.working, &self.revision.assets)?;
        Ok(self.revision.clone())
    }
    fn metadata_dirty(&self) -> bool {
        self.metadata_dirty
    }
    fn historical(&self, kept: &Historical) -> Result<Self::ReadOnly, String> {
        let c = kept.capture();
        let binding = &self.revision.showing.binding;
        if c.binding.document != binding.document
            || c.binding.domain != binding.domain
            || c.binding.format != binding.format
        {
            return Err("incompatible historical document".into());
        }
        self.layout.check(&c.working, &c.assets)?;
        Ok(FrozenParts {
            source: c.working.clone(),
            baseline: c.baseline.clone(),
            owned_facets: c.owned_facets.clone(),
            assets: c.assets.clone(),
            context: c.context.clone(),
        })
    }
}

#[derive(PartialEq)]
pub(super) struct Witness {
    working: Hash,
    saved: Option<Hash>,
    facets: BTreeMap<String, (SchemaRef, Hash)>,
    assets: BTreeMap<String, (SchemaRef, Hash)>,
}

impl Witness {
    pub(super) fn new(
        working: &Source,
        baseline: &Baseline,
        facets: &BTreeMap<String, Part>,
        assets: &BTreeMap<String, Part>,
    ) -> Result<Self, String> {
        let working = working.digest()?;
        let saved = match baseline {
            Baseline::NeverSaved => None,
            Baseline::SameAsWorking => Some(working),
            Baseline::Distinct(source) => Some(source.digest()?),
        };
        let index = |parts: &BTreeMap<String, Part>| {
            parts
                .iter()
                .map(|(name, p)| (name.clone(), (p.schema, Hash::of(&p.bytes))))
                .collect()
        };
        Ok(Self {
            working,
            saved,
            facets: index(facets),
            assets: index(assets),
        })
    }
}
