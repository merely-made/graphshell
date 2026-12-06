// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The command line's usage text.

#[cfg(feature = "personal-sync")]
pub(super) fn usage() -> &'static str {
    "usage: djinn [--dir <vault-dir>] [--profile <name>] \
     [--browser-endpoint <private-endpoint>] [--data-root <dir>] \
     [--log-file <path>] [--log-filter <directives>] [--events-file <path>] [--diagnostics-config <path>] [--resident-diagnostics] \
     [--installed] [--prefer-passphrase]\n\
     personal sync: [--sync-graph <name>] [--sync-store <path>] \
     [--sync-root <64-hex-public-root>] [--sync-peer-node <64-hex-node-id>] \
     [--sync-peer <ticket>] [--sync-relay <url>] \
     [--sync-facet <id>] [--sync-access] [--sync-scenes] \
     [--sync-handlers] [--sync-blobs]\n\
     pair and exit: --pair-node <64-hex-node-id> \
     [--pair-root <64-hex-master-root>] [--pair-label <name>]\n\
     unpair and exit: --unpair-node <64-hex-node-id>\n\
     what the other device needs: --pairing-facts\n\
     seed a node at start: [--seed-node <address> <title>]\n\
     blobs at start: [--stage-blob <file>] [--fetch-blob <64-hex-hash>]\n\
     this binary's version and commit: --version\n\
     a running resident: --resident-status | --stop-resident | --show-mere-panel <@local|domain[@mere-id][/graph-id]> [--app-endpoint <endpoint>]\n\
     enrol a vault passphrase: --enroll-passphrase [--native] [--dir <vault-dir>]\n\
     unlock at the terminal: --unlock [--native] [--app-endpoint <endpoint>] (a resident if one answers, else the custodian itself; --native asks the resident)\n\
     lock a running resident: --lock [--app-endpoint <endpoint>]"
}

#[cfg(not(feature = "personal-sync"))]
pub(super) fn usage() -> &'static str {
    "usage: djinn [--dir <vault-dir>] [--profile <name>] \
     [--browser-endpoint <private-endpoint>] [--data-root <dir>] \
     [--log-file <path>] [--prefer-passphrase]\n\
     this binary's version and commit: --version"
}
