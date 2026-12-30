import { readFileSync, writeFileSync } from 'node:fs';

const VALID_BUMPS = new Set(['keep', 'patch', 'minor', 'major']);
const bump = process.argv[2];

function fail(msg) {
  console.error(`release-bump: ${msg}`);
  process.exit(1);
}

if (!bump || !VALID_BUMPS.has(bump)) {
  fail(`invalid bump '${bump ?? ''}' (expected: keep | patch | minor | major)`);
}

const cargoPath = 'Cargo.toml';
const rcPath = 'assets/Seasonify.rc';
const cargoRaw = readFileSync(cargoPath, 'utf8');
const match = cargoRaw.match(/(\[workspace\.package\][\s\S]*?\r?\nversion\s*=\s*")(\d+)\.(\d+)\.(\d+)(")/);
if (!match) {
  fail('could not find [workspace.package] version in Cargo.toml');
}

let major = Number(match[2]);
let minor = Number(match[3]);
let patch = Number(match[4]);

if (bump === 'patch') patch += 1;
else if (bump === 'minor') {
  minor += 1;
  patch = 0;
} else if (bump === 'major') {
  major += 1;
  minor = 0;
  patch = 0;
}

const nextVersion = `${major}.${minor}.${patch}`;
const nextCargo = cargoRaw.replace(match[0], `${match[1]}${nextVersion}${match[5]}`);
writeFileSync(cargoPath, nextCargo, 'utf8');

const rcRaw = readFileSync(rcPath, 'utf8');
const rcComma = `${major},${minor},${patch},0`;
const nextRc = rcRaw
  .replace(/^FILEVERSION\s+\d+,\d+,\d+,\d+/m, `FILEVERSION ${rcComma}`)
  .replace(/^PRODUCTVERSION\s+\d+,\d+,\d+,\d+/m, `PRODUCTVERSION ${rcComma}`)
  .replace(/VALUE "FileVersion",\s*"[^"]*"/, `VALUE "FileVersion", "${nextVersion}.0"`)
  .replace(/VALUE "ProductVersion",\s*"[^"]*"/, `VALUE "ProductVersion", "${nextVersion}"`);

if (
  !nextRc.includes(`FILEVERSION ${rcComma}`) ||
  !nextRc.includes(`VALUE "ProductVersion", "${nextVersion}"`)
) {
  fail(`failed to update version fields in ${rcPath}`);
}

writeFileSync(rcPath, nextRc, 'utf8');
process.stdout.write(`${nextVersion}\n`);
