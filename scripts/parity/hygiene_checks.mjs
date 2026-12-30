import fs from 'node:fs';
import path from 'node:path';
import { listFiles, stripRustCfgTestItems, toPosix } from './rust_lexer.mjs';

const MAX_README_LINES = 300;
const MAX_CHANGELOG_INITIAL_LINES = 20;
const MAX_CHANGELOG_BULLET_CHARS = 100;
const LOCALE_SECTIONS = ['tray', 'builtinPresets', 'ui', 'countries'];

const CYRILLIC_RE = /[А-Яа-яЁё]/;
const DUAL_LANG_HELPER_RE = /\bconst\s+t\s*=\s*\(\s*ru\b/;

const DEMO_STUB_PATTERNS = [
  ['Demo ', 'only'].join(''),
  ['made-up ', 'value'].join(''),
  ['Demo', ':'].join(''),
  ['2560', 'x1440'].join(''),
  ['1920', 'x1080'].join(''),
  ['Forest ', 'visitors'].join(''),
];

function countTextLines(raw) {
  const lines = raw.split(/\r?\n/);
  if (lines.length > 0 && lines[lines.length - 1] === '') lines.pop();
  return lines.length;
}

export function checkChangelog(repoRoot, issues) {
  const abs = path.join(repoRoot, 'CHANGELOG.md');
  if (!fs.existsSync(abs)) {
    issues.push('[CHANGELOG_MISSING] CHANGELOG.md is missing');
    return;
  }
  const raw = fs.readFileSync(abs, 'utf8');
  const lines = raw.split(/\r?\n/);
  const lineCount = countTextLines(raw);
  const unreleasedIdx = lines.findIndex((l) => l.trim() === '## [Unreleased]');
  if (unreleasedIdx === -1) {
    issues.push('[CHANGELOG_UNRELEASED] CHANGELOG.md must contain "## [Unreleased]"');
    return;
  }
  const hasRelease = /^## \[\d+\.\d+\.\d+\]/m.test(raw);
  if (!hasRelease && lineCount > MAX_CHANGELOG_INITIAL_LINES) {
    issues.push(
      `[CHANGELOG_TOO_LONG] CHANGELOG.md has ${lineCount} lines before first release (max ${MAX_CHANGELOG_INITIAL_LINES})`,
    );
  }
  let endIdx = lines.length;
  for (let i = unreleasedIdx + 1; i < lines.length; i += 1) {
    if (lines[i].startsWith('## [')) {
      endIdx = i;
      break;
    }
  }
  const cliFlagRe = /(?:^|[\s(`'"[,;])--[a-z][a-z0-9-]*/i;
  let bullets = 0;
  for (let i = unreleasedIdx + 1; i < endIdx; i += 1) {
    const line = lines[i];
    if (!line.startsWith('- ')) continue;
    bullets += 1;
    const text = line.slice(2).trim();
    if (text.length > MAX_CHANGELOG_BULLET_CHARS) {
      issues.push(
        `[CHANGELOG_BULLET_TOO_LONG] CHANGELOG.md:${i + 1} is ${text.length} chars (max ${MAX_CHANGELOG_BULLET_CHARS}): ${text}`,
      );
    }
    if (cliFlagRe.test(text)) {
      issues.push(
        `[CHANGELOG_CLI_FLAG] CHANGELOG.md:${i + 1} must not mention CLI flags: ${text}`,
      );
    }
  }
  if (!hasRelease && bullets === 0) {
    issues.push('[CHANGELOG_EMPTY] CHANGELOG.md "## [Unreleased]" section has no bullet entries');
  }
}

function extractLocalImages(src) {
  const refs = [];
  const mdRe = /!\[[^\]]*\]\(\s*<?([^>\s)]+)>?(?:\s+"[^"]*")?\s*\)/g;
  const htmlRe = /<img\b[^>]*\bsrc\s*=\s*["']([^"']+)["'][^>]*>/gi;
  let m;
  while ((m = mdRe.exec(src)) !== null) refs.push(m[1]);
  while ((m = htmlRe.exec(src)) !== null) refs.push(m[1]);
  return refs
    .filter((u) => !/^(?:https?:|data:|mailto:|#)/i.test(u))
    .map((u) => toPosix(u.split(/[?#]/)[0]));
}

export function checkReadmes(repoRoot, issues) {
  const specs = [
    { file: 'README.md', ownDir: 'docs/screenshots/en/', otherDir: 'docs/screenshots/ru/' },
    { file: 'README.ru.md', ownDir: 'docs/screenshots/ru/', otherDir: 'docs/screenshots/en/' },
  ];
  for (const { file, ownDir, otherDir } of specs) {
    const abs = path.join(repoRoot, file);
    if (!fs.existsSync(abs)) {
      issues.push(`[README_MISSING] ${file} is missing`);
      continue;
    }
    const raw = fs.readFileSync(abs, 'utf8');
    const lineCount = countTextLines(raw);
    if (lineCount > MAX_README_LINES) {
      issues.push(`[README_TOO_LONG] ${file}: ${lineCount} lines (max ${MAX_README_LINES})`);
    }
    const imgs = extractLocalImages(raw);
    const ownRefs = new Set();
    for (const imgRel of imgs) {
      const imgAbs = path.join(repoRoot, imgRel);
      if (!fs.existsSync(imgAbs)) {
        issues.push(`[README_IMAGE_MISSING] ${file} references missing image '${imgRel}'`);
      }
      if (imgRel.startsWith(otherDir)) {
        issues.push(
          `[README_LOCALE_MISMATCH] ${file} references wrong-locale screenshot '${imgRel}' (expected '${ownDir}')`,
        );
      }
      if (imgRel.startsWith(ownDir)) ownRefs.add(imgRel);
    }
    const ownAbsDir = path.join(repoRoot, ownDir);
    if (!fs.existsSync(ownAbsDir)) {
      issues.push(`[README_SCREENSHOT_MISSING] ${ownDir} directory is missing`);
      continue;
    }
    const diskShots = fs
      .readdirSync(ownAbsDir)
      .filter((n) => n.toLowerCase().endsWith('.png'))
      .map((n) => toPosix(path.join(ownDir, n)));
    if (ownRefs.size === 0) {
      issues.push(`[README_SCREENSHOT_MISSING] ${file} references no screenshots from '${ownDir}'`);
    }
    for (const shot of diskShots) {
      if (!ownRefs.has(shot)) {
        issues.push(`[README_SCREENSHOT_UNUSED] ${file} does not reference '${shot}'`);
      }
    }
  }
}

export function findCssComments(src) {
  const hits = [];
  let i = 0;
  let line = 1;
  while (i < src.length) {
    const ch = src[i];
    if (ch === '\n') {
      line += 1;
      i += 1;
      continue;
    }
    if (ch === '"' || ch === "'") {
      const q = ch;
      i += 1;
      while (i < src.length) {
        if (src[i] === '\n') line += 1;
        if (src[i] === '\\' && i + 1 < src.length) {
          i += 2;
        } else if (src[i] === q) {
          i += 1;
          break;
        } else {
          i += 1;
        }
      }
      continue;
    }
    if (ch === '/' && src[i + 1] === '*') {
      hits.push(line);
      i += 2;
      while (i < src.length && !(src[i] === '*' && src[i + 1] === '/')) {
        if (src[i] === '\n') line += 1;
        i += 1;
      }
      i += 2;
      continue;
    }
    i += 1;
  }
  return hits;
}

export function findHtmlComments(src) {
  const hits = [];
  let i = 0;
  let line = 1;
  while (i < src.length) {
    if (src[i] === '\n') {
      line += 1;
      i += 1;
      continue;
    }
    if (src.startsWith('<!--', i)) {
      hits.push(line);
      const end = src.indexOf('-->', i + 4);
      const slice = src.slice(i, end === -1 ? src.length : end + 3);
      line += (slice.match(/\n/g) || []).length;
      i = end === -1 ? src.length : end + 3;
      continue;
    }
    i += 1;
  }
  return hits;
}

export function findPs1Comments(src) {
  const hits = [];
  let i = 0;
  let line = 1;
  while (i < src.length) {
    const ch = src[i];
    if (ch === '\n') {
      line += 1;
      i += 1;
      continue;
    }
    if (ch === "'") {
      i += 1;
      while (i < src.length) {
        if (src[i] === '\n') line += 1;
        if (src[i] === "'" && src[i + 1] === "'") {
          i += 2;
        } else if (src[i] === "'") {
          i += 1;
          break;
        } else {
          i += 1;
        }
      }
      continue;
    }
    if (ch === '"') {
      i += 1;
      while (i < src.length) {
        if (src[i] === '\n') line += 1;
        if (src[i] === '`' && i + 1 < src.length) {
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
    if (ch === '<' && src[i + 1] === '#') {
      hits.push(line);
      const end = src.indexOf('#>', i + 2);
      const slice = src.slice(i, end === -1 ? src.length : end + 2);
      line += (slice.match(/\n/g) || []).length;
      i = end === -1 ? src.length : end + 2;
      continue;
    }
    if (ch === '#') {
      hits.push(line);
      while (i < src.length && src[i] !== '\n') i += 1;
      continue;
    }
    i += 1;
  }
  return hits;
}

export function checkUiLocalesAndStubs(repoRoot, uiFiles, issues) {
  for (const abs of uiFiles) {
    const rel = toPosix(path.relative(repoRoot, abs));
    const raw = fs.readFileSync(abs, 'utf8');
    const lines = raw.split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
      if (CYRILLIC_RE.test(lines[i])) {
        issues.push(`[UI_HARDCODED_LOCALE] ${rel}:${i + 1} contains hardcoded Cyrillic text`);
        break;
      }
    }
    if (rel.endsWith('.js') && DUAL_LANG_HELPER_RE.test(raw)) {
      issues.push(`[UI_HARDCODED_LOCALE] ${rel} defines hardcoded bilingual helper const t = (ru, ...)`);
    }
    if (rel.endsWith('.js') || rel.endsWith('.html')) {
      for (const stub of DEMO_STUB_PATTERNS) {
        if (raw.includes(stub)) {
          issues.push(`[UI_DEMO_STUB] ${rel} contains forbidden demo stub '${stub}'`);
        }
      }
    }
  }
}

export function checkLocaleFilesAndKeyUsage(repoRoot, uiJsFiles, issues) {
  const enPath = path.join(repoRoot, 'locales', 'en.json');
  const ruPath = path.join(repoRoot, 'locales', 'ru.json');
  if (!fs.existsSync(enPath) || !fs.existsSync(ruPath)) {
    issues.push('[LOCALE_KEY_DRIFT] Missing locales/en.json or locales/ru.json');
    return;
  }
  let en;
  let ru;
  try {
    en = JSON.parse(fs.readFileSync(enPath, 'utf8'));
    ru = JSON.parse(fs.readFileSync(ruPath, 'utf8'));
  } catch (err) {
    issues.push(`[LOCALE_KEY_DRIFT] Failed to parse locales JSON: ${err.message}`);
    return;
  }
  for (const section of LOCALE_SECTIONS) {
    const enMap = en[section];
    const ruMap = ru[section];
    if (!enMap || typeof enMap !== 'object' || !ruMap || typeof ruMap !== 'object') {
      issues.push(`[LOCALE_KEY_DRIFT] Missing section '${section}' in en.json or ru.json`);
      continue;
    }
    const enKeys = new Set(Object.keys(enMap));
    const ruKeys = new Set(Object.keys(ruMap));
    for (const k of enKeys) {
      if (!ruKeys.has(k)) {
        issues.push(`[LOCALE_KEY_DRIFT] Key '${section}.${k}' missing in locales/ru.json`);
      }
      if (typeof enMap[k] !== 'string' || enMap[k].trim().length === 0) {
        issues.push(`[LOCALE_KEY_DRIFT] Empty value for '${section}.${k}' in locales/en.json`);
      }
    }
    for (const k of ruKeys) {
      if (!enKeys.has(k)) {
        issues.push(`[LOCALE_KEY_DRIFT] Key '${section}.${k}' missing in locales/en.json`);
      }
      if (typeof ruMap[k] !== 'string' || ruMap[k].trim().length === 0) {
        issues.push(`[LOCALE_KEY_DRIFT] Empty value for '${section}.${k}' in locales/ru.json`);
      }
    }
  }
  const enUiKeys = new Set(Object.keys(en.ui || {}));
  const usedKeys = new Map();
  const trRe = /\btr\(\s*(['"])([a-zA-Z0-9._-]+)\1/g;
  const toggleRe = /\btoggle\(\s*(['"])[^'"]+\1\s*,\s*(['"])([a-zA-Z0-9._-]+)\2/g;
  for (const abs of uiJsFiles) {
    const rel = toPosix(path.relative(repoRoot, abs));
    const raw = fs.readFileSync(abs, 'utf8');
    let m;
    while ((m = trRe.exec(raw)) !== null) {
      if (!usedKeys.has(m[2])) usedKeys.set(m[2], rel);
    }
    while ((m = toggleRe.exec(raw)) !== null) {
      if (!usedKeys.has(m[3])) usedKeys.set(m[3], rel);
    }
  }
  const rustUiRe = /\bui_(?:string|format)\s*\([^,]+,\s*"([a-zA-Z0-9._-]+)"/g;
  for (const abs of listFiles(path.join(repoRoot, 'crates'), '.rs')) {
    const rel = toPosix(path.relative(repoRoot, abs));
    if (
      rel.includes('/tests/') ||
      rel.endsWith('/tests.rs') ||
      rel.endsWith('_tests.rs') ||
      rel.startsWith('crates/seasonify-core/src/regression/')
    ) {
      continue;
    }
    const prodSrc = stripRustCfgTestItems(fs.readFileSync(abs, 'utf8'));
    let m;
    while ((m = rustUiRe.exec(prodSrc)) !== null) {
      if (!usedKeys.has(m[1])) usedKeys.set(m[1], rel);
    }
  }
  for (const [key, rel] of usedKeys) {
    if (!enUiKeys.has(key)) {
      issues.push(`[LOCALE_MISSING_KEY] ${rel} references missing locale key 'ui.${key}'`);
    }
  }
  for (const key of enUiKeys) {
    if (!usedKeys.has(key)) {
      issues.push(`[LOCALE_DEAD_KEY] locales/en.json contains unused key 'ui.${key}'`);
    }
  }
}
