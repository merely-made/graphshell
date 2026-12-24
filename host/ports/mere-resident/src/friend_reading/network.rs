use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Semaphore;
use transport::{AcceptedSession, Alpn, IrohStream, IrohTransport, Transport};

use super::{EXCHANGE, FriendReading};

const CONNECTIONS: usize = 32;
const TAKE_AWAY: Duration = Duration::from_secs(20);

pub(super) async fn listen(service: Weak<FriendReading>, transport: Arc<IrohTransport>) {
    let slots = Arc::new(Semaphore::new(CONNECTIONS));
    while let Ok(accepted) = transport.accept(Alpn::new(friend_reads::ALPN)).await {
        let Ok(slot) = Arc::clone(&slots).try_acquire_owned() else {
            continue;
        };
        let Some(service) = service.upgrade() else {
            break;
        };
        tokio::spawn(async move {
            let _slot = slot;
            if let Err(problem) = answer(&service, accepted).await {
                tracing::debug!(%problem, "a friend's read was not answered");
            }
        });
    }
}

async fn answer(
    service: &FriendReading,
    accepted: AcceptedSession<IrohStream>,
) -> Result<(), String> {
    let reader = accepted.peer.ok_or("the reader is not known")?.to_bytes();
    let mut stream = accepted.stream;
    let read = async {
        let mut asked = Vec::new();
        (&mut stream)
            .take(friend_reads::MAX_REQUEST_BYTES as u64 + 1)
            .read_to_end(&mut asked)
            .await
            .map_err(|error| error.to_string())?;
        if asked.len() > friend_reads::MAX_REQUEST_BYTES {
            return Err("the request is too large".into());
        }
        service.read(reader, &asked).await
    };
    let read = tokio::time::timeout(EXCHANGE, read)
        .await
        .unwrap_or_else(|_| Err("the page took too long".into()));
    let finished = async {
        stream.write_all(&friend_reads::answer(read)).await?;
        stream.shutdown().await?;
        Ok::<_, std::io::Error>(())
    };
    tokio::time::timeout(TAKE_AWAY, finished)
        .await
        .map_err(|_| "the reader did not take the answer".to_string())?
        .map_err(|error| error.to_string())
}
