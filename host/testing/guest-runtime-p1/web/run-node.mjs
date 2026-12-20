import { readFile } from 'node:fs/promises';
import { CONTROL_CALL, runProjection } from './run-projection.js';

const load = (path) => readFile(new URL(path, import.meta.url));
const control = process.argv.includes('--control');
const result = await runProjection(load, { control });
console.log(JSON.stringify(result, null, 2));
const passed = control
  ? !result.equal && result.differsAt === CONTROL_CALL
  : result.equal && result.closedSessions === 1 && result.openSessions === 0;
process.exit(passed ? 0 : 1);
