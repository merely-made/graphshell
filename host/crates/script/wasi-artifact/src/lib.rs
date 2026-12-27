//! Inspect components and adapt Preview 1 commands without instantiating either.
//! A role identifies a candidate interface, not a grant or a successful link.

mod interface;
mod preview1;

use std::fmt;

pub use interface::Role;
pub use proofs::{Hash, HashFn};

/// Keep the portable preflight ceiling aligned with guest-sandbox, without linking Wasmtime.
pub const MAX_COMPONENT_BYTES: usize = 16 * 1024 * 1024;

fn check_size(bytes: &[u8], stage: &str) -> Result<(), Error> {
    if bytes.len() > MAX_COMPONENT_BYTES {
        return Err(Error(format!(
            "{stage} exceeds {MAX_COMPONENT_BYTES} bytes"
        )));
    }
    Ok(())
}

/// Names the adapter used for this derivation, not a publisher's signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    pub name: &'static str,
    /// Version of the WASI CLI ABI exported by the adapter (not the Cargo package).
    pub version: &'static str,
    pub digest: Hash,
}

/// Compare the whole identity when rechecking a saved binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub original: Hash,
    pub component: Hash,
    pub adapter: Option<Adapter>,
    /// Bind the entry selection, including for commands with compatibility exports.
    pub role: Role,
}

#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<wasmparser::BinaryReaderError> for Error {
    fn from(error: wasmparser::BinaryReaderError) -> Self {
        Self(format!("Invalid WebAssembly: {error}"))
    }
}

/// An immutable inspected input. A supplied component is stored only once.
#[derive(Debug, Clone)]
pub struct Artifact {
    original: Vec<u8>,
    adapted: Option<Vec<u8>>,
    identity: Identity,
    interface: interface::Interface,
}

impl Artifact {
    /// Validate the exact input; inspect a derived component the same way as a supplied one.
    ///
    /// # Errors
    /// Returns the validation or adaptation failure for malformed input or an unsupported
    /// core module. A valid unfamiliar component remains inspectable as `Role::Other`.
    pub fn inspect(input: &[u8]) -> Result<Self, Error> {
        check_size(input, "WebAssembly input")?;
        let original = Hash::sha256(input);
        let (adapted, adapter, component) = if wasmparser::Parser::is_core_wasm(input) {
            let (bytes, adapter) = preview1::adapt(input)?;
            check_size(&bytes, "Adapted component")?;
            let digest = Hash::sha256(&bytes);
            (Some(bytes), Some(adapter), digest)
        } else {
            (None, None, original)
        };
        let interface = interface::inspect(adapted.as_deref().unwrap_or(input))?;
        let role = match interface.roles[..] {
            [role] => role,
            _ => Role::Other,
        };
        if adapted.is_some() && role != Role::Command02 {
            return Err(Error(
                "Preview 1 adaptation did not produce a WASI 0.2 command".into(),
            ));
        }
        Ok(Self {
            original: input.to_vec(),
            adapted,
            identity: Identity {
                original,
                component,
                adapter,
                role,
            },
            interface,
        })
    }

    /// The same component, entered as a command where it has that entry too.
    /// The selection is part of its identity.
    #[must_use]
    pub fn as_command(self) -> Self {
        self.entered(Role::is_command)
    }

    /// The same component, entered as an HTTP service where it has that entry too.
    #[must_use]
    pub fn as_service(self) -> Self {
        self.entered(Role::is_service)
    }

    fn entered(mut self, wanted: impl Fn(Role) -> bool) -> Self {
        let mut roles = self.roles().iter().copied().filter(|role| wanted(*role));
        if let (Some(role), None) = (roles.next(), roles.next()) {
            self.identity.role = role;
        }
        self
    }

    /// The identity with every digest taken under `func`. Bindings saved before
    /// SHA-256 became the default were made from BLAKE3 digests.
    #[must_use]
    pub fn identity_under(&self, func: HashFn) -> Identity {
        Identity {
            original: Hash::digest(func, &self.original),
            component: Hash::digest(func, self.bytes()),
            adapter: self.identity.adapter.clone().map(|adapter| Adapter {
                digest: preview1::adapter_digest(func),
                ..adapter
            }),
            role: self.identity.role,
        }
    }

    /// Decode the supplied or locally adapted component into its WIT world.
    /// Include referenced interfaces so that named imports expose their real signatures.
    ///
    /// # Errors
    /// Reports binary WIT packages and boundaries WIT cannot express. Never show
    /// a partial contract as though it describes the full component.
    pub fn wit(&self) -> Result<String, Error> {
        let decoded = wit_component::decode(self.bytes())
            .map_err(|error| Error(format!("Cannot decode component WIT: {error:#}")))?;
        let wit_component::DecodedWasm::Component(resolve, world) = decoded else {
            return Err(Error(
                "Expected a component, found a binary WIT package".into(),
            ));
        };
        let world = &resolve.worlds[world];
        if world.imports.len() != self.imports().len()
            || world.exports.len() != self.exports().len()
        {
            return Err(Error(
                "WIT cannot represent every component import and export".into(),
            ));
        }
        let package = world
            .package
            .ok_or_else(|| Error("Missing WIT world package".into()))?;
        let dependencies: Vec<_> = resolve
            .packages
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| id != package)
            .collect();
        let mut printer = wit_component::WitPrinter::default();
        printer
            .print(&resolve, package, &dependencies)
            .map_err(|error| Error(format!("Cannot print component WIT: {error:#}")))?;
        Ok(printer.output.to_string())
    }

    /// The unmodified input, including any original metadata.
    pub fn original(&self) -> &[u8] {
        &self.original
    }

    /// The component to subject to the host's world, linker and grant checks.
    pub fn bytes(&self) -> &[u8] {
        self.adapted.as_deref().unwrap_or(&self.original)
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    /// Ambiguous components require explicit selection rather than guessing a role.
    pub fn role(&self) -> Role {
        self.identity.role
    }

    /// Every entry this component offers, in the order it exports them.
    pub fn roles(&self) -> &[Role] {
        &self.interface.roles
    }

    /// Names on the outer component only, not on encapsulated modules or components.
    pub fn imports(&self) -> &[String] {
        &self.interface.imports
    }

    pub fn exports(&self) -> &[String] {
        &self.interface.exports
    }
}

#[cfg(test)]
mod tests;
