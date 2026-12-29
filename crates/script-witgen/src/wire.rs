//! Implement the local wire on types that are already in scope.
use std::path::Path;

use anyhow::Result;
use wit_bindgen_core::wit_parser::{InterfaceId, Resolve};

use crate::{Gen, named, read};

/// Only byte encoding for a native data module. Aliases use the target's codec.
///
/// # Errors
/// Returns an error for invalid WIT, an unknown interface or an unsupported codec.
pub fn generate_wire(wit: &Path, interface: &str) -> Result<String> {
    let (resolve, package) = read(wit)?;
    adapters(&resolve, named(&resolve, package, interface)?, false)
}

/// Byte encoding and RPC over existing native values.
///
/// # Errors
/// Returns an error if the interface or its operations cannot use the local wire.
pub fn generate_rpc(wit: &Path, interface: &str) -> Result<String> {
    let (resolve, package) = read(wit)?;
    adapters(&resolve, named(&resolve, package, interface)?, true)
}

/// Add codecs and, for a service, calls to one upstream interface module.
/// Only the local wire's resource handles and flag masks have their own shapes.
///
/// # Errors
/// Returns an error on types and calls unsupported by the local wire.
pub fn adapters(resolve: &Resolve, id: InterfaceId, service: bool) -> Result<String> {
    let mut g = Gen {
        resolve,
        current: id,
        out: String::new(),
    };
    let iface = &resolve.interfaces[id];
    for (name, &ty) in &iface.types {
        g.typedef(name, ty)?;
    }
    if service {
        let functions: Vec<_> = iface.functions.values().collect();
        g.handler(&functions)?;
        g.client(&functions)?;
    }
    Ok(g.out)
}
