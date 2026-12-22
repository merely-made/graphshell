use std::path::PathBuf;
use std::time::Instant;

use guest_sandbox::{Floor, Guest, GuestStore, WATCHDOG_TICK, wasmtime};
use tokio::sync::watch;
use wasmtime::component::Linker;
use wasmtime::{Engine, Result, UpdateDeadline};
use wasmtime_wasi::p2::pipe::MemoryInputPipe;
use wasmtime_wasi::{FsPerms, WasiCtx, WasiView, p2, p3};

use crate::output::Pipes;
use crate::{Artifact, Budget, Hash, HashFn, Identity, Role};

/// A host-selected directory. Never populate this from an untrusted artifact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directory {
    pub host: PathBuf,
    pub guest: String,
    pub writable: bool,
}

/// Only these inputs cross into a run. Arguments include argv[0].
#[derive(Clone, Default)]
pub struct Inputs {
    pub args: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub stdin: Vec<u8>,
    /// Leave stdin open for a foreground writer instead of supplying a fixed buffer.
    pub live_stdin: bool,
    pub directories: Vec<Directory>,
}

/// Comparison key only. A saved key is never authority to start a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding(pub Hash);

impl Binding {
    /// The key names its function: v2 is SHA-256, and v1 was BLAKE3 throughout.
    #[must_use]
    pub fn for_inputs(id: &Identity, inputs: &Inputs) -> Self {
        let fields = Self::fields(id, inputs);
        Self(match id.component.func() {
            HashFn::Sha256 => {
                let context = b"Graphshell WASI command binding v2";
                Hash::sha256(&[context.as_slice(), &fields].concat())
            },
            HashFn::Blake3 => Hash::from_digest(
                HashFn::Blake3,
                blake3::derive_key("Graphshell WASI command binding v1", &fields),
            ),
        })
    }

    fn fields(id: &Identity, inputs: &Inputs) -> Vec<u8> {
        let mut out = Vec::new();
        let mut field = |tag: u8, bytes: &[u8]| {
            out.push(tag);
            out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
            out.extend_from_slice(bytes);
        };
        field(0, id.original.as_bytes());
        field(1, id.component.as_bytes());
        field(
            13,
            match id.role {
                Role::Command02 => b"wasi:cli/run@0.2",
                Role::Command03 => b"wasi:cli/run@0.3",
                _ => b"not a command",
            },
        );
        if let Some(adapter) = &id.adapter {
            field(2, adapter.digest.as_bytes());
            field(3, adapter.name.as_bytes());
            field(4, adapter.version.as_bytes());
        }
        for arg in &inputs.args {
            field(5, arg.as_bytes());
        }
        for (key, value) in &inputs.environment {
            field(6, key.as_bytes());
            field(7, value.as_bytes());
        }
        field(8, &inputs.stdin);
        field(12, &[u8::from(inputs.live_stdin)]);
        for dir in &inputs.directories {
            field(9, dir.host.as_os_str().as_encoded_bytes());
            field(10, dir.guest.as_bytes());
            field(11, &[u8::from(dir.writable)]);
        }
        out
    }
}

enum Entry {
    P2(p2::bindings::CommandPre<Guest<()>>),
    P3(p3::bindings::CommandPre<Guest<()>>),
}

/// A checked, single-use launch. Nothing has been instantiated.
pub struct Command {
    identity: Identity,
    blake3_identity: Identity,
    engine: Engine,
    entry: Entry,
}

impl Command {
    /// Validate both sides of the contract without executing a start function.
    ///
    /// # Errors
    /// Refuses non-commands, malformed types, unsupported imports and oversize components.
    pub fn prepare(artifact: &Artifact) -> Result<Self> {
        if !matches!(artifact.role(), Role::Command02 | Role::Command03) {
            wasmtime::bail!("not a supported WASI command: {:?}", artifact.role());
        }
        let engine = guest_sandbox::guarded_engine()?;
        let component = guest_sandbox::compile(&engine, artifact.bytes())?;
        let mut linker = Linker::<Guest<()>>::new(&engine);
        // A 0.3 program may use 0.2 through its language runtime. Bind the
        // versioned interfaces independently of the exported entry point.
        guest_sandbox::link_wasi(&mut linker, Floor::Interactive)?;
        p3::cli::add_to_linker(&mut linker)?;
        p3::clocks::add_to_linker(&mut linker)?;
        p3::filesystem::add_to_linker(&mut linker)?;
        p3::random::add_to_linker(&mut linker)?;
        let entry = match artifact.role() {
            Role::Command02 => Entry::P2(p2::bindings::CommandPre::new(
                linker.instantiate_pre(&component)?,
            )?),
            Role::Command03 => Entry::P3(p3::bindings::CommandPre::new(
                linker.instantiate_pre(&component)?,
            )?),
            role => wasmtime::bail!("not a supported WASI command: {role:?}"),
        };
        Ok(Self {
            identity: artifact.identity().clone(),
            blake3_identity: artifact.identity_under(HashFn::Blake3),
            engine,
            entry,
        })
    }

    #[must_use]
    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    /// Whether `key` was made for this command and these inputs, by either version.
    #[must_use]
    pub fn is_bound_by(&self, key: Binding, inputs: &Inputs) -> bool {
        let id = match key.0.func() {
            HashFn::Sha256 => &self.identity,
            HashFn::Blake3 => &self.blake3_identity,
        };
        Binding::for_inputs(id, inputs) == key
    }

    pub(crate) fn execute(
        self,
        inputs: Inputs,
        budget: Budget,
        pipes: &Pipes,
        reader: Option<tokio::io::DuplexStream>,
        mut stop: watch::Receiver<bool>,
    ) -> Result<Exit> {
        if *stop.borrow() {
            return Ok(Exit::Cancelled);
        }
        let mut wasi = WasiCtx::builder();
        wasi.args(&inputs.args)
            .envs(&inputs.environment)
            .stdout(pipes.out.clone())
            .stderr(pipes.err.clone())
            .allow_tcp(false)
            .allow_udp(false)
            .allow_ip_name_lookup(false);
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

        let mut guest = GuestStore::new(&self.engine, Floor::Interactive, budget, vec![], ())?;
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
        let _watch = guest_sandbox::Watchdog::start(self.engine, WATCHDOG_TICK);
        let result = guest.run_on(|store| async move {
            let run = async move {
                let status = match self.entry {
                    Entry::P2(pre) => {
                        let cmd = pre.instantiate_async(&mut *store).await?;
                        cmd.wasi_cli_run().call_run(store).await?
                    },
                    Entry::P3(pre) => {
                        let cmd = pre.instantiate_async(&mut *store).await?;
                        store
                            .run_concurrent(async move |accessor| {
                                cmd.wasi_cli_run().call_run(accessor).await
                            })
                            .await??
                    },
                };
                Ok(Exit::Code(if status.is_ok() { 0 } else { 1 }))
            };
            tokio::select! {
                biased;
                _ = stop.wait_for(|s| *s) => Ok(Exit::Cancelled),
                result = run => result,
            }
        });
        let Err(error) = result else { return result };
        if let Some(exit) = error.downcast_ref::<wasmtime_wasi::I32Exit>() {
            return Ok(Exit::Code(exit.0));
        }
        if *stopped.borrow()
            && matches!(
                error.downcast_ref::<wasmtime::Trap>(),
                Some(wasmtime::Trap::Interrupt)
            )
        {
            return Ok(Exit::Cancelled);
        }
        Err(error)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    Cancelled,
    Failed(String),
}
