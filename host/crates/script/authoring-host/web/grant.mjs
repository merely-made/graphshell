// Keep coordinates, revisions, capabilities and resource names at the
// owner. Construct the exact WIT inputs instead of cloning host records.
const encoder = new TextEncoder();
function require(ok, reason = 'Value outside the grant') {
    if (!ok) throw Error(reason);
}

function index(i, n) {
    require(Number.isInteger(i) && i >= 0 && i < n);
    return i;
}

function uint64(v) {
    require(typeof v === 'bigint' && v >= 0n && v <= 0xffffffffffffffffn);
    return v;
}

function array(list, limit, empty = false) {
    require(Array.isArray(list) && list.length <= limit && (empty || list.length > 0),
        'Missing or over-budget list');
    for (let i = 0; i < list.length; i++) require(Object.hasOwn(list, i), 'Sparse list');
    return list;
}

function budget(bytes) {
    const spend = n => require((bytes -= n) >= 0, 'Byte limit exceeded');
    return {
        spend,
        text(value) {
            require(typeof value === 'string' && value.length <= bytes && value.isWellFormed(),
                'Invalid or over-budget text');
            spend(encoder.encode(value).length);
            return value;
        },
        bytes(value) {
            require(value instanceof Uint8Array, 'Expected bytes');
            spend(value.byteLength);
            return new Uint8Array(value);
        },
    };
}

function interval(span, ticks) {
    const startTick = uint64(span.startTick);
    const endTick = uint64(span.endTick);
    require(startTick < endTick && endTick <= ticks);
    return { startTick, endTick };
}

function quad(value, terms) {
    const slot = i => index(i, terms.length);
    const q = {
        subject: slot(value.subject), predicate: slot(value.predicate), object: slot(value.object),
        graph: value.graph === undefined ? undefined : slot(value.graph),
    };
    require(terms[q.subject].tag !== 'literal' && terms[q.predicate].tag === 'iri' &&
        (q.graph === undefined || terms[q.graph].tag !== 'literal'));
    return q;
}

// The combined interface shares these counters across all grants, including
// read-only windows, port kinds and prerequisite/binding edges.
export function jointMeter(limits) {
    let slots = limits.slots, operations = limits.operations, edges = limits.edges;
    const read = budget(limits.readBytes), write = budget(limits.writeBytes);
    return {
        read, write,
        list(items, empty = false) {
            array(items, slots, empty);
            slots -= items.length;
            return items;
        },
        edits(items) {
            array(items, operations);
            operations -= items.length;
            return items;
        },
        edges(items) {
            array(items, edges, true);
            edges -= items.length;
            return items;
        },
    };
}

export function disclose(role, snapshot, limits, meter) {
    const read = meter?.read ?? budget(limits.readBytes);
    const list = meter?.list ?? ((items, empty) => array(items, limits.slots, empty));
    if (role === 'text' || role === 'bytes') {
        return { windows: list(snapshot.windows).map(role === 'text' ? read.text : read.bytes) };
    }
    if (role === 'tree') {
        return { nodes: list(snapshot.nodes).map(({ parent, value }, i) => {
            require(i > 0 || parent === undefined, 'Subtree root has a parent');
            return { parent: i ? index(parent, i) : undefined, value: read.text(value) };
        }) };
    }
    if (role === 'statements') {
        const terms = list(snapshot.terms).map(({ tag, val }) => {
            if (tag === 'blank') return { tag };
            require(tag === 'iri' || tag === 'literal');
            return { tag, val: read.text(val) };
        });
        const quads = list(snapshot.quads, true).map(q => quad(q, terms));
        const graphSlots = items => list(items ?? [], true).map(i => {
            require(terms[index(i, terms.length)].tag !== 'literal');
            return i;
        });
        if (!meter) return { terms, quads, graphs: graphSlots(snapshot.graphs) };
        // The joint world distinguishes selected rows from authorized new
        // assertions, and creation from deletion. Keep these lists private.
        require(!snapshot.graphs?.length, 'Declare graph creation and deletion separately');
        const assertions = list(snapshot.assertions ?? [], true).map(q => quad(q, terms));
        return { terms, quads, assertions, creates: graphSlots(snapshot.creates), drops: graphSlots(snapshot.drops) };
    }
    require(role === 'arrangement', 'Unknown role');
    const ticks = uint64(snapshot.ticks);
    return { ticks, spans: list(snapshot.spans).map(span => interval(span, ticks)) };
}

export function argumentsFor(role, grant) {
    switch (role) {
        case 'text':
        case 'bytes': return [grant.windows];
        case 'tree': return [grant.nodes];
        case 'statements': return [grant.terms, grant.quads];
        case 'arrangement': return [grant.spans];
        default: throw Error('Unknown role');
    }
}

function windowEdits(role, windows, operations, write, joint) {
    const bytes = windows.map(w => role === 'text' ? encoder.encode(w) : w);
    const changes = [];
    const point = (window, pos) => {
        const value = bytes[index(window, bytes.length)];
        require(uint64(pos) <= value.length);
        if (role === 'text') require((value[Number(pos)] & 0xc0) !== 0x80, 'Split UTF-8 character');
        return pos;
    };
    const range = ({ window, start, end }) => {
        require(point(window, start) <= point(window, end));
        return { window, start, end };
    };
    const checked = operations.map(op => {
        if (role === 'bytes') {
            const target = range(op.target);
            changes.push(target);
            return { target, replacement: write.bytes(op.replacement) };
        }
        const { tag, val } = op;
        if (tag === 'replace') {
            const target = range(val.target);
            changes.push(target);
            return { tag, val: { target, value: write.text(val.value) } };
        }
        require(tag === 'copy' || tag === 'relocate');
        const source = range(val.source);
        const { window, offset } = val.destination;
        point(window, offset);
        require(source.start < source.end);
        write.spend(Number(source.end - source.start));
        changes.push({ window, start: offset, end: offset });
        if (tag === 'relocate') {
            require(!joint || window !== source.window || offset < source.start || offset > source.end,
                'Move destination inside its source');
            changes.push(source);
        }
        return { tag, val: { source, destination: { window, offset } } };
    });
    changes.sort((a, b) => a.window - b.window || Number(a.start - b.start));
    for (let i = 1; i < changes.length; i++) {
        const a = changes[i - 1], b = changes[i];
        require(a.window !== b.window || (a.end <= b.start && a.start !== b.start), 'Overlapping edits');
    }
    return checked;
}

function treeEdits(nodes, operations, write) {
    const touched = new Set(), removed = new Set();
    const edits = operations.map(({ target, edit: { tag, val } }) => {
        index(target, nodes.length);
        require(!touched.has(target) && (target !== 0 || !['remove', 'insert-before'].includes(tag)));
        touched.add(target);
        if (tag === 'remove') {
            removed.add(target);
            return { target, edit: { tag } };
        }
        require(['set-text', 'insert-before', 'append-child'].includes(tag));
        return { target, edit: { tag, val: write.text(val) } };
    });
    nodes.forEach(({ parent }, id) => {
        if (!removed.has(parent)) return;
        require(!touched.has(id), 'Conflicting descendant change');
        removed.add(id);
    });
    return edits;
}

// Check again at the owner boundary. No reply can add another role, target,
// predicate slot or graph privilege, even if the term was readable.
export function validate(role, grant, reply, invocation, limits, meter) {
    require(reply?.invocation === invocation, 'Expired invocation');
    const ops = meter?.edits(reply.operations) ?? array(reply.operations, limits.operations, true);
    const write = meter?.write ?? budget(limits.writeBytes);
    if (role === 'text' || role === 'bytes') return windowEdits(role, grant.windows, ops, write, Boolean(meter));
    if (role === 'tree') return treeEdits(grant.nodes, ops, write);
    if (role === 'statements') {
        const keys = rows => new Set(rows.map(q => JSON.stringify(q)));
        const withdrawals = keys(grant.quads);
        const assertions = meter ? keys(grant.assertions) : withdrawals;
        const creates = new Set(meter ? grant.creates : grant.graphs);
        const drops = new Set(meter ? grant.drops : grant.graphs);
        return ops.map(({ tag, val }) => {
            if (tag === 'assert-quad' || tag === 'withdraw') {
                const checked = quad(val, grant.terms);
                const key = JSON.stringify(checked);
                require((tag === 'withdraw' ? withdrawals : assertions).has(key), 'Statement not granted or repeated');
                withdrawals.delete(key);
                assertions.delete(key);
                return { tag, val: checked };
            }
            require((tag === 'create-graph' && creates.has(val)) || (tag === 'drop-graph' && drops.has(val)),
                'Graph management requires a separate grant');
            creates.delete(val);
            drops.delete(val);
            return { tag, val };
        });
    }
    require(role === 'arrangement');
    const touched = new Set();
    return ops.map(({ target, timing }) => {
        index(target, grant.spans.length);
        require(!touched.has(target), 'Repeated span');
        touched.add(target);
        return { target, timing: interval(timing, grant.ticks) };
    });
}
