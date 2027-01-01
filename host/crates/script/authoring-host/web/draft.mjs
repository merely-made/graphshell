// A browser draft is an in-memory owner, never a file write. The same
// scoped operations supplied to the review drive its exact after image.
import { defaults } from './authoring.mjs';
import { disclose } from './grant.mjs';

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
export const revisionKind = 'browser:draft/revision@1';
export const format = value => JSON.stringify(value, (_, v) =>
    typeof v === 'bigint' ? v.toString() : v instanceof Uint8Array ? [...v] : v, 2);
const hex = bytes => Array.from(bytes, n => n.toString(16).padStart(2, '0')).join(' ');

export const hints = {
    text: 'Text window. Trailing spaces and tabs are significant.',
    bytes: 'One byte window, as hexadecimal pairs separated by spaces.',
    tree: 'JSON array of { "value": "…", "parent": 0 } nodes. Omit parent on the root.',
    statements: 'JSON with terms and quads. Drafts grant only the selected quads, not graph management.',
    arrangement: 'JSON with ticks and spans containing startTick and endTick. Quote large integers.',
};

function ticks(key, value) {
    if (!['ticks', 'startTick', 'endTick'].includes(key)) return value;
    if (!Number.isSafeInteger(value) && !(typeof value === 'string' && /^\d{1,20}$/.test(value))) {
        throw Error('Expected whole ticks');
    }
    return BigInt(value);
}

export function parse(role, source) {
    let snapshot;
    if (!source) throw Error('Enter the material to share');
    if (role === 'text') snapshot = { windows: [source] };
    if (role === 'bytes') snapshot = {
        windows: [Uint8Array.from(source.trim().split(/\s+/), pair => {
            if (!/^[0-9a-f]{2}$/i.test(pair)) throw Error('Enter hexadecimal byte pairs');
            return parseInt(pair, 16);
        })],
    };
    if (role === 'tree') snapshot = { nodes: JSON.parse(source) };
    if (role === 'statements') {
        snapshot = JSON.parse(source);
        if (snapshot.graphs?.length) throw Error('Use a graph owner for graph management');
    }
    if (role === 'arrangement') snapshot = JSON.parse(source, ticks);
    return disclose(role, snapshot, defaults);
}

function splice(original, edits) {
    edits.sort((a, b) => Number(a.target.start - b.target.start));
    const size = edits.reduce((n, { target, replacement }) =>
        n + replacement.length - Number(target.end - target.start), original.length);
    const bytes = new Uint8Array(size);
    let cursor = 0, offset = 0;
    for (const { target, replacement } of edits) {
        const prefix = original.subarray(cursor, Number(target.start));
        bytes.set(prefix, offset);
        offset += prefix.length;
        bytes.set(replacement, offset);
        offset += replacement.length;
        cursor = Number(target.end);
    }
    bytes.set(original.subarray(cursor), offset);
    return bytes;
}

function editText(source, operations) {
    const original = encoder.encode(source);
    const changes = [];
    for (const { tag, val } of operations) {
        if (tag === 'replace') {
            changes.push({ target: val.target, replacement: encoder.encode(val.value) });
        } else {
            const at = val.destination.offset;
            changes.push({
                target: { start: at, end: at },
                replacement: original.subarray(Number(val.source.start), Number(val.source.end)),
            });
            if (tag === 'relocate') changes.push({ target: val.source, replacement: new Uint8Array() });
        }
    }
    return decoder.decode(splice(original, changes));
}

function editTree(nodes, operations) {
    const changes = new Map(operations.map(e => [e.target, e.edit]));
    const indexes = new Map(), result = [], appends = [];
    for (const [i, node] of nodes.entries()) {
        const edit = changes.get(i);
        if (edit?.tag === 'remove' || (i && !indexes.has(node.parent))) continue;
        const parent = indexes.get(node.parent);
        if (edit?.tag === 'insert-before') result.push({ parent, value: edit.val });
        indexes.set(i, result.length);
        if (edit?.tag === 'append-child') appends.push({ parent: result.length, value: edit.val });
        result.push({ parent, value: edit?.tag === 'set-text' ? edit.val : node.value });
    }
    return format([...result, ...appends]);
}

export function after(role, snapshot, operations) {
    let value;
    if (role === 'text') value = editText(snapshot.windows[0], operations);
    if (role === 'bytes') value = hex(splice(snapshot.windows[0], [...operations]));
    if (role === 'tree') value = editTree(snapshot.nodes, operations);
    if (role === 'statements') {
        const quads = new Map(snapshot.quads.map(q => [format(q), q]));
        for (const { tag, val } of operations) {
            if (tag === 'withdraw') quads.delete(format(val));
            else if (tag === 'assert-quad') quads.set(format(val), val);
            else throw Error('No graph management in a draft');
        }
        value = format({ terms: snapshot.terms, quads: [...quads.values()] });
    }
    if (role === 'arrangement') {
        const spans = [...snapshot.spans];
        for (const { target, timing } of operations) spans[target] = timing;
        value = format({ ...snapshot, spans });
    }
    if (value.length > defaults.readBytes || value.includes('\r')) {
        throw Error('The result cannot be represented exactly in this draft');
    }
    return value;
}

// The graph precondition is a private browser revision, not a guess based
// on returned text and never a serializable option on the component call.
export function own(draft, drafts) {
    const { key, name, role, source, revision, writable } = draft;
    const snapshot = parse(role, source);
    const inputs = draft.needs ? [{ name: 'Required revision', kind: revisionKind }] : [];
    const outputs = draft.offers ? [{ name: 'Updated revision', kind: revisionKind }] : [];
    const current = () => draft.revision === revision && draft.source === source &&
        draft.writable === writable && draft.role === role && draft.name === name &&
        draft.needs === Boolean(inputs.length) && draft.offers === Boolean(outputs.length);
    let issued;
    function check(call) {
        if (!current()) return { state: 'stale', detail: 'Draft changed' };
        if (!call.operations) return true;
        if (!writable) return false;
        after(role, snapshot, call.operations);
        if (call.stage !== 'preflight' && inputs.length) {
            const binding = call.inputs[0];
            const target = drafts.find(d => d.key === binding?.value.key);
            if (!target || binding.kind !== revisionKind || target.revision !== binding.value.revision) {
                return { state: 'stale', detail: 'Required draft revision changed' };
            }
        }
        return true;
    }
    return {
        key, name, role, snapshot, inputs, outputs, writable, check,
        submit(call) {
            const decision = check(call);
            if (decision !== true) return decision || { state: 'refused' };
            draft.source = after(role, snapshot, call.operations);
            draft.revision++;
            issued = { key, revision: draft.revision };
            return { state: 'applied', receipt: issued };
        },
        resolve({ output, kind, receipt }) {
            if (!issued || output !== 0 || !outputs.length || kind !== revisionKind ||
                receipt !== issued || draft.revision !== issued.revision) return;
            return { kind, value: { ...issued } };
        },
    };
}
