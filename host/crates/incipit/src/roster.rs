use crate::forme::{GraphMemberId, SubgraphBinding, SubgraphId, SubgraphKind};
use kernel::graph::{FieldDefinition, FieldExtent, FieldId, RelationTerm};
use kernel::workspace::ids as ws;
use mere::model::RelationSelector;
use mere::profile::intern::TermId;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RosterTab {
    Nodes,
    Links,
    Subgraphs,
    Fields,
}

impl RosterTab {
    pub const ALL: [RosterTab; 4] = [
        RosterTab::Nodes,
        RosterTab::Links,
        RosterTab::Subgraphs,
        RosterTab::Fields,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RosterTab::Nodes => "Nodes",
            RosterTab::Links => "Links",
            RosterTab::Subgraphs => "Subgraphs",
            RosterTab::Fields => "Fields",
        }
    }

    pub fn empty_label(self) -> &'static str {
        match self {
            RosterTab::Nodes => "No nodes yet",
            RosterTab::Links => "No relations yet",
            RosterTab::Subgraphs => "No subgraphs yet",
            RosterTab::Fields => "No fields yet",
        }
    }
}

impl Default for RosterTab {
    fn default() -> Self {
        Self::Nodes
    }
}

pub fn relate_picker_label(id: TermId) -> &'static str {
    kernel::workspace::relation_short_label(Some(id))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RosterRow {
    pub member: GraphMemberId,
    pub title: String,
    pub url: String,
    pub content_type: Option<String>,
    pub section_header: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkRow {
    pub from: GraphMemberId,
    pub to: GraphMemberId,
    pub assertion_id: String,
    pub source_title: Arc<str>,
    pub source_url: Arc<str>,
    pub target_title: Arc<str>,
    pub target_url: Arc<str>,
    pub direction_label: &'static str,
    pub family: TermId,
    pub family_label: &'static str,
    pub kind_label: &'static str,
    pub source_label: Option<String>,
    pub selector: RelationSelector,
    pub editable: bool,
    pub starts_bundle: bool,
}

#[derive(Clone)]
pub struct SubgraphRow {
    pub id: SubgraphId,
    pub kind_label: String,
    pub binding_label: String,
    pub member_count: usize,
    pub selectors_label: String,
    pub drift_label: String,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldRow {
    pub id: FieldId,
    pub name: String,
    pub rule_label: String,
    pub extent_label: String,
    pub hidden: bool,
    pub selected: bool,
    pub strength: f32,
}

#[derive(Clone)]
pub struct SubgraphRowInput {
    pub id: SubgraphId,
    pub kind: Option<SubgraphKind>,
    pub binding: SubgraphBinding,
    pub member_count: usize,
    pub added_count: usize,
    pub removed_count: usize,
    pub selected: bool,
}

#[derive(Clone)]
pub struct NodeRowInput {
    pub member: GraphMemberId,
    pub title: String,
    pub url: String,
    pub content_type: Option<String>,
}

#[derive(Clone)]
pub struct LinkRowInput {
    pub from: GraphMemberId,
    pub to: GraphMemberId,
    pub assertion_id: String,
    pub source_title: Arc<str>,
    pub source_url: Arc<str>,
    pub target_title: Arc<str>,
    pub target_url: Arc<str>,
    pub kind: RelationTerm,
    pub source_label: Option<String>,
    pub editable: bool,
}

#[derive(Clone)]
pub struct FieldRowInput {
    pub id: FieldId,
    pub name: Option<String>,
    pub definition: FieldDefinition,
    pub extent: FieldExtent,
    pub hidden: bool,
    pub selected: bool,
    pub strength: f32,
}

pub fn build_node_rows(inputs: Vec<NodeRowInput>) -> Vec<RosterRow> {
    let mut rows: Vec<RosterRow> = inputs
        .into_iter()
        .map(|input| RosterRow {
            member: input.member,
            title: input.title,
            url: input.url,
            content_type: input.content_type,
            section_header: None,
        })
        .collect();
    rows.sort_by_cached_key(|row| {
        (
            content_bucket(row.content_type.as_deref()).0,
            row.title.to_lowercase(),
        )
    });
    let mut current: Option<u8> = None;
    for row in &mut rows {
        let (ord, label) = content_bucket(row.content_type.as_deref());
        if current != Some(ord) {
            current = Some(ord);
            row.section_header = Some(label);
        }
    }
    rows
}

pub fn build_link_rows(inputs: Vec<LinkRowInput>) -> Vec<LinkRow> {
    let ranks = title_ranks(&inputs);
    let mut order: Vec<_> = inputs
        .iter()
        .enumerate()
        .map(|(at, input)| {
            let ends = (ranks[&*input.source_title], ranks[&*input.target_title]);
            let kind = (input.kind.family(), relation_kind_label(&input.kind));
            (ends, kind, at)
        })
        .collect();
    order.sort_unstable_by(|a, b| {
        (a.0, a.1)
            .cmp(&(b.0, b.1))
            .then_with(|| inputs[a.2].assertion_id.cmp(&inputs[b.2].assertion_id))
            .then(a.2.cmp(&b.2))
    });
    drop(ranks);
    let mut inputs: Vec<_> = inputs.into_iter().map(Some).collect();
    let mut last: Option<(GraphMemberId, GraphMemberId)> = None;
    order
        .into_iter()
        .filter_map(|(_, (family, kind_label), at)| {
            let input = inputs[at].take()?;
            let bundle = Some((input.from, input.to));
            let starts_bundle = last != bundle;
            last = bundle;
            Some(LinkRow {
                from: input.from,
                to: input.to,
                assertion_id: input.assertion_id,
                source_title: input.source_title,
                source_url: input.source_url,
                target_title: input.target_title,
                target_url: input.target_url,
                direction_label: "->",
                family,
                family_label: edge_family_label(family),
                kind_label,
                source_label: input.source_label,
                selector: relation_selector(&input.kind),
                editable: input.editable,
                starts_bundle,
            })
        })
        .collect()
}

fn title_ranks(inputs: &[LinkRowInput]) -> HashMap<&str, usize> {
    let mut lowered: HashMap<&str, String> = HashMap::new();
    for input in inputs {
        for title in [&*input.source_title, &*input.target_title] {
            lowered.entry(title).or_insert_with(|| title.to_lowercase());
        }
    }
    let order: HashMap<&str, usize> = lowered
        .values()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .enumerate()
        .map(|(rank, title)| (title, rank))
        .collect();
    lowered
        .iter()
        .map(|(title, lower)| (*title, order[lower.as_str()]))
        .collect()
}

pub fn build_subgraph_rows(inputs: Vec<SubgraphRowInput>) -> Vec<SubgraphRow> {
    inputs
        .into_iter()
        .map(|input| SubgraphRow {
            id: input.id,
            kind_label: subgraph_kind_label(input.kind.as_ref()),
            binding_label: subgraph_binding_label(&input.binding).to_string(),
            member_count: input.member_count,
            selectors_label: subgraph_binding_selectors_label(&input.binding),
            drift_label: subgraph_drift_label(
                &input.binding,
                input.added_count,
                input.removed_count,
            ),
            selected: input.selected,
        })
        .collect()
}

pub fn build_field_rows(inputs: Vec<FieldRowInput>) -> Vec<FieldRow> {
    let mut rows: Vec<FieldRow> = inputs
        .into_iter()
        .map(|input| FieldRow {
            id: input.id,
            name: display_field_name(input.name.as_deref(), input.id),
            rule_label: field_definition_label(&input.definition).to_string(),
            extent_label: field_extent_label(&input.extent),
            hidden: input.hidden,
            selected: input.selected,
            strength: input.strength,
        })
        .collect();
    rows.sort_by_cached_key(|row| (!row.selected, row.name.to_lowercase(), row.id.as_uuid()));
    rows
}

pub fn content_bucket(content_type: Option<&str>) -> (u8, &'static str) {
    const FEEDS: [&str; 3] = [
        "application/rss+xml",
        "application/atom+xml",
        "application/feed+json",
    ];
    const MENUS: [&str; 4] = [
        "application/gopher-menu",
        "application/x-nex",
        "application/x-guppy",
        "text/x-finger",
    ];
    let Some(content_type) = content_type else {
        return (3, "Unknown");
    };
    let base = content_type.split(';').next().unwrap_or_default().trim();
    let is_any = |kinds: &[&str]| kinds.iter().any(|kind| base.eq_ignore_ascii_case(kind));
    if is_any(&FEEDS) {
        (1, "Feeds")
    } else if is_any(&MENUS) {
        (2, "Menus")
    } else {
        (0, "Documents")
    }
}

pub fn relation_selector(kind: &RelationTerm) -> RelationSelector {
    kind.selector()
}

pub fn edge_family_label(family: TermId) -> &'static str {
    kernel::workspace::family_label(family).unwrap_or("Relation")
}

pub fn subgraph_kind_label(kind: Option<&SubgraphKind>) -> String {
    match kind {
        Some(SubgraphKind::Ego { radius }) => format!("Ego r{radius}"),
        Some(SubgraphKind::Corridor) => "Corridor".to_string(),
        Some(SubgraphKind::Component) => "Component".to_string(),
        Some(SubgraphKind::Loop) => "Loop".to_string(),
        Some(SubgraphKind::Frontier) => "Frontier".to_string(),
        Some(SubgraphKind::Facet) => "Facet".to_string(),
        Some(SubgraphKind::Session) => "Session".to_string(),
        Some(SubgraphKind::Bridge) => "Bridge".to_string(),
        Some(SubgraphKind::WorkbenchCorrespondence) => "Workbench".to_string(),
        Some(SubgraphKind::Sparql { .. }) => "Saved query".to_string(),
        None => "Subgraph".to_string(),
    }
}

pub fn subgraph_binding_label(binding: &SubgraphBinding) -> &'static str {
    match binding {
        SubgraphBinding::UnlinkedSession => "Session",
        SubgraphBinding::Linked { .. } => "Linked",
        SubgraphBinding::Branched { .. } => "Branched",
    }
}

pub fn subgraph_binding_selectors_label(binding: &SubgraphBinding) -> String {
    let selectors = match binding {
        SubgraphBinding::Linked { spec } => &spec.selectors,
        SubgraphBinding::Branched { parent_spec, .. } => &parent_spec.selectors,
        SubgraphBinding::UnlinkedSession => return "all relations".to_string(),
    };
    if selectors.is_empty() {
        "all relations".to_string()
    } else {
        selectors.join(", ")
    }
}

pub fn field_definition_label(definition: &FieldDefinition) -> &'static str {
    match definition {
        FieldDefinition::Scalar(_) => "Scalar",
        FieldDefinition::Vector(_) => "Vector",
    }
}

pub fn field_extent_label(extent: &FieldExtent) -> String {
    match extent {
        FieldExtent::Global => "Global".to_string(),
        FieldExtent::Region {
            min_x,
            min_y,
            max_x,
            max_y,
        } => format!(
            "Region {:.0},{:.0} - {:.0},{:.0}",
            min_x, min_y, max_x, max_y
        ),
        FieldExtent::AttachedToNode(id) => format!("Attached {}", short_id(*id)),
        FieldExtent::Polygon { points } => format!("Polygon ({} pts)", points.len()),
    }
}

pub fn short_id(id: impl ToString) -> String {
    id.to_string().chars().take(8).collect()
}

pub fn display_field_name(name: Option<&str>, id: FieldId) -> String {
    match name {
        Some(name) => name.to_string(),
        None => format!("Field {}", short_id(id.as_uuid())),
    }
}

pub fn relation_kind_label(kind: &RelationTerm) -> &'static str {
    let id = if kind.is_traversal() {
        Some(ws::REL_TRAVERSAL)
    } else {
        kind.id()
    };
    kernel::workspace::relation_short_label(id)
}

fn subgraph_drift_label(
    binding: &SubgraphBinding,
    added_count: usize,
    removed_count: usize,
) -> String {
    if added_count > 0 || removed_count > 0 {
        format!("+{added_count} -{removed_count}")
    } else if matches!(binding, SubgraphBinding::Linked { .. }) {
        "clean".to_string()
    } else {
        "manual".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_bucket_groups_known_content_shapes() {
        assert_eq!(content_bucket(None), (3, "Unknown"));
        assert_eq!(content_bucket(Some("application/rss+xml")), (1, "Feeds"));
        assert_eq!(
            content_bucket(Some("application/gopher-menu")),
            (2, "Menus")
        );
        assert_eq!(
            content_bucket(Some("text/html; charset=utf-8")),
            (0, "Documents")
        );
    }

    #[test]
    fn build_node_rows_sorts_and_marks_section_headers() {
        let rows = build_node_rows(vec![
            NodeRowInput {
                member: GraphMemberId::from_u128(1),
                title: "Zeta".to_string(),
                url: "https://zeta.test".to_string(),
                content_type: Some("text/html".to_string()),
            },
            NodeRowInput {
                member: GraphMemberId::from_u128(2),
                title: "Alpha".to_string(),
                url: "https://alpha.test".to_string(),
                content_type: Some("application/rss+xml".to_string()),
            },
        ]);
        assert_eq!(rows[0].title, "Zeta");
        assert_eq!(rows[0].section_header, Some("Documents"));
        assert_eq!(rows[1].title, "Alpha");
        assert_eq!(rows[1].section_header, Some("Feeds"));
    }

    #[test]
    fn roster_keeps_same_kind_assertions_distinct_and_uses_source_editability() {
        let from = GraphMemberId::from_u128(11);
        let to = GraphMemberId::from_u128(22);
        let rows = build_link_rows(vec![
            LinkRowInput {
                from,
                to,
                assertion_id: "generated-reason-02".to_string(),
                source_title: "From".into(),
                source_url: "https://from.test".into(),
                target_title: "To".into(),
                target_url: "https://to.test".into(),
                kind: kernel::graph::RelationTerm::of(
                    mere::profile::core::ids::REL_CONTAINMENT_COLLECTION_MEMBER,
                ),
                source_label: Some("second reason".to_string()),
                editable: false,
            },
            LinkRowInput {
                from,
                to,
                assertion_id: "personal-reason-01".to_string(),
                source_title: "From".into(),
                source_url: "https://from.test".into(),
                target_title: "To".into(),
                target_url: "https://to.test".into(),
                kind: kernel::graph::RelationTerm::of(
                    mere::profile::core::ids::REL_CONTAINMENT_COLLECTION_MEMBER,
                ),
                source_label: Some("first reason".to_string()),
                editable: true,
            },
        ]);

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].assertion_id, "generated-reason-02");
        assert!(!rows[0].editable);
        assert_eq!(rows[1].assertion_id, "personal-reason-01");
        assert!(rows[1].editable);
        assert_eq!(rows[0].selector, rows[1].selector);
    }

    #[test]
    fn link_rows_order_by_titles_without_case_and_group_each_pair() {
        let link = |from: u128, to: u128, source: &str, target: &str, id: &str| LinkRowInput {
            from: GraphMemberId::from_u128(from),
            to: GraphMemberId::from_u128(to),
            assertion_id: id.to_string(),
            source_title: source.into(),
            source_url: "https://source.test".into(),
            target_title: target.into(),
            target_url: "https://target.test".into(),
            kind: kernel::graph::RelationTerm::of(
                mere::profile::core::ids::REL_CONTAINMENT_COLLECTION_MEMBER,
            ),
            source_label: None,
            editable: false,
        };
        let rows = build_link_rows(vec![
            link(1, 2, "beta", "Alpha", "1"),
            link(3, 2, "Alpha", "gamma", "4"),
            link(1, 4, "beta", "alpine", "2"),
            link(3, 2, "Alpha", "gamma", "3"),
            link(5, 2, "alpha", "Beta", "5"),
        ]);
        let order: Vec<_> = rows
            .iter()
            .map(|row| (row.assertion_id.as_str(), row.starts_bundle))
            .collect();
        assert_eq!(
            order,
            [("5", true), ("3", true), ("4", false), ("1", true), ("2", true)]
        );
    }
}
