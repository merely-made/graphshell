use super::*;
pub(super) struct CloseEndpoint(
    pub(super) Arc<IrohTransport>,
    pub(super) tokio::runtime::Handle,
);
impl Drop for CloseEndpoint {
    fn drop(&mut self) {
        // Each guest owns a dedicated endpoint. Dropping just the stream
        // leaves the holder waiting on Iroh's idle timer before it can
        // remove this guest's presence and stop serving Live selections.
        let endpoint = self.0.clone();
        self.1.spawn(async move {
            let _ = endpoint.close().await;
        });
    }
}
