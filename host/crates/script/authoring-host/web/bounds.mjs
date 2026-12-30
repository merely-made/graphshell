// Component adapters frequently omit memory and table maxima. The browser
// has no store limiter, so constrain each core *before* its instantiation.
// Accept only ordinary memory32 and nullable funcref/externref tables.
function leb(n) {
    const out = [];
    do {
        const low = n % 128;
        n = Math.floor(n / 128);
        out.push(n ? low | 128 : low);
    } while (n);
    return out;
}

function bounded(bytes, limits) {
    if (!WebAssembly.validate(bytes)) throw Error('Invalid core module');
    let offset = 8;
    function uint() {
        let n = 0;
        for (let shift = 0; shift <= 28; shift += 7) {
            const b = bytes[offset++];
            n += (b & 127) * 2 ** shift;
            if (b < 128 && n <= 0xffffffff) return n;
        }
        throw Error('Invalid size');
    }
    const chunks = [bytes.subarray(0, 8)];
    const charge = { pages: 0, entries: 0 };
    while (offset < bytes.byteLength) {
        const start = offset;
        const section = bytes[offset++];
        const len = uint();
        const end = offset + len;
        if (section !== 4 && section !== 5) {
            chunks.push(bytes.subarray(start, end));
            offset = end;
            continue;
        }
        const count = uint();
        if (count > 64) throw Error('Too many tables or memories');
        const data = leb(count);
        for (let i = 0; i < count; i++) {
            const kind = section === 4 ? 'entries' : 'pages';
            if (section === 4) {
                const type = bytes[offset++];
                if (![0x70, 0x6f].includes(type)) throw Error('Unsupported table type');
                data.push(type);
            }
            const flags = uint();
            if (flags > 1) throw Error('Unsupported memory or table flags');
            const min = uint();
            const remaining = limits[kind] - charge[kind];
            const max = flags ? Math.min(uint(), remaining) : remaining;
            if (min > max) throw Error('Core exceeds memory or table budget');
            charge[kind] += max;
            data.push(1, ...leb(min), ...leb(max));
        }
        if (offset !== end) throw Error('Unexpected limits encoding');
        chunks.push(Uint8Array.of(section, ...leb(data.length), ...data));
    }
    const output = new Uint8Array(chunks.reduce((sum, c) => sum + c.length, 0));
    let cursor = 0;
    for (const chunk of chunks) {
        output.set(chunk, cursor);
        cursor += chunk.length;
    }
    return { output, charge };
}

// Charge every instantiation, including repeated uses of a single module.
// Imported tables and memories originate in another charged module. WASI
// supplies neither. There is no fallback to uncapped instantiation.
export async function instantiate(bindings, modules, imports, memoryBytes, entries) {
    const limits = { pages: Math.floor(memoryBytes / 65536), entries };
    const costs = new Map();
    const compiled = new Map();
    for (const [path, bytes] of modules) {
        const { output, charge } = bounded(bytes, limits);
        const mod = await WebAssembly.compile(output);
        costs.set(mod, charge);
        compiled.set(path, mod);
    }
    let instances = 0;
    return bindings.instantiate(path => {
        if (!compiled.has(path)) throw Error('Unknown core module');
        return compiled.get(path);
    }, imports, (mod, imports) => {
        const cost = costs.get(mod);
        if (!cost || ++instances > 64 || (limits.pages -= cost.pages) < 0 ||
            (limits.entries -= cost.entries) < 0) throw Error('Core instance budget exhausted');
        return WebAssembly.instantiate(mod, imports);
    });
}
