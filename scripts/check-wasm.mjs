// Checks the two wasm modules the pages embed through the pages' own loader
// (crates/sayuki-web/src/wasm_loader.js), in Node, as a browser would run them:
// each loads with no imports and reports this workspace's version; report.html's
// selects as the job model does, answers a bad request with an error, and knows
// none of the workbench's calls; workbench.html's also reads a file, turns a
// bond, assembles a cluster, and removes duplicates. CI runs it after
// scripts/build-wasm.sh. Usage: node scripts/check-wasm.mjs [directory]
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import vm from 'node:vm';

const root = new URL('..', import.meta.url);
const dir = process.argv[2] ? pathToFileURL(`${resolve(process.argv[2])}/`) : new URL('target/wasm32-unknown-unknown/wasm/', root);
const version = /\[workspace\.package\]\s*version = "([^"]+)"/.exec(readFileSync(new URL('Cargo.toml', root), 'utf8'))[1];
vm.runInThisContext(readFileSync(new URL('crates/sayuki-web/src/wasm_loader.js', root), 'utf8'));
const module = (name) => readFileSync(new URL(`sayuki_${name}.wasm`, dir)).toString('base64');

let failures = 0;
function expect(what, condition, detail) {
  console.log(`${condition ? 'ok  ' : 'FAIL'}  ${what}`);
  if (!condition) {
    failures += 1;
    console.log(`      ${JSON.stringify(detail)}`);
  }
}

const water = [0, 0, 0, 960, 0, 0, -240, 930, 0];
const request = (keep) => ({
  symbols: ['O', 'H', 'H'],
  scale: 1000,
  candidates: [
    { id: 'c001', energy_hartree: -76.0, xyz: water },
    { id: 'c002', energy_hartree: -75.999999, xyz: water },
    { id: 'c003', energy_hartree: -75.99, xyz: [0, 0, 0, 960, 0, 0, -900, 400, 0] },
  ],
  keep,
  free_energy: false,
  temperature: 298.15,
});
const final = { preset: 'final' };
const waterXyz = '3\nwater\nO 0.000 0.000 0.000\nH 0.960 0.000 0.000\nH -0.240 0.930 0.000\n';
const butane = '14\nbutane\nC 0.000000 0.000000 0.000000\nC 1.530000 0.000000 0.000000\nC 2.040724 1.442241 0.000000\nC 3.570724 1.442241 0.000000\nH -0.363849 0.513740 -0.889823\nH -0.363849 -1.027479 0.000000\nH -0.363849 0.513740 0.889823\nH 1.892817 -0.514469 0.889823\nH 1.892817 -0.514469 -0.889823\nH 1.677908 1.956711 0.889823\nH 1.677908 1.956711 -0.889823\nH 3.934574 0.928502 -0.889823\nH 3.934574 2.469721 0.000000\nH 3.934574 0.928502 0.889823\n';

for (const name of ['report', 'workbench']) {
  console.log(`${name} module`);
  const sayuki = sayukiWasm(module(name), version);
  const versionAnswer = await sayuki.call('version', {});
  expect(`version ${version}`, versionAnswer.ok === version, versionAnswer);
  const kept = await sayuki.call('select', request(final));
  expect('select keeps one of two duplicates', kept.ok && kept.ok.kept.length === 1 && kept.ok.dropped.c002 === 'duplicate of c001', kept);
  const wider = await sayuki.call('select', request({ ...final, energy_window: 8.0 }));
  expect('a wider window keeps the bent water', wider.ok && wider.ok.kept.length === 2 && wider.ok.toml === '{ preset = "final", energy_window = 8.0 }', wider);
  const bad = await sayuki.call('select', { symbols: [] });
  expect('a bad request is an error answer', typeof bad.error === 'string' && bad.error.startsWith('bad request'), bad);
  const after = await sayuki.call('version', {});
  expect('the module still answers after an error', after.ok === version, after);

  const read = await sayuki.call('read', { name: 'water.xyz', text: waterXyz });
  if (name === 'report') {
    expect('the report module knows no workbench call', read.error === 'unknown call read', read);
    continue;
  }
  expect('read opens an XYZ file', read.ok && read.ok.frames.length === 1 && read.ok.frames[0].bonds.join() === '0,1,0,2', read);
  const rotors = await sayuki.call('rotors', { name: 'butane.xyz', text: butane, frame: 0 });
  const central = rotors.ok && rotors.ok.find((rotor) => rotor.atoms.join() === '1,2');
  expect('rotors suggest the central bond of butane', central && central.suggested && central.label === 'C2-C3', rotors);
  const seeds = await sayuki.call('torsions', {
    name: 'butane.xyz', text: butane, frame: 0, bonds: [[1, 2]],
    count: 3, seed: 1, angle_step: 120, collision_min_distance: 0.75, dedup_threshold: null,
  });
  expect('torsions make three seeds', seeds.ok && seeds.ok.frames.length === 3, seeds.error);
  const cluster = await sayuki.call('assemble', {
    fragments: [{ name: 'water.xyz', text: waterXyz, frame: 0, copies: 3 }],
    count: 2, seed: 7, box_size: 6, min_distance: 1.6, min_radius: null, max_radius: null, dedup_threshold: null,
  });
  expect('assemble makes two water trimers', cluster.ok && cluster.ok.frames.length === 2 && cluster.ok.frames[0].symbols.length === 9, cluster.error);
  const twice = `${waterXyz.replace('water', 'E=-76.0')}${waterXyz.replace('water', 'E=-75.9999999')}`;
  const dedup = await sayuki.call('dedup', { name: 'isomers.xyz', text: twice, mode: 'cregen', energy_threshold: null, energy_window: null, rmsd: null, energy_unit: null });
  expect('dedup keeps one of two duplicates', dedup.ok && dedup.ok.clusters.length === 1 && dedup.ok.clusters[0].members.join() === '0,1', dedup);
}

const stale = sayukiWasm(module('report'), '0.0.0');
const refused = await stale.call('select', request(final));
expect('a page of another version refuses the module', typeof refused.error === 'string' && refused.error.includes('0.0.0'), refused);
const none = sayukiWasm('', version);
expect('a build without a module says so', !none.available && (await none.call('version', {})).error.includes('no wasm module'), null);

if (failures) {
  console.log(`${failures} check(s) failed`);
  process.exit(1);
}
console.log('Both wasm modules work through the page loader.');
