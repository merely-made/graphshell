import { $init, generate } from '@bytecodealliance/jco-transpile/component';
import { readFile, readdir, mkdir, writeFile } from 'node:fs/promises';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { generateOptions, pack, toolRoles, sha256 } from './bundle.mjs';
import { defaults } from './authoring.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const folder = process.env.CARGO_TARGET_DIR;
if (!folder) throw Error('Set CARGO_TARGET_DIR to the Graphshell checkout target before building');
const guests = resolve(folder, 'wasm32-wasip2', process.argv.includes('--release') ? 'release' : 'debug');
const root = join(here, 'dist');
const compiler = resolve(dirname(fileURLToPath(import.meta.resolve('@bytecodealliance/jco-transpile/component'))), '..');
const { version } = JSON.parse(await readFile(join(compiler, 'package.json'), 'utf8'));
const vendor = join(compiler, 'vendor');
const assets = {};
await mkdir(join(root, 'vendor'), { recursive: true });
async function emit(path, source) {
    const bytes = typeof source === 'string' ? Buffer.from(source) : source;
    await writeFile(join(root, path), bytes);
    assets[path] = { digest: await sha256(bytes), length: bytes.length };
    return assets[path];
}
for (const path of ['index.html', 'style.css', 'app.mjs', 'authoring.mjs', 'bounds.mjs',
    'bundle.mjs', 'grant.mjs', 'execute.mjs', 'translate.mjs', 'joint.mjs', 'review.mjs',
    'joint.html', 'joint.css', 'joint-app.mjs', 'draft.mjs', 'availability.mjs']) {
    await emit(path, await readFile(join(here, path)));
}
await emit('vendor/LICENSE', await readFile(join(compiler, 'LICENSE')));
await emit('vendor/bindgen.mjs', await readFile(join(vendor, 'js-component-bindgen-component-instantiation.js')));
const cores = [];
for (const path of await readdir(vendor)) {
    if (!/^js-component-bindgen-component\.core\d*\.wasm$/.test(path)) continue;
    cores.push({ path, ...await emit('vendor/' + path, await readFile(join(vendor, path))) });
}
if (!cores.length) throw Error('Missing local translator');
await emit('vendor/translator.mjs',
    'export const translatorVersion = ' + JSON.stringify(version) + ';\nexport const cores = ' + JSON.stringify(cores) + ';\n');

const labels = ['Normalize line endings', 'Trim byte windows', 'Trim text leaves',
    'Withdraw statements', 'Move one tick earlier', 'Review related changes'];
const names = ['line_endings', 'trim_bytes', 'trim_tree', 'withdraw', 'shift', 'joint'];
const catalog = [];
await $init;
for (const [i, role] of toolRoles.entries()) {
    const componentFile = 'authoring_' + names[i] + '.wasm';
    const raw = await readFile(join(guests, componentFile));
    if (raw.length > defaults.componentBytes) throw Error('Oversize guest: ' + componentFile);
    const componentDigest = await sha256(raw);
    const bundle = pack(role, componentDigest, version, generate(raw, generateOptions), defaults.bundleBytes);
    const path = role + '.bundle';
    const { digest: bundleDigest } = await emit(path, bundle);
    catalog.push({ role, label: labels[i], componentFile, componentDigest, bundleDigest, path });
}
await emit('catalog.mjs', 'export const catalog = ' + JSON.stringify(catalog.filter(e => e.role !== 'joint'), null, 2)
    + ';\nexport const jointTool = ' + JSON.stringify(catalog.find(e => e.role === 'joint'), null, 2) + ';\n');
const policy = await readFile(join(here, 'offline.js'), 'utf8');
const identity = await sha256(Buffer.from(JSON.stringify(assets) + policy));
const bytes = Object.values(assets).reduce((n, { length }) => n + length, 0);
await writeFile(join(root, 'offline.js'), 'const version = "' + identity + '";\nconst assets = ' +
    JSON.stringify(assets) + ';\n' + policy);
console.log(JSON.stringify({ version, assets: Object.keys(assets).length, bytes, identity }));
