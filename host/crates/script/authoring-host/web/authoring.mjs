import { operation, roles, toolRoles, sha256, unpack } from './bundle.mjs';
import { disclose, validate } from './grant.mjs';
import { capture, validateJoint } from './joint.mjs';
import { reviewFor } from './review.mjs';

export { roles, sha256 };
const MiB = 1024 * 1024;

export const defaults = Object.freeze({
    componentBytes: 16 * MiB, bundleBytes: 24 * MiB, translationMemory: 256 * MiB,
    executionMemory: 64 * MiB, tableEntries: 65536, translationMs: 15000, executionMs: 3000,
    slots: 4096, readBytes: 4 * MiB, operations: 4096, writeBytes: 4 * MiB,
    targets: 64, edges: 4096,
});

function checkedLimits(overrides) {
    const limits = { ...defaults };
    for (const [name, value] of Object.entries(overrides)) {
        if (!Object.hasOwn(defaults, name) || !Number.isSafeInteger(value) || value < 1 ||
            value > 0x7fffffff) throw Error('Invalid authoring limit: ' + name);
        limits[name] = value;
    }
    return Object.freeze(limits);
}

function call(kind, payload, timeout, signal) {
    signal?.throwIfAborted();
    return new Promise((resolve, reject) => {
        const url = new URL(kind === 'translate' ? './translate.mjs' : './execute.mjs', import.meta.url);
        const worker = new Worker(url, { type: 'module', name: 'authoring-' + kind });
        const finish = (done, value) => {
            signal?.removeEventListener('abort', abort);
            clearTimeout(timer);
            worker.terminate();
            done(value);
        };
        const abort = () => finish(reject, signal.reason);
        const timer = setTimeout(() => finish(reject, Error(kind + ' timed out')), timeout);
        signal?.addEventListener('abort', abort, { once: true });
        worker.onerror = worker.onmessageerror = () => finish(reject, Error(kind + ' worker failed'));
        worker.onmessage = ({ data }) => {
            if (data?.result === undefined) finish(reject, Error(data?.failure || kind + ' failed'));
            else finish(resolve, data.result);
        };
        try { worker.postMessage(payload); } catch (error) { finish(reject, error); }
    });
}

async function read(input, limit) {
    const length = input instanceof Blob ? input.size : input?.byteLength;
    if (!length || length > limit) throw Error('File exceeds byte limit or is empty');
    if (input instanceof Blob) return new Uint8Array(await input.arrayBuffer());
    if (input instanceof Uint8Array) return new Uint8Array(input);
    if (input instanceof ArrayBuffer) return new Uint8Array(input.slice(0));
    throw Error('Expected binary data or a File');
}

export class BrowserAuthoring {
    #limits;
    #admitted = new WeakMap();
    #busy = false;

    constructor(options = {}) { this.#limits = checkedLimits(options); }

    async #one(task) {
        if (this.#busy) throw Error('Another authoring request is running');
        this.#busy = true;
        try { return await task(); } finally { this.#busy = false; }
    }

    #register(bytes, role, componentDigest, bundleDigest) {
        const { translatorVersion } = unpack(bytes, role, componentDigest);
        const handle = Object.freeze({ role, componentDigest, bundleDigest, translatorVersion });
        this.#admitted.set(handle, bytes);
        return handle;
    }

    // Installation confers no grant over an owner's data.
    async importComponent(role, input, { signal, expectedDigest } = {}) {
        return this.#one(async () => {
            const limits = this.#limits;
            const bytes = await read(input, limits.componentBytes);
            if (!toolRoles.includes(role) || ![0, 97, 115, 109, 13, 0, 1, 0].every((v, i) => bytes[i] === v)) {
                throw Error('Expected a binary Wasm component and known authoring role');
            }
            const componentDigest = await sha256(bytes);
            if (expectedDigest !== undefined && expectedDigest !== componentDigest) {
                throw Error('Component digest mismatch');
            }
            const bundle = await call('translate', { bytes, role, componentDigest, limits }, limits.translationMs, signal);
            const bundleDigest = await sha256(bundle);
            signal?.throwIfAborted();
            return this.#register(bundle, role, componentDigest, bundleDigest);
        });
    }

    // The expected digests come from the application's trusted catalog.
    // A bundle cannot certify itself. Never derive this pin from user input.
    async admitPrebuilt({ role, componentDigest, bundleDigest }, input) {
        return this.#one(async () => {
            const bytes = await read(input, this.#limits.bundleBytes);
            if (await sha256(bytes) !== bundleDigest) throw Error('Bundle digest mismatch');
            return this.#register(bytes, role, componentDigest, bundleDigest);
        });
    }

    revoke(handle) { this.#admitted.delete(handle); }

    // One fresh disclosure decision over the exact ordered set of read and
    // write targets. Single-role permissions can never authorize this call.
    async proposeJoint(handle, targets, { consent, authorize, signal } = {}) {
        return this.#one(async () => {
            const bytes = this.#admitted.get(handle);
            if (!bytes || handle.role !== 'joint' || typeof consent !== 'function' ||
                typeof authorize !== 'function') throw Error('Joint access requires a separate grant');
            const live = stage => {
                signal?.throwIfAborted();
                if (!this.#admitted.has(handle) || authorize(handle, stage) !== true ||
                    !this.#admitted.has(handle)) throw Error('Stale or revoked joint access');
            };
            const { role, componentDigest } = handle;
            const limits = this.#limits;
            const { owners, grants } = capture(targets, limits);
            const checkAll = async stage => {
                live(stage);
                for (const [slot, owner] of owners.entries()) {
                    if (await owner.check({ slot, stage }) !== true) throw Error('Target changed: ' + owner.name);
                }
                live(stage);
            };
            await checkAll('before-consent');
            const views = owners.map(({ name, role, writable, inputs, outputs }, i) =>
                ({ name, role, writable, inputs, outputs, view: grants[i].view }));
            if (await consent({ handle, command: operation(role) + '#propose',
                targets: structuredClone(views) }) !== true) throw Error('Joint disclosure declined');
            await checkAll('before-disclosure');
            const invocation = crypto.getRandomValues(new BigUint64Array(1))[0];
            const reply = await call('execute', {
                bytes, role, componentDigest, grant: grants, invocation, limits,
            }, limits.executionMs, signal);
            await checkAll('before-review');
            return reviewFor(owners, validateJoint(grants, reply, invocation, limits), live);
        });
    }

    // The embedding owner closes over its target, current authority, tool
    // revision and source stamp. Never serialize that closure to the worker.
    async propose(handle, snapshot, { authorize, signal } = {}) {
        return this.#one(async () => {
            if (handle?.role === 'joint') throw Error('Joint access requires a separate grant');
            const bytes = this.#admitted.get(handle);
            const check = stage => {
                signal?.throwIfAborted();
                if (!bytes || typeof authorize !== 'function' || authorize(handle, stage) !== true ||
                    !this.#admitted.has(handle)) throw Error('Stale or revoked authoring grant');
            };
            check('before-disclosure');
            const { role, componentDigest } = handle;
            const limits = this.#limits;
            const grant = disclose(role, snapshot, limits);
            const invocation = crypto.getRandomValues(new BigUint64Array(1))[0];
            const reply = await call('execute', { bytes, role, componentDigest, grant, invocation, limits },
                limits.executionMs, signal);
            check('before-review');
            return validate(role, grant, reply, invocation, limits);
        });
    }
}
