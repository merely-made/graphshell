import { BrowserAuthoring, defaults } from './authoring.mjs';
import { jointTool } from './catalog.mjs';
import { hints, own, after, format } from './draft.mjs';
import { offline } from './availability.mjs';

const $ = id => document.getElementById(id);
function node(type, value) {
    const result = document.createElement(type);
    result.textContent = value;
    return result;
}
function inspect(title, value) {
    const details = node('details', '');
    details.append(node('summary', title), node('pre', format(value)));
    return details;
}
const host = new BrowserAuthoring();
const drafts = [], sources = [];
const roles = { text: 'Text', bytes: 'Bytes', tree: 'Tree', statements: 'Statements', arrangement: 'Arrangement' };
let handle, review, controller, generation = 0, nextDraft = 1;
const status = message => { $('status').textContent = message; };
const provider = () => $('provider').selectedOptions[0].text;
function update() {
    $('setup').disabled = Boolean(controller);
    $('setup').hidden = Boolean(review);
    $('review').hidden = !review;
    $('cancel').hidden = !controller;
    $('add').disabled = drafts.length >= defaults.targets;
    $('run').disabled = !handle || drafts.length < 2 || !drafts.some(d => d.writable);
}
function change() {
    generation++;
    $('results').hidden = true;
    status('');
    update();
}
function add(role) {
    drafts.push({ key: crypto.randomUUID(), name: 'Draft ' + nextDraft++, role,
        writable: true, source: '', offers: false, needs: false, revision: 1 });
    draw();
    change();
}

function draw() {
    $('drafts').replaceChildren();
    drafts.forEach((draft, index) => {
        const card = $('draft').content.firstElementChild.cloneNode(true);
        const field = selector => card.querySelector(selector);
        const role = field('.role'), name = field('.name'), text = field('textarea');
        const write = field('.write'), offer = field('.offer'), need = field('.need');
        for (const [id, label] of Object.entries(roles)) role.add(new Option(label, id));
        role.value = draft.role;
        name.value = draft.name;
        write.checked = draft.writable;
        offer.checked = draft.offers;
        need.checked = draft.needs;
        text.value = draft.source;
        text.maxLength = defaults.readBytes;
        field('.hint').textContent = hints[draft.role];
        const ports = () => {
            offer.disabled = !write.checked;
            need.disabled = !write.checked || index === 0;
            if (offer.disabled) offer.checked = draft.offers = false;
            if (need.disabled) need.checked = draft.needs = false;
        };
        ports();
        card.oninput = () => {
            ports();
            Object.assign(draft, { revision: draft.revision + 1, source: text.value,
                name: name.value.trim(), role: role.value, writable: write.checked,
                offers: offer.checked, needs: need.checked });
            field('.hint').textContent = hints[draft.role];
            change();
        };
        field('.remove').onclick = () => { drafts.splice(index, 1); draw(); change(); };
        $('drafts').append(card);
    });
}

async function choose() {
    if (handle) host.revoke(handle);
    handle = undefined;
    $('identity').textContent = '';
    controller = new AbortController();
    change();
    const signal = controller.signal;
    try {
        const source = sources[$('provider').selectedIndex - 1];
        if (source) handle = await host.importComponent('joint', source, { signal });
        else {
            const response = await fetch(jointTool.path, { signal });
            if (!response.ok) throw Error('Joint tool unavailable');
            handle = await host.admitPrebuilt(jointTool, await response.arrayBuffer());
        }
        $('identity').textContent = 'Component SHA-256: ' + handle.componentDigest;
    } catch (error) {
        status(signal.aborted ? 'Cancelled.' : error.message);
    } finally {
        controller = undefined;
        update();
    }
}

function ask({ handle, command, targets }) {
    const dialog = $('consent');
    $('summary').textContent = provider() + ' · ' + command;
    $('digest').textContent = 'SHA-256: ' + handle.componentDigest;
    $('combined').replaceChildren();
    for (const target of targets) {
        const row = node('li', '');
        row.append(node('strong', target.name + ' · ' + roles[target.role] +
            (target.writable ? ' · Read and propose edits' : ' · Read only')));
        for (const port of target.inputs) row.append(node('p', 'Requires: ' + port.name + ' · ' + port.kind));
        for (const port of target.outputs) row.append(node('p', 'Offers: ' + port.name + ' · ' + port.kind));
        row.append(inspect('Inspect granted material', target.view));
        $('combined').append(row);
    }
    dialog.returnValue = 'deny';
    return new Promise(resolve => {
        dialog.onclose = () => {
            $('combined').replaceChildren();
            resolve(dialog.returnValue === 'allow');
        };
        dialog.showModal();
    });
}

const selected = () => [...$('groups').querySelectorAll('input:checked')].map(input => Number(input.value));
function present(targets, groups) {
    $('groups').replaceChildren();
    $('review-tool').textContent = provider() + ' · ' + handle.componentDigest.slice(0, 12);
    const steps = new Map(groups.map(({ slot }, i) => [slot, i + 1]));
    const choices = () => {
        const slots = selected();
        const orphan = groups.find(g => slots.includes(g.slot) && g.requires.some(r => !slots.includes(r)));
        $('apply').disabled = !slots.length || Boolean(orphan);
        status(orphan ? 'Select each prerequisite for “' + orphan.name + '” or decline that change.'
            : 'Choose any independent changes. Each selected draft is checked before writing.');
    };
    for (const group of groups) {
        const row = node('div', '');
        row.className = 'group';
        const title = node('label', '');
        const input = node('input', '');
        input.type = 'checkbox';
        input.value = group.slot;
        input.onchange = choices;
        title.append(input, ' ' + steps.get(group.slot) + '. ' + group.name + ' · ' + roles[group.role]);
        row.append(title);
        const dependencies = group.requires.map(r => 'step ' + steps.get(r)).join(', ');
        const notice = node('p', dependencies ? 'Requires ' + dependencies + '.' : 'Independent change.');
        row.append(notice);
        for (const b of group.bindings) {
            row.append(node('p', b.inputName + '  ←  ' + b.outputName + ' from step ' +
                steps.get(b.producer) + ' · ' + b.kind));
        }
        const before = drafts[group.slot].source;
        const next = after(group.role, targets[group.slot].snapshot, group.operations);
        const diff = node('div', '');
        diff.className = 'compare';
        for (const [caption, value] of [['Current', before], ['Proposed', next]]) {
            const column = node('div', '');
            column.append(node('strong', caption), node('pre', group.role === 'text' ? JSON.stringify(value) : value));
            diff.append(column);
        }
        row.append(diff, inspect('Inspect typed operations', group.operations));
        $('groups').append(row);
    }
    choices();
}

$('run').onclick = async () => {
    change();
    const captured = generation;
    controller = new AbortController();
    const signal = controller.signal;
    update();
    try {
        const targets = drafts.map(d => {
            try { return own(d, drafts); } catch (error) { throw Error(d.name + ': ' + error.message); }
        });
        const candidate = await host.proposeJoint(handle, targets, {
            signal, consent: ask,
            authorize: tool => tool === handle && captured === generation,
        });
        if (!candidate.groups.length) {
            candidate.cancel();
            status('The tool proposed no changes.');
            return;
        }
        present(targets, candidate.groups);
        review = candidate;
    } catch (error) {
        status(signal.aborted ? 'Cancelled.' : error.message);
    } finally {
        controller = undefined;
        update();
    }
};
$('apply').onclick = async () => {
    $('apply').disabled = $('discard').disabled = true;
    try {
        const outcomes = await review.submit(selected());
        $('outcomes').replaceChildren();
        for (const { name, state, detail } of outcomes) {
            $('outcomes').append(node('li', name + ': ' + state + (detail ? ' · ' + detail : '')));
        }
        $('results').hidden = false;
        review = undefined;
        status('Results apply to these browser drafts only.');
        draw();
        update();
        $('results').scrollIntoView({ block: 'nearest' });
    } catch (error) { status(error.message); }
    finally { $('discard').disabled = false; }
};
$('discard').onclick = () => {
    review.cancel();
    review = undefined;
    change();
    status('Discarded without changing drafts.');
};
$('cancel').onclick = () => controller?.abort();
$('add').onclick = () => add('text');
$('provider').onchange = choose;
$('import').onchange = () => {
    const source = $('import').files[0];
    $('import').value = '';
    if (!source) return;
    if (source.size > defaults.componentBytes) return status('The component is too large.');
    sources.push(source);
    $('provider').add(new Option(source.name, sources.length, false, true));
    return choose();
};
$('provider').add(new Option(jointTool.label, 'prebuilt'));
add('text');
add('bytes');
void choose();
void offline($('offline'));
