const FAILED = -1;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

export class PulleyHost {
  #x;

  static async create(bytes) {
    const { instance } = await WebAssembly.instantiate(bytes, {});
    const host = new PulleyHost();
    host.#x = instance.exports;
    host.imports = WebAssembly.Module.imports(new WebAssembly.Module(bytes));
    host.#call(() => host.#x.init());
    return host;
  }

  #answer() {
    const { memory, answer_ptr, answer_len } = this.#x;
    return decoder.decode(new Uint8Array(memory.buffer, answer_ptr(), answer_len()));
  }

  #call(call) {
    const status = call();
    const answer = this.#answer();
    if (status === FAILED) throw new Error(answer);
    return answer;
  }

  #put(bytes) {
    const at = this.#x.alloc(bytes.length);
    new Uint8Array(this.#x.memory.buffer, at, bytes.length).set(bytes);
    return at;
  }

  load(slot, bytes) {
    const at = this.#put(bytes);
    this.#call(() => this.#x.load(slot, at, bytes.length));
  }

  projectionStart() {
    this.#call(() => this.#x.projection_start());
  }

  projectionRun() {
    return JSON.parse(this.#call(() => this.#x.projection_run()));
  }

  turn(request) {
    const bytes = encoder.encode(JSON.stringify(request));
    const at = this.#put(bytes);
    return JSON.parse(this.#call(() => this.#x.turn(at, bytes.length)));
  }

  attach(request) {
    const bytes = encoder.encode(JSON.stringify(request));
    const at = this.#put(bytes);
    return JSON.parse(this.#call(() => this.#x.script_attach(at, bytes.length)));
  }

  deliver(kind, payload = '') {
    const k = encoder.encode(kind);
    const p = encoder.encode(payload);
    const at = this.#put(k);
    const pat = this.#put(p);
    return JSON.parse(this.#call(() => this.#x.script_deliver(at, k.length, pat, p.length)));
  }

  detach() {
    this.#call(() => this.#x.script_detach());
  }

  get memoryBytes() {
    return this.#x.memory.buffer.byteLength;
  }
}

export const SLOT = { projection: 0, document: 1, bomb: 2 };
