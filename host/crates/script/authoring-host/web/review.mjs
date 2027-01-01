// The component is gone before review begins. Every object crossing the
// review UI is a copy. Each owner receives just its own batch and, only at
// use, the typed results to which the reviewer explicitly agreed.
function request(group, stage, inputs) {
    return structuredClone({ stage, slot: group.slot, operations: group.operations.val,
        bindings: group.bindings, inputs });
}

const reason = error => String(error?.message ?? error ?? 'Owner refused').slice(0, 256);

async function check(owner, group, stage, inputs, authorize) {
    try {
        authorize(stage);
        const result = await owner.check(request(group, stage, inputs));
        authorize(stage);
        if (result === true) return;
        return { state: result?.state === 'stale' ? 'stale' : 'refused',
            detail: reason(result?.detail ?? 'Owner refused the batch') };
    } catch (error) {
        return { state: 'refused', detail: reason(error) };
    }
}

function accepted(groups, selected) {
    if (!Array.isArray(selected) || selected.length > groups.length) throw Error('Invalid selection');
    const chosen = new Set(selected);
    const steps = groups.filter(group => chosen.has(group.slot));
    if (steps.length !== selected.length) throw Error('Unknown or duplicate group');
    if (steps.some(step => step.requires.some(id => !chosen.has(id)))) {
        throw Error('Select each prerequisite explicitly or decline the dependent change');
    }
    return steps;
}

function publicGroup(group, owners) {
    const owner = owners[group.slot];
    return {
        name: owner.name, slot: group.slot, role: owner.role, requires: [...group.requires],
        operations: structuredClone(group.operations.val),
        bindings: group.bindings.map(b => ({
            ...b, kind: owner.inputs[b.input].kind,
            inputName: owner.inputs[b.input].name,
            outputName: owners[b.producer].outputs[b.output].name,
        })),
    };
}

const success = new Set(['applied', 'durable']);
const incomplete = new Set(['partial', 'unconfirmed', 'submitted', 'accepted', 'stale', 'refused']);

export function reviewFor(owners, groups, authorize) {
    let used = false;
    return Object.freeze({
        get groups() { return groups.map(group => publicGroup(group, owners)); },
        get used() { return used; },
        cancel() { used = true; },
        async submit(selected) {
            if (used) throw Error('This review has expired');
            const steps = accepted(groups, selected);
            // Spend the review before awaiting the first callback. A racing
            // click or uncertain reply must not cause an automatic retry.
            used = true;
            const outcomes = new Map(groups.map(group => [group.slot, {
                slot: group.slot, name: owners[group.slot].name,
                state: steps.includes(group) ? 'unattempted' : 'declined',
            }]));
            let refused = false;
            for (const group of steps) {
                const failure = await check(owners[group.slot], group, 'preflight', [], authorize);
                if (failure) {
                    Object.assign(outcomes.get(group.slot), failure);
                    refused = true;
                }
            }
            if (refused) return [...outcomes.values()];
            const needed = new Map();
            for (const group of steps) for (const { producer, output } of group.bindings) {
                if (!needed.has(producer)) needed.set(producer, new Set());
                needed.get(producer).add(output);
            }
            const evidence = new Map();
            for (const group of steps) {
                const owner = owners[group.slot], status = outcomes.get(group.slot);
                const inputs = group.bindings.map(({ input, producer, output }) => ({
                    input, kind: owner.inputs[input].kind, value: evidence.get(producer).get(output),
                })).sort((a, b) => a.input - b.input);
                const failure = await check(owner, group, 'before-submit', inputs, authorize);
                if (failure) {
                    Object.assign(status, failure);
                    break;
                }
                // Owner callbacks must compare and commit atomically against
                // their own live target. A throw may occur after a real write.
                let result;
                try {
                    result = await owner.submit(request(group, 'submit', inputs));
                    status.state = success.has(result?.state) || incomplete.has(result?.state)
                        ? result.state : 'unconfirmed';
                    if (typeof result?.detail === 'string') status.detail = reason(result.detail);
                } catch {
                    status.state = 'unconfirmed';
                }
                if (!success.has(status.state)) break;
                if (!needed.has(group.slot)) continue;
                // Resolve before *any* later submission, even an unrelated
                // one. An applied edit with a missing result remains applied.
                const values = new Map();
                try {
                    if (result.receipt == null) throw Error('Missing receipt');
                    for (const output of needed.get(group.slot)) {
                        const kind = owner.outputs[output].kind;
                        const proof = await owner.resolve({ output, kind, receipt: result.receipt });
                        if (proof?.kind !== kind || proof.value == null) throw Error('Result not confirmed');
                        values.set(output, structuredClone(proof.value));
                    }
                    evidence.set(group.slot, values);
                } catch {
                    status.missingResult = true;
                    status.detail = 'The owner confirmed the change but not the required result.';
                    break;
                }
            }
            return [...outcomes.values()];
        },
    });
}
