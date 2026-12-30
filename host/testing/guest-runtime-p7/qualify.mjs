// Build the same component bytes once for both Pulley widths. Artifacts go
// outside the checkout. Only ever deserialize output of this matched build.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';

const { values: { output, browser, time } } = parseArgs({ options: {
  output: { type: 'string' }, browser: { type: 'string' }, time: { type: 'boolean' },
} });
if (!output || !process.env.CARGO_TARGET_DIR) {
  throw new Error('Set CARGO_TARGET_DIR and pass --output <local evidence directory>');
}
const root = import.meta.dirname;
const contracts = resolve(root, '../../../crates');
const script = resolve(root, '../../crates/script');
const target = resolve(process.env.CARGO_TARGET_DIR);
const dir = resolve(output);
const site = join(dir, 'site');
const build = join(site, 'build');
mkdirSync(build, { recursive: true });

function run(command, args, save) {
  const { error, status, stdout } = spawnSync(command, args, {
    stdio: ['ignore', save ? 'pipe' : 'inherit', 'inherit'], encoding: 'utf8',
    env: { ...process.env, CARGO_TARGET_DIR: target },
  });
  if (error) throw error;
  if (save) writeFileSync(join(dir, save), stdout);
  if (status !== 0) throw new Error(command + ' failed: ' + (save ?? args.join(' ')));
  return stdout;
}

function compile(path, ...options) {
  run('cargo', ['build', '--manifest-path', join(path, 'Cargo.toml'), '--release', ...options]);
}

const guests = [
  ['projection', 'app-host/guest-projection', 'projection_guest'],
  ['document', 'document-host/guest', 'document_core_guest'],
  ['bomb', 'document-host/guest-bomb', 'document_core_guest_bomb'],
];
const patches = ['graphshell-endpoint', 'chirograph', 'vector-sheet'].flatMap(name => [
  '--config', "patch.'https://github.com/merely-made/graphshell.git'." + name +
    ".path='" + join(contracts, name).replaceAll('\\', '/') + "'",
]);
const wit = join(script, 'wit', 'world.wit');
const source = readFileSync(join(contracts, 'graphshell-endpoint/wit/world.wit'));
mkdirSync(join(script, 'wit'), { recursive: true });
if (!existsSync(wit) || !readFileSync(wit).equals(source)) {
  const staged = wit + '.' + process.pid + '.tmp';
  writeFileSync(staged, source);
  renameSync(staged, wit);
}
// Snapshot each build immediately. The checkout's Cargo target can be
// reused by another command while we are compiling the other guests.
const paths = guests.map(([key, path, name]) => {
  compile(join(script, path), '--target', 'wasm32-wasip2', ...(key === 'projection' ? patches : []));
  const input = join(dir, name + '.wasm');
  copyFileSync(join(target, 'wasm32-wasip2/release', name + '.wasm'), input);
  return input;
});
compile(join(root, 'tool'));
compile(join(root, 'wasm-host'), '--target', 'wasm32-unknown-unknown');
const tool = join(target, 'release', 'guest-runtime-p7-tool' + (process.platform === 'win32' ? '.exe' : ''));
const digest = path => createHash('sha256').update(readFileSync(path)).digest('hex');
const aot = (name, width) => join(build, name + '.pulley' + width + '.cwasm');
for (const [index, [name]] of guests.entries()) {
  const expected = digest(paths[index]);
  console.log(name, 'component SHA-256', expected);
  run(tool, ['imports', paths[index]], name + '-imports.txt');
  for (const width of [32, 64]) {
    run(tool, ['precompile', name, paths[index], aot(name, width), 'pulley' + width]);
    if (digest(paths[index]) !== expected) throw new Error(name + ' input changed during precompile');
  }
}
run(tool, ['native', ...guests.map(([name]) => aot(name, 64)), join(build, 'reference.json'),
  join(root, 'cases.json'), join(build, 'native-pulley64.json')]);
copyFileSync(join(target, 'wasm32-unknown-unknown/release/guest_runtime_p7_wasm_host.wasm'), join(build, 'host.wasm'));
copyFileSync(join(root, 'cases.json'), join(site, 'cases.json'));
cpSync(join(root, 'web'), join(site, 'web'), { recursive: true });
const flags = WebAssembly.Suspending ? [] : ['--experimental-wasm-jspi'];
const report = JSON.parse(run(process.execPath, [...flags, join(site, 'web/run-node.mjs')], 'node.json'));
console.log('Node', report.node, report.passed, report.projection.calls, 'calls,', report.cases.cases.length, 'cases');
if (time) {
  run(tool, ['time', ...paths], 'native-time.txt');
  run(process.execPath, [...flags, join(site, 'web/timing-node.mjs')], 'node-time.json');
}
if (browser) await chromium(browser);

async function chromium(executablePath) {
  const { chromium } = createRequire(join(dir, 'test.cjs'))('playwright-core');
  const server = createServer((req, res) => {
    if (!/^\/(web|build)\/[a-z0-9_.-]+$/.test(req.url) && req.url !== '/cases.json') {
      return res.writeHead(404).end();
    }
    try {
      const bytes = readFileSync(join(site, req.url));
      const mime = req.url.endsWith('.html') ? 'text/html'
        : req.url.endsWith('.js') ? 'text/javascript' : 'application/octet-stream';
      res.writeHead(200, { 'Content-Type': mime, 'Cache-Control': 'no-store' }).end(bytes);
    } catch {
      res.writeHead(404).end();
    }
  });
  const session = await chromium.launch({ executablePath, headless: true });
  try {
    await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
    const page = await session.newPage();
    for (const name of time ? ['index', 'timing'] : ['index']) {
      await page.goto('http://127.0.0.1:' + server.address().port + '/web/' + name + '.html');
      await page.waitForFunction(() => window.__result, undefined, { timeout: 180000 });
      const result = await page.evaluate(() => window.__result);
      writeFileSync(join(dir, name === 'index' ? 'browser.json' : 'browser-time.json'), JSON.stringify(result, null, 2));
      if (!result.passed) throw new Error(JSON.stringify(result));
      console.log('Chromium', session.version(), name, result.passed);
    }
  } finally {
    server.close();
    await session.close();
  }
}
