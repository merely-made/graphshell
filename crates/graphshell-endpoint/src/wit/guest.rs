#[macro_export]
macro_rules! import_session {
    ($imports:ident, $($script:ident)::+) => {
        struct $imports;

        const _: () = {
            use std::pin::Pin;
            use std::rc::Rc;
            use std::task::{Context, Poll};
            use $($script)::+::projection_session as imported;
            use $crate::values::{Cross, projections as w};
            use $crate::wit::{Failure, Notice, SessionCalls};

            type Waiting = Pin<Box<dyn Future<Output = Result<Notice, Failure>>>>;

            pub struct Open {
                waiting: std::cell::RefCell<Option<Waiting>>,
                s: Rc<imported::Session>,
            }

            impl Open {
                fn poll(&self, cx: &mut Context<'_>) -> Poll<Result<Notice, Failure>> {
                    let mut waiting = self.waiting.borrow_mut();
                    let answer = waiting
                        .get_or_insert_with(|| {
                            let s = self.s.clone();
                            Box::pin(async move { s.wait_notice().await.cross() })
                        })
                        .as_mut()
                        .poll(cx);
                    if answer.is_ready() {
                        *waiting = None;
                    }
                    answer
                }
            }

            impl SessionCalls for $imports {
                type Session = Open;
                fn mounts(&mut self) -> Result<Vec<String>, Failure> {
                    imported::mounts().cross()
                }
                fn discover(
                    &mut self,
                    mount: Option<&str>,
                ) -> Result<w::EndpointDescriptor, Failure> {
                    imported::discover(mount).cross()
                }
                fn open(
                    &mut self,
                    mount: Option<&str>,
                    request: w::SessionOpen,
                ) -> Result<(Open, w::SessionOpened), Failure> {
                    match imported::open(mount, &request.cross()) {
                        Ok((session, opened)) => {
                            let (waiting, s) = (Default::default(), Rc::new(session));
                            Ok((Open { waiting, s }, opened.cross()))
                        },
                        Err(failure) => Err(failure.cross()),
                    }
                }
                fn snapshot(
                    &mut self,
                    s: &Open,
                    ask: w::ProjectionAsk,
                ) -> Result<w::Envelope, Failure> {
                    s.s.snapshot(&ask.cross()).cross()
                }
                fn fetch(
                    &mut self,
                    s: &Open,
                    address: w::ContentHash,
                ) -> Result<w::ResourceBytes, Failure> {
                    s.s.fetch(address.cross()).cross()
                }
                fn chunk(
                    &mut self,
                    s: &Open,
                    address: w::ContentHash,
                    offset: u64,
                    length: u32,
                ) -> Result<w::ResourceChunk, Failure> {
                    s.s.chunk(address.cross(), offset, length).cross()
                }
                fn resume(
                    &mut self,
                    s: &Open,
                    ask: w::ResumeAsk,
                ) -> Result<w::ResumeReply, Failure> {
                    s.s.resume(&ask.cross()).cross()
                }
                fn intent(
                    &mut self,
                    s: &Open,
                    call: w::IntentCall,
                ) -> Result<w::IntentResult, Failure> {
                    s.s.intent(&call.cross()).cross()
                }
                fn query(
                    &mut self,
                    s: &Open,
                    ask: w::QueryAsk,
                ) -> Result<w::QueryPage, Failure> {
                    s.s.query(&ask.cross()).cross()
                }
                fn retained_pages(
                    &mut self,
                    s: &Open,
                    limits: w::RetainedLimits,
                ) -> Result<w::RetainedPages, Failure> {
                    s.s.retained_pages(limits.cross()).cross()
                }
                fn suspend(&mut self, s: &Open) -> Result<(), Failure> {
                    s.s.suspend().cross()
                }
                fn take_notice(
                    &mut self,
                    s: &Open,
                ) -> Result<Option<Notice>, Failure> {
                    if s.waiting.borrow().is_some() {
                        return Ok(None);
                    }
                    s.s.take_notice().cross()
                }
                fn wait_notice(&mut self, s: &Open) -> Result<Notice, Failure> {
                    wit_bindgen::block_on(std::future::poll_fn(|cx| s.poll(cx)))
                }
                fn poll_wait(
                    &mut self,
                    s: &Open,
                    cx: &mut Context<'_>,
                ) -> Poll<Option<Result<Notice, Failure>>> {
                    s.poll(cx).map(Some)
                }
                fn end_wait(&mut self, s: &Open) {
                    *s.waiting.borrow_mut() = None;
                }
                fn close(&mut self, s: Open) -> Result<(), Failure> {
                    drop(s);
                    Ok(())
                }
            }
        };
    };
}

#[macro_export]
macro_rules! export_session {
    ($component:ident, $($exported:ident)::+, $handler:ty, $server:expr) => {
        const _: () = {
            use std::cell::{Cell, RefCell};
            use $($exported)::+ as exported;
            use $crate::values::{Cross, projections as w};
            use $crate::wit::Failure;
            use $crate::wit::bindings::{Handler, Session};

            thread_local! {
                static HANDLER: RefCell<Option<$handler>> = const { RefCell::new(None) };
            }

            fn with<R>(
                call: impl FnOnce(&mut $handler) -> Result<R, Failure>,
            ) -> Result<R, Failure> {
                HANDLER.with(|held| {
                    let mut held = held.borrow_mut();
                    let handler = match &mut *held {
                        Some(handler) => handler,
                        none => {
                            let made: Result<$handler, Failure> = ($server)();
                            none.insert(made?)
                        },
                    };
                    call(handler)
                })
            }

            pub struct Held(Session, Cell<bool>);

            struct Waited<'a>(&'a Cell<bool>);

            impl Drop for Waited<'_> {
                fn drop(&mut self) {
                    self.0.set(false);
                }
            }

            impl Drop for Held {
                fn drop(&mut self) {
                    let handle = Session(std::mem::take(&mut self.0.0));
                    let _ = with(|h| {
                        h.drop_session(handle);
                        Ok(())
                    });
                }
            }

            impl exported::Guest for $component {
                type Session = Held;
                fn mounts() -> Result<Vec<String>, exported::Failure> {
                    with(|h| h.mounts()).cross()
                }
                fn discover(
                    mount: Option<String>,
                ) -> Result<exported::EndpointDescriptor, exported::Failure> {
                    with(|h| h.discover(mount)).cross()
                }
                fn open(
                    mount: Option<String>,
                    request: exported::SessionOpen,
                ) -> Result<(exported::Session, exported::SessionOpened), exported::Failure>
                {
                    match with(|h| h.open(mount, request.cross())) {
                        Ok((session, opened)) => {
                            let held = Held(session, Cell::new(false));
                            Ok((exported::Session::new(held), opened.cross()))
                        },
                        Err(failure) => Err(failure.cross()),
                    }
                }
            }

            impl exported::GuestSession for Held {
                fn snapshot(
                    &self,
                    ask: exported::ProjectionAsk,
                ) -> Result<exported::Envelope, exported::Failure> {
                    with(|h| h.session_snapshot(&self.0, ask.cross())).cross()
                }
                fn fetch(
                    &self,
                    address: exported::ContentHash,
                ) -> Result<exported::ResourceBytes, exported::Failure> {
                    with(|h| h.session_fetch(&self.0, address.cross())).cross()
                }
                fn chunk(
                    &self,
                    address: exported::ContentHash,
                    offset: u64,
                    length: u32,
                ) -> Result<exported::ResourceChunk, exported::Failure> {
                    with(|h| h.session_chunk(&self.0, address.cross(), offset, length)).cross()
                }
                fn resume(
                    &self,
                    ask: exported::ResumeAsk,
                ) -> Result<exported::ResumeReply, exported::Failure> {
                    with(|h| h.session_resume(&self.0, ask.cross())).cross()
                }
                fn intent(
                    &self,
                    call: exported::IntentCall,
                ) -> Result<exported::IntentResult, exported::Failure> {
                    with(|h| h.session_intent(&self.0, call.cross())).cross()
                }
                fn query(
                    &self,
                    ask: exported::QueryAsk,
                ) -> Result<exported::QueryPage, exported::Failure> {
                    with(|h| h.session_query(&self.0, ask.cross())).cross()
                }
                fn retained_pages(
                    &self,
                    limits: exported::RetainedLimits,
                ) -> Result<exported::RetainedPages, exported::Failure> {
                    with(|h| h.session_retained_pages(&self.0, limits.cross())).cross()
                }
                fn suspend(&self) -> Result<(), exported::Failure> {
                    with(|h| h.session_suspend(&self.0)).cross()
                }
                fn take_notice(&self) -> Result<Option<exported::Notice>, exported::Failure> {
                    with(|h| h.session_take_notice(&self.0)).cross()
                }
                async fn wait_notice(&self) -> Result<exported::Notice, exported::Failure> {
                    if self.1.replace(true) {
                        let busy = Failure::Refused("the session is already waited on".into());
                        return Err(busy.cross());
                    }
                    let _waited = Waited(&self.1);
                    let next = std::future::poll_fn(|cx| {
                        with(|h| Ok(h.session_wait_notice(cx, &self.0)))
                            .unwrap_or_else(|failure| std::task::Poll::Ready(Err(failure)))
                    });
                    next.await.cross()
                }
            }
        };
    };
}

#[macro_export]
macro_rules! cross_session_values {
    ($($script:ident)::+) => {
        $crate::cross_scenes!($($script)::+::scenes);
        $crate::cross_scores!($($script)::+::scores);
        $crate::cross_projections!($($script)::+::projections);
    };
}
