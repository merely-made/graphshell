export const written = { stdout: '', stderr: '' };

const decoder = new TextDecoder();

export class Error {
  toDebugString() {
    return 'stub stream error';
  }
}

export class Pollable {
  ready() {
    return true;
  }
  block() {}
}

export class InputStream {
  read() {
    throw { tag: 'closed' };
  }
  blockingRead() {
    throw { tag: 'closed' };
  }
  subscribe() {
    return new Pollable();
  }
}

export class OutputStream {
  constructor(sink) {
    this.sink = sink;
  }
  checkWrite() {
    return 4096n;
  }
  write(bytes) {
    written[this.sink] += decoder.decode(bytes);
  }
  blockingWriteAndFlush(bytes) {
    this.write(bytes);
  }
  flush() {}
  blockingFlush() {}
  subscribe() {
    return new Pollable();
  }
}

export class TerminalInput {}
export class TerminalOutput {}

export const cliEnvironment = {
  getEnvironment: () => [],
  getArguments: () => [],
  initialCwd: () => undefined,
};
export const cliExit = {
  exit(status) {
    throw new globalThis.Error(`guest called exit: ${JSON.stringify(status)}`);
  },
  exitWithCode(code) {
    throw new globalThis.Error(`guest called exit with code ${code}`);
  },
};
export const cliStdin = { getStdin: () => new InputStream() };
export const cliStdout = { getStdout: () => new OutputStream('stdout') };
export const cliStderr = { getStderr: () => new OutputStream('stderr') };
export const cliTerminalInput = { TerminalInput };
export const cliTerminalOutput = { TerminalOutput };
export const cliTerminalStdin = { getTerminalStdin: () => undefined };
export const cliTerminalStdout = { getTerminalStdout: () => undefined };
export const cliTerminalStderr = { getTerminalStderr: () => undefined };
export const clocksMonotonicClock = {
  now: () => BigInt(Math.round(performance.now() * 1e6)),
  subscribeDuration: () => new Pollable(),
};
export const clocksWallClock = {
  now() {
    const ms = Date.now();
    return { seconds: BigInt(Math.floor(ms / 1000)), nanoseconds: (ms % 1000) * 1e6 };
  },
};
export const ioError = { Error };
export const ioPoll = { Pollable, poll: (list) => Uint32Array.from(list.keys()) };
export const ioStreams = { InputStream, OutputStream };
