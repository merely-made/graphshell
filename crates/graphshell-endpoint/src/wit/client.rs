// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! [`SessionCalls`] through the generated client, over any transport.

use std::task::{Context, Poll};

use std::io;

use script_wire::Transport;

use super::bindings::{Client, Session};
use super::{Failure, Notice, SessionCalls};
use crate::values::projections as w;

/// The generated client as [`SessionCalls`].
pub struct Calls<T: Transport>(pub Client<T>);

impl<T: Transport> Calls<T> {
    pub fn new(transport: T) -> Self {
        Self(Client(transport))
    }
}

fn gone(e: io::Error) -> Failure {
    Failure::Disconnected(e.to_string())
}

impl<T: Transport> SessionCalls for Calls<T> {
    type Session = Session;
    fn mounts(&mut self) -> Result<Vec<String>, Failure> {
        self.0.mounts().map_err(gone)?
    }
    fn discover(&mut self, mount: Option<&str>) -> Result<w::EndpointDescriptor, Failure> {
        self.0.discover(mount.map(Into::into)).map_err(gone)?
    }
    fn open(
        &mut self,
        mount: Option<&str>,
        request: w::SessionOpen,
    ) -> Result<(Session, w::SessionOpened), Failure> {
        self.0.open(mount.map(Into::into), request).map_err(gone)?
    }
    fn snapshot(&mut self, s: &Session, ask: w::ProjectionAsk) -> Result<w::Envelope, Failure> {
        self.0.session_snapshot(s, ask).map_err(gone)?
    }
    fn fetch(&mut self, s: &Session, address: w::ContentHash) -> Result<w::ResourceBytes, Failure> {
        self.0.session_fetch(s, address).map_err(gone)?
    }
    fn chunk(
        &mut self,
        s: &Session,
        address: w::ContentHash,
        offset: u64,
        length: u32,
    ) -> Result<w::ResourceChunk, Failure> {
        self.0
            .session_chunk(s, address, offset, length)
            .map_err(gone)?
    }
    fn resume(&mut self, s: &Session, ask: w::ResumeAsk) -> Result<w::ResumeReply, Failure> {
        self.0.session_resume(s, ask).map_err(gone)?
    }
    fn intent(&mut self, s: &Session, call: w::IntentCall) -> Result<w::IntentResult, Failure> {
        self.0.session_intent(s, call).map_err(gone)?
    }
    fn query(&mut self, s: &Session, ask: w::QueryAsk) -> Result<w::QueryPage, Failure> {
        self.0.session_query(s, ask).map_err(gone)?
    }
    fn retained_pages(
        &mut self,
        s: &Session,
        limits: w::RetainedLimits,
    ) -> Result<w::RetainedPages, Failure> {
        self.0.session_retained_pages(s, limits).map_err(gone)?
    }
    fn suspend(&mut self, s: &Session) -> Result<(), Failure> {
        self.0.session_suspend(s).map_err(gone)?
    }
    fn take_notice(&mut self, s: &Session) -> Result<Option<Notice>, Failure> {
        self.0.session_take_notice(s).map_err(gone)?
    }
    fn wait_notice(&mut self, s: &Session) -> Result<Notice, Failure> {
        self.0.session_wait_notice(s).map_err(gone)?
    }
    /// This channel carries one call at a time and blocks, so this does.
    fn poll_wait(
        &mut self,
        s: &Session,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Notice, Failure>>> {
        Poll::Ready(Some(self.wait_notice(s)))
    }
    fn close(&mut self, s: Session) -> Result<(), Failure> {
        self.0.drop_session(s).map_err(gone)
    }
}
