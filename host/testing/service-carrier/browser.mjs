// Run the P7 receiver page against one ephemeral E3 graph on loopback.
import { createReadStream, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';

const [output, executablePath, input, component, host, scale, seconds, mode] = process.argv.slice(2);
const { chromium } = createRequire(join(resolve(output), 'p6.cjs'))('playwright-core');
const web = resolve(import.meta.dirname, '../guest-runtime-p7/web');
const files = new Map([
  ['/keyframe', input], ['/component', component], ['/host', host],
  ['/', join(web, 'transfer.html')], ['/pulley-host.js', join(web, 'pulley-host.js')],
  ['/fibers.js', join(web, 'fibers.js')],
]);
const server = createServer((req, res) => {
  const path = files.get(req.url.split("?")[0]);
  if (!path) return res.writeHead(404).end();
  const mime = path.endsWith('.js') ? 'text/javascript'
    : path.endsWith('.html') ? 'text/html' : 'application/octet-stream';
  res.writeHead(200, {
    'Content-Type': mime, 'Content-Length': statSync(path).size,
    'Cache-Control': 'no-store', 'X-Graph-Nodes': scale,
  });
  const stream = createReadStream(path);
  res.on('close', () => stream.destroy());
  stream.pipe(res);
});

const browser = await chromium.launch({ executablePath, headless: true });
try {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const page = await browser.newPage();
  page.on('pageerror', error => console.error(error));
  await page.goto('http://127.0.0.1:' + server.address().port + (mode === 'incremental' ? '/?incremental' : '/'));
  await page.waitForFunction(() => window.__result, undefined, { timeout: Number(seconds) * 1000 });
  const result = await page.evaluate(() => window.__result);
  if (!result.switches || result.error) throw new Error(JSON.stringify(result));
  for (const row of result.rows) {
    console.log(JSON.stringify({ engine: 'Chromium ' + browser.version(), switches: result.switches, ...row }));
  }
} finally {
  server.close();
  await browser.close();
}
