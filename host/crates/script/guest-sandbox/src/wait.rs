// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Running a guest call from synchronous code.

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;
use std::time::{Duration, Instant};

use crate::Floor;

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Drive `call` on this thread for at most `limit`. Fuel and epochs stop running guest
/// code; this stops a guest parked in a host call, such as a long sleep.
///
/// # Errors
///
/// `call`'s own, or that it was still waiting at the limit. Its instance is then spent.
pub fn block_on<R>(
    limit: Duration,
    floor: Floor,
    call: impl Future<Output = wasmtime::Result<R>>,
) -> wasmtime::Result<R> {
    match floor {
        Floor::Pure => drive(limit, call),
        // WASI's timers need a runtime to live on; without one, a guest's sleep panics.
        Floor::Interactive => {
            wasmtime_wasi::runtime::with_ambient_tokio_runtime(|| drive(limit, call))
        },
    }
}

fn drive<R>(
    limit: Duration,
    call: impl Future<Output = wasmtime::Result<R>>,
) -> wasmtime::Result<R> {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let started = Instant::now();
    let mut call = pin!(call);
    loop {
        if let Poll::Ready(result) = call.as_mut().poll(&mut cx) {
            return result;
        }
        let left = limit.saturating_sub(started.elapsed());
        if left.is_zero() {
            return Err(wasmtime::Error::msg(format!(
                "the guest was still waiting at its deadline ({limit:?})"
            )));
        }
        std::thread::park_timeout(left);
    }
}

/// Wait inside an asynchronous import on [`Floor::Interactive`], where the guest's deadline
/// can still end the call.
pub async fn pause(time: Duration) {
    tokio::time::sleep(time).await;
}
