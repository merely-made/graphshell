/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The old name of [`surface_api`], renamed 2026-12-07. Everything here is a
//! re-export, so types from either name are the same types. Delete this crate
//! once no sibling repository depends on `mere-surface-api`.

pub use surface_api::*;
