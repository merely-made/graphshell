import { spawnWorker } from './env.js';

const WORKER_SCRIPT = 'guest-worker.js';

export const APPLIED = 'applied';
export const CONFLICT = 'conflict';
export const UNKNOWN_NODE = 'unknownNode';
export const REFUSED = 'refused';
export const TRAPPED = 'trapped';

export const TIME_LIMIT = 'time-limit';
export const GUEST_TRAP = 'guest-trap';
export const WORKER_ERROR = 'worker-error';

export class ScriptSupervisor {
  constructor(document, options) {
    this.document = document;
    this.options = options;
    this.worker = null;
  }

  get attached() {
    return this.worker !== null;
  }

  async attach() {
    if (this.worker) throw new Error('already attached');
    const { dir, name, memoryCapBytes, origins, maxFetchesPerTurn } = this.options;
    const worker = await spawnWorker(WORKER_SCRIPT);
    this.worker = worker;
    const ready = this.#next(worker, null);
    worker.post({ type: 'init', dir, name, memoryCapBytes, origins, maxFetchesPerTurn });
    const reply = await ready;
    if (reply.type !== 'ready') {
      this.detach();
      throw new Error(`attach failed: ${reply.message ?? reply.type}`);
    }
    return reply.logs;
  }

  #next(worker, limitMs) {
    return new Promise((resolve) => {
      let timer = null;
      const finish = (reply) => {
        clearTimeout(timer);
        resolve(reply);
      };
      worker.onMessage(finish);
      worker.onError((error) => finish({ type: 'worker-error', message: String(error?.message ?? error) }));
      if (limitMs !== null) {
        timer = setTimeout(() => finish({ type: 'time-limit' }), limitMs);
      }
    });
  }

  async deliver(kind, payload) {
    if (!this.worker) throw new Error('not attached: a trapped script is detached');
    const worker = this.worker;
    const started = performance.now();
    const reply = this.#next(worker, this.options.timeLimitMs);
    worker.post({ type: 'turn', kind, payload, snapshot: this.document.view() });
    const message = await reply;
    const elapsedMs = performance.now() - started;
    if (message.type === 'turn') return { ...this.#settle(message), elapsedMs, logs: message.logs, memoryBytes: message.memoryBytes };
    this.detach();
    if (message.type === 'time-limit') {
      return { outcome: TRAPPED, reason: TIME_LIMIT, elapsedMs, memoryBytes: null, logs: [] };
    }
    return {
      outcome: TRAPPED,
      reason: message.type === 'trap' ? GUEST_TRAP : WORKER_ERROR,
      message: message.message,
      stderr: message.stderr,
      elapsedMs,
      memoryBytes: message.memoryBytes ?? null,
      logs: message.logs ?? [],
    };
  }

  #settle(message) {
    if (message.batch) return this.document.apply(message.batch);
    switch (message.error.tag) {
      case 'revision-conflict': return { outcome: CONFLICT, revision: message.error.val };
      case 'unknown-node': return { outcome: UNKNOWN_NODE, node: message.error.val };
      default: return { outcome: REFUSED, message: message.error.val };
    }
  }

  detach() {
    const worker = this.worker;
    this.worker = null;
    worker?.terminate();
  }
}
