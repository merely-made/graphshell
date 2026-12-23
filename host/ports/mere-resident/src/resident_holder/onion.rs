#[cfg(feature = "tor")]
mod enabled {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use muniment::MemoryBackend;
    use murm_tor::{EmbeddedTor, WebOnion};
    use release_gateway::Gateway;
    use tokio::sync::Semaphore;

    const NAME: &str = "release-pages";
    const CONNECTIONS: usize = 128;
    const REACH_CHECK: Duration = Duration::from_secs(5);

    pub struct Onion {
        web: WebOnion,
        address: String,
        _tor: EmbeddedTor,
    }

    impl Onion {
        pub fn open(root: &Path) -> Result<Self, String> {
            let tor = EmbeddedTor::open(root.join("tor")).map_err(|error| error.to_string())?;
            let web = tor.web(NAME).map_err(|error| error.to_string())?;
            let address = web.address().map_err(|error| error.to_string())?;
            Ok(Self {
                web,
                address,
                _tor: tor,
            })
        }

        pub fn address(&self) -> String {
            self.address.clone()
        }

        pub async fn serve(self, gateway: Arc<Gateway<MemoryBackend>>) {
            tokio::join!(self.answer(gateway), self.announce());
        }

        async fn announce(&self) {
            while !self.web.reachable() {
                tokio::time::sleep(REACH_CHECK).await;
            }
            tracing::info!(address = %self.address, "release pages reachable over Tor");
        }

        async fn answer(&self, gateway: Arc<Gateway<MemoryBackend>>) {
            let slots = Arc::new(Semaphore::new(CONNECTIONS));
            let mut open = tokio::task::JoinSet::new();
            loop {
                while open.try_join_next().is_some() {}
                let Ok(slot) = slots.clone().acquire_owned().await else {
                    return;
                };
                let stream = match self.web.accept().await {
                    Ok(stream) => stream,
                    Err(error) => {
                        tracing::warn!(%error, "release pages left Tor");
                        return;
                    },
                };
                let gateway = gateway.clone();
                open.spawn(async move {
                    let _slot = slot;
                    gateway.connection(stream).await;
                });
            }
        }
    }
}

#[cfg(not(feature = "tor"))]
mod enabled {
    use std::convert::Infallible;
    use std::path::Path;
    use std::sync::Arc;

    use muniment::MemoryBackend;
    use release_gateway::Gateway;

    pub struct Onion(Infallible);

    impl Onion {
        pub fn open(_root: &Path) -> Result<Self, String> {
            Err("this build has no Tor; build it with the `tor` feature".into())
        }

        pub fn address(&self) -> String {
            match self.0 {}
        }

        pub async fn serve(self, _gateway: Arc<Gateway<MemoryBackend>>) {
            match self.0 {}
        }
    }
}

pub use enabled::Onion;
