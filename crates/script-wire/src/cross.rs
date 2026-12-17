// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The same WIT value in two generators' types.

/// This value as another generator's type for the same WIT type. `script-witgen`'s
/// `cross_<interface>!` implements it both ways, for wit-bindgen's types in a guest and
/// Wasmtime's in a host.
pub trait Cross<T> {
    fn cross(self) -> T;
}

macro_rules! alike {
    ($($t:ty),* $(,)?) => {$(
        impl Cross<$t> for $t {
            fn cross(self) -> $t {
                self
            }
        }
    )*};
}

alike!((), bool, u8, i8, u16, i16, u32, i32, u64, i64, f32, f64, char, String);

impl<A: Cross<B>, B> Cross<Vec<B>> for Vec<A> {
    fn cross(self) -> Vec<B> {
        self.into_iter().map(Cross::cross).collect()
    }
}

impl<A: Cross<B>, B> Cross<Option<B>> for Option<A> {
    fn cross(self) -> Option<B> {
        self.map(Cross::cross)
    }
}

impl<A: Cross<B>, B, E: Cross<F>, F> Cross<Result<B, F>> for Result<A, E> {
    fn cross(self) -> Result<B, F> {
        match self {
            Ok(value) => Ok(value.cross()),
            Err(error) => Err(error.cross()),
        }
    }
}

impl<A: Cross<C>, B: Cross<D>, C, D> Cross<(C, D)> for (A, B) {
    fn cross(self) -> (C, D) {
        (self.0.cross(), self.1.cross())
    }
}
