use super::*;
pub(super) async fn snapshot(
    page: &Page,
    reservoir: Option<ResidentReservoir>,
    routes: Option<&MereRoutes>,
) -> Frame {
    let records = match reservoir.as_ref() {
        Some(reservoir) => reservoir.meres().await.ok(),
        None => None,
    };
    let Page::Focus(focus) = page else {
        let homes = match reservoir {
            Some(owner) => owner.homes().await.unwrap_or_default(),
            None => vec![],
        };
        return Frame::Browse(records.map(|rows| {
            rows.into_iter()
                .map(|m| CatalogEntry {
                    home: homes
                        .iter()
                        .find(|h| h.id.partition(m.persona, &m.domain) == m.id)
                        .map(|h| format!("{} · {}", h.name, &h.id.0.to_string()[..8])),
                    domain: m.domain,
                    id: m.id,
                })
                .collect()
        }));
    };
    let mut apps = None;
    let mut people = focus.graph.map(|_| ("this graph".into(), None));
    let mut available = false;
    if let (Some(mere), Some(routes)) = (
        records
            .as_ref()
            .and_then(|rows| rows.iter().find(|m| matches_focus(focus, m))),
        routes,
    ) {
        apps = routes.owner_panel_apps(mere).await.ok().map(|rows| {
            rows.into_iter()
                .map(|r| {
                    format!(
                        "{} ({})",
                        r.application,
                        match (r.explicit, r.ambient) {
                            (true, true) => "direct and ambient",
                            (false, true) => "ambient",
                            _ => "direct",
                        }
                    )
                })
                .collect()
        });
        available = apps.is_some();
        if let Some(id) = focus.graph
            && let Ok(graph) = routes.owner_panel_graph(mere, id).await
        {
            people = Some((
                graph.name,
                Some(
                    graph
                        .guest
                        .into_iter()
                        .map(|(who, edit)| {
                            format!("{who} ({})", if edit { "can edit" } else { "can read" })
                        })
                        .collect(),
                ),
            ));
        }
    }
    Frame::Focus {
        focus: focus.clone(),
        apps,
        people,
        available,
    }
}
