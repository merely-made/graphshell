use std::collections::VecDeque;

use chirograph::wire::ItemAssembler;
use chirograph::{
    Carrier, CarrierError, CarrierNotice, CarrierOutput, CarrierRequest, CarrierRequestBody,
    CarrierResponse, CarrierResponseBody,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::runtime::{Handle, Runtime};

pub enum CarrierRuntime {
    Owned(Runtime),
    Borrowed(Handle),
}

impl CarrierRuntime {
    pub fn owned() -> std::io::Result<Self> {
        Ok(Self::Owned(Runtime::new()?))
    }

    pub fn borrowed(handle: Handle) -> Self {
        Self::Borrowed(handle)
    }

    fn block_on<F: std::future::Future>(&self, future: F) -> F::Output {
        match self {
            CarrierRuntime::Owned(runtime) => runtime.block_on(future),
            CarrierRuntime::Borrowed(handle) => handle.block_on(future),
        }
    }
}

pub struct NetworkCarrier<S> {
    runtime: CarrierRuntime,
    writer: WriteHalf<S>,
    incoming: Incoming<ReadHalf<S>>,
    notices: VecDeque<CarrierNotice>,
    next_id: u64,
    closed: bool,
}

impl<S: AsyncRead + AsyncWrite + Unpin> NetworkCarrier<S> {
    pub fn over(stream: S, runtime: CarrierRuntime) -> Self {
        let (reader, writer) = tokio::io::split(stream);
        Self {
            runtime,
            writer,
            incoming: Incoming {
                reader,
                items: ItemAssembler::default(),
            },
            notices: VecDeque::new(),
            next_id: 1,
            closed: false,
        }
    }
}

async fn write_request<W>(writer: &mut W, request: &CarrierRequest) -> Result<(), CarrierError>
where
    W: AsyncWrite + Unpin,
{
    let item = chirograph::wire::encode(request).map_err(|error| {
        CarrierError::Disconnected(format!("could not encode carrier request: {error}"))
    })?;
    writer.write_all(&item).await.map_err(|error| {
        CarrierError::Disconnected(format!("could not send carrier request: {error}"))
    })?;
    writer.flush().await.map_err(|error| {
        CarrierError::Disconnected(format!("could not flush carrier request: {error}"))
    })
}

struct Incoming<R> {
    reader: R,
    items: ItemAssembler,
}

async fn next_item<R: AsyncRead + Unpin>(
    incoming: &mut Incoming<R>,
) -> std::io::Result<Option<Vec<u8>>> {
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        if let Some(item) = incoming
            .items
            .next_item()
            .map_err(chirograph::wire::invalid)?
        {
            return Ok(Some(item));
        }
        let read = incoming.reader.read(&mut chunk).await?;
        if read == 0 {
            incoming.items.finish().map_err(chirograph::wire::invalid)?;
            return Ok(None);
        }
        incoming.items.push(&chunk[..read]);
    }
}

async fn read_output<R>(incoming: &mut Incoming<R>) -> Result<CarrierOutput, CarrierError>
where
    R: AsyncRead + Unpin,
{
    let item = next_item(incoming)
        .await
        .map_err(|error| {
            CarrierError::Disconnected(format!("could not read carrier output: {error}"))
        })?
        .ok_or_else(|| {
            CarrierError::Disconnected("endpoint closed without an output frame".into())
        })?;
    chirograph::wire::decode::<CarrierOutput>(&item)
        .map_err(|error| CarrierError::Disconnected(format!("invalid carrier output: {error}")))
}

impl<S: AsyncRead + AsyncWrite + Unpin> Carrier for NetworkCarrier<S> {
    fn request(&mut self, body: CarrierRequestBody) -> Result<CarrierResponseBody, CarrierError> {
        if self.closed {
            return Err(CarrierError::Disconnected(
                "projection carrier is closed".into(),
            ));
        }
        let id = self.next_id;
        self.next_id += 1;
        let Self {
            runtime,
            writer,
            incoming,
            notices,
            ..
        } = self;
        runtime.block_on(async move {
            write_request(writer, &CarrierRequest { id, body }).await?;
            loop {
                match read_output(incoming).await? {
                    CarrierOutput::Notice(notice) => notices.push_back(notice),
                    CarrierOutput::Response(response) => {
                        return match_response(response, id);
                    },
                }
            }
        })
    }

    fn take_notice(&mut self) -> Option<CarrierNotice> {
        self.notices.pop_front()
    }

    fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError> {
        if let Some(notice) = self.take_notice() {
            return Ok(notice);
        }
        if self.closed {
            return Err(CarrierError::Disconnected(
                "projection carrier is closed".into(),
            ));
        }
        let Self {
            runtime, incoming, ..
        } = self;
        runtime.block_on(async move {
            match read_output(incoming).await? {
                CarrierOutput::Notice(notice) => Ok(notice),
                CarrierOutput::Response(response) => Err(CarrierError::Disconnected(format!(
                    "endpoint sent unexpected response {} while Graphshell waited for a notice",
                    response.id
                ))),
            }
        })
    }

    fn shutdown(&mut self) -> Result<(), CarrierError> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let Self {
            runtime, writer, ..
        } = self;
        runtime
            .block_on(async move { writer.shutdown().await })
            .map_err(|error| {
                CarrierError::Disconnected(format!(
                    "projection carrier did not close cleanly: {error}"
                ))
            })
    }
}

fn match_response(response: CarrierResponse, id: u64) -> Result<CarrierResponseBody, CarrierError> {
    if response.id != id {
        return Err(CarrierError::Disconnected(format!(
            "carrier response id {} did not match request {id}",
            response.id
        )));
    }
    response
        .body
        .map_err(chirograph::CarrierFailure::into_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chirograph::{ProjectionSession, Revision, SceneEpoch};
    use tokio::io::AsyncWriteExt;

    fn notice() -> CarrierNotice {
        CarrierNotice {
            session: ProjectionSession("fixture:scene".into()),
            epoch: SceneEpoch(3),
            revision: Revision(2),
        }
    }

    fn response(id: u64, body: CarrierResponseBody) -> CarrierOutput {
        CarrierOutput::Response(CarrierResponse { id, body: Ok(body) })
    }

    fn scripted(
        runtime: &Runtime,
        script: Vec<CarrierOutput>,
    ) -> NetworkCarrier<tokio::io::DuplexStream> {
        let (client, mut server) = tokio::io::duplex(64 * 1024);
        runtime.spawn(async move {
            for frame in script {
                let item = chirograph::wire::encode(&frame).unwrap();
                server.write_all(&item).await.unwrap();
                server.flush().await.unwrap();
            }
            std::future::pending::<()>().await;
        });
        NetworkCarrier::over(client, CarrierRuntime::borrowed(runtime.handle().clone()))
    }

    #[test]
    fn a_request_is_answered_by_the_response_that_carries_its_id() {
        let runtime = Runtime::new().unwrap();
        let mut carrier = scripted(&runtime, vec![response(1, CarrierResponseBody::Closed)]);
        assert!(matches!(
            carrier.request(CarrierRequestBody::Close).unwrap(),
            CarrierResponseBody::Closed
        ));
    }

    #[test]
    fn a_notice_in_flight_is_queued_rather_than_mistaken_for_an_answer() {
        let runtime = Runtime::new().unwrap();
        let mut carrier = scripted(
            &runtime,
            vec![
                CarrierOutput::Notice(notice()),
                response(1, CarrierResponseBody::Closed),
            ],
        );
        assert!(matches!(
            carrier.request(CarrierRequestBody::Close).unwrap(),
            CarrierResponseBody::Closed
        ));
        assert_eq!(carrier.take_notice(), Some(notice()));
        assert_eq!(carrier.take_notice(), None, "a notice is delivered once");
    }

    #[test]
    fn waiting_for_a_notice_blocks_until_the_endpoint_rings() {
        let runtime = Runtime::new().unwrap();
        let (client, mut server) = tokio::io::duplex(64 * 1024);
        runtime.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            let item = chirograph::wire::encode(&CarrierOutput::Notice(notice())).unwrap();
            server.write_all(&item).await.unwrap();
            server.flush().await.unwrap();
            std::future::pending::<()>().await;
        });
        let mut carrier =
            NetworkCarrier::over(client, CarrierRuntime::borrowed(runtime.handle().clone()));
        assert_eq!(carrier.wait_for_notice().unwrap(), notice());
    }

    #[test]
    fn a_response_for_another_request_is_an_error_rather_than_a_wrong_answer() {
        let runtime = Runtime::new().unwrap();
        let mut carrier = scripted(&runtime, vec![response(99, CarrierResponseBody::Closed)]);
        let error = carrier.request(CarrierRequestBody::Close).unwrap_err();
        assert!(
            error.message().contains("did not match request 1"),
            "{error}"
        );
        assert!(
            error.is_disconnected(),
            "a stream that lost its place cannot be recovered by asking again"
        );
    }

    #[test]
    fn a_closed_carrier_refuses_rather_than_writing_to_a_dead_stream() {
        let runtime = Runtime::new().unwrap();
        let mut carrier = scripted(&runtime, Vec::new());
        carrier.shutdown().unwrap();
        carrier.shutdown().expect("a second shutdown is a no-op");
        let error = carrier.request(CarrierRequestBody::Close).unwrap_err();
        assert!(error.message().contains("closed"), "{error}");
        assert!(error.is_disconnected());
    }
}
