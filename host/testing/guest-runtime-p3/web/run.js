export const EXPECTED = 1542256704;
const FAILED = -2147483648;
const SHORT_FUEL = 1000000n;
const NO_LIMIT = 0n;
const ROUNDS = 5;

export async function runProbe(load) {
  const host = await WebAssembly.instantiate(await load('./wasmi_host.wasm'), {});
  const { memory, alloc, run_module, last_error_ptr, last_error_len } = host.instance.exports;
  const lastError = () =>
    new TextDecoder().decode(new Uint8Array(memory.buffer, last_error_ptr(), last_error_len()));

  const bytes = await load('./module.wasm');
  const at = alloc(bytes.length);
  new Uint8Array(memory.buffer, at, bytes.length).set(bytes);

  const samples = [];
  let value;
  for (let i = 0; i < ROUNDS; i++) {
    const started = performance.now();
    value = run_module(at, bytes.length, NO_LIMIT);
    samples.push(performance.now() - started);
  }
  samples.sort((a, b) => a - b);
  const error = value === FAILED ? lastError() : null;

  const short = run_module(at, bytes.length, SHORT_FUEL);
  const cutOff = short === FAILED;

  return {
    passed: value === EXPECTED && cutOff,
    value,
    expected: EXPECTED,
    runMs: Number(samples[ROUNDS >> 1].toFixed(1)),
    fastestMs: Number(samples[0].toFixed(1)),
    slowestMs: Number(samples[ROUNDS - 1].toFixed(1)),
    rounds: ROUNDS,
    cutOffByShortFuel: cutOff,
    shortFuelMessage: cutOff ? lastError() : null,
    error,
  };
}
