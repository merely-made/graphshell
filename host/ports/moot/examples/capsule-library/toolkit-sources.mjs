// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

import { execFile } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { promisify } from 'node:util';

// Use the app's resolution, including any local source overrides. A nearby
// Cambium checkout may be at a different revision from the built web host.
export async function toolkitSources(runtime, digest) {
  const { stdout } = await promisify(execFile)('cargo', [
    'metadata', '--format-version', '1', '--filter-platform', 'wasm32-unknown-unknown',
    '--features', 'applets',
  ], { cwd: resolve(runtime, '..'), maxBuffer: 64 * 1024 * 1024 });
  const { packages } = JSON.parse(stdout);
  const sources = {};
  for (const [name, files] of [
    ['cambium-web', ['input.rs', 'lib.rs']],
    ['cambium-rootstock', ['lib.rs', 'owned_layout.rs']],
  ]) {
    const matches = packages.filter(pkg => pkg.name === name);
    if (matches.length !== 1) throw new Error('Expected one resolved ' + name + ', found ' + matches.length);
    const root = dirname(matches[0].manifest_path);
    for (const file of files) {
      sources[name + '/src/' + file] = digest(await readFile(join(root, 'src', file)));
    }
  }
  return sources;
}
