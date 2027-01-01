// A real localhost Chromium deployment. Node serves static assets, supplies
// the original components as local files and independently checks the results.
import { chromium } from 'playwright-core';
import { createServer } from 'node:http';
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import { dirname, join, resolve, extname } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { catalog } from './dist/catalog.mjs';
import { sha256 } from './bundle.mjs';
import { qualifyJoint } from './qualify-joint.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const site = join(here, 'dist');
const folder = process.env.CARGO_TARGET_DIR;
if (!folder) throw Error('Set CARGO_TARGET_DIR to the Graphshell checkout target');
const output = process.env.AUTHORING_OUTPUT;
const guests = resolve(folder, 'wasm32-wasip2', process.argv.includes('--release') ? 'release' : 'debug');
const contentType = { '.mjs': 'text/javascript', '.js': 'text/javascript', '.html': 'text/html',
    '.css': 'text/css', '.wasm': 'application/wasm' };
let offline = false;
const requestsAfterOffline = [];
const server = createServer(async (request, response) => {
    const path = request.url === '/' ? '/index.html' : request.url;
    if (offline) {
        requestsAfterOffline.push(path);
        response.writeHead(503).end();
        return;
    }
    if (!/^\/(?:vendor\/)?[a-zA-Z0-9_][a-zA-Z0-9_.-]*$/.test(path)) {
        response.writeHead(404).end();
        return;
    }
    try {
        const bytes = await readFile(join(site, path));
        if (path === '/execute.mjs') {
            response.setHeader('Content-Security-Policy', "default-src 'none'; script-src 'self' blob: 'wasm-unsafe-eval'; connect-src 'none'; worker-src 'none'");
        }
        if (path === '/translate.mjs') {
            response.setHeader('Content-Security-Policy', "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; worker-src 'none'");
        }
        response.writeHead(200, { 'Content-Type': contentType[extname(path)] ?? 'application/octet-stream',
            'Content-Length': bytes.length, 'Cache-Control': 'no-store' }).end(bytes);
    } catch { response.writeHead(404).end(); }
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
let browser;
try {
    browser = await chromium.launch({ executablePath: process.env.CHROME, headless: true });
    const context = await browser.newContext({ viewport: { width: 1360, height: 910 } });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => { errors.push(error.message); console.error(error.message); });
    page.on('console', msg => { if (msg.type() === 'error') console.error(msg.text()); });
    await page.goto('http://127.0.0.1:' + server.address().port + '/');
    await page.waitForFunction(() => navigator.serviceWorker.controller &&
        document.querySelector('#identity').textContent.includes('SHA-256') &&
        document.querySelector('#offline').textContent === 'Available offline');
    await page.waitForLoadState('networkidle');
    offline = true;
    await context.setOffline(true);
    await page.reload();
    await page.waitForFunction(() => !navigator.onLine && navigator.serviceWorker.controller &&
        document.querySelector('#offline').textContent === 'Available offline' &&
        document.querySelector('#identity').textContent.includes('SHA-256'));
    const report = { chromium: browser.version(), tools: [], controls: [] };
    for (const entry of catalog) {
        const bytes = await readFile(join(guests, entry.componentFile));
        assert.equal(await sha256(bytes), entry.componentDigest);
        const result = await page.evaluate(async ({ entry, binary }) => {
            const { BrowserAuthoring } = await import('./authoring.mjs');
            const host = new BrowserAuthoring();
            const prebuilt = new Uint8Array(await (await fetch(entry.path)).arrayBuffer());
            const comp = Uint8Array.from(atob(binary), x => x.charCodeAt(0));
            const raw = await host.importComponent(entry.role, comp, { expectedDigest: entry.componentDigest });
            const cached = await host.admitPrebuilt(entry, prebuilt);
            const inputs = {
                text: { windows: ['雪\r\nline\r'] },
                bytes: { windows: [Uint8Array.of(255, 65, 32, 9)] },
                tree: { nodes: [{ value: '' }, { parent: 0, value: '  Tree  ' }] },
                statements: { terms: [{ tag: 'iri', val: 'urn:s' }, { tag: 'iri', val: 'urn:p' },
                    { tag: 'literal', val: 'value' }], quads: [{ subject: 0, predicate: 1, object: 2 }] },
                arrangement: { spans: [{ startTick: 9n, endTick: 12n }], ticks: 16n },
            };
            const snapshot = inputs[entry.role];
            const run = async tool => host.propose(tool, snapshot, { authorize: h => h === tool });
            const plain = value => JSON.parse(JSON.stringify(value, (_, v) =>
                typeof v === 'bigint' ? Number(v) : v instanceof Uint8Array ? [...v] : v));
            return { local: plain(await run(raw)), built: plain(await run(cached)),
                same: raw.bundleDigest === cached.bundleDigest, version: raw.translatorVersion };
        }, { entry, binary: bytes.toString('base64') });
        const expected = {
            text: [{ tag: 'replace', val: { target: { window: 0, start: 3, end: 4 }, value: '' } }],
            bytes: [{ target: { window: 0, start: 2, end: 4 }, replacement: [] }],
            tree: [{ target: 1, edit: { tag: 'set-text', val: 'Tree' } }],
            statements: [{ tag: 'withdraw', val: { subject: 0, predicate: 1, object: 2 } }],
            arrangement: [{ target: 0, timing: { startTick: 8, endTick: 11 } }],
        };
        assert.deepEqual(result.local, expected[entry.role]);
        assert.deepEqual(result.built, expected[entry.role]);
        assert.equal(result.same, true, entry.role + ' translation differs');
        report.tools.push({ ...entry, translator: result.version });
        console.log(entry.role + ': raw and prebuilt agree offline');
    }
    const text = catalog[0];
    const fixture = join(guests, text.componentFile);
    // The controls themselves are test code supplied by the harness, never
    // served as an application module. They challenge a fresh offline page.
    report.controls = await page.evaluate(async ({ entry, binary }) => {
        const { BrowserAuthoring } = await import('./authoring.mjs');
        const { disclose, validate } = await import('./grant.mjs');
        const { defaults } = await import('./authoring.mjs');
        const host = new BrowserAuthoring(), checks = [];
        const prebuilt = new Uint8Array(await (await fetch(entry.path)).arrayBuffer());
        const raw = Uint8Array.from(atob(binary), x => x.charCodeAt(0));
        const tool = await host.admitPrebuilt(entry, prebuilt);
        const yes = { authorize: () => true }, source = { windows: ['a\r\nb'] };
        async function refuse(name, task, expected) {
            try { await task(); } catch (error) {
                if (expected && !expected.test(error.message)) throw Error(name + ': ' + error.message);
                checks.push(name);
                return;
            }
            throw Error('Broken control: ' + name + ' was accepted');
        }
        const modified = prebuilt.slice();
        modified[modified.length - 1] ^= 1;
        await refuse('altered bundle', () => host.admitPrebuilt(entry, modified), /digest/);
        await refuse('wrong component identity', () => host.admitPrebuilt({ ...entry, componentDigest: '0'.repeat(64) }, prebuilt), /identity/);
        await refuse('invalid component header', () => host.importComponent('text', raw.slice(0, 5)), /binary/);
        await refuse('malformed component', () => host.importComponent('text', raw.slice(0, 15)));
        await refuse('wrong WIT role', () => host.importComponent('bytes', raw), /role/);
        await refuse('component byte cap', () => new BrowserAuthoring({ componentBytes: 64 }).importComponent('text', raw), /byte limit/);
        await refuse('output bundle cap', () => new BrowserAuthoring({ bundleBytes: 64 }).importComponent('text', raw), /bundle/);
        await refuse('translator memory', () => new BrowserAuthoring({ translationMemory: 65536 }).importComponent('text', raw), /memory/);
        await refuse('translator timeout', () => new BrowserAuthoring({ translationMs: 1 }).importComponent('text', raw), /timed out/);
        const run = async limits => {
            const runtime = new BrowserAuthoring(limits);
            return runtime.propose(await runtime.admitPrebuilt(entry, prebuilt), source, yes);
        };
        await refuse('execution memory', () => run({ executionMemory: 65536 }), /memory/);
        // One memory with minimum one page and no maximum, exported as m.
        const memory = new Uint8Array([0,97,115,109,1,0,0,0,5,3,1,0,1,7,5,1,1,109,2,0]);
        const { instantiate } = await import('./bounds.mjs');
        const limited = await instantiate({
            instantiate: (load, imports, create) => create(load('core'), imports),
        }, [['core', memory]], {}, 2 * 65536, 32);
        limited.exports.m.grow(1);
        await refuse('unbounded memory growth', () => limited.exports.m.grow(1), /maximum/i);
        await refuse('execution timeout', () => run({ executionMs: 1 }), /timed out/);
        await refuse('read budget', () => run({ readBytes: 1 }), /limit|budget/);
        const single = new BrowserAuthoring({ operations: 1 });
        const restricted = await single.admitPrebuilt(entry, prebuilt);
        await refuse('operation budget', () => single.propose(restricted, { windows: ['\r\n\r\n'] }, yes), /budget/);
        await refuse('write budget', () => validate('text', source, {
            invocation: 1n, operations: [{ tag: 'replace', val: {
                target: { window: 0, start: 0n, end: 1n }, value: 'too long',
            } }],
        }, 1n, { ...defaults, writeBytes: 1 }), /budget/);
        await refuse('missing authority', () => host.propose(tool, source), /revoked/);
        await refuse('grant changed during run', () => host.propose(tool, source, {
            authorize: (_, stage) => stage === 'before-disclosure',
        }), /revoked/);
        await refuse('forged tool handle', () => host.propose({ ...tool }, source, yes), /revoked/);
        const abort = new AbortController();
        const pending = host.propose(tool, source, { ...yes, signal: abort.signal });
        abort.abort();
        await refuse('cancelled request', () => pending, /aborted/);
        const check = (role, scope, operations, id = 1n) => () => validate(role,
            disclose(role, scope, defaults), { invocation: id, operations }, 1n, defaults);
        await refuse('expired invocation', check('text', source, [], 2n), /Expired/);
        await refuse('split UTF-8', check('text', { windows: ['雪'] }, [
            { tag: 'replace', val: { target: { window: 0, start: 1n, end: 2n }, value: '' } },
        ]), /UTF-8/);
        await refuse('unknown byte window', check('bytes', { windows: [Uint8Array.of(1)] }, [
            { target: { window: 1, start: 0n, end: 1n }, replacement: Uint8Array.of(7) },
        ]), /outside/);
        await refuse('remove subtree root', check('tree', { nodes: [{ value: '' }] },
            [{ target: 0, edit: { tag: 'remove' } }]), /outside/);
        const nodes = [{ value: '' }, { parent: 0, value: '' }, { parent: 1, value: 'leaf' }];
        await refuse('removed ancestor', check('tree', { nodes }, [
            { target: 2, edit: { tag: 'set-text', val: 'new' } },
            { target: 1, edit: { tag: 'remove' } },
        ]), /descendant/);
        const graph = { terms: [{ tag: 'iri', val: 'urn:graph' }], quads: [] };
        if (JSON.stringify(disclose('statements', { ...graph, address: 'hidden', revision: 7,
            terms: [{ ...graph.terms[0], durableId: 'private' }] }, defaults)) !==
            JSON.stringify({ ...graph, graphs: [] })) throw Error('Unexpected host disclosure');
        await refuse('ungranted graph', check('statements', graph, [{ tag: 'drop-graph', val: 0 }]), /separate/);
        check('statements', { ...graph, graphs: [0] }, [{ tag: 'drop-graph', val: 0 }])();
        await refuse('ungranted quad', check('statements', graph, [
            { tag: 'assert-quad', val: { subject: 0, predicate: 0, object: 0 } },
        ]), /granted/);
        await refuse('ticks outside grant', check('arrangement', {
            ticks: 2n, spans: [{ startTick: 0n, endTick: 2n }],
        }, [{ target: 0, timing: { startTick: 0n, endTick: 3n } }]), /outside/);
        if ((await host.propose(tool, source, yes)).length !== 1) throw Error('Fresh worker failed');
        host.revoke(tool);
        await refuse('revoked tool', () => host.propose(tool, source, yes), /revoked/);
        return checks;
    }, { entry: text, binary: (await readFile(fixture)).toString('base64') });
    await page.locator('#import').setInputFiles(fixture);
    await page.waitForFunction(() => document.querySelector('#provider').value !== 'built-in' &&
        document.querySelector('#identity').textContent.includes('SHA-256'));
    await page.locator('#input').fill('Research notes\n\nObservations from the garden.');
    await page.locator('#crlf').check();
    await page.locator('#run').click();
    await page.waitForFunction(() => document.querySelector('#status').textContent.startsWith('2 operations'));
    assert.match(await page.locator('#output').innerText(), /bytes 14–15/);
    assert.match(await page.locator('#operations').textContent(), /"tag": "replace"/);
    if (output) {
        await mkdir(output, { recursive: true });
        await page.screenshot({ path: join(output, 'offline-review.png'), fullPage: true });
    }
    report.joint = await qualifyJoint(page, guests, output);
    assert.deepEqual(errors, []);
    assert.deepEqual(requestsAfterOffline, []);
    if (output) await writeFile(join(output, 'result.json'), JSON.stringify(report, null, 2));
    console.log(browser.version() + ': offline reload, local file import, ' + report.controls.length +
        ' single-role and ' + report.joint.controls.length + ' joint controls, fresh worker after ' +
        'cancellation, zero server requests while offline');
} finally {
    await browser?.close();
    server.close();
}
