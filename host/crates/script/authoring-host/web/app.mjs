import { BrowserAuthoring, defaults } from './authoring.mjs';
import { catalog } from './catalog.mjs';

const host = new BrowserAuthoring();
const element = id => document.getElementById(id);
const role = element('role'), provider = element('provider'), input = element('input');
const run = element('run'), cancel = element('cancel'), file = element('import');
const status = element('status'), output = element('output'), identity = element('identity');
const descriptions = {
    text: ['Text', 'Paste one text window. The proposal uses UTF-8 byte offsets.'],
    bytes: ['Bytes', 'One byte window per line, in hexadecimal pairs separated by spaces.'],
    tree: ['Document subtree', 'Enter a JSON array of nodes with value and optional parent index. List parents first.'],
    statements: ['Graph statements', 'Enter JSON containing terms, quads and optional graph-management slots (graphs).'],
    arrangement: ['Arrangement', 'Enter JSON containing ticks and spans with startTick and endTick. Large integers may be quoted.'],
};
let handle, generation = 0, controller;
const imports = new Map();
for (const [key, [label]] of Object.entries(descriptions)) role.add(new Option(label, key));

function invalidate() {
    generation++;
    controller?.abort();
    output.textContent = '';
    element('details').hidden = true;
    element('operations').textContent = '';
    status.textContent = 'Waiting for a proposal.';
}

function refresh() {
    run.disabled = !handle || !input.value || Boolean(controller);
    cancel.disabled = !controller;
    file.disabled = role.disabled = provider.disabled = Boolean(controller);
}

async function useTool() {
    invalidate();
    if (handle) host.revoke(handle);
    handle = undefined;
    identity.textContent = '';
    const id = provider.value;
    const entry = catalog.find(e => e.role === role.value);
    controller = new AbortController();
    const signal = controller.signal;
    refresh();
    try {
        if (id === 'built-in') {
            const response = await fetch(entry.path, { signal });
            if (!response.ok) throw Error('Built-in tool unavailable');
            handle = await host.admitPrebuilt(entry, await response.arrayBuffer());
        } else {
            const source = imports.get(id);
            handle = await host.importComponent(role.value, source, { signal });
        }
        identity.textContent = 'Component SHA-256: ' + handle.componentDigest;
    } catch (error) {
        status.textContent = signal.aborted ? 'Cancelled.' : error.message;
    } finally {
        controller = undefined;
        refresh();
    }
}

function describe(edits, granted) {
    const range = span => 'window ' + (span.window + 1) + ', bytes ' + span.start + '–' + span.end;
    const json = value => JSON.stringify(value);
    const bytes = role.value === 'text' ? granted.windows.map(text => new TextEncoder().encode(text)) : [];
    return edits.map((op, i) => {
        const label = (i + 1) + '. ';
        if (role.value === 'text') {
            if (op.tag === 'replace') {
                const { target, value } = op.val;
                const removed = new TextDecoder().decode(bytes[target.window].subarray(Number(target.start), Number(target.end)));
                return label + range(target) + '\n   ' + json(removed) + ' → ' + json(value);
            }
            const { source, destination } = op.val;
            return label + op.tag + ' ' + range(source) + ' to window ' + (destination.window + 1) + ', byte ' + destination.offset;
        }
        if (role.value === 'bytes') return label + range(op.target) + ' → ' + op.replacement.length + ' replacement bytes';
        if (role.value === 'tree') return label + 'node ' + op.target + ' · ' + op.edit.tag +
            (op.edit.tag === 'remove' ? '' : '\n   ' + json(op.edit.val));
        if (role.value === 'statements') return label + op.tag + '\n   ' + json(op.val);
        const before = granted.spans[op.target], after = op.timing;
        return label + 'span ' + op.target + ' · ticks ' + before.startTick + '–' + before.endTick +
            ' → ' + after.startTick + '–' + after.endTick;
    }).join('\n\n');
}

function chooseRole() {
    input.value = '';
    element('line-setting').hidden = role.value !== 'text';
    provider.replaceChildren(new Option(catalog.find(e => e.role === role.value).label, 'built-in'));
    for (const [id, source] of imports) {
        if (id.startsWith(role.value + ':')) provider.add(new Option(source.name, id));
    }
    element('hint').textContent = descriptions[role.value][1];
    return useTool();
}

function snapshot() {
    const value = input.value;
    switch (role.value) {
        case 'text': return { windows: [element('crlf').checked ? value.replaceAll('\n', '\r\n') : value] };
        case 'bytes': return {
            windows: value.trim().split('\n').map(line => Uint8Array.from(line.trim().split(/\s+/), pair => {
                if (!/^[0-9a-f]{2}$/i.test(pair)) throw Error('Enter byte values in hexadecimal pairs.');
                return parseInt(pair, 16);
            })),
        };
        case 'tree': return { nodes: JSON.parse(value) };
        case 'statements': return JSON.parse(value);
        case 'arrangement': return JSON.parse(value, (key, v) => {
            if (!['ticks', 'startTick', 'endTick'].includes(key)) return v;
            if (!Number.isSafeInteger(v) && !(typeof v === 'string' && /^\d{1,20}$/.test(v))) {
                throw Error('Use whole ticks. Quote integers outside the safe JSON range.');
            }
            return BigInt(v);
        });
    }
}

role.onchange = chooseRole;
provider.onchange = useTool;
file.onchange = () => {
    const source = file.files[0];
    file.value = '';
    if (!source) return;
    invalidate();
    if (!source.size || source.size > defaults.componentBytes) {
        status.textContent = 'The component is empty or too large.';
        return;
    }
    const id = role.value + ':' + generation;
    imports.set(id, source);
    provider.add(new Option(source.name, id, false, true));
    return useTool();
};
input.oninput = () => { invalidate(); refresh(); };
element('crlf').onchange = input.oninput;
element('clear').onclick = () => { input.value = ''; invalidate(); refresh(); input.focus(); };
cancel.onclick = () => controller?.abort();
run.onclick = async () => {
    invalidate();
    const captured = generation;
    controller = new AbortController();
    const signal = controller.signal;
    refresh();
    status.textContent = 'Running locally…';
    try {
        const granted = snapshot();
        const edits = await host.propose(handle, granted, {
            signal, authorize: tool => tool === handle && captured === generation,
        });
        if (generation !== captured) return;
        output.textContent = edits.length ? describe(edits, granted) : 'No changes proposed.';
        element('details').hidden = !edits.length;
        element('operations').textContent = JSON.stringify(edits, (_, v) => typeof v === 'bigint' ? String(v)
            : v instanceof Uint8Array ? [...v] : v, 2);
        status.textContent = edits.length + (edits.length === 1 ? ' operation.' : ' operations.') +
            ' Nothing has been applied.';
    } catch (error) {
        status.textContent = signal.aborted ? 'Cancelled.' : error.message;
    } finally {
        controller = undefined;
        refresh();
    }
};

async function offline() {
    try {
        // Do not request a service-worker update during an offline reload.
        if (!navigator.onLine && navigator.serviceWorker.controller) {
            await navigator.serviceWorker.ready;
            element('offline').textContent = 'Available offline';
            return;
        }
        const registration = await navigator.serviceWorker.register('./offline.js');
        const worker = registration.installing;
        if (worker) await new Promise((resolve, reject) => {
            const check = () => {
                if (worker.state === 'redundant') reject(Error('Offline install failed'));
                if (['activated', 'installed'].includes(worker.state)) resolve();
            };
            worker.addEventListener('statechange', check);
            check();
        });
        await navigator.serviceWorker.ready;
        element('offline').textContent = 'Available offline';
    } catch {
        element('offline').textContent = 'Offline storage unavailable';
    }
}
input.maxLength = defaults.readBytes;
void chooseRole();
void offline();
