use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use crate::mod_loader::{
    AdmissionLevel, InstallRecord, ModCapability, ModManifest, WasmModRuntime, WasmModSource,
    WasmRefusal, admit_wasm, hash_bytes,
};
use guest_sandbox::GuestStore;
use wasmtime::Engine;

use crate::{
    BuildError, BuiltComponent, CapPermission, CheckReport, ComponentBuilder, DocumentCore, Grant,
    Quota, ScriptHost, World, build_instance, guarded, seed_dom,
};

struct ActiveMod {
    store: GuestStore<ScriptHost>,
    bindings: DocumentCore,
}

pub struct DocumentScriptRuntime {
    engine: Engine,
    allowed: Vec<ModCapability>,
    active: Mutex<HashMap<String, ActiveMod>>,
    records: Mutex<HashMap<String, InstallRecord>>,
}

impl DocumentScriptRuntime {
    pub fn new(allowed: Vec<ModCapability>) -> Self {
        Self {
            engine: crate::guarded_engine().expect("the host's engine configuration is valid"),
            allowed,
            active: Mutex::new(HashMap::new()),
            records: Mutex::new(HashMap::new()),
        }
    }

    pub fn permissive() -> Self {
        Self::new(vec![
            ModCapability::Network,
            ModCapability::Filesystem,
            ModCapability::Identity,
            ModCapability::Clipboard,
            ModCapability::Exec,
        ])
    }

    pub fn active_ids(&self) -> Vec<String> {
        match self.active.lock() {
            Ok(active) => active.keys().cloned().collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn admit(
        &self,
        manifest: &ModManifest,
        version: &str,
        component: &Path,
        level: AdmissionLevel,
        readmit: bool,
    ) -> Result<InstallRecord, WasmRefusal> {
        let mut records = self
            .records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let prior = if readmit {
            None
        } else {
            records.get(&manifest.mod_id)
        };
        let record = admit_wasm(manifest, version, component, level, &self.allowed, prior)?;
        records.insert(manifest.mod_id.clone(), record.clone());
        Ok(record)
    }

    pub fn record(&self, mod_id: &str) -> Option<InstallRecord> {
        self.records.lock().ok()?.get(mod_id).cloned()
    }

    pub fn build_cwasm(
        &self,
        mod_id: &str,
        component: &Path,
        out: &Path,
    ) -> Result<InstallRecord, String> {
        let mut records = self.records.lock().map_err(|_| "records lock poisoned")?;
        let record = records
            .get_mut(mod_id)
            .ok_or_else(|| WasmRefusal::NoRecord { id: mod_id.into() }.words())?;
        if record.level != AdmissionLevel::Conformant {
            return Err(format!("'{mod_id}' is in dev mode; only an admitted component builds"));
        }
        let bytes = std::fs::read(component).map_err(|e| format!("{}: {e}", component.display()))?;
        record.verify_component(&bytes).map_err(|e| e.words())?;
        let cwasm = crate::precompile_bytes(&bytes).map_err(|e| format!("precompile: {e}"))?;
        std::fs::write(out, &cwasm).map_err(|e| format!("{}: {e}", out.display()))?;
        record.note_build(hash_bytes(&cwasm));
        Ok(record.clone())
    }

    fn grant_of(&self, manifest: &ModManifest) -> Grant {
        let dev = self
            .record(&manifest.mod_id)
            .is_some_and(|r| r.level == AdmissionLevel::DevMode);
        grant_for(manifest, if dev { &[] } else { &self.allowed })
    }

    pub fn check(
        &self,
        manifest: &ModManifest,
        component: &Path,
        world: &World,
    ) -> Result<CheckReport, WasmRefusal> {
        let report = crate::check(component, &self.grant_of(manifest), world)?;
        if let Ok(mut records) = self.records.lock() {
            if let Some(r) = records.get_mut(&manifest.mod_id) {
                r.note_check(report.words());
            }
        }
        Ok(report)
    }

    pub fn build_project(
        &self,
        mod_id: &str,
        builder: &dyn ComponentBuilder,
        project: &Path,
    ) -> Result<BuiltComponent, BuildError> {
        let result = builder.build(project);
        if let Ok(mut records) = self.records.lock() {
            if let Some(r) = records.get_mut(mod_id) {
                r.note_component_build(match &result {
                    Ok(b) => format!("built {}", b.path.display()),
                    Err(e) => e.words(),
                });
            }
        }
        result
    }

    pub fn is_active(&self, mod_id: &str) -> bool {
        self.active
            .lock()
            .map(|a| a.contains_key(mod_id))
            .unwrap_or(false)
    }
}

fn grant_for(manifest: &ModManifest, allowed: &[ModCapability]) -> Grant {
    let granted =
        |c: ModCapability| manifest.capabilities.contains(&c) && allowed.contains(&c);
    Grant {
        log: CapPermission::Allow,
        document: CapPermission::Allow,
        net: if granted(ModCapability::Network) {
            CapPermission::Allow
        } else {
            CapPermission::Deny
        },
    }
}

impl WasmModRuntime for DocumentScriptRuntime {
    fn activate(&self, manifest: &ModManifest, source: &WasmModSource) -> Result<(), String> {
        if let Some(denied) = manifest
            .capabilities
            .iter()
            .find(|c| !self.allowed.contains(c))
        {
            let import = match denied {
                ModCapability::Network => " (import mere:script/net stays unlinked)",
                _ => "",
            };
            return Err(format!(
                "mod '{}' requests capability {:?}{import} not granted by this surface",
                manifest.mod_id, denied
            ));
        }

        {
            let active = self
                .active
                .lock()
                .map_err(|_| "runtime lock poisoned".to_string())?;
            if active.contains_key(&manifest.mod_id) {
                return Err(format!("mod '{}' already active", manifest.mod_id));
            }
        }

        let record = self.record(&manifest.mod_id);
        let granted_by_surface: &[ModCapability] = match &record {
            Some(r) if r.level == AdmissionLevel::DevMode => &[],
            _ => &self.allowed,
        };
        let grant = grant_for(manifest, granted_by_surface);
        let note_trap = |why: &str| {
            if let Ok(mut records) = self.records.lock() {
                if let Some(r) = records.get_mut(&manifest.mod_id) {
                    r.note_trap(why);
                }
            }
        };
        let (mut store, bindings) = build_instance(
            &self.engine,
            &source.module_path,
            seed_dom(),
            &grant,
            Quota::default().into(),
            record.as_ref(),
        )
        .map_err(|e| {
            note_trap(&e.to_string());
            format!("instantiate '{}': {e}", manifest.mod_id)
        })?;
        guarded(&mut store, |store| bindings.call_activate(store)).map_err(|e| {
            note_trap(&e.to_string());
            format!("activate '{}': {e}", manifest.mod_id)
        })?;

        self.active
            .lock()
            .map_err(|_| "runtime lock poisoned".to_string())?
            .insert(manifest.mod_id.clone(), ActiveMod { store, bindings });
        Ok(())
    }

    fn deactivate(&self, mod_id: &str) -> Result<(), String> {
        let entry = {
            let mut active = self
                .active
                .lock()
                .map_err(|_| "runtime lock poisoned".to_string())?;
            active.remove(mod_id)
        };
        let ActiveMod {
            mut store,
            bindings,
        } = entry.ok_or_else(|| format!("mod '{mod_id}' not active"))?;
        guarded(&mut store, |store| bindings.call_deactivate(store))
            .map_err(|e| format!("deactivate '{mod_id}': {e}"))?;
        Ok(())
    }
}
