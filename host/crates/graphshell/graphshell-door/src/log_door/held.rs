use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use async_trait::async_trait;
use muniment::{Backend, StoreError, WriteOp};
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::declaration::AppDeclaration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;

use crate::domain_door::ensure_domain_for;
use catchment::{DomainId, HomeId};
use personae::PersonaId;

use super::{LogDoorClient, LogDoorError, LogOp, MAX_KEYS};

const TICK: Duration = Duration::from_millis(50);
const LOOK: Duration = Duration::from_secs(1);
const PATIENCE: Duration = Duration::from_secs(20);
const MEMORY: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct LogUse {
    pub endpoint: String,
    pub app: AppId,
    pub declaration: AppDeclaration,
    pub domain: String,
    pub persona: String,
}

impl LogUse {
    pub fn route(&self) -> Result<AppRouteId, LogDoorError> {
        AppRouteId::new(format!("mere/{}", self.domain))
            .map_err(|error| LogDoorError::Unexpected(error.to_string()))
    }

    fn address(&self, home: Option<HomeId>) -> Result<(Option<String>, AppRouteId), String> {
        let Some(home) = home else {
            return self.route().map(|r| (None, r)).map_err(|e| e.to_string());
        };
        let persona = PersonaId::from_uuid(self.persona.parse().map_err(|_| "Missing persona")?);
        if home.0.is_nil() {
            return Err("Missing Mere".into());
        }
        if home == HomeId::personal(persona) {
            return self.address(None);
        }
        let domain = DomainId::new(&self.domain).map_err(|e| e.to_string())?;
        let route = AppRouteId::new(format!(
            "mere/{}/{}",
            domain.as_str(),
            home.partition(persona, &domain)
        ))
        .map_err(|e| e.to_string())?;
        Ok((Some(home.0.to_string()), route))
    }

    async fn connect(&self, home: Option<HomeId>) -> Result<LogDoorClient, String> {
        let (selection, route) = self.address(home)?;
        ensure_domain_for(
            &self.endpoint,
            &self.app,
            &self.declaration,
            &self.domain,
            Some(&self.persona),
            selection.as_deref(),
        )
        .await?;
        LogDoorClient::open_at(self, route)
            .await
            .map_err(|error| error.to_string())
    }
}

type Reply<T> = oneshot::Sender<Result<T, LogDoorError>>;

enum Ask {
    Values(Vec<String>, Reply<Vec<Option<Vec<u8>>>>),
    Keys(LogOp, Reply<Vec<String>>),
    Apply(Vec<WriteOp>, Reply<()>),
    Enter(Reply<()>),
    Leave,
}

fn is_kept(key: &str) -> bool {
    key.starts_with("log/") || key.starts_with("op/")
}

fn ended() -> StoreError {
    StoreError::Backend("the shared store's connection has ended".into())
}

#[derive(Clone)]
pub struct HeldLog {
    asks: mpsc::UnboundedSender<Ask>,
    changes: watch::Receiver<u64>,
}

pub struct LogTurn(mpsc::UnboundedSender<Ask>);

impl Drop for LogTurn {
    fn drop(&mut self) {
        let _ = self.0.send(Ask::Leave);
    }
}

impl HeldLog {
    pub fn open(used: LogUse) -> Result<Self, String> {
        Self::hold(used, None)
    }

    /// Open only this owner's partition, including after reconnects.
    pub fn open_in(used: LogUse, home: HomeId) -> Result<Self, String> {
        Self::hold(used, Some(home))
    }
    fn hold(used: LogUse, home: Option<HomeId>) -> Result<Self, String> {
        let (asks, asked) = mpsc::unbounded_channel();
        let (changed, changes) = watch::channel(0);
        let (opened, open) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name(format!("{}-history", used.app.as_str()))
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => return drop(opened.send(Err(error.to_string()))),
                };
                runtime.block_on(async move {
                    match used.connect(home).await {
                        Ok(client) => {
                            changed.send_replace(client.generation());
                            let _ = opened.send(Ok(()));
                            Worker {
                                used,
                                home,
                                client: Some(client),
                                connection: 0,
                                turn: None,
                                waiting: VecDeque::new(),
                                changed,
                                entries: BTreeMap::new(),
                                held_bytes: 0,
                            }
                            .run(asked)
                            .await;
                        },
                        Err(error) => drop(opened.send(Err(error))),
                    }
                });
            })
            .map_err(|error| error.to_string())?;
        open.recv()
            .map_err(|_| "the shared store's connection did not start".to_string())??;
        Ok(Self { asks, changes })
    }

    async fn ask<T>(&self, ask: impl FnOnce(Reply<T>) -> Ask) -> Result<T, StoreError> {
        let (reply, answer) = oneshot::channel();
        self.asks.send(ask(reply)).map_err(|_| ended())?;
        Ok(answer.await.map_err(|_| ended())??)
    }

    pub async fn enter(&self) -> Result<LogTurn, StoreError> {
        self.ask(Ask::Enter).await?;
        Ok(LogTurn(self.asks.clone()))
    }

    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.clone()
    }
}

#[async_trait]
impl Backend for HeldLog {
    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let mut values = self.get_many(&[key.to_string()]).await?;
        Ok(values.pop().flatten())
    }

    async fn get_many(&self, keys: &[String]) -> Result<Vec<Option<Vec<u8>>>, StoreError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        self.ask(|reply| Ask::Values(keys.to_vec(), reply)).await
    }

    async fn put(&self, key: &str, bytes: &[u8]) -> Result<(), StoreError> {
        self.apply(&[WriteOp::Put {
            key: key.into(),
            value: bytes.to_vec(),
        }])
        .await
    }

    async fn delete(&self, key: &str) -> Result<(), StoreError> {
        self.apply(&[WriteOp::Delete { key: key.into() }]).await
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>, StoreError> {
        let prefix = prefix.to_string();
        self.ask(|reply| Ask::Keys(LogOp::List { prefix }, reply))
            .await
    }

    async fn scan(&self, start: &str, end: &str) -> Result<Vec<String>, StoreError> {
        let (start, end) = (start.to_string(), end.to_string());
        self.ask(|reply| Ask::Keys(LogOp::Scan { start, end }, reply))
            .await
    }

    async fn apply(&self, ops: &[WriteOp]) -> Result<(), StoreError> {
        if ops.is_empty() {
            return Ok(());
        }
        self.ask(|reply| Ask::Apply(ops.to_vec(), reply)).await
    }
}

enum Turn {
    Local(Reply<()>, Instant),
    Write(Vec<WriteOp>, Reply<()>, Instant),
}

struct Worker {
    used: LogUse,
    home: Option<HomeId>,
    client: Option<LogDoorClient>,
    connection: u64,
    turn: Option<u64>,
    waiting: VecDeque<Turn>,
    changed: watch::Sender<u64>,
    entries: BTreeMap<String, Vec<u8>>,
    held_bytes: usize,
}

impl Worker {
    async fn run(mut self, mut asked: mpsc::UnboundedReceiver<Ask>) {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut looked = Instant::now();
        loop {
            tokio::select! {
                biased;
                ask = asked.recv() => match ask {
                    Some(ask) => self.take(ask).await,
                    None => break,
                },
                _ = tick.tick() => {
                    self.next_turn().await;
                    if looked.elapsed() >= LOOK {
                        if let Ok(client) = self.client().await
                            && let Err(error) = client.done(LogOp::State).await
                        {
                            self.failed(&error);
                        }
                        looked = Instant::now();
                    }
                },
            }
            self.announce();
        }
        if let Some(client) = self.client.take() {
            let _ = client.close().await;
        }
    }

    fn announce(&self) {
        if let Some(client) = &self.client {
            let now = client.generation();
            self.changed.send_if_modified(|seen| {
                let moved = *seen != now;
                *seen = now;
                moved
            });
        }
    }

    fn failed(&mut self, error: &LogDoorError) {
        if matches!(error, LogDoorError::Door(_) | LogDoorError::Unexpected(_)) {
            self.client = None;
        }
    }

    async fn client(&mut self) -> Result<&mut LogDoorClient, LogDoorError> {
        if self.client.is_none() {
            let client = self
                .used
                .connect(self.home)
                .await
                .map_err(LogDoorError::Unexpected)?;
            self.connection += 1;
            self.client = Some(client);
        }
        Ok(self.client.as_mut().expect("just connected"))
    }

    async fn read<T>(
        &mut self,
        ask: impl AsyncFn(&mut LogDoorClient) -> Result<T, LogDoorError>,
    ) -> Result<T, LogDoorError> {
        let first = ask(self.client().await?).await;
        let Err(error) = first else { return first };
        self.failed(&error);
        if self.client.is_some() {
            return Err(error);
        }
        let again = ask(self.client().await?).await;
        if let Err(error) = &again {
            self.failed(error);
        }
        again
    }

    async fn take(&mut self, ask: Ask) {
        match ask {
            Ask::Values(keys, reply) => {
                let _ = reply.send(self.values(keys).await);
            },
            Ask::Keys(op, reply) => {
                let _ = reply.send(self.keys(op).await);
            },
            Ask::Apply(writes, reply) if self.turn.is_some() => {
                let _ = reply.send(self.write(&writes).await);
            },
            Ask::Apply(writes, reply) => {
                self.waiting
                    .push_back(Turn::Write(writes, reply, Instant::now()));
                self.next_turn().await;
            },
            Ask::Enter(reply) => {
                self.waiting.push_back(Turn::Local(reply, Instant::now()));
                self.next_turn().await;
            },
            Ask::Leave => {
                self.leave().await;
                self.next_turn().await;
            },
        }
    }

    async fn leave(&mut self) {
        let held = self.turn.take() == Some(self.connection);
        if held
            && let Some(client) = &mut self.client
            && let Err(error) = client.done(LogOp::Leave).await
        {
            self.failed(&error);
        }
    }

    fn remember(&mut self, key: &str, value: &[u8]) {
        if is_kept(key) && self.held_bytes + value.len() <= MEMORY {
            self.held_bytes += value.len();
            if let Some(old) = self.entries.insert(key.into(), value.to_vec()) {
                self.held_bytes -= old.len();
            }
        }
    }

    async fn values(&mut self, keys: Vec<String>) -> Result<Vec<Option<Vec<u8>>>, LogDoorError> {
        let missing: Vec<_> = keys
            .iter()
            .filter(|key| !self.entries.contains_key(*key))
            .cloned()
            .collect();
        let mut found = BTreeMap::new();
        for keys in missing.chunks(MAX_KEYS) {
            let values = self
                .read(async |client| client.values(keys.to_vec()).await)
                .await?;
            for (key, value) in keys.iter().zip(values) {
                if let Some(value) = value {
                    self.remember(key, &value);
                    found.insert(key.clone(), value);
                }
            }
        }
        Ok(keys
            .iter()
            .map(|key| found.get(key).or_else(|| self.entries.get(key)).cloned())
            .collect())
    }

    async fn keys(&mut self, op: LogOp) -> Result<Vec<String>, LogDoorError> {
        let keys = self
            .read(async |client| client.keys(op.clone()).await)
            .await?;
        let entries: Vec<_> = keys.iter().filter(|key| is_kept(key)).cloned().collect();
        if entries.len() > 1 && self.held_bytes < MEMORY {
            self.values(entries).await?;
        }
        Ok(keys)
    }

    async fn write(&mut self, writes: &[WriteOp]) -> Result<(), LogDoorError> {
        if self.turn.is_some_and(|turn| turn != self.connection) || self.client.is_none() {
            return Err(LogDoorError::Refused(
                "the connection was lost during a change, so it was not saved".into(),
            ));
        }
        let done = self.client().await?.apply(writes).await;
        match &done {
            Ok(()) => {
                for write in writes {
                    if let WriteOp::Put { key, value } = write {
                        self.remember(key, value);
                    }
                }
            },
            Err(error) => self.failed(error),
        }
        done
    }

    async fn enter(&mut self) -> Result<(), LogDoorError> {
        self.read(async |client| client.done(LogOp::Enter).await)
            .await?;
        self.turn = Some(self.connection);
        Ok(())
    }

    async fn next_turn(&mut self) {
        while self.turn.is_none()
            && let Some(turn) = self.waiting.pop_front()
        {
            let (Turn::Local(_, since) | Turn::Write(_, _, since)) = &turn;
            let entered = self.enter().await;
            if matches!(entered, Err(LogDoorError::Busy)) && since.elapsed() < PATIENCE {
                self.waiting.push_front(turn);
                return;
            }
            match (turn, entered) {
                (Turn::Local(reply, _), Ok(())) => {
                    if reply.send(Ok(())).is_err() {
                        self.leave().await;
                    }
                },
                (Turn::Write(writes, reply, _), Ok(())) => {
                    let done = self.write(&writes).await;
                    self.leave().await;
                    let _ = reply.send(done);
                },
                (Turn::Local(reply, _) | Turn::Write(_, reply, _), Err(error)) => {
                    let _ = reply.send(Err(error));
                },
            }
        }
    }
}
