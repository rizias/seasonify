import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { extractBracedBody, listFiles, toPosix } from './rust_lexer.mjs';

export function checkHygieneAndDocs(repoRoot, rustFiles, parsedProdRust, failHard) {
  const allRustRaw = rustFiles.map((f) => fs.readFileSync(f, 'utf8')).join('\n');
  for (const forbiddenType of [
    'PreyClaimTable',
    'SocketOccupancyTable',
    'SocketLease',
    'LeasePhase',
    'WorldEcsRuntime',
    'PackValidator',
  ]) {
    if (new RegExp(`\\b${forbiddenType}\\b`).test(allRustRaw)) {
      failHard('LEGACY_DEBT', `Deleted legacy/lock symbol \`${forbiddenType}\` reappeared in crates/`);
    }
  }

  const allCoreWorldCode = parsedProdRust
    .filter((f) => f.rel.startsWith('crates/seasonify-core/src/world/'))
    .map((f) => f.codeOnly)
    .join('\n');
  if (!/\bpub\s+struct\s+FlatSpatialGrid\b/.test(allCoreWorldCode)) {
    failHard('SPATIAL_FAKE', 'Missing `pub struct FlatSpatialGrid` (64 DIP O(1) spatial hash) in world/');
  }

  const engineRuntimeCode = parsedProdRust
    .filter(
      (f) =>
        f.rel === 'crates/seasonify-engine/src/runtime.rs' ||
        f.rel.startsWith('crates/seasonify-engine/src/runtime/'),
    )
    .map((f) => f.codeOnly)
    .join('\n');
  if (engineRuntimeCode && !/\b(PackHotReloader|reload_packs_if_changed)\b/.test(engineRuntimeCode)) {
    failHard(
      'PACK_BARRIER_2',
      'seasonify-engine/src/runtime is missing Atomic Hot-Reload watcher (`PackHotReloader` / `reload_packs_if_changed`)',
    );
  }

  const bannedLintTokens = [
    'clippy::cognitive_complexity',
    'clippy::too_many_lines',
    'clippy::too_many_arguments',
    'clippy::complexity',
    'clippy::all',
    'clippy::pedantic',
    'clippy::unwrap_used',
    'clippy::expect_used',
  ];
  for (const f of parsedProdRust) {
    for (const banned of bannedLintTokens) {
      if (f.prodRaw.includes(banned)) {
        failHard('LINT_CHEAT', `${f.rel} suppresses '${banned}' in production code instead of refactoring`);
      }
    }
    if (
      /^\s*#!\[allow\(unsafe_code\)\]/m.test(f.prodRaw) ||
      /#\[allow\(unsafe_code\)\]\s*(pub(\([^)]*\))?\s+)?mod\s+/m.test(f.prodRaw)
    ) {
      failHard(
        'UNSAFE_BLANKET',
        `${f.rel} uses file/module-wide allow(unsafe_code); scope #[allow(unsafe_code)] to individual FFI items with // SAFETY:`,
      );
    }
  }

  const contribPath = path.join(repoRoot, 'CONTRIBUTING.md');
  if (!fs.existsSync(contribPath)) {
    failHard('CONTRIBUTING_MD_MISSING', 'Missing root CONTRIBUTING.md rule-enforcer document');
  } else {
    const contribSrc = fs.readFileSync(contribPath, 'utf8');
    for (const token of [
      'scripts/check.ps1',
      'scripts/verify-invariants.mjs',
      'scripts/check-code-hygiene.mjs',
      'clippy.toml',
      'spec/golden/manifest.sha256',
      'spec/locked-tests.sha256',
    ]) {
      if (!contribSrc.includes(token)) {
        failHard('CONTRIBUTING_MD_DRIFT', `CONTRIBUTING.md is missing required reference '${token}'`);
      }
    }
  }

  for (const mdRel of ['README.md', 'docs/REGIONAL_PACKS.md', 'docs/WORLD_ARCHITECTURE_V1.md']) {
    const mdPath = path.join(repoRoot, mdRel);
    if (!fs.existsSync(mdPath)) {
      failHard('DOC_MISSING', `Missing required documentation file '${mdRel}'`);
      continue;
    }
    const mdSrc = fs.readFileSync(mdPath, 'utf8');
    for (const stale of ['Возможности v0.1', 'SocketLease', 'LeasePhase::Reserved', 'WorldEcsRuntime']) {
      if (mdSrc.includes(stale)) {
        failHard('DOC_STALE', `${mdRel} still contains obsolete pre-v2.0 architecture reference '${stale}'`);
      }
    }
  }
}

export function checkEntityPod(parsedProdRust, failHard) {
  const heapTokens = [
    { re: /\bString\b/, label: 'String' },
    { re: /\bVec\s*</, label: 'Vec<...>' },
    { re: /\bBox\s*</, label: 'Box<...>' },
    { re: /\bHashMap\b/, label: 'HashMap' },
    { re: /\bBTreeMap\b/, label: 'BTreeMap' },
    { re: /\bArc\s*</, label: 'Arc<...>' },
    { re: /\bRc\s*</, label: 'Rc<...>' },
  ];
  const entityFiles = parsedProdRust.filter((f) =>
    f.rel.startsWith('crates/seasonify-core/src/world/entity/'),
  );
  for (const ef of entityFiles) {
    const itemRe = /\b(?:pub(?:\([^)]*\))?\s+)?(struct|enum)\s+([A-Za-z0-9_]+)(?:<[^>]*>)?\s*\{/g;
    let m;
    while ((m = itemRe.exec(ef.codeOnly)) !== null) {
      const typeName = m[2];
      const body = extractBracedBody(
        ef.codeOnly.slice(m.index),
        new RegExp(`^\\b(?:pub(?:\\([^)]*\\))?\\s+)?(?:struct|enum)\\s+${typeName}(?:<[^>]*>)?\\s*\\{`),
      );
      if (body === null) continue;
      const isCommandBuffer = /^(?:World)?Command(?:Buffer|Queue)$/.test(typeName);
      for (const heapTok of heapTokens) {
        if (isCommandBuffer && heapTok.label === 'Vec<...>') continue;
        if (heapTok.re.test(body)) {
          failHard(
            'ENTITY_POD',
            `${ef.rel}: \`${typeName}\` contains heap-allocated \`${heapTok.label}\` (EntityInstance & components must be fixed-size POD)`,
          );
        }
      }
    }
  }
}

export function checkGoldenAndLockedTests(repoRoot, failHard) {
  const goldenDir = path.join(repoRoot, 'spec', 'golden');
  const goldenManifestPath = path.join(goldenDir, 'manifest.sha256');
  if (!fs.existsSync(goldenManifestPath)) {
    failHard('GOLDEN_DRIFT', 'Missing `spec/golden/manifest.sha256`');
  } else {
    const lines = fs
      .readFileSync(goldenManifestPath, 'utf8')
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    if (lines.length < 408) {
      failHard('GOLDEN_DRIFT', `Expected >= 408 entries in spec/golden/manifest.sha256, found ${lines.length}`);
    }
    const manifestMap = new Map();
    for (const line of lines) {
      const m = /^([0-9a-fA-F]{64})\s+(.+)$/.exec(line);
      if (!m) {
        failHard('GOLDEN_DRIFT', `Malformed line in spec/golden/manifest.sha256: '${line}'`);
        continue;
      }
      const expectedHash = m[1].toLowerCase();
      const rel = toPosix(m[2].trim());
      manifestMap.set(rel, expectedHash);
      const fullPath = path.join(goldenDir, rel);
      if (!fs.existsSync(fullPath)) {
        failHard('GOLDEN_DRIFT', `Missing golden file 'spec/golden/${rel}'`);
      } else {
        const actualHash = crypto.createHash('sha256').update(fs.readFileSync(fullPath)).digest('hex');
        if (actualHash !== expectedHash) {
          failHard('GOLDEN_DRIFT', `SHA-256 mismatch for 'spec/golden/${rel}' (expected ${expectedHash}, got ${actualHash})`);
        }
      }
    }
    const diskGoldenFiles = listFiles(goldenDir).filter(
      (f) => path.resolve(f) !== path.resolve(goldenManifestPath),
    );
    for (const df of diskGoldenFiles) {
      const rel = toPosix(path.relative(goldenDir, df));
      if (!manifestMap.has(rel)) {
        failHard('GOLDEN_DRIFT', `Unlisted file in spec/golden/: '${rel}' is not in manifest.sha256`);
      }
    }
  }

  const lockedManifestPath = path.join(repoRoot, 'spec', 'locked-tests.sha256');
  const regressionDir = path.join(repoRoot, 'crates', 'seasonify-core', 'src', 'regression');
  if (!fs.existsSync(lockedManifestPath)) {
    failHard('LOCKED_TEST_DRIFT', 'Missing `spec/locked-tests.sha256`');
  } else {
    const lines = fs
      .readFileSync(lockedManifestPath, 'utf8')
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    const lockedMap = new Map();
    for (const line of lines) {
      const m = /^([0-9a-fA-F]{64})\s+(.+)$/.exec(line);
      if (!m) {
        failHard('LOCKED_TEST_DRIFT', `Malformed line in spec/locked-tests.sha256: '${line}'`);
        continue;
      }
      const expectedHash = m[1].toLowerCase();
      const rel = toPosix(m[2].trim());
      lockedMap.set(rel, expectedHash);
      const fullPath = path.join(repoRoot, rel);
      if (!fs.existsSync(fullPath)) {
        failHard('LOCKED_TEST_DRIFT', `Locked regression file deleted: '${rel}'`);
      } else {
        const lfText = fs.readFileSync(fullPath, 'utf8').replace(/\r\n/g, '\n');
        const actualHash = crypto.createHash('sha256').update(Buffer.from(lfText, 'utf8')).digest('hex');
        if (actualHash !== expectedHash) {
          failHard('LOCKED_TEST_DRIFT', `Locked test modified: '${rel}' (expected ${expectedHash}, got ${actualHash})`);
        }
      }
    }
    for (const rf of listFiles(regressionDir)) {
      const rel = toPosix(path.relative(repoRoot, rf));
      if (rel.startsWith('crates/seasonify-core/src/regression/probe/')) continue;
      if (!lockedMap.has(rel)) {
        failHard('LOCKED_TEST_DRIFT', `Unlocked file in regression/ outside probe/: '${rel}'`);
      }
    }
  }

  const catalogPath = path.join(repoRoot, 'spec', '05-regression-catalog.md');
  if (!fs.existsSync(catalogPath)) {
    failHard('REGRESSION_COVERAGE', 'Missing `spec/05-regression-catalog.md`');
  } else {
    const catSrc = fs.readFileSync(catalogPath, 'utf8');
    const rIds = [];
    const rowRe = /^\|\s*R-(\d{2,3})\s*\|/gm;
    let rm;
    while ((rm = rowRe.exec(catSrc)) !== null) rIds.push(rm[1]);
    if (rIds.length < 100) {
      failHard('REGRESSION_COVERAGE', `Expected >= 100 R-xx rows in spec/05-regression-catalog.md, found ${rIds.length}`);
    }
    const regRustSrc = listFiles(regressionDir, '.rs')
      .filter((f) => !toPosix(path.relative(repoRoot, f)).includes('/probe/'))
      .map((f) => fs.readFileSync(f, 'utf8'))
      .join('\n');
    if (/#\[\s*ignore\b/.test(regRustSrc)) {
      failHard('REGRESSION_COVERAGE', 'Found `#[ignore]` inside `crates/seasonify-core/src/regression/`');
    }
    for (const num of rIds) {
      const fnRe = new RegExp(`\\bfn\\s+r_${num}_[a-z0-9_]+\\s*\\(`);
      if (!fnRe.test(regRustSrc)) {
        failHard('REGRESSION_COVERAGE', `Catalog item R-${num} is missing test function \`fn r_${num}_...()\``);
      }
    }
  }
}
