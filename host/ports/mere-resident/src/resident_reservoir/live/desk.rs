//! The broker authenticates the app and owns the connection ID. Labels
//! alone are discoverable. Application state lives only at the provider.
use super::super::{CardValueV1, ReservoirEndpoint};
use super::*;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Default)]
pub(in crate::resident_reservoir) struct Desk(Mutex<HashMap<Uuid, Offer>>);
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Stage {
    Open,
    Reading,
    Reviewing,
    Approved,
    Checked,
    Terminal,
}
struct Offer {
    owner: Uuid,
    listed: Listing,
    expires: Instant,
    caller: Option<(Uuid, String, String)>,
    stage: Stage,
    pending: Option<(Uuid, Command, bool)>,
    result: Option<(Uuid, Decision, Option<Material>)>,
}

const GONE: &str = "Offer unavailable or changed";
fn label(txt: &str) -> bool {
    !txt.trim().is_empty() && txt.len() <= 256 && !txt.chars().any(char::is_control)
}

impl Desk {
    fn handle(&self, connection: Uuid, app: &str, op: Op) -> Result<Out, String> {
        let mut offers = self.0.lock().map_err(|_| GONE)?;
        offers.retain(|_, o| o.expires > Instant::now());
        let target = match op {
            Op::ImportV1(_) | Op::Inspect(..) | Op::RequestRead(_) | Op::ReadGranted => return Err(GONE.into()),
            Op::Share(text) => {
                if !label(&text)
                    || offers.len() >= 64
                    || offers.values().any(|o| o.owner == connection)
                {
                    return Err("Invalid or duplicate offer".into());
                }
                let id = Uuid::new_v4();
                offers.insert(
                    id,
                    Offer {
                        owner: connection,
                        listed: Listing {
                            id,
                            app: app.into(),
                            label: text,
                        },
                        expires: Instant::now() + Duration::from_secs(900),
                        caller: None,
                        stage: Stage::Open,
                        pending: None,
                        result: None,
                    },
                );
                return Ok(Out::Offered(id));
            },
            Op::List => {
                let mut visible = offers
                    .values()
                    .filter(|o| o.stage == Stage::Open && o.owner != connection)
                    .map(|o| o.listed.clone())
                    .collect::<Vec<_>>();
                visible.sort_by_key(|o| o.id);
                return Ok(Out::Choices(visible));
            },
            Op::Ask(id, ..)
            | Op::Poll(id, ..)
            | Op::Reply(id, ..)
            | Op::Pull(id)
            | Op::Held(id, _)
            | Op::Ready(id)
            | Op::Cancel(id) => id,
        };
        let offer = offers.get_mut(&target).ok_or(GONE)?;
        let sender = offer
            .caller
            .as_ref()
            .is_some_and(|c| c.0 == connection && c.1 == app);
        let owner = offer.owner == connection && offer.listed.app == app;
        match op {
            Op::Ask(_, tool, command)
                if !owner && offer.pending.is_none() && offer.result.is_none() =>
            {
                if offer.stage == Stage::Open && command == Command::Read && label(&tool) {
                    offer.caller = Some((connection, app.into(), tool));
                } else if !sender || offer.caller.as_ref().is_none_or(|c| c.2 != tool) {
                    return Err(GONE.into());
                }
                offer.stage = match (&command, offer.stage) {
                    (Command::Read, Stage::Open) => Stage::Reading,
                    (Command::Review(_), Stage::Reviewing) => Stage::Reviewing,
                    (Command::Check, Stage::Approved | Stage::Checked) => Stage::Approved,
                    (Command::Apply, Stage::Checked) => Stage::Terminal,
                    _ => return Err("Out-of-order draft operation".into()),
                };
                let request = Uuid::new_v4();
                offer.pending = Some((request, command, false));
                Ok(Out::Sent(request))
            },
            Op::Held(_, request)
                if owner
                    && offer
                        .pending
                        .as_ref()
                        .is_some_and(|p| p.0 == request && p.2) =>
            {
                Ok(Out::Ack)
            },
            Op::Ready(_)
                if sender
                    && offer.pending.is_none()
                    && offer.result.is_none()
                    && offer.stage == Stage::Reviewing =>
            {
                Ok(Out::Ack)
            },
            Op::Pull(_) if owner => {
                if let Some((id, cmd, taken)) = &mut offer.pending
                    && !*taken
                {
                    let (_, who, tool) = offer.caller.as_ref().ok_or(GONE)?;
                    *taken = true;
                    Ok(Out::Received(*id, who.clone(), tool.clone(), cmd.clone()))
                } else {
                    Ok(Out::Wait)
                }
            },
            Op::Reply(_, request, decision, value) if owner => {
                let Some((id, cmd, true)) = &offer.pending else {
                    return Err(GONE.into());
                };
                if request != *id
                    || value.is_some() != (*cmd == Command::Read && decision == Decision::Yes)
                {
                    return Err(GONE.into());
                }
                offer.stage = match (cmd, &decision) {
                    (Command::Read, Decision::Yes) => Stage::Reviewing,
                    (Command::Review(_), Decision::Yes) => Stage::Approved,
                    (Command::Check, Decision::Yes) => Stage::Checked,
                    (Command::Apply, Decision::Applied) => Stage::Terminal,
                    (_, Decision::Yes | Decision::Applied) => return Err(GONE.into()),
                    _ => Stage::Terminal,
                };
                offer.pending = None;
                offer.result = Some((request, decision, value));
                Ok(Out::Ack)
            },
            Op::Poll(_, request) if sender => {
                if let Some((id, _, _)) = &offer.result {
                    if *id != request {
                        return Err(GONE.into());
                    }
                    let (_, decision, value) = offer.result.take().ok_or(GONE)?;
                    if offer.stage == Stage::Terminal {
                        offers.remove(&target);
                    }
                    Ok(Out::Result(decision, value))
                } else if offer.pending.as_ref().is_some_and(|p| p.0 == request) {
                    Ok(Out::Wait)
                } else {
                    Err(GONE.into())
                }
            },
            Op::Cancel(_) if owner || sender => {
                offers.remove(&target);
                Ok(Out::Ack)
            },
            _ => Err(GONE.into()),
        }
    }
    pub(in crate::resident_reservoir) fn release(&self, connection: Uuid) {
        if let Ok(mut all) = self.0.lock() {
            all.retain(|_, o| {
                if o.caller.as_ref().is_some_and(|c| c.0 == connection) {
                    return false;
                }
                o.owner != connection || (o.stage == Stage::Terminal && o.result.is_some())
            });
        }
    }
}

impl ReservoirEndpoint {
    pub(in crate::resident_reservoir) fn exchange(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.response = None;
        if bytes.len() > MAX {
            return Err(GONE.into());
        }
        let app = self.application.as_ref().ok_or(GONE)?;
        if self.declaration.is_none() || !self.routes.as_ref().is_some_and(|r| r.reservoir_app(app))
        {
            return Err(GONE.into());
        }
        let m: Message = chirograph::wire::decode(bytes).map_err(err)?;
        if m.schema != SCHEMA {
            return Err(GONE.into());
        }
        let answer = match m.action {
            Op::ImportV1(request) => Out::ImportV1(Box::new(
                self.shared.imports.handle(self, app.as_str(), *request)?,
            )),
            Op::RequestRead(home) => {
                self.ask_pick(home)?;
                Out::Ack
            },
            Op::Inspect(home, item, temporary) => {
                self.inspect(home, item, temporary)?;
                Out::Ack
            },
            Op::ReadGranted => Out::Granted(self.run(self.read_pick())?),
            op => self.shared.desk.handle(self.connection, app.as_str(), op)?,
        };
        self.response = Some(CardValueV1 {
            label: format!("{SCHEMA}/{}", m.nonce),
            value: serde_json::to_string(&answer).map_err(err)?,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offers_are_connection_bound_and_an_applied_reply_survives_owner_exit_once() {
        let d = Desk::default();
        let (o, c, x) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let Out::Offered(id) = d
            .handle(o, "editor", Op::Share("Selection".into()))
            .unwrap()
        else {
            panic!()
        };
        let ask = |cmd| Op::Ask(id, "tool".into(), cmd);
        assert!(d.handle(c, "viewer", ask(Command::Apply)).is_err());
        for cmd in [
            Command::Read,
            Command::Review(Edits::Text(vec![])),
            Command::Check,
            Command::Apply,
        ] {
            let Out::Sent(q) = d.handle(c, "viewer", ask(cmd.clone())).unwrap() else {
                panic!()
            };
            assert!(d.handle(x, "viewer", Op::Poll(id, q)).is_err());
            assert!(d.handle(x, "editor", Op::Pull(id)).is_err());
            assert!(matches!(
                d.handle(o, "editor", Op::Pull(id)),
                Ok(Out::Received(..))
            ));
            let done = cmd == Command::Apply;
            let choice = if done {
                Decision::Applied
            } else {
                Decision::Yes
            };
            let view = (cmd == Command::Read).then(|| Material::Text(vec!["draft".into()]));
            assert!(
                d.handle(o, "editor", Op::Reply(id, q, choice, view))
                    .is_ok()
            );
            if done {
                d.release(o)
            }
            assert!(matches!(
                d.handle(c, "viewer", Op::Poll(id, q)),
                Ok(Out::Result(..))
            ));
            assert!(d.handle(c, "viewer", Op::Poll(id, q)).is_err());
        }
        assert!(d.handle(c, "viewer", ask(Command::Apply)).is_err());
    }
}
