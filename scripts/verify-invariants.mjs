import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  checkEntityPod,
  checkGoldenAndLockedTests,
  checkHygieneAndDocs,
} from './parity/locks.mjs';
import {
  lexRustCodeAndStrings,
  listFiles,
  stripRustCfgTestItems,
  toPosix,
} from './parity/rust_lexer.mjs';
import { checkReleaseAndOfflineGuards } from './parity/release_guards.mjs';
import { checkSpeciesAndPackGuards } from './parity/species_guards.mjs';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, '..');
const args = new Set(process.argv.slice(2));
const noRatchet = args.has('--no-ratchet');
const dumpRatchet = args.has('--dump-ratchet');

const hardErrors = [];
const ratchetableViolations = new Map();

function failHard(code, msg) {
  hardErrors.push(`[${code}] ${msg}`);
}

function recordRatchetable(code, keySuffix, msg) {
  const key = `${code}:${keySuffix}`;
  if (!ratchetableViolations.has(key)) {
    ratchetableViolations.set(key, { code, msg });
  }
}

function reconcileRatchet() {
  const ratchetPath = path.join(repoRoot, 'spec', 'legacy-ratchet.json');
  if (noRatchet) {
    for (const [key, { code, msg }] of [...ratchetableViolations.entries()].sort((a, b) =>
      a[0].localeCompare(b[0]),
    )) {
      failHard(code, `${msg} [key: ${key}]`);
    }
    return;
  }

  const ratchetSet = new Set();
  const ratchetExistsOnDisk = fs.existsSync(ratchetPath);
  let headRatchetText = null;
  let ratchetEverCommitted = false;
  try {
    headRatchetText = execFileSync('git', ['show', 'HEAD:spec/legacy-ratchet.json'], {
      cwd: repoRoot,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    });
    ratchetEverCommitted = true;
  } catch {
    try {
      const logOut = execFileSync('git', ['log', '-n', '1', '--oneline', '--', 'spec/legacy-ratchet.json'], {
        cwd: repoRoot,
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
      }).trim();
      if (logOut.length > 0) ratchetEverCommitted = true;
    } catch {
      ratchetEverCommitted = false;
    }
  }

  if (ratchetExistsOnDisk) {
    if (headRatchetText === null && ratchetEverCommitted) {
      failHard('RATCHET_EMPTY', 'spec/legacy-ratchet.json was already emptied and deleted in HEAD; recreating it is forbidden');
    }
    const parsed = JSON.parse(fs.readFileSync(ratchetPath, 'utf8'));
    if (!parsed || !Array.isArray(parsed.entries)) {
      failHard('RATCHET_STALE', 'spec/legacy-ratchet.json must have `{ "entries": [...] }`');
    } else {
      if (parsed.entries.length === 0) {
        failHard('RATCHET_EMPTY', 'spec/legacy-ratchet.json has 0 entries; delete spec/legacy-ratchet.json once all legacy debt is retired');
      }
      for (const entry of parsed.entries) {
        if (ratchetSet.has(entry)) {
          failHard('RATCHET_STALE', `Duplicate entry '${entry}' in spec/legacy-ratchet.json`);
        }
        ratchetSet.add(entry);
      }
    }
    if (headRatchetText !== null) {
      const headParsed = JSON.parse(headRatchetText);
      const headSet = new Set(Array.isArray(headParsed.entries) ? headParsed.entries : []);
      for (const entry of ratchetSet) {
        if (!headSet.has(entry)) {
          failHard('RATCHET_GROW', `New legacy entry '${entry}' added to spec/legacy-ratchet.json (ratchet may only shrink compared to HEAD)`);
        }
      }
    }
  }

  for (const [key, { code, msg }] of [...ratchetableViolations.entries()].sort((a, b) =>
    a[0].localeCompare(b[0]),
  )) {
    if (!ratchetSet.has(key)) {
      failHard(code, `${msg} (not in spec/legacy-ratchet.json: '${key}')`);
    }
  }
  for (const entry of [...ratchetSet].sort()) {
    if (!ratchetableViolations.has(entry)) {
      failHard('RATCHET_STALE', `Legacy entry '${entry}' is no longer present in code — remove it from spec/legacy-ratchet.json`);
    }
  }
}

const rustFiles = listFiles(path.join(repoRoot, 'crates'), '.rs');
const prodRustFiles = rustFiles.filter((f) => {
  const rel = toPosix(path.relative(repoRoot, f));
  if (rel.includes('/tests/') || rel.endsWith('/tests.rs') || rel.endsWith('_tests.rs')) return false;
  if (rel.startsWith('crates/seasonify-core/src/regression/')) return false;
  return true;
});
const parsedProdRust = prodRustFiles.map((absPath) => {
  const rel = toPosix(path.relative(repoRoot, absPath));
  const raw = fs.readFileSync(absPath, 'utf8');
  const prodRaw = stripRustCfgTestItems(raw);
  const { codeOnly, strings } = lexRustCodeAndStrings(prodRaw);
  return { absPath, rel, raw, prodRaw, codeOnly, strings };
});

checkHygieneAndDocs(repoRoot, rustFiles, parsedProdRust, failHard);
checkEntityPod(parsedProdRust, failHard);
checkGoldenAndLockedTests(repoRoot, failHard);
checkReleaseAndOfflineGuards(repoRoot, parsedProdRust, failHard);
checkSpeciesAndPackGuards(repoRoot, parsedProdRust, recordRatchetable);

if (dumpRatchet) {
  console.log(JSON.stringify({ entries: [...ratchetableViolations.keys()].sort() }, null, 2));
  process.exit(0);
}

reconcileRatchet();

if (hardErrors.length > 0) {
  console.error(`INVARIANTS_FAIL: ${hardErrors.length} architectural violation(s) detected:`);
  for (const e of hardErrors) console.error(`  - ${e}`);
  process.exit(1);
}

console.log(
  `INVARIANTS_PASS: ${parsedProdRust.length} prod Rust files verified (0 violations, ${ratchetableViolations.size} ratcheted legacy item(s) tracked).`,
);
