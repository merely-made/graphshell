import { runDocument, toJson } from './run-document.js';

const result = await runDocument();
console.log(toJson(result));
process.exit(result.passed ? 0 : 1);
