// The server is disconnected before this runs. Exercise the same compiled
// component as the native owners, including the local browser translator.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { sha256 } from './bundle.mjs';
import { jointTool } from './dist/catalog.mjs';

async function challenge({ entry, binary }) {
    const { BrowserAuthoring, defaults } = await import('./authoring.mjs');
    const { capture, jointArguments, validateJoint } = await import('./joint.mjs');
    const { format, after } = await import('./draft.mjs');
    const host = new BrowserAuthoring(), controls = [];
    const prebuilt = new Uint8Array(await (await fetch(entry.path)).arrayBuffer());
    const bytes = Uint8Array.from(atob(binary), c => c.charCodeAt(0));
    const raw = await host.importComponent('joint', bytes, { expectedDigest: entry.componentDigest });
    const built = await host.admitPrebuilt(entry, prebuilt);
    function expect(ok, message) { if (!ok) throw Error(message); }
    async function refuse(name, task, expected) {
        try { await task(); } catch (error) {
            expect(expected.test(error.message), name + ': ' + error.message);
            controls.push(name);
            return;
        }
        throw Error('Broken control: ' + name);
    }
    expect(raw.bundleDigest === built.bundleDigest, 'Joint translation mismatch');
    const kind = 'source:revision@1', privateText = 'hidden-owner-data';
    const snapshots = {
        text: { windows: ['雪  '], path: privateText },
        bytes: { windows: [Uint8Array.of(255, 65, 32, 9)] },
        tree: { nodes: [{ value: '' }, { parent: 0, value: ' leaf ' }] },
        statements: { terms: [{ tag: 'iri', val: 'urn:s' }, { tag: 'iri', val: 'urn:p' },
            { tag: 'literal', val: 'value' }], quads: [{ subject: 0, predicate: 1, object: 2 }] },
        arrangement: { ticks: 9n, spans: [{ startTick: 3n, endTick: 5n }] },
    };
    const requests = [], post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (data, ...rest) {
        if (data.grant) requests.push(format(data.grant));
        return post.call(this, data, ...rest);
    };
    const log = { prompts: 0 };
    function fixture(mode = 'ok', tool = built) {
        const writes = [], checks = [], issued = [], verified = [];
        const owners = Object.entries(snapshots).map(([role, snapshot], i) => ({
            name: 'Selection ' + i, key: privateText + i, role, snapshot, writable: true,
            outputs: i === 1 ? [{ name: 'New revision', kind }] : [],
            inputs: i === 3 ? [{ name: 'Source proof', kind }] : [],
            check({ stage, inputs }) {
                if (stage === 'before-disclosure' && mode === 'changed') return false;
                if (stage === 'preflight') {
                    checks.push(i);
                    if (i === 1 && mode === 'stale') return { state: 'stale' };
                    if (inputs.length) return false;
                }
                if (stage === 'before-submit' && i === 3) {
                    if (mode === 'recheck') return { state: 'stale' };
                    verified.push(inputs[0].value);
                }
                return true;
            },
            submit({ operations, inputs }) {
                writes.push(i);
                if (mode === 'lost') throw Error('Connection lost');
                if (mode === 'partial') return { state: 'partial' };
                if (mode === 'accepted') return { state: 'accepted' };
                if (i === 3) verified.push(inputs[0].value);
                const receipt = { i, operations };
                issued[i] = receipt;
                return { state: 'applied', receipt: mode === 'no receipt' ? undefined : receipt };
            },
            resolve(call) {
                if (i !== 1 || call.output !== 0 || call.kind !== kind ||
                    call.receipt !== issued[1] || mode === 'missing') return;
                return { kind: mode === 'wrong kind' ? 'other' : kind, value: privateText };
            },
        }));
        const options = {
            authorize: h => h === tool,
            consent: ({ handle, command, targets }) => {
                log.prompts++;
                expect(handle === tool && command === 'mere:authoring/joint@0.2.0#propose' &&
                    targets.length === owners.length && targets.every((target, i) =>
                        target.name === owners[i].name && target.role === owners[i].role &&
                        target.writable === owners[i].writable), 'Wrong disclosure');
                targets[0].view.windows[0] = 'cannot replace captured material';
                return mode !== 'deny';
            },
        };
        return { writes, checks, issued, verified, owners, options,
            run: () => host.proposeJoint(tool, owners, options) };
    }
    try {
        const deny = fixture('deny');
        await refuse('single grants cannot combine', () => host.proposeJoint(built, deny.owners,
            { authorize: () => true, immediate: true }), /separate/);
        await refuse('joint tool in single role', () => host.propose(built, snapshots.text,
            { authorize: () => true }), /separate/);
        await refuse('denied combined read', deny.run, /declined/);
        await refuse('changed before disclosure', fixture('changed').run, /changed/);
        expect(requests.length === 0, 'Worker saw unapproved material');

        const first = fixture('ok', raw), second = fixture();
        const local = await first.run(), cached = await second.run();
        expect(requests.length === 2 && log.prompts === 4 && requests.every(r =>
            !r.includes(privateText) && !r.includes('Selection') && !r.includes('Source proof')),
        'Extra disclosure or missing consent');
        const groups = local.groups;
        expect(format(groups) === format(cached.groups) && groups.length === 5, 'Wrong joint proposals');
        expect(groups[2].requires.join() === '0' && groups[3].requires.join() === '1' &&
            groups[3].bindings[0].kind === kind && groups[3].bindings[0].inputName === 'Source proof' &&
            groups[3].bindings[0].outputName === 'New revision', 'Dependency or port lost');
        const proposed = groups.map(g => after(g.role, snapshots[g.role], g.operations));
        expect(proposed[0] === '雪' && proposed[1] === 'ff 41' && JSON.parse(proposed[2])[1].value === 'leaf' &&
            !JSON.parse(proposed[3]).quads.length && JSON.parse(proposed[4]).spans[0].startTick === '2',
        'Wrong edits');
        await refuse('orphan group', () => local.submit([2]), /prerequisite/);
        await refuse('orphan binding', () => local.submit([3]), /prerequisite/);
        await refuse('duplicate selection', () => local.submit([1, 1]), /duplicate/);
        groups[0].operations.length = 0;
        const states = list => list.map(r => r.state).join();
        const applied = await local.submit([4, 2, 1, 0, 3]);
        expect(states(applied) === 'applied,applied,applied,applied,applied' &&
            first.issued[0].operations.length === 1 && first.writes.join() === '0,1,2,3,4' &&
            first.checks.join() === first.writes.join() && first.verified.join() === [privateText, privateText].join() &&
            !format([applied, local.groups]).includes(privateText), 'Incorrect owner dispatch');
        await refuse('replay', () => local.submit([1]), /expired/);
        const independent = await cached.submit([1]);
        expect(second.writes.join() === '1' && second.checks.join() === '1' &&
            states(independent) === 'declined,applied,declined,declined,declined', 'Independent selection lost');
        const outcomes = {};
        for (const [mode, expected, writes] of [
            ['stale', 'unattempted,stale,unattempted,unattempted,declined', ''],
            ['lost', 'unconfirmed,unattempted,unattempted,unattempted,declined', '0'],
            ['partial', 'partial,unattempted,unattempted,unattempted,declined', '0'],
            ['accepted', 'accepted,unattempted,unattempted,unattempted,declined', '0'],
            ['missing', 'applied,applied,unattempted,unattempted,declined', '0,1'],
            ['wrong kind', 'applied,applied,unattempted,unattempted,declined', '0,1'],
            ['no receipt', 'applied,applied,unattempted,unattempted,declined', '0,1'],
            ['recheck', 'applied,applied,applied,stale,declined', '0,1,2'],
        ]) {
            const run = fixture(mode);
            const result = await (await run.run()).submit([0, 1, 2, 3]);
            expect(states(result) === expected && run.writes.join() === writes &&
                run.checks.join() === '0,1,2,3' && Boolean(result[1].missingResult) === (writes === '0,1'),
            'Broken stop: ' + mode);
            outcomes[mode] = states(result);
            controls.push(mode);
        }
        const read = fixture();
        read.owners[0].writable = false;
        expect(!(await read.run()).groups.some(g => g.slot === 0), 'Read-only writes');
        const revoked = fixture(), review = await revoked.run();
        host.revoke(built);
        expect((await review.submit([0]))[0].state === 'refused' && !revoked.writes.length, 'Revoked write');
        controls.push('revoked before submit');

        // Hostile replies cannot change the grant or reset budgets per target.
        const owner = first.owners[0];
        const targets = [owner, { ...owner, name: 'Other', key: 'other' }];
        await refuse('duplicate target', () => capture([owner, owner], defaults), /duplicate/);
        await refuse('ambiguous labels', () => capture([owner, { ...owner, key: 'other' }], defaults), /Ambiguous/);
        for (const [counter, limit] of [['readBytes', 5], ['slots', 1], ['targets', 1]]) {
            await refuse('combined ' + counter, () => capture(targets, { ...defaults, [counter]: limit }),
                /limit|budget/);
        }
        const { grants } = capture(targets, defaults);
        const batch = { slot: 0, requires: [], bindings: [], operations: { tag: 'text', val: [
            { tag: 'replace', val: { target: { window: 0, start: 0n, end: 0n }, value: 'ab' } },
        ] } };
        const other = { ...batch, slot: 1 };
        const reply = (groups, limits = {}, invocation = 1n) => () => validateJoint(grants,
            { invocation, groups }, 1n, { ...defaults, ...limits });
        await refuse('wrong invocation', reply([batch], {}, 2n), /Expired/);
        await refuse('wrong tag', reply([{ ...batch, operations: { tag: 'bytes' } }]), /mismatched/);
        await refuse('unknown target', reply([{ ...batch, slot: 2 }]), /Unknown/);
        await refuse('duplicate batch', reply([batch, batch]), /Repeated/);
        await refuse('missing prerequisite', reply([{ ...other, requires: [0] }]), /Missing/);
        await refuse('cycle', reply([{ ...batch, requires: [1] }, { ...other, requires: [0] }]), /Cyclic/);
        await refuse('combined operations', reply([batch, other], { operations: 1 }), /budget/);
        await refuse('combined bytes', reply([batch, other], { writeBytes: 2 }), /budget|limit/);
        grants[1].writable = false;
        await refuse('read-only target', reply([other]), /read-only/);
        grants[1].writable = true;
        const relocate = { tag: 'relocate', val: { source: { window: 0, start: 0n, end: 3n },
            destination: { window: 0, offset: 3n } } };
        await refuse('move into itself', reply([{ ...batch, operations: { tag: 'text', val: [relocate] } }]),
            /Move destination/);
        const selected = snapshots.statements.quads[0];
        const allowed = { ...selected, subject: 1 };
        const graph = { ...first.owners[3], inputs: [], snapshot: {
            ...snapshots.statements, assertions: [allowed], creates: [0], drops: [1],
        } };
        const graphGrants = capture([owner, graph], defaults).grants;
        expect(Object.keys(jointArguments(graphGrants)[1].value.val).join() === 'terms,quads',
            'Disclosed private graph grants');
        const editGraph = (...val) => () => validateJoint(graphGrants, { invocation: 1n,
            groups: [{ ...other, operations: { tag: 'graph', val } }] }, 1n, defaults);
        editGraph({ tag: 'withdraw', val: selected }, { tag: 'assert-quad', val: allowed },
            { tag: 'create-graph', val: 0 }, { tag: 'drop-graph', val: 1 })();
        await refuse('renew selected assertion', editGraph({ tag: 'assert-quad', val: selected }), /granted/);
        await refuse('withdraw new assertion', editGraph({ tag: 'withdraw', val: allowed }), /granted/);
        await refuse('drop with create grant', editGraph({ tag: 'drop-graph', val: 0 }), /separate/);
        await refuse('create with drop grant', editGraph({ tag: 'create-graph', val: 1 }), /separate/);
        grants[0].outputs = [kind];
        grants[1].inputs = [kind];
        const binding = { producer: 0, input: 0, output: 0 };
        const bound = { ...other, requires: [0], bindings: [binding] };
        expect(reply([bound, batch])().map(g => g.slot).join() === '0,1', 'Not ordered');
        await refuse('combined edges', reply([batch, bound], { edges: 1 }), /budget/);
        await refuse('missing port', reply([batch, other]), /Missing/);
        await refuse('duplicate binding', reply([batch, { ...bound, bindings: [binding, binding] }]), /Duplicate/);
        await refuse('undeclared output', reply([batch, { ...bound, bindings: [{ ...binding, output: 1 }] }]), /Unknown/);
        await refuse('implicit prerequisite', reply([batch, { ...bound, requires: [] }]), /prerequisite/);
        grants[0].outputs = ['other'];
        await refuse('undeclared conversion', reply([batch, bound]), /incompatible/);
        return { ...entry, translator: raw.translatorVersion, controls, outcomes,
            independent: states(independent), applied: states(applied) };
    } finally {
        Worker.prototype.postMessage = post;
    }
}

export async function qualifyJoint(page, guests, output) {
    const file = join(guests, jointTool.componentFile);
    const component = await readFile(file);
    assert.equal(await sha256(component), jointTool.componentDigest);
    const report = await page.evaluate(challenge, { entry: jointTool, binary: component.toString('base64') });
    console.log('joint: raw and prebuilt agree offline across all five roles');
    await page.locator('a[href="./joint.html"]').click();
    await page.waitForFunction(() => !navigator.onLine && document.querySelector('#identity')?.textContent.includes('SHA-256'));
    const rows = page.locator('#drafts article');
    const first = rows.nth(0), other = rows.nth(1);
    await first.locator('.name').fill('Field notes');
    await first.locator('textarea').fill('Notes from the garden   ');
    await first.locator('.offer').check();
    await other.locator('.name').fill('Original source');
    await other.locator('textarea').fill('ff 41 20 09');
    await other.locator('.need').check();
    await page.locator('#run').click();
    await page.locator('#consent[open]').waitFor();
    assert.match(await page.locator('#summary').textContent(), /@0\.2\.0/);
    assert.match(await page.locator('#combined').textContent(), /Field notes.*Original source/s);
    await page.locator('button[value="deny"]').click();
    await page.waitForFunction(() => document.querySelector('#status').textContent.includes('declined'));
    assert.equal(await first.locator('textarea').inputValue(), 'Notes from the garden   ');
    await page.locator('#import').setInputFiles(file);
    await page.waitForFunction(() => document.querySelector('#provider').selectedIndex === 1 &&
        document.querySelector('#identity').textContent.includes('SHA-256') && !document.querySelector('#run').disabled);
    await page.locator('#run').click();
    await page.locator('#consent[open]').waitFor();
    const capture = async name => {
        if (output) await page.screenshot({ path: join(output, 'joint-' + name + '.png'), fullPage: true });
    };
    await capture('permission');
    await page.locator('#allow').click();
    const choices = page.locator('#groups .group input');
    await choices.nth(1).check();
    assert.equal(await page.locator('#apply').isDisabled(), true);
    await choices.nth(0).check();
    assert.equal(await page.locator('#apply').isEnabled(), true);
    await capture('review');
    await page.locator('#apply').click();
    await page.locator('#outcomes li').nth(1).waitFor();
    assert.deepEqual(await page.locator('#outcomes li').allTextContents(), ['Field notes: applied', 'Original source: applied']);
    assert.equal(await first.locator('textarea').inputValue(), 'Notes from the garden');
    assert.equal(await other.locator('textarea').inputValue(), 'ff 41');
    await capture('applied');
    return report;
}
