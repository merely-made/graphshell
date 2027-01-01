// Versioned joint-tool world. WIT calls receive only relative view data,
// capability bits and port kinds. Labels, real owner identities, declared
// graph privileges, timing origins, revisions and result values stay local.
import { roles } from './bundle.mjs';
import { disclose, jointMeter, validate } from './grant.mjs';

const variant = role => role === 'statements' ? 'graph' : role;
function slot(value, length) {
    if (!Number.isInteger(value) || value < 0 || value >= length) throw Error('Unknown joint slot');
    return value;
}

function label(value) {
    if (typeof value !== 'string' || !value.trim() || value.length > 256) throw Error('Missing or oversize name');
    return value;
}

function ports(items, meter) {
    const names = new Set();
    return meter.list(items ?? [], true).map(({ name, kind }) => {
        if (names.has(name) || !/^[A-Za-z0-9][A-Za-z0-9._:@+/-]*$/.test(label(kind))) {
            throw Error('Ambiguous name or invalid portable kind');
        }
        names.add(name);
        return { name: label(name), kind: meter.read.text(kind) };
    });
}

export function capture(targets, limits) {
    if (!Array.isArray(targets) || targets.length < 2 || targets.length > limits.targets) {
        throw Error('Choose two or more targets within the joint limit');
    }
    const keys = new Set(), names = new Set(), owners = [], grants = [];
    const meter = jointMeter(limits);
    for (const target of targets) {
        const { key, name, role, writable, snapshot, check, submit, resolve } = target;
        if (typeof key !== 'string' || !key.trim() || keys.has(key)) throw Error('Missing or duplicate target');
        if (!roles.includes(role) || typeof writable !== 'boolean' || typeof check !== 'function' ||
            (writable && typeof submit !== 'function')) throw Error('Invalid authoring owner');
        keys.add(key);
        const title = label(name).trim();
        if (names.has(title)) throw Error('Ambiguous destination: give each target a distinct name');
        names.add(title);
        const inputs = ports(target.inputs, meter), outputs = ports(target.outputs, meter);
        if (!writable && (inputs.length || outputs.length)) throw Error('Read-only targets have no write ports');
        if (outputs.length && typeof resolve !== 'function') throw Error('Output ports require confirmation');
        const view = disclose(role, snapshot, limits, meter);
        owners.push({ name: title, role, writable, inputs, outputs, check, submit, resolve });
        grants.push({ role, writable, view, inputs: inputs.map(p => p.kind), outputs: outputs.map(p => p.kind) });
    }
    if (!grants.some(g => g.writable)) throw Error('Missing writable target');
    return { owners, grants };
}

export function jointArguments(grants) {
    return grants.map(({ role, writable, inputs, outputs, view }) => {
        let val;
        switch (role) {
            case 'statements': val = { terms: view.terms, quads: view.quads }; break;
            case 'tree': val = view.nodes; break;
            case 'arrangement': val = view.spans; break;
            case 'text':
            case 'bytes': val = view.windows; break;
            default: throw Error('Unknown joint role');
        }
        return { value: { tag: variant(role), val }, writable, inputs, outputs };
    });
}

// Rebuild the whole reply on both sides of the worker boundary. Preserve
// the WIT shape in transit; do not accept an independently authored plan.
export function validateJoint(grants, reply, invocation, limits) {
    if (reply?.invocation !== invocation) throw Error('Expired joint invocation');
    if (!Array.isArray(reply.groups) || reply.groups.length > grants.length) throw Error('Invalid group count');
    const meter = jointMeter(limits);
    const groups = new Map();
    for (const next of reply.groups) {
        const id = slot(next.slot, grants.length);
        const grant = grants[id];
        if (groups.has(id) || !grant.writable || next.operations?.tag !== variant(grant.role)) {
            throw Error('Repeated, read-only or mismatched target');
        }
        const val = validate(grant.role, grant.view, { invocation, operations: next.operations.val },
            invocation, limits, meter);
        // jco lifts list<u32> as Uint32Array. Check its size before
        // converting to the ordinary arrays used by the review surface.
        if (next.requires?.length > grants.length) throw Error('Too many prerequisites');
        const req = next.requires instanceof Uint32Array ? [...next.requires] : next.requires;
        const requires = meter.edges(req).map(key => slot(key, grants.length));
        if (requires.includes(id) || new Set(requires).size !== requires.length) {
            throw Error('Invalid prerequisite');
        }
        const bound = new Set();
        const bindings = meter.edges(next.bindings).map(({ input, producer, output }) => {
            slot(input, grant.inputs.length);
            slot(producer, grants.length);
            slot(output, grants[producer].outputs.length);
            if (!requires.includes(producer) || bound.has(input) ||
                grant.inputs[input] !== grants[producer].outputs[output]) {
                throw Error('Duplicate or incompatible binding, or missing prerequisite');
            }
            bound.add(input);
            return { input, producer, output };
        });
        if (bound.size !== grant.inputs.length) throw Error('Missing input binding');
        groups.set(id, { slot: id, operations: { tag: next.operations.tag, val }, requires, bindings });
    }
    for (const group of groups.values()) {
        if (group.requires.some(id => !groups.has(id))) throw Error('Missing prerequisite');
    }
    // Stable topological order is also the order presented for review.
    const ordered = [];
    while (groups.size) {
        const next = [...groups.values()].find(g => g.requires.every(i => !groups.has(i)));
        if (!next) throw Error('Cyclic joint dependencies');
        ordered.push(next);
        groups.delete(next.slot);
    }
    return ordered;
}
