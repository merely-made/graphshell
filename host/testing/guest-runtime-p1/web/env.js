export const IS_NODE = typeof process !== 'undefined' && Boolean(process.versions?.node);

export async function loadBytes(path) {
  const url = new URL(path, import.meta.url);
  if (IS_NODE) {
    const { readFile } = await import('node:fs/promises');
    return new Uint8Array(await readFile(url));
  }
  return new Uint8Array(await (await fetch(url)).arrayBuffer());
}

export async function spawnWorker(path) {
  const url = new URL(path, import.meta.url);
  if (IS_NODE) {
    const { Worker } = await import('node:worker_threads');
    const worker = new Worker(url);
    let terminated = false;
    return {
      post: (message) => worker.postMessage(message),
      onMessage: (handler) => worker.on('message', handler),
      onError(handler) {
        worker.on('error', handler);
        worker.on('exit', (code) => {
          if (!terminated) handler(new Error(`worker exited with code ${code}`));
        });
      },
      terminate() {
        terminated = true;
        return worker.terminate();
      },
    };
  }
  const worker = new Worker(url, { type: 'module' });
  return {
    post: (message) => worker.postMessage(message),
    onMessage: (handler) => worker.addEventListener('message', (event) => handler(event.data)),
    onError: (handler) => worker.addEventListener('error', (event) => handler(new Error(event.message))),
    terminate() {
      worker.terminate();
    },
  };
}

export async function openPort() {
  if (IS_NODE) {
    const { parentPort } = await import('node:worker_threads');
    return {
      post: (message) => parentPort.postMessage(message),
      onMessage: (handler) => parentPort.on('message', handler),
    };
  }
  return {
    post: (message) => self.postMessage(message),
    onMessage: (handler) => self.addEventListener('message', (event) => handler(event.data)),
  };
}
