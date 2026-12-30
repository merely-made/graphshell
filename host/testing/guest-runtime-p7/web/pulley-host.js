import { instantiate } from './fibers.js';

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export class PulleyHost {
  #wasm;
  #busy = false;

  static async create(bytes) {
    const host = new PulleyHost();
    host.#wasm = await instantiate(bytes);
    host.imports = host.#wasm.imports;
    const info = await host.#call('init');
    if (!info.pulley) throw new Error('P7 is not running Pulley');
    return host;
  }

  // A stack switch yields to JS. Keep the module, TLS, store and answer
  // exclusively borrowed until the *outer* call returns, including cleanup.
  async #call(name, ...inputs) {
    if (this.#busy || !this.#wasm) throw new Error('P7 host busy or closed');
    this.#busy = true;
    const { x } = this.#wasm;
    const buffers = [];
    try {
      const args = [];
      for (const input of inputs) {
        if (typeof input === 'number') {
          args.push(input);
          continue;
        }
        const bytes = typeof input === 'string' ? encoder.encode(input) : input;
        const at = x.alloc(bytes.length);
        buffers.push([at, bytes.length]);
        new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
        args.push(at, bytes.length);
      }
      let status;
      try {
        status = await WebAssembly.promising(x[name])(...args);
      } catch (error) {
        this.#wasm = null; // Never re-enter a trapped host.
        throw error;
      }
      if (name === 'shutdown') {
        const wasm = this.#wasm;
        this.#wasm = null;
        return wasm.finish();
      }
      const ptr = x.answer_ptr();
      const len = x.answer_len();
      const answer = decoder.decode(new Uint8Array(x.memory.buffer, ptr, len));
      if (status !== 0) throw new Error(answer);
      return JSON.parse(answer);
    } finally {
      if (this.#wasm) for (const [at, len] of buffers) x.free(at, len);
      this.#busy = false;
    }
  }

  load(slot, bytes) { return this.#call('load', slot, bytes); }
  projectionStart() { return this.#call('projection_start'); }
  projectionRun() { return this.#call('projection_run'); }
  turn(request) { return this.#call('turn', JSON.stringify(request)); }
  attach(request) { return this.#call('script_attach', JSON.stringify(request)); }
  deliver(kind, payload = '') { return this.#call('script_deliver', kind, payload); }
  detach() { return this.#call('script_detach'); }
  close() { return this.#call('shutdown'); }
}

export const SLOT = { projection: 0, document: 1, bomb: 2 };
