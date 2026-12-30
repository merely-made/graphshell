//! Exercise the old dispatch fixture with generated upstream calls instead.
//! Projection's own release tests cover the resource destructor and retries.
#![cfg(feature = "wrpc")]
use graphshell_endpoint::channel::{Transport, block_on, caller, request};
use std::{
    io,
    sync::{Arc, Mutex},
    task::Poll,
};
use wit_bindgen_wrpc::wrpc_core::{ResourceBorrow, ResourceOwn};

mod generated {
    wit_bindgen_wrpc::generate!({path:"tests/wit",world:"conformance-loop",generate_all});
}
use generated::exports::test::conformance::values::*;
use generated::test::conformance::values as api;

#[derive(Default, Clone)]
struct Loopback(Arc<Mutex<Vec<String>>>);

impl HandlerHandle for Loopback {
    async fn new(&self, seed: u32) -> io::Result<ResourceOwn<Handle>> {
        Ok(ResourceOwn::from(seed.to_le_bytes().to_vec()))
    }
    async fn make(&self, name: String) -> io::Result<ResourceOwn<Handle>> {
        Ok(ResourceOwn::from(name.into_bytes()))
    }
    async fn type_(&self, this: ResourceBorrow<Handle>, match_: u32) -> io::Result<u32> {
        Ok(AsRef::<[u8]>::as_ref(&this).len() as u32 + match_)
    }
}
impl Handler for Loopback {
    async fn echo(&self, value: Bag) -> io::Result<Bag> {
        Ok(value)
    }
    async fn type_(&self, loop_: u32) -> io::Result<Result<ResourceOwn<Handle>, Shape>> {
        Ok(Ok(self.new(loop_).await?))
    }
    async fn later(&self, value: String) -> io::Result<String> {
        Ok(std::future::poll_fn(|cx| {
            let mut polls = self.0.lock().unwrap();
            polls.push(value.clone());
            if polls.len() == 1 {
                cx.waker().wake_by_ref();
                Poll::Pending
            } else {
                Poll::Ready(value.clone())
            }
        })
        .await)
    }
}
impl Transport for Loopback {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        let mut reply = Vec::new();
        let (hdr, stream) = request(&frame, &mut reply)?;
        let call = generated::handle(self, &hdr.instance, &hdr.name, stream)
            .map_err(|_| io::Error::other("unrecognized invocation"))?;
        block_on(call).map_err(io::Error::other)?;
        Ok(reply)
    }
}
#[test]
fn dispatch_borrows_a_pending_request_and_validates_before_effects() {
    struct Corrupt(Loopback);
    impl Transport for Corrupt {
        fn call(&mut self, mut frame: Vec<u8>) -> io::Result<Vec<u8>> {
            frame.push(0);
            self.0.call(frame)
        }
    }
    let mut link = Loopback::default();
    let handle = block_on(api::Handle::new(caller(&mut link), 37)).unwrap();
    assert_eq!(
        block_on(api::Handle::type_(
            caller(&mut link),
            &handle.as_borrow(),
            5
        ))
        .unwrap(),
        9
    );
    assert_eq!(
        block_on(api::type_(caller(&mut link), 37))
            .unwrap()
            .unwrap(),
        handle
    );
    let made = block_on(api::Handle::make(caller(&mut link), "m")).unwrap();
    assert_eq!(AsRef::<[u8]>::as_ref(&made), b"m");
    assert!(block_on(api::later(caller(&mut Corrupt(link.clone())), "abc")).is_err());
    assert!(link.0.lock().unwrap().is_empty());
    assert_eq!(
        block_on(api::later(caller(&mut link), "abc")).unwrap(),
        "abc"
    );
    assert_eq!(*link.0.lock().unwrap(), ["abc", "abc"]);
}
