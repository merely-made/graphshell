// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use kernel::graph::{Graph, RelationKey};
use mere::model::{GraphStratum, SemanticStatement};
use uuid::Uuid;

use crate::access_inspection::access_summary;

use super::{
    LinkHistoryEntry, LinkHistoryInspection, LinkOwner, LinkTarget, SourceEndpoint,
    StatementInspection, kernel_coverage, owner,
};
/// Explicit retained-history view for a displayed pair. The default
/// [`inspect_link`] remains held-only.
pub fn inspect_link_history(
    graph: &Graph,
    target: LinkTarget,
) -> Result<LinkHistoryInspection, String> {
    inspect_link_history_with_source(
        graph,
        target,
        scenograph::link::LinkSource::Unavailable {
            reason: "Graphshell receives a kernel graph without its owning source authority or public revision".into(),
        },
    )
}

/// Read held and withdrawn relation assertions retained in this supplied
/// graph snapshot. This does not replay a session journal or authorize writes.
pub fn inspect_link_history_with_source(
    graph: &Graph,
    target: LinkTarget,
    source: scenograph::link::LinkSource,
) -> Result<LinkHistoryInspection, String> {
    let first = access_summary(graph, target.first)?.1;
    let second = access_summary(graph, target.second)?.1;
    let mut notes = Vec::new();
    for member in [target.first, target.second] {
        let key = graph
            .get_node_key_by_id(member)
            .expect("access resolved above");
        match graph.shown_resource_id(key) {
            Some(id) if graph.resource(id).is_some() => {},
            Some(id) => notes.push(format!("The recorded Resource {id} is not held here")),
            None => notes.push(format!(
                "No Resource association is recorded for access {member}"
            )),
        }
    }
    let reading = cartography::canvas::link_reading::read_link_history(
        graph,
        target.first,
        target.second,
        source,
    )?;
    let mut entries = Vec::new();
    for link in reading.links {
        let stratum = match link.key.stratum {
            scenograph::link::LinkStratum::Surface => GraphStratum::Surface,
            scenograph::link::LinkStratum::Resource => GraphStratum::Resource,
        };
        for bucket in link.buckets {
            let displayed_from = bucket
                .displayed_from
                .parse()
                .map_err(|_| "Invalid displayed source identity")?;
            let displayed_to = bucket
                .displayed_to
                .parse()
                .map_err(|_| "Invalid displayed target identity")?;
            let source_from = bucket
                .source_from
                .id
                .parse()
                .map_err(|_| "Invalid source endpoint identity")?;
            let source_to = bucket
                .source_to
                .id
                .parse()
                .map_err(|_| "Invalid target endpoint identity")?;
            for assertion in bucket.assertions {
                entries.push(LinkHistoryEntry {
                    displayed_from,
                    displayed_to,
                    owner: LinkOwner {
                        stratum,
                        from: SourceEndpoint {
                            id: source_from,
                            address: bucket.source_from.address.clone(),
                        },
                        to: SourceEndpoint {
                            id: source_to,
                            address: bucket.source_to.address.clone(),
                        },
                    },
                    assertion,
                });
            }
        }
    }
    entries.sort_by(|a, b| {
        let a_assertion = &a.assertion;
        let b_assertion = &b.assertion;
        let time_order = match (a_assertion.first_asserted_ms, b_assertion.first_asserted_ms) {
            (Some(a), Some(b)) => a.cmp(&b),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        time_order
            .then_with(|| a_assertion.id.cmp(&b_assertion.id))
            .then_with(|| {
                let order = |stratum| match stratum {
                    GraphStratum::Resource => 0,
                    GraphStratum::Surface => 1,
                };
                order(a.owner.stratum).cmp(&order(b.owner.stratum))
            })
            .then_with(|| a.owner.from.id.cmp(&b.owner.from.id))
            .then_with(|| a.owner.to.id.cmp(&b.owner.to.id))
            .then_with(|| a.displayed_from.cmp(&b.displayed_from))
            .then_with(|| a.displayed_to.cmp(&b.displayed_to))
    });
    let coverage = kernel_coverage(reading.coverage)?;
    Ok(LinkHistoryInspection {
        first,
        second,
        source: reading.source,
        entries,
        notes,
        coverage,
    })
}

/// Re-resolve the exact held assertion independently of the displayed pair.
/// Resource assertions remain inspectable after an access changes its binding.
pub fn inspect_statement(graph: &Graph, statement_id: &str) -> Result<StatementInspection, String> {
    let (key, statement) = graph
        .find_held_assertion(statement_id)
        .ok_or_else(|| format!("Assertion {statement_id} is no longer held here"))?;
    let source = match key {
        RelationKey::Resource(key) => {
            let (_, from, to, _) = graph
                .resource_relations()
                .find(|(held, _, _, _)| *held == key)
                .ok_or("The assertion's Resource endpoints are unavailable")?;
            owner(graph, GraphStratum::Resource, from, to)
        },
        RelationKey::Surface(_) => {
            // Surface rows precede lifted Resource rows; the matching statement
            // necessarily supplies a row. This does not infer current placement.
            let (_, row) = graph
                .projected_relations()
                .find(|(held, _)| *held == key)
                .ok_or("The assertion's access endpoints are unavailable")?;
            owner(
                graph,
                GraphStratum::Surface,
                graph
                    .get_node(row.from)
                    .ok_or("The assertion's source access is unavailable")?
                    .id,
                graph
                    .get_node(row.to)
                    .ok_or("The assertion's target access is unavailable")?
                    .id,
            )
        },
    };
    Ok(StatementInspection {
        owner: source,
        statement: statement.into(),
    })
}

/// Re-resolve a held statement within its exact directed owner. This is the
/// safe follow-through for a source-bound UI action: equal statement IDs in
/// another direction or stratum cannot retarget the inspection.
///
/// Identical retained copies of one ID within the requested owner collapse to
/// one result. Conflicting copies in that same owner fail closed rather than
/// selecting whichever bucket happens to iterate first.
pub fn inspect_statement_at_owner(
    graph: &Graph,
    statement_id: &str,
    stratum: GraphStratum,
    from: Uuid,
    to: Uuid,
) -> Result<StatementInspection, String> {
    let requested_owner = owner(graph, stratum, from, to);
    let mut found: Option<SemanticStatement> = None;

    let mut consider = |statement: &SemanticStatement| -> Result<(), String> {
        if statement.statement_id != statement_id {
            return Ok(());
        }
        if let Some(previous) = &found {
            if previous != statement {
                return Err(format!(
                    "Conflicting retained copies of assertion {statement_id} in the requested owner"
                ));
            }
        } else {
            found = Some(statement.clone());
        }
        Ok(())
    };

    match stratum {
        GraphStratum::Surface => {
            if let Some((from_key, to_key)) = graph
                .get_node_key_by_id(from)
                .zip(graph.get_node_key_by_id(to))
            {
                for (_, _, target, payload) in graph.surface_outgoing_relation_buckets(from_key) {
                    if target != to_key {
                        continue;
                    }
                    for statement in payload.assertions() {
                        consider(statement)?;
                    }
                }
            }
        },
        GraphStratum::Resource => {
            for (_, source, target, payload) in graph.resource_relations() {
                if (source, target) != (from, to) {
                    continue;
                }
                for statement in payload.assertions() {
                    consider(statement)?;
                }
            }
        },
    }

    let statement = found.filter(SemanticStatement::is_held).ok_or_else(|| {
        format!(
            "Assertion {statement_id} is not held for the requested {stratum:?} owner {from} -> {to}"
        )
    })?;
    Ok(StatementInspection {
        owner: requested_owner,
        statement: (&statement).into(),
    })
}
