use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use murm_i2p::{EmbeddedRouter, RouterConfig, Transit};
use tokio::sync::watch;
use transport::i2p::Bridge;

use super::{I2pRouterStateV1, I2pSettings};

pub(super) const FIRST_ROUTER_BACKOFF: Duration = Duration::from_secs(1);
pub(super) const MAX_ROUTER_BACKOFF: Duration = Duration::from_secs(300);
pub(super) const HEALTHY_ROUTER_RUN: Duration = Duration::from_secs(600);
const DEFAULT_TRANSIT_TUNNELS: usize = 256;

pub(super) trait SupervisedRouter: Send + 'static {
    fn sam(&self) -> SocketAddr;
    fn bridge(&self) -> Bridge {
        Bridge::new(self.sam())
    }
    fn stopped(&self) -> impl std::future::Future<Output = String> + Send;
    fn shutdown(self) -> impl std::future::Future<Output = ()> + Send;
}

impl SupervisedRouter for EmbeddedRouter {
    fn sam(&self) -> SocketAddr {
        self.report().sam
    }

    async fn stopped(&self) -> String {
        format!("{:?}", EmbeddedRouter::stopped(self).await)
    }

    async fn shutdown(self) {
        let _ = EmbeddedRouter::shutdown(self).await;
    }
}

pub(super) trait RouterStarter: Send + 'static {
    type Router: SupervisedRouter;
    fn start(
        &mut self,
        config: RouterConfig,
    ) -> impl std::future::Future<Output = Result<Self::Router, String>> + Send;
}

pub(super) struct EmbeddedStarter;

impl RouterStarter for EmbeddedStarter {
    type Router = EmbeddedRouter;

    async fn start(&mut self, config: RouterConfig) -> Result<Self::Router, String> {
        EmbeddedRouter::start(config)
            .await
            .map_err(|error| error.to_string())
    }
}

#[derive(Clone, Copy)]
pub(super) struct SupervisorTimings {
    pub first_backoff: Duration,
    pub max_backoff: Duration,
    pub healthy_after: Duration,
}

impl Default for SupervisorTimings {
    fn default() -> Self {
        Self {
            first_backoff: FIRST_ROUTER_BACKOFF,
            max_backoff: MAX_ROUTER_BACKOFF,
            healthy_after: HEALTHY_ROUTER_RUN,
        }
    }
}

pub(super) fn run_supervisor(
    storage: PathBuf,
    settings: I2pSettings,
    state_tx: watch::Sender<I2pRouterStateV1>,
    bridge_tx: watch::Sender<Option<Bridge>>,
    stop_rx: watch::Receiver<bool>,
) {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            state_tx.send_replace(I2pRouterStateV1::BackingOff {
                reason: error.to_string(),
                retry_ms: 0,
                restarts: 1,
            });
            return;
        },
    };
    runtime.block_on(supervise_loop(
        storage,
        settings,
        state_tx,
        bridge_tx,
        stop_rx,
        EmbeddedStarter,
        SupervisorTimings::default(),
    ));
}

pub(super) async fn supervise_loop<S: RouterStarter>(
    storage: PathBuf,
    settings: I2pSettings,
    state_tx: watch::Sender<I2pRouterStateV1>,
    bridge_tx: watch::Sender<Option<Bridge>>,
    mut stop_rx: watch::Receiver<bool>,
    mut starter: S,
    timings: SupervisorTimings,
) {
    let mut backoff = timings.first_backoff;
    let mut restarts = 0u32;
    let transit = if settings.carry_traffic {
        Transit::On {
            max_tunnels: DEFAULT_TRANSIT_TUNNELS,
        }
    } else {
        Transit::Off
    };
    loop {
        if *stop_rx.borrow() {
            bridge_tx.send_replace(None);
            state_tx.send_replace(I2pRouterStateV1::Stopped);
            return;
        }
        state_tx.send_replace(I2pRouterStateV1::Starting);
        bridge_tx.send_replace(None);
        let config = RouterConfig::new(&storage, transit, settings.publish_address);
        let (reason, healthy) = match starter.start(config).await {
            Ok(router) => {
                let started_at = Instant::now();
                let sam = router.sam();
                bridge_tx.send_replace(Some(router.bridge()));
                state_tx.send_replace(I2pRouterStateV1::Running { sam, restarts });
                let ended = tokio::select! {
                    () = async {
                        let _ = stop_rx.wait_for(|stop| *stop).await;
                    } => {
                        bridge_tx.send_replace(None);
                        state_tx.send_replace(I2pRouterStateV1::Stopped);
                        router.shutdown().await;
                        return;
                    },
                    ended = router.stopped() => ended,
                };
                (ended, started_at.elapsed() >= timings.healthy_after)
            },
            Err(error) => (error, false),
        };
        if healthy {
            backoff = timings.first_backoff;
        }
        restarts = restarts.saturating_add(1);
        let retry_ms = backoff.as_millis() as u64;
        bridge_tx.send_replace(None);
        state_tx.send_replace(I2pRouterStateV1::BackingOff {
            reason,
            retry_ms,
            restarts,
        });
        tracing::warn!(restarts, retry_ms, "I2P router stopped; waiting before restart");
        tokio::select! {
            _ = stop_rx.wait_for(|stop| *stop) => {
                state_tx.send_replace(I2pRouterStateV1::Stopped);
                return;
            },
            () = tokio::time::sleep(backoff) => {},
        }
        backoff = (backoff * 2).min(timings.max_backoff);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use tokio::sync::oneshot;

    use super::*;

    struct FakeRouter {
        sam: SocketAddr,
        end_rx: Mutex<Option<oneshot::Receiver<String>>>,
    }

    impl SupervisedRouter for FakeRouter {
        fn sam(&self) -> SocketAddr {
            self.sam
        }

        async fn stopped(&self) -> String {
            let rx = self.end_rx.lock().unwrap().take().unwrap();
            rx.await.unwrap_or_else(|_| "dropped".into())
        }

        async fn shutdown(self) {}
    }

    struct ScriptedStarter {
        runs: VecDeque<Result<(SocketAddr, oneshot::Receiver<String>), String>>,
    }

    impl RouterStarter for ScriptedStarter {
        type Router = FakeRouter;

        async fn start(&mut self, _config: RouterConfig) -> Result<Self::Router, String> {
            match self.runs.pop_front().expect("scripted router run") {
                Ok((sam, rx)) => Ok(FakeRouter {
                    sam,
                    end_rx: Mutex::new(Some(rx)),
                }),
                Err(err) => Err(err),
            }
        }
    }

    #[tokio::test]
    async fn supervisor_states_waits_and_healthy_backoff_reset() {
        let sam1: SocketAddr = "127.0.0.1:17656".parse().unwrap();
        let sam2: SocketAddr = "127.0.0.1:17657".parse().unwrap();
        let sam3: SocketAddr = "127.0.0.1:17658".parse().unwrap();
        let (end1_tx, end1_rx) = oneshot::channel();
        let (end2_tx, end2_rx) = oneshot::channel();
        let (end3_tx, end3_rx) = oneshot::channel();
        let (_end4_tx, end4_rx) = oneshot::channel();
        let starter = ScriptedStarter {
            runs: VecDeque::from([
                Ok((sam1, end1_rx)),
                Ok((sam2, end2_rx)),
                Ok((sam3, end3_rx)),
                Ok((sam1, end4_rx)),
            ]),
        };
        let timings = SupervisorTimings {
            first_backoff: Duration::from_millis(40),
            max_backoff: Duration::from_millis(400),
            healthy_after: Duration::from_millis(120),
        };
        let (state_tx, mut state_rx) = watch::channel(I2pRouterStateV1::Starting);
        let (bridge_tx, bridge_rx) = watch::channel(None);
        let (stop_tx, stop_rx) = watch::channel(false);
        let dir = tempfile::tempdir().unwrap();
        let task = tokio::spawn(supervise_loop(
            dir.path().to_path_buf(),
            I2pSettings::default(),
            state_tx,
            bridge_tx,
            stop_rx,
            starter,
            timings,
        ));

        state_rx
            .wait_for(|s| *s == I2pRouterStateV1::Running { sam: sam1, restarts: 0 })
            .await
            .unwrap();
        assert_eq!(bridge_rx.borrow().unwrap().addr(), sam1);

        let _ = end1_tx.send("Exited".into());
        state_rx
            .wait_for(|s| {
                matches!(
                    s,
                    I2pRouterStateV1::BackingOff {
                        retry_ms: 40,
                        restarts: 1,
                        ..
                    }
                )
            })
            .await
            .unwrap();
        assert!(bridge_rx.borrow().is_none());

        state_rx
            .wait_for(|s| *s == I2pRouterStateV1::Running { sam: sam2, restarts: 1 })
            .await
            .unwrap();
        let _ = end2_tx.send("Panicked".into());
        state_rx
            .wait_for(|s| {
                matches!(
                    s,
                    I2pRouterStateV1::BackingOff {
                        retry_ms: 80,
                        restarts: 2,
                        ..
                    }
                )
            })
            .await
            .unwrap();

        state_rx
            .wait_for(|s| *s == I2pRouterStateV1::Running { sam: sam3, restarts: 2 })
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(160)).await;
        let _ = end3_tx.send("ExitedAfterLongRun".into());
        tokio::time::timeout(
            Duration::from_secs(1),
            state_rx.wait_for(|s| {
                matches!(
                    s,
                    I2pRouterStateV1::BackingOff {
                        retry_ms: 40,
                        restarts: 3,
                        ..
                    }
                )
            }),
        )
        .await
        .expect("backoff did not reset to 40ms after a healthy run")
        .unwrap();

        let _ = stop_tx.send(true);
        task.await.unwrap();
        assert_eq!(*state_rx.borrow(), I2pRouterStateV1::Stopped);
    }
}
