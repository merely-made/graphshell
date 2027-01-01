export const roles = Object.freeze(['text', 'bytes', 'tree', 'statements', 'arrangement']);
export const toolRoles = Object.freeze([...roles, 'joint']);
export const operation = role => role === 'joint' ? 'mere:authoring/joint@0.2.0' : 'mere:authoring/' + role + '@0.1.0';
const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });
const digest = /^[0-9a-f]{64}$/;
const allowed = new Set([
    'wasi:cli/environment', 'wasi:cli/exit', 'wasi:cli/stdin', 'wasi:cli/stdout',
    'wasi:cli/stderr', 'wasi:cli/terminal-input', 'wasi:cli/terminal-output',
    'wasi:cli/terminal-stdin', 'wasi:cli/terminal-stdout', 'wasi:cli/terminal-stderr',
    'wasi:io/error', 'wasi:io/streams', 'wasi:io/poll',
    'wasi:clocks/monotonic-clock', 'wasi:clocks/wall-clock',
]);
export function pureImports(translator = false) {
    const denied = function () { throw Error('WASI capability unavailable'); };
    const host = () => new Proxy(Object.create(null), { get: (_, field) =>
        typeof field === 'string' && /^[A-Z]/.test(field) ? class Restricted {} : denied });
    const imports = Object.create(null);
    for (const module of allowed) imports[module] = host();
    imports['wasi:cli/environment'] = { getEnvironment: () => [], getArguments: () => [], initialCwd: () => undefined };
    if (translator) {
        imports['wasi:filesystem/preopens'] = { getDirectories: () => [] };
        imports['wasi:filesystem/types'] = host();
        imports['wasi:random/random'] = {
            getRandomBytes(n) {
                if (n > 65536n) throw Error('Translator random request too large');
                return crypto.getRandomValues(new Uint8Array(Number(n)));
            },
        };
    }
    return imports;
}

export async function sha256(bytes) {
    const sum = await crypto.subtle.digest('SHA-256', bytes);
    return Array.from(new Uint8Array(sum), v => v.toString(16).padStart(2, '0')).join('');
}

export const generateOptions = {
    name: 'tool', noTypescript: true, noNodejsCompat: true, base64Cutoff: 0,
    instantiation: { tag: 'async' },
};

// A four-byte header length, a JSON index, then raw core modules and one
// generated binding. The host pins the hash of this entire byte sequence
// independently of the component hash. Never trust an embedded checksum.
export function pack(role, componentDigest, translatorVersion, generated, cap) {
    const { files, imports, exports } = generated;
    if (!toolRoles.includes(role) ||
        !exports.some(([key, kind]) => key === operation(role) && kind === 'instance') ||
        exports.some(([key]) => key !== role && key !== operation(role))) {
        throw Error('Component does not match the requested role');
    }
    if (imports.some(name => !allowed.has(name))) throw Error('Component requires unauthorized imports');
    const header = encoder.encode(JSON.stringify({
        version: 1, componentDigest, translatorVersion, role,
        files: files.map(([name, bytes]) => [name, bytes.byteLength]),
    }));
    const size = 4 + header.length + files.reduce((n, [, bytes]) => n + bytes.byteLength, 0);
    if (size > cap || header.length > 8192 || files.length > 64) throw Error('Generated bundle exceeds limits');
    const bundle = new Uint8Array(size);
    new DataView(bundle.buffer).setUint32(0, header.length);
    bundle.set(header, 4);
    let offset = 4 + header.length;
    for (const [, bytes] of files) {
        bundle.set(bytes, offset);
        offset += bytes.byteLength;
    }
    unpack(bundle, role, componentDigest);
    return bundle;
}

export function unpack(bytes, role, componentDigest) {
    const size = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(0);
    if (size > 8192 || size + 4 > bytes.length) throw Error('Invalid bundle index');
    const meta = JSON.parse(decoder.decode(bytes.subarray(4, size + 4)));
    if (meta.version !== 1 || meta.role !== role || !toolRoles.includes(role) ||
        !digest.test(componentDigest) || meta.componentDigest !== componentDigest ||
        !Array.isArray(meta.files) || meta.files.length > 64) throw Error('Bundle identity mismatch');
    let offset = size + 4;
    const modules = new Map();
    let binding;
    for (const [path, size] of meta.files) {
        if (!Number.isSafeInteger(size) || size <= 0 || size > bytes.length - offset) {
            throw Error('Invalid bundled length');
        }
        const slice = bytes.subarray(offset, offset + size);
        if (path === 'tool.js' && !binding) binding = slice;
        else if (typeof path === 'string' && /^tool\.core\d*\.wasm$/.test(path) && !modules.has(path)) {
            modules.set(path, slice);
        } else throw Error('Unexpected generated file');
        offset += size;
    }
    if (offset !== bytes.length || !binding || !modules.size) throw Error('Incomplete bundle');
    return { modules, binding, translatorVersion: meta.translatorVersion };
}
