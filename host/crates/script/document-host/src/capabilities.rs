use super::*;
use crate::mod_loader::InstallRecord;

#[derive(Debug)]
pub enum Guarded {
    Completed,
    Trapped(String),
}

pub async fn run_guarded(
    component_path: &Path,
    kind: &str,
    mem_bytes: usize,
    epoch_deadline_ticks: u64,
) -> wasmtime::Result<Guarded> {
    let engine = guarded_engine()?;
    let (mut store, bindings) = build_instance(
        &engine,
        component_path,
        seed_dom(),
        &Grant::allow_all(),
        Budget {
            mem_bytes,
            epoch_deadline_ticks,
            ..Budget::interactive()
        },
        None,
    )?;
    let ev = Event {
        kind: kind.to_string(),
        payload: String::new(),
    };
    let outcome = guarded(&mut store, |store| bindings.call_activate(store)).and_then(|()| {
        guarded(&mut store, |store| turn(&bindings, store, ev)).map(drop)
    });
    Ok(match outcome {
        Ok(()) => Guarded::Completed,
        Err(e) => Guarded::Trapped(format!("{e}")),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapPermission {
    Allow,
    Prompt,
    Deny,
}

#[derive(Clone, Debug)]
pub struct Grant {
    pub log: CapPermission,
    pub document: CapPermission,
    pub net: CapPermission,
}

impl Grant {
    pub fn from_authority(
        provider: &impl servitor::AuthorityProvider,
        subject: servitor::Subject,
    ) -> Self {
        use servitor::{Cap, Mode};
        let allow = |path: &str, mode: Mode| match Cap::scope(path) {
            Ok(cap) if provider.covers(subject, &cap, mode) => CapPermission::Allow,
            _ => CapPermission::Deny,
        };
        Self {
            log: allow("doc/log", Mode::Write),
            document: allow("doc/document", Mode::Write),
            net: allow("doc/net", Mode::Write),
        }
    }

    pub fn allow_all() -> Self {
        Self {
            log: CapPermission::Allow,
            document: CapPermission::Allow,
            net: CapPermission::Allow,
        }
    }

    pub fn deny_document() -> Self {
        Self {
            log: CapPermission::Allow,
            document: CapPermission::Deny,
            net: CapPermission::Deny,
        }
    }

    pub fn granted_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        if self.log == CapPermission::Allow {
            names.push("mere:script/log".to_string());
        }
        if self.document == CapPermission::Allow {
            names.push("mere:script/document-host".to_string());
        }
        if self.net == CapPermission::Allow {
            names.push("mere:script/net".to_string());
        }
        names
    }
}

pub(crate) fn link_with_grant(
    linker: &mut Linker<Guest<ScriptHost>>,
    grant: &Grant,
) -> wasmtime::Result<()> {
    guest_sandbox::link_wasi(linker, Floor::Interactive)?;
    guest_sandbox::link_caps(linker)?;
    if grant.log == CapPermission::Allow {
        guest_sandbox::link_log(linker)?;
    }
    if grant.document == CapPermission::Allow {
        crate::mere::script::document_host::add_to_linker::<_, HasSelf<ScriptHost>>(linker, |g| {
            &mut g.data
        })?;
    }
    if grant.net == CapPermission::Allow {
        crate::mere::script::net::add_to_linker::<_, HasSelf<ScriptHost>>(linker, |g| &mut g.data)?;
    }
    Ok(())
}

pub(crate) fn load_component(
    engine: &Engine,
    path: &Path,
    pin: Option<&InstallRecord>,
) -> wasmtime::Result<Component> {
    let is_cwasm = path.extension().and_then(|e| e.to_str()) == Some("cwasm");
    match pin {
        None if is_cwasm => Err(wasmtime::Error::msg(format!(
            "{}: a .cwasm loads only against its install record (hash of a host build)",
            path.display()
        ))),
        None => Component::from_file(engine, path),
        Some(record) => {
            let bytes = std::fs::read(path)?;
            if is_cwasm {
                record.verify_cwasm(&bytes).map_err(wasmtime::Error::new)?;
                unsafe { Component::deserialize(engine, &bytes) }
            } else {
                record.verify_component(&bytes).map_err(wasmtime::Error::new)?;
                Component::new(engine, &bytes)
            }
        },
    }
}

pub fn precompile_to_cwasm(component_path: &Path) -> wasmtime::Result<Vec<u8>> {
    precompile_bytes(&std::fs::read(component_path)?)
}

pub fn precompile_bytes(component: &[u8]) -> wasmtime::Result<Vec<u8>> {
    let engine = guarded_engine()?;
    Component::new(&engine, component)?.serialize()
}

pub(crate) fn build_instance(
    engine: &Engine,
    component_path: &Path,
    dom: ScriptedDom,
    grant: &Grant,
    budget: Budget,
    pin: Option<&InstallRecord>,
) -> wasmtime::Result<(GuestStore<ScriptHost>, DocumentCore)> {
    let component = load_component(engine, component_path, pin)?;
    let mut linker = Linker::new(engine);
    link_with_grant(&mut linker, grant)?;
    let granted = grant.granted_names();
    let mut store = GuestStore::new(engine, Floor::Interactive, budget, granted, new_host(dom))?;
    let bindings = guarded(&mut store, |store| {
        DocumentCore::instantiate_async(store, &component, &linker)
    })?;
    Ok((store, bindings))
}

pub async fn instantiate_with_grant(component_path: &Path, grant: &Grant) -> wasmtime::Result<()> {
    let engine = guarded_engine()?;
    let (mut store, bindings) = build_instance(
        &engine,
        component_path,
        seed_dom(),
        grant,
        Budget::interactive(),
        None,
    )?;
    guarded(&mut store, |store| bindings.call_activate(store))?;
    Ok(())
}
