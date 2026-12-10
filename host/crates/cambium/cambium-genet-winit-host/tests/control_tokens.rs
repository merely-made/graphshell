// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Control tokens through the real retained host's layout: Tabard's density
//! seed moves the shell, the title bar and the workspace controls; with no
//! theme sheet they keep their earlier sizes; an override wins over both.

use cambium::control_tokens::control_token_overrides;
use cambium::{INSTRUMENT_CSS, SHELL_CSS, TITLE_BAR_CSS, TitleBarSlot, el, title_bar};
use cambium_genet_winit_host::Harness;
use genet_scripted_dom::{NodeId, ScriptedDom};
use layout_dom_api::{LayoutDom, LocalName, Namespace};
use tabard::measures::{Density, Measures};

struct App;

type Child = TitleBarSlot<App>;
type Logic = fn(&App) -> Child;
type TestHost = Harness<App, Logic, Child>;

fn root(_: &App) -> Child {
    Box::new(
        el(
            "div",
            (
                title_bar(
                    Box::new(el("span", "T")),
                    Box::new(el("span", "Title")),
                    Box::new(el("span", "")),
                    Box::new(el("span", "")),
                ),
                el("button", "Read")
                    .attr("id", "shell-control")
                    .attr("class", "shell-control"),
                el(
                    "div",
                    el("div", el("button", "Split").attr("id", "workspace-button"))
                        .attr("class", "workspace-controls"),
                )
                .attr("class", "instrument-workspace"),
            ),
        )
        .attr("id", "fixture-root"),
    )
}

fn harness(theme_css: &str) -> TestHost {
    let sheet = format!(
        "{theme_css}\n{TITLE_BAR_CSS}\n{SHELL_CSS}\n{INSTRUMENT_CSS}\n\
         #fixture-root {{ width:600px; height:400px; }}\n\
         #shell-control, #workspace-button {{ display:block; }}\n"
    );
    let mut host = Harness::with_commands(sheet, root as Logic, |_| App);
    host.layout_at(600.0, 400.0);
    host
}

fn node_with_attr(dom: &ScriptedDom, node: NodeId, attribute: &str, value: &str) -> Option<NodeId> {
    if dom.attribute(node, &Namespace::from(""), &LocalName::from(attribute)) == Some(value) {
        return Some(node);
    }
    dom.dom_children(node)
        .find_map(|child| node_with_attr(dom, child, attribute, value))
}

fn height(host: &TestHost, attribute: &str, value: &str) -> f32 {
    let node = {
        let dom = host.runner().dom();
        let dom = dom.borrow();
        node_with_attr(&dom, host.runner().root(), attribute, value)
            .unwrap_or_else(|| panic!("missing {attribute}={value}"))
    };
    host.painted_rect(node).unwrap().3
}

/// Title bar, shell control and workspace button heights.
fn heights(theme_css: &str) -> [f32; 3] {
    let host = harness(theme_css);
    [
        height(&host, "class", "cambium-title-bar"),
        height(&host, "id", "shell-control"),
        height(&host, "id", "workspace-button"),
    ]
}

fn measures(density: Density) -> String {
    Measures {
        density,
        ..Measures::default()
    }
    .css_custom_properties()
}

#[test]
fn the_density_seed_moves_all_three_control_families() {
    let [compact, regular, roomy] = Density::ALL.map(|density| heights(&measures(density)));
    for family in 0..3 {
        assert!(
            compact[family] < regular[family] && regular[family] < roomy[family],
            "family {family}: {compact:?} {regular:?} {roomy:?}"
        );
    }
    // The title bar is a bar (control step 3), a shell control a row (step 2).
    for (density, measured) in Density::ALL.into_iter().zip([compact, regular, roomy]) {
        let control = Measures {
            density,
            ..Measures::default()
        }
        .control();
        assert!((measured[0] - f32::from(control[2])).abs() < 0.6, "{measured:?}");
        assert!((measured[1] - f32::from(control[1])).abs() < 0.6, "{measured:?}");
    }
}

#[test]
fn without_a_theme_sheet_controls_keep_their_earlier_sizes() {
    let [title_bar, shell_control, _] = heights("");
    assert!((title_bar - 36.0).abs() < 0.6, "{title_bar}");
    assert!((shell_control - 28.0).abs() < 0.6, "{shell_control}");
}

#[test]
fn a_legacy_variable_beats_the_theme_and_an_override_beats_both() {
    let theme = measures(Density::Roomy);
    let legacy = format!(
        "{theme}\n#fixture-root {{ --titlebar-min-height:50px; --shell-control-size:40px; }}"
    );
    let [title_bar, shell_control, _] = heights(&legacy);
    assert!((title_bar - 50.0).abs() < 0.6, "{title_bar}");
    assert!((shell_control - 40.0).abs() < 0.6, "{shell_control}");

    let overrides = control_token_overrides(
        "#fixture-root",
        [
            ("title-bar-min-height", "60px"),
            ("shell-control-min-height", "52px"),
        ],
    )
    .unwrap();
    let [title_bar, shell_control, _] = heights(&format!("{legacy}\n{overrides}"));
    assert!((title_bar - 60.0).abs() < 0.6, "{title_bar}");
    assert!((shell_control - 52.0).abs() < 0.6, "{shell_control}");
}
