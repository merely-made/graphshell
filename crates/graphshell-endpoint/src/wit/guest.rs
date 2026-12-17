// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The projection session inside a component: what a guest that imports one, exports one,
//! or does both would otherwise write by hand over wit-bindgen's types.

/// Defines `struct $imports`, the imported projection session as
/// [`SessionCalls`](crate::wit::SessionCalls). `$script` is the module wit-bindgen put the
/// `mere:script` imports in, usually `mere::script`. Invoke it once, and
/// [`cross_session_values!`](crate::cross_session_values) beside it.
#[macro_export]
macro_rules! import_session {
    ($imports:ident, $($script:ident)::+) => {
        /// The imported projection session.
        struct $imports;

        const _: () = {
            use $($script)::+::projection_session as imported;
            use $crate::values::{Cross, projections as w};
            use $crate::wit::{Failure, Notice, SessionCalls};

            impl SessionCalls for $imports {
                type Session = imported::Session;
                fn discover(&mut self) -> Result<w::EndpointDescriptor, Failure> {
                    imported::discover().cross()
                }
                fn open(
                    &mut self,
                    request: w::SessionOpen,
                ) -> Result<(imported::Session, w::SessionOpened), Failure> {
                    match imported::open(&request.cross()) {
                        Ok((session, opened)) => Ok((session, opened.cross())),
                        Err(failure) => Err(failure.cross()),
                    }
                }
                fn snapshot(
                    &mut self,
                    s: &imported::Session,
                    ask: w::ProjectionAsk,
                ) -> Result<w::Envelope, Failure> {
                    s.snapshot(&ask.cross()).cross()
                }
                fn fetch(
                    &mut self,
                    s: &imported::Session,
                    address: w::ContentHash,
                ) -> Result<w::ResourceBytes, Failure> {
                    s.fetch(address.cross()).cross()
                }
                fn chunk(
                    &mut self,
                    s: &imported::Session,
                    address: w::ContentHash,
                    offset: u64,
                    length: u32,
                ) -> Result<w::ResourceChunk, Failure> {
                    s.chunk(address.cross(), offset, length).cross()
                }
                fn resume(
                    &mut self,
                    s: &imported::Session,
                    ask: w::ResumeAsk,
                ) -> Result<w::ResumeReply, Failure> {
                    s.resume(&ask.cross()).cross()
                }
                fn intent(
                    &mut self,
                    s: &imported::Session,
                    call: w::IntentCall,
                ) -> Result<w::IntentResult, Failure> {
                    s.intent(&call.cross()).cross()
                }
                fn query(
                    &mut self,
                    s: &imported::Session,
                    ask: w::QueryAsk,
                ) -> Result<w::QueryPage, Failure> {
                    s.query(&ask.cross()).cross()
                }
                fn retained_pages(
                    &mut self,
                    s: &imported::Session,
                    limits: w::RetainedLimits,
                ) -> Result<w::RetainedPages, Failure> {
                    s.retained_pages(limits.cross()).cross()
                }
                fn suspend(&mut self, s: &imported::Session) -> Result<(), Failure> {
                    s.suspend().cross()
                }
                fn take_notice(
                    &mut self,
                    s: &imported::Session,
                ) -> Result<Option<Notice>, Failure> {
                    s.take_notice().cross()
                }
                fn wait_notice(&mut self, s: &imported::Session) -> Result<Notice, Failure> {
                    s.wait_notice().cross()
                }
                fn close(&mut self, s: imported::Session) -> Result<(), Failure> {
                    drop(s);
                    Ok(())
                }
            }
        };
    };
}

/// Exports a projection session from `$component` through a
/// [`Handler`](crate::wit::bindings::Handler). `$exported` is the module wit-bindgen put
/// the exported `projection_session` in. `$server` makes the handler, once, on the first
/// call; a failure to make it is that call's answer, and the next call tries again. Invoke
/// [`cross_session_values!`](crate::cross_session_values) beside it.
#[macro_export]
macro_rules! export_session {
    ($component:ident, $($exported:ident)::+, $handler:ty, $server:expr) => {
        const _: () = {
            use std::cell::RefCell;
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

            /// One exported session: the handler's handle for it.
            pub struct Held(Session);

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
                fn discover() -> Result<exported::EndpointDescriptor, exported::Failure> {
                    with(|h| h.discover()).cross()
                }
                fn open(
                    request: exported::SessionOpen,
                ) -> Result<(exported::Session, exported::SessionOpened), exported::Failure>
                {
                    match with(|h| h.open(request.cross())) {
                        Ok((session, opened)) => {
                            Ok((exported::Session::new(Held(session)), opened.cross()))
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
                fn wait_notice(&self) -> Result<exported::Notice, exported::Failure> {
                    with(|h| h.session_wait_notice(&self.0)).cross()
                }
            }
        };
    };
}

/// Every value a projection session exchanges, converted between ours and another
/// generator's types. `$script` is the module holding theirs, usually `mere::script`.
#[macro_export]
macro_rules! cross_session_values {
    ($($script:ident)::+) => {
        $crate::cross_scenes!($($script)::+::scenes);
        $crate::cross_scores!($($script)::+::scores);
        $crate::cross_projections!($($script)::+::projections);
    };
}
