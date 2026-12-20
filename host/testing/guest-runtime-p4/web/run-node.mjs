import { readFile } from 'node:fs/promises';
import { runProbe } from './run.js';

const load = (path) => readFile(new URL(path, import.meta.url));
const result = await runProbe(load);
result.node = process.version;
console.log(JSON.stringify(result, null, 2));
process.exit(result.passed ? 0 : 1);
