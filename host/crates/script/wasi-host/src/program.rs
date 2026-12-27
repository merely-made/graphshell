//! A component checked against the host, and the one way to run it.
use std::time::Instant;

use guest_sandbox::{Floor, Guest, GuestStore, WATCHDOG_TICK, wasmtime};
use tokio::io::DuplexStream;
use tokio::sync::watch;
use wasmtime::component::InstancePre;
use wasmtime::{Engine, Result, Store, Trap, UpdateDeadline};
use wasmtime_wasi::p2::pipe::MemoryInputPipe;
use wasmtime_wasi::{FsPerms, WasiCtx, WasiView as _};

use crate::link::{self, Access};
use crate::network::{Policy, Sockets};
use crate::output::Pipes;
use crate::{Artifact, Binding, Budget, HashFn, Identity, Inputs};

pub(crate) struct Program {
    identity: Identity,
    blake3_identity: Identity,
    engine: Engine,
}

impl Program {
    /// Compile the component and bind its imports, without starting anything.
    pub fn check(artifact: &Artifact) -> Result<(Self, InstancePre<Guest<Access>>)> {
        let engine = guest_sandbox::guarded_engine()?;
        let component = guest_sandbox::compile(&engine, artifact.bytes())?;
        let linked = link::linker(&engine)?.instantiate_pre(&component)?;
        let program = Self {
            identity: artifact.identity().clone(),
            blake3_identity: artifact.identity_under(HashFn::Blake3),
            engine,
        };
        Ok((program, linked))
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn is_bound_by(&self, key: Binding, inputs: &Inputs) -> bool {
        let id = match key.0.func() {
            HashFn::Sha256 => &self.identity,
            HashFn::Blake3 => &self.blake3_identity,
        };
        Binding::for_inputs(id, inputs) == key
    }

    /// Give `call` a store of its own until it ends, its time is up or `stop`
    /// is set. Nothing comes back from a stopped call.
    pub fn run<R>(
        &self,
        inputs: Inputs,
        reader: Option<DuplexStream>,
        budget: Budget,
        pipes: &Pipes,
        mut stop: watch::Receiver<bool>,
        call: impl AsyncFnOnce(&mut Store<Guest<Access>>) -> Result<R>,
    ) -> Result<Option<R>> {
        if *stop.borrow() {
            return Ok(None);
        }
        let policy = Policy::new(inputs.network.clone());
        let allowed = policy.clone();
        let mut wasi = WasiCtx::builder();
        wasi.args(&inputs.args)
            .envs(&inputs.environment)
            .stdout(pipes.out.clone())
            .stderr(pipes.err.clone())
            .allow_tcp(inputs.network.tcp != Sockets::default())
            .allow_udp(inputs.network.udp != Sockets::default())
            .allow_ip_name_lookup(true)
            .socket_addr_check(move |address, what| {
                Box::pin(std::future::ready(allowed.allows(address, what)))
            });
        if let Some(reader) = reader {
            wasi.stdin(wasmtime_wasi::cli::AsyncStdinStream::new(reader));
        } else {
            wasi.stdin(MemoryInputPipe::new(inputs.stdin));
        }
        for directory in inputs.directories {
            let perms = if directory.writable {
                FsPerms::ReadWrite
            } else {
                FsPerms::ReadOnly
            };
            wasi.preopened_dir(&directory.host, directory.guest, perms)?;
        }

        let access = Access::new(policy, budget.handles);
        let mut guest = GuestStore::new(&self.engine, Floor::Interactive, budget, vec![], access)?;
        let store = guest.armed();
        *store.data_mut().ctx().ctx = wasi.build();
        let interrupt = stop.clone();
        let stopped = stop.clone();
        let started = Instant::now();
        // The same wall deadline applies during instantiation and the entry call.
        // Epochs interrupt CPU work. The select below wakes blocked async imports.
        store.set_epoch_deadline(1);
        store.epoch_deadline_callback(move |_| {
            if *interrupt.borrow() || started.elapsed() >= budget.deadline() {
                Ok(UpdateDeadline::Interrupt)
            } else {
                Ok(UpdateDeadline::Continue(1))
            }
        });
        let _watch = guest_sandbox::Watchdog::start(self.engine.clone(), WATCHDOG_TICK);
        let result = guest.run_on(|store| async move {
            tokio::select! {
                biased;
                _ = stop.wait_for(|stop| *stop) => Ok(None),
                result = call(store) => result.map(Some),
            }
        });
        match result {
            Err(error)
                if *stopped.borrow()
                    && matches!(error.downcast_ref::<Trap>(), Some(Trap::Interrupt)) =>
            {
                Ok(None)
            },
            result => result,
        }
    }
}
