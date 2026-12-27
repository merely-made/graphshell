import { readFile } from 'node:fs/promises';
import { timeAll } from './timing.js';

const root = new URL('../', import.meta.url);
const load = async (path) => new Uint8Array(await readFile(new URL(path, root)));
const result = await timeAll(load);
result.node = process.version;
console.log(JSON.stringify(result, null, 2));
