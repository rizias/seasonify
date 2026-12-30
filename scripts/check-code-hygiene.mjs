import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  checkChangelog,
  checkLocaleFilesAndKeyUsage,
  checkReadmes,
  checkUiLocalesAndStubs,
  findCssComments,
  findHtmlComments,
  findPs1Comments,
} from './parity/hygiene_checks.mjs';
import { lexRustCodeAndStrings, stripRustCfgTestItems } from './parity/rust_lexer.mjs';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, '..');
const reportOnly = process.argv.includes('--report-only');
const MAX_LINES = 500;
const MAX_INLINE_TAG_LINES = 20;

function toPosix(relPath) {
  return relPath.replace(/\\/g, '/');
}

function listFiles(dir, exts) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      out.push(...listFiles(full, exts));
    } else if (exts.some((ext) => ent.name.endsWith(ext))) {
      out.push(full);
    }
  }
  return out;
}

function loadLockedFiles() {
  const lockPath = path.join(repoRoot, 'spec', 'locked-tests.sha256');
  const set = new Set();
  if (!fs.existsSync(lockPath)) return set;
  for (const line of fs.readFileSync(lockPath, 'utf8').split(/\r?\n/)) {
    const parts = line.trim().split(/\s+/);
    if (parts.length >= 2) set.add(toPosix(parts[1]));
  }
  return set;
}

function findRustComments(src) {
  const hits = [];
  const len = src.length;
  let i = 0;
  let line = 1;
  while (i < len) {
    const ch = src[i];
    const next = i + 1 < len ? src[i + 1] : '';
    if (ch === '\n') {
      line += 1;
      i += 1;
      continue;
    }
    if (ch === 'r' || (ch === 'b' && next === 'r')) {
      let j = ch === 'b' ? i + 2 : i + 1;
      let hashes = 0;
      while (j < len && src[j] === '#') {
        hashes += 1;
        j += 1;
      }
      if (j < len && src[j] === '"') {
        const close = '"' + '#'.repeat(hashes);
        const end = src.indexOf(close, j + 1);
        const slice = src.slice(i, end === -1 ? len : end + close.length);
        line += (slice.match(/\n/g) || []).length;
        i = end === -1 ? len : end + close.length;
        continue;
      }
    }
    if (ch === '"' || (ch === 'b' && next === '"')) {
      i += ch === 'b' ? 2 : 1;
      while (i < len) {
        if (src[i] === '\n') line += 1;
        if (src[i] === '\\' && i + 1 < len) {
          if (src[i + 1] === '\n') line += 1;
          i += 2;
        } else if (src[i] === '"') {
          i += 1;
          break;
        } else {
          i += 1;
        }
      }
      continue;
    }
    if (ch === "'") {
      if (src[i + 1] === '\\') {
        let j = i + 2;
        while (j < len && src[j] !== "'" && src[j] !== '\n') j += 1;
        i = j < len && src[j] === "'" ? j + 1 : i + 1;
        continue;
      }
      if (i + 2 < len && src[i + 2] === "'") {
        i += 3;
        continue;
      }
      i += 1;
      continue;
    }
    if (ch === '/' && next === '/') {
      const start = i;
      while (i < len && src[i] !== '\n') i += 1;
      const text = src.slice(start, i);
      if (!/^\/\/\s*SAFETY:/.test(text)) {
        hits.push(line);
      }
      continue;
    }
    if (ch === '/' && next === '*') {
      hits.push(line);
      let depth = 1;
      i += 2;
      while (i < len && depth > 0) {
        if (src[i] === '\n') line += 1;
        if (src[i] === '/' && src[i + 1] === '*') {
          depth += 1;
          i += 2;
        } else if (src[i] === '*' && src[i + 1] === '/') {
          depth -= 1;
          i += 2;
        } else {
          i += 1;
        }
      }
      continue;
    }
    i += 1;
  }
  return hits;
}

function canStartRegex(prevToken) {
  if (!prevToken) return true;
  if ('=([,;:!&|?{}+-*%^~<>'.includes(prevToken)) return true;
  return /^(?:return|case|throw|typeof|void|delete|in|of|new|yield|await)$/.test(prevToken);
}

function findJsComments(src) {
  const hits = [];
  const len = src.length;
  let i = 0;
  let line = 1;
  let prevToken = '';
  while (i < len) {
    const ch = src[i];
    const next = i + 1 < len ? src[i + 1] : '';
    if (ch === '\n') {
      line += 1;
      i += 1;
      continue;
    }
    if (/\s/.test(ch)) {
      i += 1;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      const quote = ch;
      i += 1;
      while (i < len) {
        if (src[i] === '\n') line += 1;
        if (src[i] === '\\' && i + 1 < len) {
          if (src[i + 1] === '\n') line += 1;
          i += 2;
        } else if (src[i] === quote) {
          i += 1;
          break;
        } else {
          i += 1;
        }
      }
      prevToken = 'str';
      continue;
    }
    if (ch === '/' && next === '/') {
      hits.push(line);
      while (i < len && src[i] !== '\n') i += 1;
      continue;
    }
    if (ch === '/' && next === '*') {
      hits.push(line);
      i += 2;
      while (i < len && !(src[i] === '*' && src[i + 1] === '/')) {
        if (src[i] === '\n') line += 1;
        i += 1;
      }
      i += 2;
      continue;
    }
    if (ch === '/' && canStartRegex(prevToken)) {
      i += 1;
      let inClass = false;
      while (i < len && src[i] !== '\n') {
        if (src[i] === '\\' && i + 1 < len) {
          i += 2;
        } else if (src[i] === '[') {
          inClass = true;
          i += 1;
        } else if (src[i] === ']') {
          inClass = false;
          i += 1;
        } else if (src[i] === '/' && !inClass) {
          i += 1;
          while (i < len && /[a-z]/i.test(src[i])) i += 1;
          break;
        } else {
          i += 1;
        }
      }
      prevToken = 're';
      continue;
    }
    if (/[A-Za-z0-9_$]/.test(ch)) {
      const start = i;
      while (i < len && /[A-Za-z0-9_$]/.test(src[i])) i += 1;
      prevToken = src.slice(start, i);
      continue;
    }
    prevToken = ch;
    i += 1;
  }
  return hits;
}

function checkHtmlInlineBlobs(rel, src, issues) {
  for (const tag of ['script', 'style']) {
    const re = new RegExp(`<${tag}\\b[^>]*>([\\s\\S]*?)</${tag}>`, 'gi');
    let m;
    while ((m = re.exec(src)) !== null) {
      const count = m[1].split(/\r?\n/).filter((l) => l.trim().length > 0).length;
      if (count > MAX_INLINE_TAG_LINES) {
        issues.push(`[INLINE_${tag.toUpperCase()}] ${rel} has ${count} inline <${tag}> lines (max ${MAX_INLINE_TAG_LINES})`);
      }
    }
  }
}

function checkProdRustAllows(rel, prodSrc, issues) {
  const { codeOnly } = lexRustCodeAndStrings(prodSrc);
  const re = /#!?\[allow\(([^)]+)\)\]/g;
  let m;
  while ((m = re.exec(codeOnly)) !== null) {
    if (m[1].trim() === 'unsafe_code') continue;
    issues.push(`[LINT_ALLOW_BYPASS] ${rel} contains non-unsafe_code suppression: ${m[0]}`);
  }
}

function reportCommentHits(rel, hits, issues) {
  if (hits.length > 0) {
    issues.push(`[NOISE_COMMENT] ${rel}: ${hits.length} comment(s) (first lines: ${hits.slice(0, 5).join(', ')})`);
  }
}

const locked = loadLockedFiles();
const sizeIssues = [];
const commentIssues = [];
const htmlIssues = [];
const allowIssues = [];
const docsIssues = [];
const i18nIssues = [];

for (const abs of listFiles(path.join(repoRoot, 'crates'), ['.rs'])) {
  const rel = toPosix(path.relative(repoRoot, abs));
  if (locked.has(rel)) continue;
  const raw = fs.readFileSync(abs, 'utf8');
  const lines = raw.split(/\r?\n/).length;
  if (lines > MAX_LINES) {
    sizeIssues.push(`[FILE_TOO_LARGE] ${rel}: ${lines} lines (max ${MAX_LINES})`);
  }
  reportCommentHits(rel, findRustComments(raw), commentIssues);
  const isTestPath =
    rel.includes('/tests/') ||
    rel.endsWith('/tests.rs') ||
    rel.endsWith('_tests.rs') ||
    rel.startsWith('crates/seasonify-core/src/regression/');
  if (!isTestPath) {
    checkProdRustAllows(rel, stripRustCfgTestItems(raw), allowIssues);
  }
}

const uiFiles = listFiles(path.join(repoRoot, 'assets', 'ui'), ['.html', '.css', '.js']);
const uiJsFiles = [];
for (const abs of uiFiles) {
  const rel = toPosix(path.relative(repoRoot, abs));
  const raw = fs.readFileSync(abs, 'utf8');
  const lines = raw.split(/\r?\n/).length;
  if (lines > MAX_LINES) {
    sizeIssues.push(`[FILE_TOO_LARGE] ${rel}: ${lines} lines (max ${MAX_LINES})`);
  }
  if (rel.endsWith('.js')) {
    uiJsFiles.push(abs);
    reportCommentHits(rel, findJsComments(raw), commentIssues);
  } else if (rel.endsWith('.css')) {
    reportCommentHits(rel, findCssComments(raw), commentIssues);
  } else if (rel.endsWith('.html')) {
    reportCommentHits(rel, findHtmlComments(raw), commentIssues);
    checkHtmlInlineBlobs(rel, raw, htmlIssues);
  }
}

for (const abs of listFiles(path.join(repoRoot, 'scripts'), ['.mjs', '.ps1'])) {
  const rel = toPosix(path.relative(repoRoot, abs));
  const raw = fs.readFileSync(abs, 'utf8');
  const lines = raw.split(/\r?\n/).length;
  if (lines > MAX_LINES) {
    sizeIssues.push(`[FILE_TOO_LARGE] ${rel}: ${lines} lines (max ${MAX_LINES})`);
  }
  if (rel.endsWith('.mjs')) {
    reportCommentHits(rel, findJsComments(raw), commentIssues);
  } else if (rel.endsWith('.ps1')) {
    reportCommentHits(rel, findPs1Comments(raw), commentIssues);
  }
}

checkUiLocalesAndStubs(repoRoot, uiFiles, i18nIssues);
checkLocaleFilesAndKeyUsage(repoRoot, uiJsFiles, i18nIssues);
checkChangelog(repoRoot, docsIssues);
checkReadmes(repoRoot, docsIssues);

const all = [
  ...sizeIssues,
  ...commentIssues,
  ...htmlIssues,
  ...allowIssues,
  ...i18nIssues,
  ...docsIssues,
];
if (all.length === 0) {
  console.log(
    `CODE_HYGIENE_PASS: 0 files > ${MAX_LINES} lines, 0 noise comments, 0 oversized inline HTML blocks, 0 lint bypasses, locales/UI/CHANGELOG/README valid.`,
  );
  process.exit(0);
}

console.error(
  `CODE_HYGIENE_${reportOnly ? 'REPORT' : 'FAIL'}: ${all.length} issue(s) (${sizeIssues.length} size, ${commentIssues.length} comments, ${htmlIssues.length} html, ${allowIssues.length} allow, ${i18nIssues.length} i18n, ${docsIssues.length} docs)`,
);
for (const item of all.slice(0, 60)) {
  console.error(`  - ${item}`);
}
if (all.length > 60) console.error(`  ... and ${all.length - 60} more`);
process.exit(reportOnly ? 0 : 1);
