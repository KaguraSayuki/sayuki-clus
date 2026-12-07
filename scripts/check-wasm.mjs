// Checks the wasm module the pages embed through the pages' own loader
// (crates/sayuki-web/src/wasm_loader.js), in Node, as a browser would run it:
// the module loads with no imports, reports this workspace's version, selects as
// the job model does, and answers a bad request with an error. CI runs it after
// scripts/build-wasm.sh. Usage: node scripts/check-wasm.mjs [module.wasm]
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const root = new URL('..', import.meta.url);
const wasmPath = process.argv[2] || new URL('target/wasm32-unknown-unknown/wasm/sayuki_wasm.wasm', root);
const version = /\[workspace\.package\]\s*version = "([^"]+)"/.exec(readFileSync(new URL('Cargo.toml', root), 'utf8'))[1];
vm.runInThisContext(readFileSync(new URL('crates/sayuki-web/src/wasm_loader.js', root), 'utf8'));

let failures = 0;
function expect(what, condition, detail) {
  console.log(`${condition ? 'ok  ' : 'FAIL'}  ${what}`);
  if (!condition) {
    failures += 1;
    console.log(`      ${JSON.stringify(detail)}`);
  }
}

const sayuki = sayukiWasm(readFileSync(wasmPath).toString('base64'), version);
const water = [0, 0, 0, 960, 0, 0, -240, 930, 0];
const request = (rules) => ({
  symbols: ['O', 'H', 'H'],
  scale: 1000,
  candidates: [
    { id: 'c001', energy_hartree: -76.0, xyz: water },
    { id: 'c002', energy_hartree: -75.999999, xyz: water },
    { id: 'c003', energy_hartree: -75.99, xyz: [0, 0, 0, 960, 0, 0, -900, 400, 0] },
  ],
  rules,
  free_energy: false,
  temperature: 298.15,
});
const final = { name: 'final', dedup: true, energy_window: 3.0, rmsd: 0.2, energy_threshold: null, population: null, max_structures: null };

const version_answer = await sayuki.call('version', {});
expect(`version ${version}`, version_answer.ok === version, version_answer);
const kept = await sayuki.call('select', request(final));
expect('select keeps one of two duplicates', kept.ok && kept.ok.kept.length === 1 && kept.ok.dropped.c002 === 'duplicate of c001', kept);
const wider = await sayuki.call('select', request({ ...final, energy_window: 8.0 }));
expect('a wider window keeps the bent water', wider.ok && wider.ok.kept.length === 2 && wider.ok.toml === '{ preset = "final", energy_window = 8.0 }', wider);
const bad = await sayuki.call('select', { symbols: [] });
expect('a bad request is an error answer', typeof bad.error === 'string' && bad.error.startsWith('bad request'), bad);
const after = await sayuki.call('version', {});
expect('the module still answers after an error', after.ok === version, after);
const stale = sayukiWasm(readFileSync(wasmPath).toString('base64'), '0.0.0');
const refused = await stale.call('select', request(final));
expect('a page of another version refuses the module', typeof refused.error === 'string' && refused.error.includes('0.0.0'), refused);
const none = sayukiWasm('', version);
expect('a build without a module says so', !none.available && (await none.call('version', {})).error.includes('no wasm module'), null);

if (failures) {
  console.log(`${failures} check(s) failed`);
  process.exit(1);
}
console.log('The wasm module works through the page loader.');
