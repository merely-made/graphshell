// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The compact owner window. Only the owner renders this data. Launching
//! applications supply a focus hint, never the displayed grants.

use crate::MereViewElement;
use cambium::{button, el};

/// Each section is read independently. An empty resolved section and a failed
/// read produce different text, including after a vault lock or disconnection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessList {
    Available(Vec<String>),
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusedMere {
    pub domain: String,
    pub available: bool,
    pub apps: AccessList,
    pub graph: Option<(String, AccessList)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    Browse,
    OpenFullView,
    OpenTurnstone,
}

pub fn access_panel<State: 'static>(
    focused: Option<&FocusedMere>,
    act: impl Fn(&mut State, PanelAction) + Clone + 'static,
) -> MereViewElement<State, ()> {
    let mut body: Vec<MereViewElement<State, ()>> = Vec::new();
    if let Some(mere) = focused {
        body.push(Box::new(el("h2", mere.domain.clone())));
        body.push(list(
            "Apps with access to this mere",
            &mere.apps,
            "No apps have access.",
        ));
        if let Some((name, people)) = &mere.graph {
            body.push(list(
                &format!("People with co-op access to {name}"),
                people,
                "No current guest invitation.",
            ));
        } else if mere.available {
            body.push(Box::new(el("p", "Open a graph to see its guest invitations.")));
        }
        if mere.available {
            let open = act.clone();
            body.push(Box::new(button(
                "Open full Mere view",
                move |s: &mut State, _| open(s, PanelAction::OpenFullView),
            )));
            let launch = act.clone();
            body.push(Box::new(button("Open in Turnstone", move |s: &mut State, _| {
                launch(s, PanelAction::OpenTurnstone)
            })));
        }
    } else {
        body.push(Box::new(el("p", "No active mere".to_owned())));
    }
    body.push(Box::new(button("Browse meres", move |s: &mut State, _| {
        act(s, PanelAction::Browse)
    })));
    Box::new(
        el("section", body)
            .attr("aria-label", "Mere")
            .attr("class", "mere-access-panel"),
    )
}

fn list<State: 'static>(
    heading: &str,
    access: &AccessList,
    empty: &str,
) -> MereViewElement<State, ()> {
    let content: MereViewElement<State, ()> = match access {
        AccessList::Unavailable => Box::new(el("p", "Access information unavailable".to_owned())),
        AccessList::Available(rows) if rows.is_empty() => Box::new(el("p", empty.to_owned())),
        AccessList::Available(rows) => Box::new(el(
            "ul",
            rows.iter()
                .map(|row| el("li", row.clone()))
                .collect::<Vec<_>>(),
        )),
    };
    Box::new(el("section", (el("h3", heading.to_owned()), content)))
}
