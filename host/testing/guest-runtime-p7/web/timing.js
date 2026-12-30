import { PulleyHost, SLOT } from './pulley-host.js';

const MIB = 1024 * 1024;
const ROUNDS = 7;
const TURN_ROUNDS = 5;
const TURNS = 200;
const BOMB_CAP = 256 * MIB;
const LOOP_FUEL = [2_000_000, 50_000_000];

export function median(samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  return sorted[sorted.length >> 1];
}

const summary = (samples) => ({
  medianMs: Number(median(samples).toFixed(3)),
  minMs: Number(Math.min(...samples).toFixed(3)),
  maxMs: Number(Math.max(...samples).toFixed(3)),
  rounds: samples.length,
});

async function timed(fn) {
  const started = performance.now();
  const value = await fn();
  return { ms: performance.now() - started, value };
}

async function projectionP7(load) {
  const files = {
    host: await load('build/host.wasm'),
    projection: await load('build/projection.pulley32.cwasm'),
  };
  const reference = JSON.parse(new TextDecoder().decode(await load('build/reference.json')));
  const [total, hostMs, deserialize, start, run] = [[], [], [], [], []];
  for (let i = 0; i < ROUNDS; i += 1) {
    const t0 = performance.now();
    const host = await PulleyHost.create(files.host);
    const t1 = performance.now();
    await host.load(SLOT.projection, files.projection);
    const t2 = performance.now();
    await host.projectionStart();
    const t3 = performance.now();
    const result = await host.projectionRun();
    const t4 = performance.now();
    if (JSON.stringify(result.transcript) !== JSON.stringify(reference)) {
      throw new Error('Pulley projection run differs from the reference');
    }
    total.push(t4 - t0);
    hostMs.push(t1 - t0);
    deserialize.push(t2 - t1);
    start.push(t3 - t2);
    run.push(t4 - t3);
    await host.close();
  }
  return {
    loadCompileInstantiateAndRun: summary(total),
    parts: { createHostModule: summary(hostMs), deserializeGuest: summary(deserialize), linkAndInstantiate: summary(start) },
    runOnly: summary(run),
  };
}

async function documentP7(load) {
  const host = await PulleyHost.create(await load('build/host.wasm'));
  const bytes = await load('build/document.pulley32.cwasm');
  const deserialize = [];
  const attach = [];
  const turn = [];
  for (let round = 0; round < TURN_ROUNDS; round += 1) {
    deserialize.push((await timed(() => host.load(SLOT.document, bytes))).ms);
    attach.push((await timed(() => host.attach({ guest: 'document' }))).ms);
    const { ms, value } = await timed(async () => {
      let last;
      for (let i = 0; i < TURNS; i += 1) last = await host.deliver('set', 'x');
      return last;
    });
    if (value.outcome !== 'applied' || value.revision !== TURNS) throw new Error('Pulley set turns did not all apply');
    turn.push(ms / TURNS);
    await host.detach();
  }
  await host.close();
  return { deserializeGuest: summary(deserialize), attach: summary(attach), setTurn: summary(turn) };
}

async function bombP7(load) {
  const host = await PulleyHost.create(await load('build/host.wasm'));
  await host.load(SLOT.bomb, await load('build/bomb.pulley32.cwasm'));
  const ms = [];
  for (let round = 0; round < TURN_ROUNDS; round += 1) {
    await host.attach({ guest: 'bomb', memoryCap: BOMB_CAP });
    const { ms: took, value } = await timed(() => host.deliver('grow'));
    if (value.outcome !== 'trapped' || value.growthsDenied < 1) throw new Error('Pulley bomb was not denied by the cap');
    ms.push(took);
    await host.detach();
  }
  await host.close();
  return summary(ms);
}

async function loopP7(load) {
  const host = await PulleyHost.create(await load('build/host.wasm'));
  await host.load(SLOT.bomb, await load('build/bomb.pulley32.cwasm'));
  const readings = {};
  for (const fuel of LOOP_FUEL) {
    const ms = [];
    for (let round = 0; round < TURN_ROUNDS; round += 1) {
      await host.attach({ guest: 'bomb', fuel });
      const { ms: took, value } = await timed(() => host.deliver('loop'));
      if (value.outcome !== 'trapped' || !value.message.includes('all fuel consumed')) throw new Error('loop was not cut off by fuel');
      ms.push(took);
      await host.detach();
    }
    readings[`fuel_${fuel}`] = summary(ms);
  }
  await host.close();
  return readings;
}

export async function timeAll(load) {
  return {
    note: 'Medians over the rounds named. Each timed run is checked (transcript equal, turns applied, traps as expected).',
    projection_script: await projectionP7(load),
    document_set_turn_200_per_round: await documentP7(load),
    bomb_grow_to_256MiB_cap_deliver_only: await bombP7(load),
    runaway_loop_cut_off_by_fuel: await loopP7(load),
  };
}
