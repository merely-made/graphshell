//! One host-side authoring operation in Incipit. Only the opaque offer
//! travels in Hest. Keep the captured material and approval with the caller.
mod joint;
use hest::menu::Command;
pub use hest::{EffectClass, Invocation, Outcome as Status};
use incipit::application::{self, Contract, Definition, Entry, Inventory, Payload, Workspace};
pub use incipit::application::{Refusal, Ticket};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug)]
pub struct Operation {
    pub id: &'static str,
    pub label: &'static str,
    pub schema: &'static str,
    pub effect: EffectClass,
    pub role: &'static str,
    pub output: &'static str,
}

/// A one-use binding. A program edit affects subsequent offers. Replacing
/// the provider cancels this one, even if the menu label did not change.
pub struct Offer {
    invocation: Invocation,
    serial: u64,
    plan: application::Prepared,
    operation: Operation,
}

pub struct Pending {
    ticket: Ticket,
    run: application::Run<Port>,
    operation: Operation,
}

struct Port(&'static str);
impl Payload for Port {
    fn kind(&self) -> &str {
        self.0
    }
}

/// The caller retains the typed receipt even for a partially committed
/// command. Hest has no terminal success for a lost or partial write.
#[derive(Debug)]
pub struct Completion<T> {
    pub ticket: Ticket,
    pub status: Option<Status>,
    pub result: T,
}

pub enum End {
    Done,
    Stale,
    Refused(String),
    Cancelled,
    Incomplete(String),
}

impl Operation {
    pub fn command(self) -> Command {
        Command::new(self.id, self.label, "authoring", self.effect)
    }

    fn inventory(self, generation: u64) -> Inventory {
        Inventory::from([(
            self.role.into(),
            application::Offer {
                generation,
                contract: Contract {
                    version: 1,
                    input: "authoring.offer".into(),
                    output: self.output.into(),
                },
            },
        )])
    }

    /// Prepare a native single-role entry with the same ticket checks as
    /// other Incipit programs. The role is not a provider or a grant.
    ///
    /// # Errors
    /// Reject an invalid definition or exhausted invocation space.
    pub fn offer(self, revision: u64, generation: u64) -> Result<Offer, Refusal> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let serial = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| Refusal::Invalid("authoring invocation exhausted".into()))?;
        let inventory = self.inventory(generation);
        let role = self.role.to_owned();
        let contract = &inventory[&role].contract;
        let program = Definition {
            schema: 1,
            id: role.clone(),
            revision,
            entries: [(
                "invoke".into(),
                Entry {
                    workspace: "owner".into(),
                    input: contract.input.clone(),
                    output: contract.output.clone(),
                    steps: vec![role.clone()],
                },
            )]
            .into(),
            workspaces: [(
                "owner".into(),
                Workspace {
                    root: role.clone(),
                    tools: vec![],
                    settings: Default::default(),
                },
            )]
            .into(),
            roles: [(role, contract.clone())].into(),
        };
        Ok(Offer {
            invocation: self
                .command()
                .invocation(self.schema, serial.to_le_bytes().to_vec()),
            serial,
            plan: program.prepare("invoke", &inventory)?,
            operation: self,
        })
    }
}

impl Offer {
    pub fn invocation(&self) -> &Invocation {
        &self.invocation
    }

    /// # Errors
    /// A different call, operation, effect, schema or provider is stale.
    /// The owner still has to check the captured subject and grants.
    pub fn activate(self, invocation: &Invocation, generation: u64) -> Result<Pending, Refusal> {
        if invocation != &self.invocation {
            return Err(Refusal::Incompatible(self.operation.id.into()));
        }
        let current = self.operation.inventory(generation);
        let mut run = self
            .plan
            .start(&current, self.serial, Port("authoring.offer"))?;
        let request = run.dispatch(&current)?.ok_or(Refusal::Finished)?;
        Ok(Pending {
            ticket: request.ticket,
            run,
            operation: self.operation,
        })
    }
}

impl Pending {
    pub fn ticket(&self) -> &Ticket {
        &self.ticket
    }

    pub fn request_id(&self) -> String {
        let t = &self.ticket;
        format!(
            "{}:{}:{}:{}:{}",
            t.application, t.revision, t.invocation, t.step, t.generation
        )
    }

    /// Complete only on an owner result, never on queue acceptance. The
    /// ticket must come back with the result, not from the current focus.
    ///
    /// # Errors
    /// Refuse a late, substituted or duplicate completion. Borrow the
    /// receipt on the caller's side until the ticket has been checked.
    pub fn finish<T>(
        &mut self,
        ticket: Ticket,
        generation: u64,
        end: End,
        result: T,
    ) -> Result<Completion<T>, Refusal> {
        use application::Outcome;
        let (outcome, status) = match end {
            End::Done => (
                Outcome::Completed(Port(self.operation.output)),
                Some(Status::Done),
            ),
            End::Stale => (Outcome::Stale, Some(Status::Stale)),
            End::Refused(reason) => (
                Outcome::Rejected(reason.clone()),
                Some(Status::Refused { reason }),
            ),
            End::Cancelled => (Outcome::Cancelled, None),
            End::Incomplete(reason) => (Outcome::Failed(reason), None),
        };
        self.run.complete(
            &self.operation.inventory(generation),
            ticket.clone(),
            outcome,
        )?;
        Ok(Completion {
            ticket,
            status,
            result,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OP: Operation = Operation {
        id: "test:clip",
        label: "Clip",
        schema: "test.clip/1",
        effect: EffectClass::DomainTruth,
        role: "test.clip",
        output: "test.saved",
    };

    #[test]
    fn offers_are_private_and_bound_to_one_operation_and_provider() {
        let make = || OP.offer(3, 7).unwrap();
        let other = make().invocation().clone();
        assert_eq!(other.arguments.len(), 8);
        assert!(make().activate(&other, 7).is_err());
        for i in 0..4 {
            let offer = make();
            let mut call = offer.invocation().clone();
            match i {
                0 => call.effect = EffectClass::Curation,
                1 => call.id.push('x'),
                2 => call.schema_id.push('x'),
                _ => call.arguments.clear(),
            }
            assert!(offer.activate(&call, 7).is_err());
        }
        let offer = make();
        let call = offer.invocation().clone();
        assert!(matches!(
            offer.activate(&call, 8),
            Err(Refusal::Replaced(_))
        ));
    }

    #[test]
    fn a_partial_result_belongs_to_the_original_call_once() {
        let begin = |revision| {
            let offer = OP.offer(revision, 7).unwrap();
            let call = offer.invocation().clone();
            offer.activate(&call, 7).unwrap()
        };
        let mut old = begin(3);
        let mut new = begin(4);
        let ticket = old.ticket().clone();
        assert_eq!(ticket.revision, 3);
        assert_eq!(new.ticket().revision, 4);
        assert_eq!(
            new.finish(ticket.clone(), 7, End::Done, ()).unwrap_err(),
            Refusal::UnexpectedCompletion
        );
        let partial = old
            .finish(
                ticket.clone(),
                7,
                End::Incomplete("citation".into()),
                ("saved", false),
            )
            .unwrap();
        assert_eq!(partial.result, ("saved", false));
        assert_eq!(partial.status, None);
        assert_eq!(
            old.finish(ticket, 7, End::Done, ()).unwrap_err(),
            Refusal::Finished
        );
        assert!(matches!(
            new.finish(new.ticket().clone(), 8, End::Done, ()),
            Err(Refusal::Replaced(_))
        ));
    }
}
