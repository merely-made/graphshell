import init, { run_module } from './pkg/wasmer_host.js';

export const EXPECTED = 1542256704;
const ROUNDS = 5;

export async function runProbe(load) {
  await init({ module_or_path: await load('./pkg/wasmer_host_bg.wasm') });
  const bytes = new Uint8Array(await load('./module.wasm'));
  const samples = [];
  let value;
  let error = null;
  for (let i = 0; i < ROUNDS; i++) {
    const started = performance.now();
    try {
      value = run_module(bytes);
    } catch (reason) {
      error = String(reason);
      break;
    }
    samples.push(performance.now() - started);
  }
  samples.sort((a, b) => a - b);
  return {
    passed: value === EXPECTED,
    value,
    expected: EXPECTED,
    runMs: samples.length ? Number(samples[samples.length >> 1].toFixed(1)) : null,
    fastestMs: samples.length ? Number(samples[0].toFixed(1)) : null,
    slowestMs: samples.length ? Number(samples[samples.length - 1].toFixed(1)) : null,
    rounds: samples.length,
    error,
  };
}
