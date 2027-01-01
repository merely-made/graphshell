use crate::driver::ItemDriven;
use chirograph::wire::ItemAssembler;
use chirograph::{
    CapabilityProfile, CarrierOutput, CarrierRequest, CarrierRequestBody, CarrierResponseBody,
    ProtocolVersion, SessionOpen, SessionOpened,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};

#[derive(Debug)]
pub enum PumpError {
    Io(std::io::Error),
    Closed,
    Session(String),
}

impl std::fmt::Display for PumpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "session stream failed: {error}"),
            Self::Closed => write!(f, "the session stream ended"),
            Self::Session(reason) => write!(f, "{reason}"),
        }
    }
}

impl std::error::Error for PumpError {}

impl From<std::io::Error> for PumpError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

pub async fn read_item<R: AsyncRead + Unpin>(
    reader: &mut R,
    items: &mut ItemAssembler,
) -> std::io::Result<Option<Vec<u8>>> {
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        if let Some(item) = items.next_item().map_err(chirograph::wire::invalid)? {
            return Ok(Some(item));
        }
        let read = reader.read(&mut chunk).await?;
        if read == 0 {
            items.finish().map_err(chirograph::wire::invalid)?;
            return Ok(None);
        }
        items.push(&chunk[..read]);
    }
}

pub struct ItemPump<S> {
    reader: ReadHalf<S>,
    items: ItemAssembler,
    writer: WriteHalf<S>,
}

impl<S: AsyncRead + AsyncWrite> ItemPump<S> {
    pub fn new(stream: S) -> Self {
        let (reader, writer) = tokio::io::split(stream);
        Self {
            reader,
            items: ItemAssembler::default(),
            writer,
        }
    }

    pub async fn send(&mut self, item: &[u8]) -> Result<(), PumpError> {
        self.writer.write_all(item).await?;
        self.writer.flush().await?;
        Ok(())
    }

    pub async fn recv(&mut self) -> Result<Option<Vec<u8>>, PumpError> {
        Ok(read_item(&mut self.reader, &mut self.items).await?)
    }

    pub async fn open(
        &mut self,
        capabilities: CapabilityProfile,
    ) -> Result<SessionOpened, PumpError> {
        let request = CarrierRequest {
            id: 0,
            body: CarrierRequestBody::Open(Box::new(SessionOpen {
                version: ProtocolVersion::V1_4,
                capabilities,
            })),
        };
        let item = chirograph::wire::encode(&request)
            .map_err(|error| PumpError::Session(format!("could not encode the open: {error}")))?;
        self.send(&item).await?;
        loop {
            let Some(item) = self.recv().await? else {
                return Err(PumpError::Closed);
            };
            let output = chirograph::wire::decode::<CarrierOutput>(&item).map_err(|error| {
                PumpError::Session(format!("the endpoint sent an unreadable item: {error}"))
            })?;
            match output {
                CarrierOutput::Notice(_) => continue,
                CarrierOutput::Response(response) if response.id == 0 => {
                    return match response.body {
                        Ok(CarrierResponseBody::Opened(mut opened)) => {
                            // A legacy endpoint can echo Open while advertising
                            // only older snapshots. Never infer 1.4 from the echo.
                            if !opened.version.supported() {
                                return Err(PumpError::Session(
                                    "unsupported session version".into(),
                                ));
                            }
                            opened
                                .negotiate(ProtocolVersion::V1_4)
                                .map_err(PumpError::Session)?;
                            opened
                                .check_version(ProtocolVersion::V1_4)
                                .map_err(PumpError::Session)?;
                            Ok(*opened)
                        },
                        Ok(_) => Err(PumpError::Session(
                            "the endpoint answered the open with something else".into(),
                        )),
                        Err(failure) => Err(PumpError::Session(failure.message)),
                    };
                },
                CarrierOutput::Response(response) => {
                    return Err(PumpError::Session(format!(
                        "the endpoint answered request {} before the open",
                        response.id
                    )));
                },
            }
        }
    }

    pub async fn drive<L, F>(&mut self, session: &mut L, settled: F) -> Result<(), PumpError>
    where
        L: ItemDriven,
        F: Fn(&L) -> bool,
    {
        loop {
            for item in session.take_outgoing() {
                self.send(&item).await?;
            }
            if settled(session) {
                return Ok(());
            }
            let Some(item) = self.recv().await? else {
                return Err(PumpError::Closed);
            };
            session.on_item(&item).map_err(PumpError::Session)?;
        }
    }

    pub async fn shutdown(mut self) -> Result<(), PumpError> {
        self.writer.shutdown().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chirograph::{CarrierResponse, EndpointDescriptor, SessionStatus};

    struct Counting {
        sent: u64,
        answered: u64,
        count: u64,
        outbox: Vec<Vec<u8>>,
    }

    impl ItemDriven for Counting {
        fn take_outgoing(&mut self) -> Vec<Vec<u8>> {
            if self.outbox.is_empty() && self.sent == self.answered && self.sent < self.count {
                self.sent += 1;
                let request = CarrierRequest {
                    id: self.sent,
                    body: CarrierRequestBody::Close,
                };
                self.outbox
                    .push(chirograph::wire::encode(&request).unwrap());
            }
            std::mem::take(&mut self.outbox)
        }

        fn on_item(&mut self, item: &[u8]) -> Result<(), String> {
            match chirograph::wire::decode::<CarrierOutput>(item).map_err(|e| e.to_string())? {
                CarrierOutput::Response(response) if response.id == self.sent => {
                    self.answered += 1;
                    Ok(())
                },
                CarrierOutput::Notice(_) => Ok(()),
                other => Err(format!("unexpected {other:?}")),
            }
        }
    }

    async fn echo_endpoint(stream: tokio::io::DuplexStream) {
        let mut pump = ItemPump::new(stream);
        while let Some(item) = pump.recv().await.unwrap() {
            let request: CarrierRequest = chirograph::wire::decode(&item).unwrap();
            let body = match request.body {
                CarrierRequestBody::Open(open) => {
                    CarrierResponseBody::Opened(Box::new(SessionOpened {
                        version: open.version,
                        descriptor: EndpointDescriptor {
                            label: "echo".into(),
                            projections: Vec::new(),
                        },
                        status: SessionStatus::Live,
                        expires_at_ms: None,
                    }))
                },
                _ => CarrierResponseBody::Closed,
            };
            let output = chirograph::wire::encode(&CarrierOutput::Response(CarrierResponse {
                id: request.id,
                body: Ok(body),
            }))
            .unwrap();
            let (head, tail) = output.split_at(output.len() / 2);
            pump.send(head).await.unwrap();
            pump.send(tail).await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_session_opens_and_runs_until_settled_over_one_stream() {
        let (client, server) = tokio::io::duplex(4096);
        let endpoint = tokio::spawn(echo_endpoint(server));
        let mut pump = ItemPump::new(client);
        let opened = pump.open(CapabilityProfile::default()).await.unwrap();
        assert_eq!(opened.descriptor.label, "echo");
        assert_eq!(opened.version, ProtocolVersion::V1);

        let mut session = Counting {
            sent: 0,
            answered: 0,
            count: 3,
            outbox: Vec::new(),
        };
        pump.drive(&mut session, |session| session.answered == session.count)
            .await
            .unwrap();
        assert_eq!((session.sent, session.answered), (3, 3));
        pump.shutdown().await.unwrap();
        endpoint.await.unwrap();
    }

    #[tokio::test]
    async fn a_stream_that_ends_early_is_reported() {
        let (client, server) = tokio::io::duplex(4096);
        drop(server);
        let mut pump = ItemPump::new(client);
        assert!(matches!(
            pump.open(CapabilityProfile::default()).await,
            Err(PumpError::Io(_) | PumpError::Closed)
        ));
    }
}
