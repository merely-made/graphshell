//! Legacy RPC adapters for records already defined by upstream bindgen.
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use wit_parser::TypeDefKind;

use crate::{Gen, named, read};

/// Only byte encoding for a native data module. Aliases use the target's codec.
///
/// # Errors
/// Returns an error for invalid WIT, an unknown interface or an unsupported codec.
pub fn generate_wire(wit: &Path, interface: &str) -> Result<String> {
    adapters(wit, interface, false)
}

/// Byte encoding and a service over existing native values (settings).
///
/// # Errors
/// Returns an error if the interface or its operations cannot use the local wire.
pub fn generate_rpc(wit: &Path, interface: &str) -> Result<String> {
    adapters(wit, interface, true)
}

fn adapters(wit: &Path, interface: &str, service: bool) -> Result<String> {
    let (resolve, package) = read(wit)?;
    let id = named(&resolve, package, interface)?;
    let mut g = Gen {
        resolve: &resolve,
        top: id,
        current: id,
        elsewhere: &BTreeMap::new(),
        wire_only: true,
        out: String::new(),
    };
    let iface = &resolve.interfaces[id];
    for (name, &ty) in &iface.types {
        match resolve.types[ty].kind {
            TypeDefKind::Record(_) | TypeDefKind::Variant(_) | TypeDefKind::Enum(_) => {
                g.typedef(name, ty)?
            },
            TypeDefKind::Type(_)
            | TypeDefKind::List(_)
            | TypeDefKind::Option(_)
            | TypeDefKind::Result(_)
            | TypeDefKind::Tuple(_) => (),
            _ => anyhow::bail!("unsupported native codec for {interface}.{name}"),
        }
    }
    if service {
        let functions: Vec<_> = iface.functions.values().collect();
        g.handler(&functions)?;
        g.client(&functions)?;
    }
    Ok(g.out)
}
