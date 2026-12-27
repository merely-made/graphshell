use hest::EffectClass;
use inker::PresentationDeclaration;
use inker::presentation::Presents;
use serde::{Deserialize, Serialize};

use super::types::{ModActivationError, ModExtensionRecord};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContributionKind {
    Presentation,
    PaneAdapter,
    Pane,
    Servitor,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Contribution {
    Presentation(PresentationDeclaration),
    PaneAdapter { id: String },
    Pane { id: String },
    Servitor { id: String },
    Command {
        id: String,
        label: String,
        effect: EffectClass,
        source: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<String>,
    },
}

impl Contribution {
    pub fn kind(&self) -> ContributionKind {
        match self {
            Self::Presentation(_) => ContributionKind::Presentation,
            Self::PaneAdapter { .. } => ContributionKind::PaneAdapter,
            Self::Pane { .. } => ContributionKind::Pane,
            Self::Servitor { .. } => ContributionKind::Servitor,
            Self::Command { .. } => ContributionKind::Command,
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Presentation(declaration) => &declaration.id,
            Self::PaneAdapter { id }
            | Self::Pane { id }
            | Self::Servitor { id }
            | Self::Command { id, .. } => id,
        }
    }
}

pub(super) fn undeclared_record<'a>(
    contributes: &[Contribution],
    records: &'a [ModExtensionRecord],
) -> Option<&'a ModExtensionRecord> {
    let presentations = || {
        contributes
            .iter()
            .filter_map(|contribution| match contribution {
                Contribution::Presentation(declaration) => Some(declaration),
                _ => None,
            })
    };
    let presented = |wanted: &str, list: fn(&Presents) -> &Vec<String>| {
        presentations().any(|declaration| {
            list(&declaration.presents)
                .iter()
                .any(|have| have.eq_ignore_ascii_case(wanted))
        })
    };
    records.iter().find(|record| !match record {
        ModExtensionRecord::ProtocolScheme { scheme, .. } => {
            presented(scheme, |presents| &presents.schemes)
        },
        ModExtensionRecord::PresentationContentType { content_type, .. } => {
            presented(content_type, |presents| &presents.content_types)
        },
        ModExtensionRecord::PresentationExtension { extension, .. } => {
            presented(extension.trim_start_matches('.'), |presents| {
                &presents.extensions
            })
        },
        ModExtensionRecord::PresentationReaches {
            presentation_id, ..
        } => presentations().any(|declaration| declaration.id == *presentation_id),
        ModExtensionRecord::Action { .. }
        | ModExtensionRecord::IndexProvider { .. }
        | ModExtensionRecord::Lens { .. }
        | ModExtensionRecord::Theme { .. }
        | ModExtensionRecord::WasmRuntime { .. } => true,
    })
}

pub(super) fn verify_records(
    mod_id: &str,
    contributes: &[Contribution],
    records: Vec<ModExtensionRecord>,
) -> Result<Vec<ModExtensionRecord>, ModActivationError> {
    match undeclared_record(contributes, &records).cloned() {
        Some(record) => Err(ModActivationError::undeclared(mod_id, record, records)),
        None => Ok(records),
    }
}
