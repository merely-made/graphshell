use crate::Error;
use wasmparser::{ComponentExternalKind, ComponentTypeRef, Parser, Payload, Validator};

/// A routing hint from the outer interface names and versions only. The host must
/// still verify the selected world's types and link every required import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Command02,
    Command03,
    Service02,
    Service03,
    Middleware03,
    Other,
}

#[derive(Debug, Clone)]
pub(crate) struct Interface {
    pub imports: Vec<String>,
    pub exports: Vec<String>,
    pub role: Role,
}

fn wasi(name: &str) -> Option<(&str, u64)> {
    let (interface, version) = name.split_once('@')?;
    let version = semver::Version::parse(version).ok()?;
    (version.major == 0 && version.pre.is_empty()).then_some((interface, version.minor))
}

fn role_hint(name: &str) -> Option<Role> {
    match wasi(name)? {
        ("wasi:cli/run", 2) => Some(Role::Command02),
        ("wasi:cli/run", 3) => Some(Role::Command03),
        ("wasi:http/incoming-handler", 2) => Some(Role::Service02),
        ("wasi:http/handler", 3) => Some(Role::Service03),
        _ => None,
    }
}

pub(crate) fn inspect(bytes: &[u8]) -> Result<Interface, Error> {
    Validator::new().validate_all(bytes)?;
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut imports_handler = false;
    let mut candidates = Vec::new();
    let mut depth = 0;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload? {
            Payload::Version { .. } => depth += 1,
            Payload::End(_) => depth -= 1,
            Payload::ComponentImportSection(section) if depth == 1 => {
                for import in section {
                    let import = import?;
                    let name = import.name.full_name().into_owned();
                    imports_handler |= matches!(import.ty, ComponentTypeRef::Instance(_))
                        && wasi(&name) == Some(("wasi:http/handler", 3));
                    imports.push(name);
                }
            },
            Payload::ComponentExportSection(section) if depth == 1 => {
                for export in section {
                    let export = export?;
                    let name = export.name.full_name().into_owned();
                    if export.kind == ComponentExternalKind::Instance
                        && let Some(role) = role_hint(&name)
                    {
                        candidates.push(role);
                    }
                    exports.push(name);
                }
            },
            _ => {},
        }
    }
    let role = match candidates.as_slice() {
        // Rust 0.3 commands can also export their runtime's 0.2 entry.
        // Never retry a failed link or call via the compatibility export.
        [Role::Command02, Role::Command03] | [Role::Command03, Role::Command02] => Role::Command03,
        [Role::Service03] if imports_handler => Role::Middleware03,
        [role] => *role,
        _ => Role::Other,
    };
    Ok(Interface {
        imports,
        exports,
        role,
    })
}
