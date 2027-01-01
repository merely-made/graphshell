//! A component can only return a proposal. These adapters keep the
//! installed owner, version, original byte windows and RDF terms private.

pub mod source;
pub mod statements;

pub use authoring_host::{Budget, Host, Outcome, Owner, Rejection, Request, dispatch};

pub use authoring_host::joint::{Call, Tool};
pub mod joint;

/// Charge encoded payload and one slot per value even for empty windows.
fn charge(remaining: &mut usize, bytes: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(bytes.saturating_add(1))
        .ok_or_else(|| "authoring transfer budget exceeded".to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests;
