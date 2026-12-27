use std::path::Path;

use guest_sandbox::Floor;
use wasmtime::Engine;
use wasmtime::component::Component;
use wasmtime::component::types::ComponentItem;

use crate::Grant;
use crate::mod_loader::WasmRefusal;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct World {
    pub name: String,
    pub exports: Vec<String>,
}

const DOCUMENT_CORE: &str = "document-core";

impl World {
    pub fn document_core() -> Self {
        Self {
            name: DOCUMENT_CORE.into(),
            exports: ["activate", "handle-event", "deactivate"]
                .map(String::from)
                .into(),
        }
    }

    fn floor(&self) -> Floor {
        if self.name == DOCUMENT_CORE {
            Floor::Interactive
        } else {
            Floor::Pure
        }
    }

    #[must_use]
    pub fn requiring(mut self, export: impl Into<String>) -> Self {
        self.exports.push(export.into());
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckReport {
    pub imports: Vec<String>,
    pub exports: Vec<String>,
    pub ungranted_imports: Vec<String>,
    pub unknown_imports: Vec<String>,
    pub missing_exports: Vec<String>,
}

impl CheckReport {
    pub fn ok(&self) -> bool {
        self.ungranted_imports.is_empty()
            && self.unknown_imports.is_empty()
            && self.missing_exports.is_empty()
    }

    pub fn words(&self) -> String {
        if self.ok() {
            return "check passed".into();
        }
        let mut parts = Vec::new();
        parts.extend(
            self.ungranted_imports
                .iter()
                .map(|i| format!("import {i} is not granted")),
        );
        parts.extend(
            self.unknown_imports
                .iter()
                .map(|i| format!("import {i} is not offered by the host")),
        );
        parts.extend(
            self.missing_exports
                .iter()
                .map(|e| format!("export {e} is missing")),
        );
        format!("check failed: {}", parts.join("; "))
    }
}

fn unversioned(name: &str) -> &str {
    name.split_once('@').map_or(name, |(base, _)| base)
}

fn types_alone(engine: &Engine, import: &ComponentItem) -> bool {
    matches!(import, ComponentItem::ComponentInstance(interface)
        if interface.exports(engine).all(|(_, item)| matches!(item.ty, ComponentItem::Type(_))))
}

const ALWAYS_LINKED: [&str; 1] = ["mere:script/caps"];

pub fn check(path: &Path, grant: &Grant, world: &World) -> Result<CheckReport, WasmRefusal> {
    let bytes = std::fs::read(path).map_err(|e| WasmRefusal::Unreadable {
        path: path.display().to_string(),
        why: e.to_string(),
    })?;
    let engine = Engine::new(&crate::engine_config()).map_err(|e| WasmRefusal::Unreadable {
        path: path.display().to_string(),
        why: e.to_string(),
    })?;
    let component = Component::new(&engine, &bytes).map_err(|_| WasmRefusal::NotAComponent {
        path: path.display().to_string(),
    })?;
    let ty = component.component_type();
    let floor = world.floor();
    let granted = grant.granted_names();
    let mut report = CheckReport::default();
    for (name, import) in ty.imports(&engine) {
        let name = unversioned(name).to_string();
        let offered = floor.offers(&name)
            || ALWAYS_LINKED.contains(&name.as_str())
            || types_alone(&engine, &import.ty);
        if !(offered || granted.contains(&name)) {
            if name.starts_with("mere:script/") {
                report.ungranted_imports.push(name.clone());
            } else {
                report.unknown_imports.push(name.clone());
            }
        }
        report.imports.push(name);
    }
    report.exports = ty
        .exports(&engine)
        .map(|(name, _)| unversioned(name).to_string())
        .collect();
    report.missing_exports = world
        .exports
        .iter()
        .filter(|e| !report.exports.contains(e))
        .cloned()
        .collect();
    Ok(report)
}
