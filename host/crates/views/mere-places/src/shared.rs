//! Portable live list. Local selection and page are private until the
//! caller explicitly offers each kind of presence. No address book here.
use cambium::{PointerEvent, PointerPhase, TitleBarSlot, button, el, on_pointer};

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub label: String,
    pub selected: bool,
    pub marks: Vec<(String, u16, u16)>,
    pub others: Vec<String>,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Cursor(usize, u16, u16),
    Select(usize),
    Page(usize),
    Share,
    Viewport,
    Follow(usize),
    StopFollowing,
}
pub struct List {
    pub rows: Vec<Row>,
    pub first: usize,
    pub sharing: bool,
    pub viewport: bool,
    pub follow: Option<String>,
    pub available: Vec<(usize, String)>,
}
pub fn view<S: 'static>(
    list: List,
    send: impl Fn(&mut S, Action) + Clone + 'static,
) -> TitleBarSlot<S> {
    let mut rows: Vec<TitleBarSlot<S>> = vec![];
    let control = |label: String, a: Action| {
        let send = send.clone();
        Box::new(button(label, move |s: &mut S, _| send(s, a))) as TitleBarSlot<S>
    };
    rows.push(control(
        if list.sharing {
            "Stop sharing cursor and selection"
        } else {
            "Share cursor and selection"
        }
        .into(),
        Action::Share,
    ));
    rows.push(control(
        if list.viewport {
            "Stop sharing viewport"
        } else {
            "Share my viewport"
        }
        .into(),
        Action::Viewport,
    ));
    if let Some(name) = list.follow {
        rows.push(control(
            format!("Stop following {name}"),
            Action::StopFollowing,
        ));
    } else {
        for (i, name) in list.available {
            rows.push(control(format!("Follow {name}"), Action::Follow(i)))
        }
    }
    let start = list.first.min(list.rows.len().saturating_sub(1));
    if start > 0 {
        rows.push(control(
            "Previous items".into(),
            Action::Page(start.saturating_sub(5)),
        ))
    }
    let len = list.rows.len();
    for (i, row) in list.rows.into_iter().enumerate().skip(start).take(5) {
        let text = if row.others.is_empty() {
            row.label
        } else {
            format!("{} · selected by {}", row.label, row.others.join(", "))
        };
        let selected = row.selected;
        let press = send.clone();
        let track = send.clone();
        let mut contents: Vec<TitleBarSlot<S>> = vec![Box::new(
            button(text, move |s: &mut S, _| press(s, Action::Select(i)))
                .attr("aria-pressed", selected.to_string())
                .attr("style", "width:100%;min-height:38px;text-align:left;"),
        )];
        for (name, x, y) in row.marks {
            // Grow back into the row near the far edges. A badge must not
            // disappear behind the next button or eat its pointer events.
            let (side, x) = if x > 7500 {
                ("right", 10000u16.saturating_sub(x))
            } else {
                ("left", x)
            };
            let (edge, y) = if y > 5000 {
                ("bottom", 10000u16.saturating_sub(y))
            } else {
                ("top", y)
            };
            let style = format!(
                "position:absolute;pointer-events:none;z-index:1;background:#235d67;color:white;font-size:12px;line-height:16px;padding:2px 5px;border-radius:4px;{side}:{}%;{edge}:{}%;",
                f32::from(x) / 100.,
                f32::from(y) / 100.
            );
            contents.push(Box::new(
                el("span", format!("↖ {name}")).attr("style", style),
            ))
        }
        rows.push(Box::new(on_pointer(
            el("div", contents).attr("style", "position:relative;width:100%"),
            move |s: &mut S, ev: PointerEvent| {
                if list.sharing
                    && ev.phase == PointerPhase::Move
                    && ev.size.0 > 0.
                    && ev.size.1 > 0.
                {
                    let part = |value: f32, extent: f32| {
                        ((value / extent).clamp(0., 1.) * 10000.).round() as u16
                    };
                    track(
                        s,
                        Action::Cursor(i, part(ev.local.0, ev.size.0), part(ev.local.1, ev.size.1)),
                    );
                }
            },
        )));
    }
    if start + 5 < len {
        rows.push(control("Next items".into(), Action::Page(start + 5)))
    }
    Box::new(
        el("section", rows)
            .attr("aria-label", "Shared view")
            .attr("style", "display:flex;flex-direction:column;gap:6px"),
    )
}
