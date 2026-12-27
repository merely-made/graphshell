import { readFile } from 'node:fs/promises';
import { CONTROL_CALL, runCases, runProjection, toJson } from './run-p7.js';

const root = new URL('../', import.meta.url);
const load = async (path) => new Uint8Array(await readFile(new URL(path, root)));
const quiet = process.argv.includes('--quiet');

const projection = await runProjection(load);
const control = await runProjection(load, { control: true });
const cases = await runCases(load);

const projectionPassed = projection.equal && projection.closedSessions === 1 && projection.openSessions === 0;
const controlPassed = !control.equal && control.differsAt === CONTROL_CALL;
const result = {
  node: process.version,
  passed: projectionPassed && controlPassed && cases.passed,
  projection: { passed: projectionPassed, ...projection },
  control: { passed: controlPassed, differsAt: control.differsAt, got: control.got, want: control.want },
  cases,
};
if (quiet) {
  console.log(`projection: ${projection.equal ? 'equal' : 'DIFFERS'} (${projection.calls} of ${projection.referenceCalls} calls)`);
  console.log(`control: ${controlPassed ? 'caught at call ' + control.differsAt : 'NOT caught'}`);
  for (const c of cases.cases) console.log(`${c.passed ? 'pass' : 'FAIL'}  ${c.name}`);
  console.log(`passed: ${result.passed}`);
} else {
  console.log(toJson(result));
}
process.exit(result.passed ? 0 : 1);
