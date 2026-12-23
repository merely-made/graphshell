use std::rc::Rc;

use cambium::{
    MessageResult, OptionalAction, PointerClick, RadioGroup, RadioOption, ShellControl, ShellSlot,
    clickable, el, focusable_if, lens, map_message_result, radio_options, request_focus,
    shell_control,
};
use incipit::navigation::routes::RoutePart;
use uuid::Uuid;

use super::question::PICKER_PAGE_SIZE;
use super::{ConnectionCard, ConnectionPanel, ConnectionPicker};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionCommand {
    Ask(Uuid),
    /// Shows the picker's list from this row.
    Pages(usize),
    Choose(usize),
    Peek(Uuid),
    OpenStep(usize),
    Swap,
    Visits(bool),
    Fit,
    Done,
}

const TEXT_BUTTON: &str =
    "border-bottom:1px solid currentColor;cursor:pointer;font-weight:600;overflow-wrap:anywhere;";

/// The question or its answer. `take_focus` is for the build that first shows it.
pub fn connection_panel<State, Action, OA>(
    panel: &ConnectionPanel,
    narrow: bool,
    take_focus: bool,
    radio: fn(&mut State) -> &mut RadioGroup,
    handler: impl Fn(&mut State, ConnectionCommand) -> OA + 'static,
) -> ShellSlot<State, Action>
where
    State: 'static,
    Action: 'static,
    OA: OptionalAction<Action> + 'static,
{
    match panel {
        ConnectionPanel::Choosing(picker) => connection_picker(picker, take_focus, handler),
        ConnectionPanel::Answered(card) => {
            connection_card(card, narrow, take_focus, radio, handler)
        },
    }
}

fn frame<State, Action>(
    heading: String,
    body: Vec<ShellSlot<State, Action>>,
    take_focus: bool,
) -> ShellSlot<State, Action>
where
    State: 'static,
    Action: 'static,
{
    let section = el("section", body)
        .attr("class", "cambium-focus-card connection-answer")
        .attr("role", "region")
        .attr("aria-label", heading);
    Box::new(request_focus(focusable_if(section, true), take_focus))
}

fn title_row<State, Action>(heading: &str) -> ShellSlot<State, Action>
where
    State: 'static,
    Action: 'static,
{
    let title = el("strong", heading.to_string()).attr("class", "focus-card-title");
    Box::new(el("div", title).attr("class", "focus-card-header"))
}

fn connection_picker<State, Action, OA>(
    picker: &ConnectionPicker,
    take_focus: bool,
    handler: impl Fn(&mut State, ConnectionCommand) -> OA + 'static,
) -> ShellSlot<State, Action>
where
    State: 'static,
    Action: 'static,
    OA: OptionalAction<Action> + 'static,
{
    let handler = Rc::new(handler);
    let send = |command| {
        let handler = handler.clone();
        move |state: &mut State, _: PointerClick| handler(state, command)
    };
    let button = |label: &str, command, disabled| -> ShellSlot<State, Action> {
        shell_control(
            label.to_string(),
            label.to_string(),
            ShellControl {
                disabled,
                ..Default::default()
            },
            send(command),
        )
    };
    let heading = format!("How is {} connected to…", picker.from);
    let mut body = vec![title_row(&heading)];
    if picker.pages.is_empty() {
        body.push(Box::new(
            el("p", "There is no other page here to connect it to.").attr("role", "status"),
        ));
    }
    for (member, title) in &picker.pages {
        body.push(button(title, ConnectionCommand::Ask(*member), false));
    }
    let end = picker.start + picker.pages.len();
    let mut actions = Vec::new();
    if picker.total > PICKER_PAGE_SIZE {
        body.push(Box::new(
            el(
                "p",
                format!("{}–{end} of {}", picker.start + 1, picker.total),
            )
            .attr("class", "shell-paged-range"),
        ));
        let back = picker.start.saturating_sub(PICKER_PAGE_SIZE);
        actions.push(button(
            "Previous pages",
            ConnectionCommand::Pages(back),
            picker.start == 0,
        ));
        actions.push(button(
            "More pages",
            ConnectionCommand::Pages(end),
            end == picker.total,
        ));
    }
    actions.push(button("Done", ConnectionCommand::Done, false));
    body.push(Box::new(
        el("div", actions).attr("class", "focus-card-actions"),
    ));
    frame(heading, body, take_focus)
}

/// `radio` reaches the host's own radio group, which holds the focused route.
/// A `narrow` card leaves out how many links each route has. The host sends
/// `Done` for Escape and puts the focus back where the question was asked.
pub fn connection_card<State, Action, OA>(
    card: &ConnectionCard,
    narrow: bool,
    take_focus: bool,
    radio: fn(&mut State) -> &mut RadioGroup,
    handler: impl Fn(&mut State, ConnectionCommand) -> OA + 'static,
) -> ShellSlot<State, Action>
where
    State: 'static,
    Action: 'static,
    OA: OptionalAction<Action> + 'static,
{
    let handler = Rc::new(handler);
    let send = |command| {
        let handler = handler.clone();
        move |state: &mut State| handler(state, command)
    };
    let [(_, from), (_, to)] = &card.ends;
    let heading = format!("How {from} connects to {to}");
    let mut body = vec![title_row(&heading)];
    if let Some(status) = &card.status {
        body.push(Box::new(
            el("p", status.clone())
                .attr("class", "connection-status")
                .attr("role", "status"),
        ));
    }
    if !card.routes.is_empty() {
        let options: Vec<RadioOption> = card
            .routes
            .iter()
            .map(|route| {
                RadioOption::new(if narrow {
                    route.name.clone()
                } else {
                    format!("{} · {}", route.name, route.links)
                })
            })
            .collect();
        let chosen = card.chosen;
        let choose = handler.clone();
        body.push(Box::new(map_message_result(
            lens(
                move |radio: &mut RadioGroup| radio_options(radio, &options),
                radio,
            ),
            move |state: &mut State, message: MessageResult<()>| {
                let selected = radio(state).selected;
                if selected != chosen
                    && let Some(action) =
                        choose(state, ConnectionCommand::Choose(selected)).action()
                {
                    return MessageResult::Action(action);
                }
                match message {
                    MessageResult::RequestRebuild => MessageResult::RequestRebuild,
                    MessageResult::Stale => MessageResult::Stale,
                    MessageResult::Action(()) if selected != chosen => {
                        MessageResult::RequestRebuild
                    },
                    MessageResult::Action(()) | MessageResult::Nop => MessageResult::Nop,
                }
            },
        )));
    }
    if let Some(route) = card.routes.get(card.chosen) {
        let parts: Vec<ShellSlot<State, Action>> = route
            .sentence
            .iter()
            .map(|part| -> ShellSlot<State, Action> {
                let (command, name, class, text) = match part {
                    RoutePart::Text(text) => return Box::new(el("span", text.clone())),
                    RoutePart::Page { member, title } => (
                        ConnectionCommand::Peek(*member),
                        format!("Peek at {title}"),
                        "connection-page",
                        title,
                    ),
                    RoutePart::More { step, text } => (
                        ConnectionCommand::OpenStep(*step),
                        "Show every relationship in this step".into(),
                        "connection-more",
                        text,
                    ),
                };
                let act = send(command);
                let mut part = el::<_, State, Action>("span", text.clone())
                    .attr("class", class)
                    .attr("role", "button")
                    .attr("aria-label", name)
                    .attr("style", TEXT_BUTTON);
                if let ConnectionCommand::OpenStep(step) = command {
                    let open = route.opened.as_ref().is_some_and(|(at, _)| *at == step);
                    part = part.attr("aria-expanded", if open { "true" } else { "false" });
                }
                Box::new(clickable(part, move |state: &mut State, _| act(state)))
            })
            .collect();
        body.push(Box::new(
            el("p", parts)
                .attr("class", "connection-sentence")
                .attr("aria-live", "polite")
                .attr("style", "margin:8px 0;line-height:1.5;"),
        ));
        if let Some((_, labels)) = &route.opened {
            let rows: Vec<_> = labels
                .iter()
                .map(|label| el::<_, State, Action>("li", label.clone()))
                .collect();
            body.push(Box::new(
                el("ul", rows)
                    .attr("class", "connection-relations")
                    .attr("aria-label", "Relationships in this step"),
            ));
        }
        for page in &card.off_map {
            body.push(Box::new(
                el("p", format!("{page} is not shown on this Map."))
                    .attr("class", "connection-off-map focus-card-status"),
            ));
        }
    }
    let mut actions: Vec<ShellSlot<State, Action>> = Vec::new();
    for (label, name, command, disabled, pressed) in [
        (
            "Swap ends",
            "Swap ends",
            ConnectionCommand::Swap,
            false,
            None,
        ),
        (
            "Visits",
            "Count visits as connections",
            ConnectionCommand::Visits(!card.visits),
            false,
            Some(card.visits),
        ),
        (
            "Fit route",
            "Fit route on the Map",
            ConnectionCommand::Fit,
            card.routes.is_empty(),
            None,
        ),
        ("Done", "Done", ConnectionCommand::Done, false, None),
    ] {
        let act = send(command);
        actions.push(shell_control(
            label,
            name,
            ShellControl {
                disabled,
                pressed,
                ..Default::default()
            },
            move |state: &mut State, _| act(state),
        ));
    }
    body.push(Box::new(
        el("div", actions).attr("class", "focus-card-actions"),
    ));
    frame(heading, body, take_focus)
}
