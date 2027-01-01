//! Native host for one explicitly authorized multi-view invocation.
//! The guest sees relative values and port kinds, never private targets,
//! review decisions, owner receipts or the values they resolve to.
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Budget, Host, Outcome, Rejection};
pub use mere_source_edit::joint::{Binding, Output, Ports, Report, Step};
use mere_source_edit::joint::{JointOwner, Plan};

mod abi {
    wasmtime::component::bindgen!({
        path: "../../../../crates/graphshell-endpoint/joint-authoring-wit",
        world: "joint-tool",
        exports: { default: async },
    });
}
pub use abi::exports::mere::authoring::joint as wire;

mod validation;
use validation::Meter;
#[cfg(test)]
mod tests;

static NEXT: AtomicU64 = AtomicU64::new(1);

/// Restrictions not represented by the visible view. Only the granted
/// rows can be withdrawn; terms do not confer any graph-level rights.
#[derive(Default)]
pub enum Bounds {
    #[default]
    WindowsOrTree,
    Graph {
        assertions: Vec<wire::Quad>,
        creates: Vec<u32>,
        drops: Vec<u32>,
    },
    Arrangement {
        ticks: u64,
    },
}

/// The owner supplies a distinct, human-readable description of each
/// destination. The target holds its private address and expected base.
pub struct Offer<T> {
    name: String,
    target: T,
    grant: wire::Grant,
    bounds: Bounds,
}

impl<T> Offer<T> {
    pub fn new(name: String, target: T, grant: wire::Grant, bounds: Bounds) -> Self {
        Self {
            name,
            target,
            grant,
            bounds,
        }
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn target(&self) -> &T {
        &self.target
    }
    pub fn grant(&self) -> &wire::Grant {
        &self.grant
    }
    pub fn bounds(&self) -> &Bounds {
        &self.bounds
    }
}

/// Only a selected step in the running plan supplies this handoff. A
/// reference borrowed for inspection cannot be submitted or retried.
pub struct Submission<'a, P>(&'a P);

impl<P> Submission<'_, P> {
    pub fn proposal(&self) -> &P {
        self.0
    }
}

/// Owner-specific routing. Lowering and preflight are read-only. A submit
/// must recheck the live grant, base, and any resolved inputs at use.
pub trait Owners {
    type Target;
    type Proposal;
    type Receipt;
    type Value;

    /// # Errors
    /// Reject withdrawn admission, expired snapshots or aliased targets.
    fn admit(&self, call: &Call, offers: &[Offer<Self::Target>]) -> Result<(), String>;

    /// # Errors
    /// Refuse edits that cannot map exactly into the host's private target.
    fn lower(
        &self,
        call: &Call,
        target: Self::Target,
        ops: wire::Edits,
    ) -> Result<Self::Proposal, String>;

    /// # Errors
    /// Check this frozen proposal, including its current authority and base.
    fn check(&self, proposal: &Self::Proposal) -> Result<(), Rejection<String>>;

    fn resolve(
        &self,
        proposal: &Self::Proposal,
        receipt: &Self::Receipt,
        output: u32,
    ) -> Option<Output<Self::Value>>;

    fn submit(
        &mut self,
        proposal: Submission<'_, Self::Proposal>,
        inputs: &[Self::Value],
    ) -> Outcome<Self::Receipt, String>;
}

/// The plan and its proposals can be inspected but not swapped out.
/// Dispatch consumes both, including when a receipt was lost.
pub struct Review<P> {
    call: Call,
    names: Vec<String>,
    grants: Vec<wire::Grant>,
    plan: Plan,
    proposals: BTreeMap<u32, P>,
}

impl<P> Review<P> {
    pub fn call(&self) -> &Call {
        &self.call
    }
    pub fn steps(&self) -> &[Step] {
        self.plan.steps()
    }
    pub fn sources(&self) -> impl ExactSizeIterator<Item = (&str, &wire::Grant)> {
        self.names.iter().map(String::as_str).zip(&self.grants)
    }
    pub fn proposal(&self, slot: u32) -> Option<&P> {
        self.proposals.get(&slot)
    }

    /// # Errors
    /// Reject unknown or duplicate selections and missing prerequisites.
    pub fn selection(&self, selected: &[u32]) -> Result<Vec<u32>, String> {
        self.plan.selection(selected)
    }

    /// # Errors
    /// Reject a bad selection before writing anything. Owner refusals and
    /// uncertain outcomes appear in their corresponding per-step reports.
    pub fn run<O: Owners<Proposal = P>>(
        self,
        selected: &[u32],
        owners: &mut O,
    ) -> Result<Vec<Report<O::Receipt>>, String> {
        self.plan.run(
            selected,
            &mut Router {
                owners,
                proposals: self.proposals,
            },
        )
    }
}

struct Router<'a, O: Owners> {
    owners: &'a mut O,
    proposals: BTreeMap<u32, O::Proposal>,
}

impl<O: Owners> JointOwner for Router<'_, O> {
    type Receipt = O::Receipt;
    type Value = O::Value;
    fn check(&self, step: &Step) -> Result<(), Rejection<String>> {
        self.owners.check(&self.proposals[&step.slot])
    }
    fn resolve(
        &self,
        step: &Step,
        receipt: &Self::Receipt,
        output: u32,
    ) -> Option<Output<Self::Value>> {
        self.owners
            .resolve(&self.proposals[&step.slot], receipt, output)
    }
    fn submit(&mut self, step: &Step, inputs: &[Self::Value]) -> Outcome<Self::Receipt, String> {
        self.owners
            .submit(Submission(&self.proposals[&step.slot]), inputs)
    }
}

impl Tool<'_> {
    /// Ask for this exact combination on every run, before preparing
    /// the component. Separate grants cannot replace this decision.
    ///
    /// # Errors
    /// Reject insufficient access, invalid views, sandbox failures, a bad
    /// proposal or dependency graph, or failed read-only owner validation.
    pub fn joint<O: Owners>(
        &self,
        owners: &O,
        offers: Vec<Offer<O::Target>>,
        ask: impl FnOnce(&Call, &[Offer<O::Target>]) -> bool,
    ) -> Result<Review<O::Proposal>, String> {
        let call = self.call()?;
        let mut meter = Meter::new(self.budget);
        let mut names = HashSet::new();
        if offers.len() < 2 {
            return Err("a joint invocation needs at least two targets".into());
        }
        for offer in &offers {
            if offer.name.trim().is_empty() || !names.insert(offer.name.trim()) {
                return Err("missing or ambiguous joint destination".into());
            }
            meter.view(&offer.grant, &offer.bounds)?;
        }
        owners.admit(&call, &offers)?;
        if !ask(&call, &offers) {
            return Err("joint disclosure declined".into());
        }
        owners.admit(&call, &offers)?;
        let grants: Vec<_> = offers.iter().map(|o| o.grant.clone()).collect();
        let reply = self.invoke(&grants).map_err(|e| e.to_string())?;
        owners.admit(&call, &offers)?;
        review(call, owners, offers, grants, reply.groups, meter)
    }

    fn invoke(&self, grants: &[wire::Grant]) -> wasmtime::Result<wire::Proposal> {
        let invocation = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| wasmtime::format_err!("joint invocation space exhausted"))?;
        let (mut store, component, linker) = self.host.prepare(self.bytes, self.budget)?;
        let bindings = store.run(|s| abi::JointTool::instantiate_async(s, &component, &linker))?;
        let tool = bindings.mere_authoring_joint();
        let reply = store
            .run(|s| tool.call_propose(s, wire::Request { invocation }, grants))?
            .map_err(|why| wasmtime::format_err!("joint tool refused: {why:?}"))?;
        if reply.invocation != invocation {
            wasmtime::bail!("expired joint invocation");
        }
        Ok(reply)
    }
}

fn review<O: Owners>(
    call: Call,
    owners: &O,
    offers: Vec<Offer<O::Target>>,
    grants: Vec<wire::Grant>,
    groups: Vec<wire::Group>,
    mut meter: Meter,
) -> Result<Review<O::Proposal>, String> {
    let ports: Vec<_> = grants
        .iter()
        .map(|g| Ports {
            writable: g.writable,
            inputs: g.inputs.clone(),
            outputs: g.outputs.clone(),
        })
        .collect();
    let mut steps = Vec::new();
    let mut operations = Vec::new();
    for group in groups {
        let offer = offers
            .get(group.slot as usize)
            .ok_or("unknown joint slot")?;
        meter.group(&offer.grant, &offer.bounds, &group)?;
        steps.push(Step {
            slot: group.slot,
            requires: group.requires,
            bindings: group
                .bindings
                .into_iter()
                .map(|b| Binding {
                    input: b.input,
                    producer: b.producer,
                    output: b.output,
                })
                .collect(),
        });
        operations.push(group.operations);
    }
    let plan = Plan::new(&ports, steps)?;
    let (names, mut targets): (Vec<_>, Vec<_>) =
        offers.into_iter().map(|o| (o.name, Some(o.target))).unzip();
    let mut proposals = BTreeMap::new();
    for (step, ops) in plan.steps().iter().zip(operations) {
        let target = targets[step.slot as usize]
            .take()
            .ok_or("duplicate owner batch")?;
        let proposal = owners.lower(&call, target, ops)?;
        match owners.check(&proposal) {
            Ok(()) => {},
            Err(Rejection::Stale) => return Err(format!("stale owner at slot {}", step.slot)),
            Err(Rejection::Refused(why)) => return Err(why),
        }
        proposals.insert(step.slot, proposal);
    }
    Ok(Review {
        call,
        names,
        grants,
        plan,
        proposals,
    })
}

/// Per-invocation host context. Resolve the actual provider before use.
pub struct Tool<'a> {
    pub host: &'a Host,
    pub bytes: &'a [u8],
    pub budget: Budget,
    pub request_id: &'a str,
    pub command: &'a str,
    pub generation: u64,
}

/// Admission is checked at disclosure, during preflight, and on submit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub request_id: String,
    pub command: String,
    pub digest: String,
    pub generation: u64,
}

impl Tool<'_> {
    /// # Errors
    /// Reject a missing request, command or provider generation.
    pub fn call(&self) -> Result<Call, String> {
        if self.generation == 0
            || self.request_id.trim().is_empty()
            || self.command.trim().is_empty()
        {
            return Err("missing authoring call or provider identity".into());
        }
        Ok(Call {
            request_id: self.request_id.into(),
            command: self.command.into(),
            digest: proofs::Hash::sha256(self.bytes).to_oci(),
            generation: self.generation,
        })
    }
}
