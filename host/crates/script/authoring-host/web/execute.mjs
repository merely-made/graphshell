// This worker handles one call and has no reference to a writable owner.
// The bytes came from the local compiler or a host-pinned bundle.
import { operation, pureImports, unpack } from './bundle.mjs';
import { argumentsFor, validate } from './grant.mjs';
import { instantiate } from './bounds.mjs';
import { jointArguments, validateJoint } from './joint.mjs';

self.onmessage = async ({ data }) => {
    try {
        const { role, bytes, componentDigest, grant, invocation, limits } = data;
        const { modules, binding } = unpack(bytes, role, componentDigest);
        const url = URL.createObjectURL(new Blob([binding], { type: 'text/javascript' }));
        let bindings;
        try { bindings = await import(url); } finally { URL.revokeObjectURL(url); }
        const guest = await instantiate(bindings, modules, pureImports(),
            limits.executionMemory, limits.tableEntries);
        if (role === 'joint') {
            const reply = await guest[operation(role)].propose({ invocation }, jointArguments(grant));
            const groups = validateJoint(grant, reply, invocation, limits);
            self.postMessage({ result: { invocation, groups } });
            return;
        }
        const reply = await guest[operation(role)].propose({ invocation }, ...argumentsFor(role, grant));
        const operations = validate(role, grant, reply, invocation, limits);
        self.postMessage({ result: { invocation, operations } });
    } catch (error) {
        self.postMessage({ failure: String(error?.message ?? 'Proposal refused').slice(0, 240) });
    }
};
