import { execFile } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { promisify } from 'node:util';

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
