import { PulleyHost, SLOT } from './pulley-host.js';

const HOST = 'build/host.wasm';
const PROJECTION = 'build/projection.pulley32.cwasm';
const DOCUMENT = 'build/document.pulley32.cwasm';
const BOMB = 'build/bomb.pulley32.cwasm';
const REFERENCE = 'build/reference.json';
const NATIVE = 'build/native-pulley64.json';
const CASES = 'cases.json';
export const CONTROL_CALL = 3;

const json = async (load, path) => JSON.parse(new TextDecoder().decode(await load(path)));

function firstDifference(got, want) {
  const length = Math.max(got.length, want.length);
  for (let i = 0; i < length; i += 1) {
    if (got[i]?.[0] !== want[i]?.[0] || got[i]?.[1] !== want[i]?.[1]) return i;
  }
  return -1;
}

export async function openHost(load) {
  const host = await PulleyHost.create(await load(HOST));
  await host.load(SLOT.projection, await load(PROJECTION));
  await host.load(SLOT.document, await load(DOCUMENT));
  await host.load(SLOT.bomb, await load(BOMB));
  return host;
}

export async function runProjection(load, { control = false } = {}) {
  const host = await openHost(load);
  await host.projectionStart();
  const run = await host.projectionRun();
  const reference = await json(load, REFERENCE);
  if (control) reference[CONTROL_CALL][1] += ' (altered by the control)';
  const differsAt = firstDifference(run.transcript, reference);
  return {
    equal: differsAt === -1,
    calls: run.transcript.length,
    referenceCalls: reference.length,
    differsAt,
    got: differsAt === -1 ? null : run.transcript[differsAt] ?? null,
    want: differsAt === -1 ? null : reference[differsAt] ?? null,
    closedSessions: run.closedSessions,
    openSessions: run.openSessions,
    stderr: run.stderr,
    wasiCalls: run.wasiCalls,
    hostImports: host.imports,
    fiberSwitches: await host.close(),
  };
}

const CHECKS = {
  outcome: (r, v) => r.outcome === v,
  messageIncludes: (r, v) => r.message.includes(v),
  messageEquals: (r, v) => r.message === v,
  text: (r, v) => r.text === v,
  revision: (r, v) => r.revision === v,
  appliedRevision: (r, v) => r.appliedRevision === v,
  growthsDenied: (r, v) => r.growthsDenied === v,
  growthsDeniedAtLeast: (r, v) => r.growthsDenied >= v,
  memoryPeakAtMost: (r, v) => r.memoryPeakBytes <= v,
  memoryPeakAtLeast: (r, v) => r.memoryPeakBytes >= v,
  fuelUsedAtLeast: (r, v) => r.fuelUsed >= v,
  fuelUsedAtMost: (r, v) => r.fuelUsed <= v,
};

const AGREE = [
  'outcome', 'message', 'appliedRevision', 'text', 'revision', 'fuelUsed',
  'memoryPeakBytes', 'growthsDenied', 'stderr', 'wasiCalls',
];

export function evaluate(expect, result) {
  const checks = {};
  for (const [key, want] of Object.entries(expect)) checks[key] = CHECKS[key](result, want);
  return checks;
}

async function persistentScript(host) {
  const entries = [];
  const check = (name, checks) => entries.push({ name, group: 'script', checks, passed: Object.values(checks).every(Boolean) });

  await host.attach({ guest: 'document' });
  const pending = host.deliver('set', 'one');
  const overlap = await host.deliver('set', 'invalid').then(() => false,
    error => error.message === 'P7 host busy or closed');
  const first = await pending;
  const second = await host.deliver('set', 'two');
  await host.detach();
  check('script: the document and instance persist across turns', {
    overlappingCallRejected: overlap,
    firstApplied: first.outcome === 'applied' && first.appliedRevision === 1 && first.text === 'one',
    secondApplied: second.outcome === 'applied' && second.appliedRevision === 2 && second.text === 'two',
  });

  await host.attach({ guest: 'bomb', fuel: 2000000 });
  const before = await host.deliver('noop');
  const cut = await host.deliver('loop');
  const after = await host.deliver('noop');
  await host.detach();
  await host.attach({ guest: 'bomb', fuel: 2000000 });
  const fresh = await host.deliver('noop');
  await host.detach();
  check('script: a cut-off turn ends the script and a fresh attach completes a turn', {
    beforeApplied: before.outcome === 'applied',
    cutOffByFuel: cut.outcome === 'trapped' && cut.message.includes('all fuel consumed'),
    endedAfterTheTrap: after.outcome === 'trapped' && after.message.includes('ended by an earlier trap'),
    documentUnchanged: cut.text === 'Hello' && cut.revision === 0,
    freshAttachCompletes: fresh.outcome === 'applied',
  });
  return entries;
}

export async function runCases(load) {
  const host = await openHost(load);
  const cases = await json(load, CASES);
  const native = await json(load, NATIVE);
  if (native.target !== 'pulley64' || native.cases.length !== cases.length ||
      !native.projection.pulley || !native.projection.equal || !native.projection.controlCaught ||
      native.projection.closedSessions !== 1 || native.projection.openSessions !== 0) {
    throw new Error('missing or invalid Pulley64 control');
  }
  const out = [];
  for (const [index, c] of cases.entries()) {
    const entry = { name: c.name, group: c.group };
    try {
      const result = await host.turn(c.request);
      entry.result = result;
      entry.checks = evaluate(c.expect, result);
      const there = native.cases[index];
      entry.nativeAgrees = there.name === c.name
        && AGREE.every((k) => JSON.stringify(there.result[k]) === JSON.stringify(result[k]));
      entry.nativeDiffers = AGREE.filter((k) => JSON.stringify(there.result[k]) !== JSON.stringify(result[k]));
      entry.passed = Object.values(entry.checks).every(Boolean) && entry.nativeAgrees;
    } catch (error) {
      entry.passed = false;
      entry.error = String(error?.stack ?? error);
    }
    out.push(entry);
  }
  out.push(...await persistentScript(host));
  const peak = (needle) => out.find((e) => e.name.includes(needle))?.result?.memoryPeakBytes;
  const small = peak('denied at a 32 MiB cap');
  const large = peak('at a 64 MiB cap');
  const cross = { name: 'memory: the larger cap reached a larger memory', passed: large > small, small, large };
  const trapped = out.find((e) => e.result?.outcome === 'trapped')?.result;
  const wrong = trapped ? evaluate({ outcome: 'applied', text: 'nothing' }, trapped) : null;
  const instrument = {
    name: 'instrument: a wrong expectation is caught',
    passed: wrong !== null && Object.values(wrong).every((ok) => !ok),
  };
  const all = [...out, cross, instrument];
  return { passed: all.every((e) => e.passed), nativeCompared: true, fiberSwitches: await host.close(), cases: all };
}

export function toJson(value) {
  return JSON.stringify(value, (_, v) => (typeof v === 'bigint' ? v.toString() : v), 2);
}
