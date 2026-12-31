//! A component can only return a proposal. These adapters keep the
//! installed owner, version, original byte windows and RDF terms private.

pub mod source;
pub mod statements;

pub use authoring_host::{Budget, Host, Outcome, Owner, Rejection, Request, dispatch};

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
pub struct Call {
    pub request_id: String,
    pub command: String,
    pub digest: String,
    pub generation: u64,
}

impl Tool<'_> {
    fn call(&self) -> Result<Call, String> {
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

/// Charge encoded payload and one slot per value even for empty windows.
fn charge(remaining: &mut usize, bytes: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(bytes.saturating_add(1))
        .ok_or_else(|| "authoring transfer budget exceeded".to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests;
