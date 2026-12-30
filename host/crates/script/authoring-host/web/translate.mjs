// Loaded only on raw component import. Both the translator and its core
// modules are packaged with the application, never fetched from a CDN.
import * as bindgen from './vendor/bindgen.mjs';
import { cores, translatorVersion } from './vendor/translator.mjs';
import { generateOptions, pack, pureImports, sha256 } from './bundle.mjs';
import { instantiate } from './bounds.mjs';

self.onmessage = async ({ data: { bytes, componentDigest, role, limits } }) => {
    try {
        const modules = new Map();
        for (const { path, digest, length } of cores) {
            const response = await fetch(new URL('./vendor/' + path, import.meta.url));
            if (!response.ok || Number(response.headers.get('content-length')) > length) {
                throw Error('Local translator unavailable');
            }
            const data = new Uint8Array(await response.arrayBuffer());
            if (data.length !== length || await sha256(data) !== digest) throw Error('Translator mismatch');
            modules.set(path, data);
        }
        const generator = await instantiate(bindgen, modules, pureImports(true),
            limits.translationMemory, limits.tableEntries);
        const generated = generator.generate(bytes, generateOptions);
        // jco returns unchanged core modules as offsets into the original
        // component. Preserve those bytes and match its file ordering.
        for (const [name, { offset, length }] of generated.inputFiles) {
            if (offset + length > bytes.byteLength) throw Error('Invalid translation result');
            generated.files.push([name, bytes.subarray(offset, offset + length)]);
        }
        generated.files.sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
        const result = pack(role, componentDigest, translatorVersion, generated, limits.bundleBytes);
        self.postMessage({ result }, [result.buffer]);
    } catch (error) {
        self.postMessage({ failure: String(error?.message ?? 'Translation refused').slice(0, 240) });
    }
};
