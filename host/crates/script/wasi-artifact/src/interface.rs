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

impl Role {
    #[must_use]
    pub fn is_command(self) -> bool {
        matches!(self, Self::Command02 | Self::Command03)
    }

    #[must_use]
    pub fn is_service(self) -> bool {
        matches!(self, Self::Service02 | Self::Service03)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Interface {
    pub imports: Vec<String>,
    pub exports: Vec<String>,
    pub roles: Vec<Role>,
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
    let mut roles = Vec::new();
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
                        roles.push(role);
                    }
                    exports.push(name);
                }
            },
            _ => {},
        }
    }
    // Rust 0.3 commands can also export their runtime's 0.2 entry.
    // Never retry a failed link or call via the compatibility export.
    if roles.contains(&Role::Command03) {
        roles.retain(|role| *role != Role::Command02);
    }
    if imports_handler {
        for role in roles.iter_mut().filter(|role| **role == Role::Service03) {
            *role = Role::Middleware03;
        }
    }
    Ok(Interface {
        imports,
        exports,
        roles,
    })
}
