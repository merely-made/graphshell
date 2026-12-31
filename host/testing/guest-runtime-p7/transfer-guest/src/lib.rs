//! The guest owns one read buffer. Only the receiving host can publish.
wit_bindgen::generate!({
    path: "../../../../crates/graphshell-endpoint/tests/streaming/wit",
    world: "receiver",
    generate_all,
});

use test::bounded::staging;

thread_local! {static RECEIVED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };}
struct Component;
impl Guest for Component {
    async fn progress() -> u64 {
        RECEIVED.get()
    }

    async fn consume(expected: u64, capacity: u32) -> Result<u64, String> {
        if !(1..=16 * 1024).contains(&capacity) {
            return Err("invalid capacity".into());
        }
        RECEIVED.set(0);
        let (mut body, done) = test::bounded::keyframes::read();
        let drain = async move {
            let mut total = 0_u64;
            let mut buf = Vec::with_capacity(capacity as usize);
            loop {
                let (status, mut bytes) = body.read(buf).await;
                match status {
                    wit_bindgen::StreamResult::Dropped => break,
                    wit_bindgen::StreamResult::Cancelled => return Err("cancelled".into()),
                    wit_bindgen::StreamResult::Complete(n) => {
                        if n == 0 || n != bytes.len() || n > capacity as usize {
                            return Err("read bound".into());
                        }
                        total = total.checked_add(n as u64).ok_or("overflow")?;
                        if total > expected {
                            return Err("length".into());
                        }
                        if !staging::append(&bytes) {
                            return Err("cancelled".into());
                        }
                        if RECEIVED.replace(total) == 0 {
                            staging::pause().await;
                        }
                        bytes.clear();
                        buf = bytes;
                    },
                }
            }
            if total != expected {
                return Err("length".into());
            }
            Ok::<_, String>(total)
        };
        let (total, ()) =
            futures_util::future::try_join(drain, std::future::IntoFuture::into_future(done))
                .await?;
        Ok(total)
    }
}
export!(Component);
