import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { toPosix } from './rust_lexer.mjs';

const CANONICAL_CHANGELOG_RELEASE_SHA256 =
  'e2c7e214d6a0fb6765624c0033f96d181341d4e40d1fc91acf4b730a603b59ca';

const BINARY_EXTS = new Set([
  '.png', '.jpg', '.jpeg', '.webp', '.gif', '.ico', '.bmp',
  '.wav', '.mp3', '.ogg', '.ttf', '.otf', '.woff', '.woff2',
  '.zip', '.7z', '.tar', '.gz', '.bin', '.exe', '.dll', '.lib',
]);

const FORBIDDEN_TOKEN_HASHES = new Set([
  '2c10375c958efbae9e3903e83a3236344f3662ce39c8d941880c313a2533b928',
  '460f00807d5855cebb87070f6c31fbf5c5bb9a0a58f70e1ae9fa5c07bcdc2fb5',
  '7bf742cb898473d871f52cbef604480a281b77404da4dd92577b4fe1fb8d5af3',
  'ac0a3dfd6dddb20962cecff6ee5fe65e19d3923be20e52c5ab52ff877f7e4c32',
  'd4d2fddd7a3963e6abd870c006adcc2915dfedfafd073722d94f1c460b4dbabe',
  '8e0475b1f613a6db40ddcf012a0cbb3f044d1fd22bb6034b289e7ff25b7e595d',
  '7171b73fae682f6d9ecd7f5df1e32181db261468c2819ee5f79f0bb55c83d700',
  '055b838bf447198fdda06134a5d15e445cf09d98d95014b4e1de87f5e49d6358',
]);

const FORBIDDEN_BIGRAM_HASHES = new Set([
  '05cce38e8748b2e761d0f72888445c2b30e4fe86eaf455c9da02d46b730a1d26',
]);

const TOKEN_HASH_CACHE = new Map();

function sha256Cached(value) {
  const cached = TOKEN_HASH_CACHE.get(value);
  if (cached !== undefined) return cached;
  const digest = crypto.createHash('sha256').update(value).digest('hex');
  TOKEN_HASH_CACHE.set(value, digest);
  return digest;
}

const UPDATER_BAN_RES = [
  { re: /update[-_]check/i, label: 'update-check / update_check' },
  { re: /api\.github\.com/i, label: 'api.github.com' },
];

const URL_HOST_RE = /\bhttps?:\/\/([A-Za-z0-9.-]+)(?::\d+)?/gi;
const BARE_DOMAIN_RE =
  /^(?:[a-z0-9-]+\.)+(?:com|org|net|io|dev|app|ai|ru|gov|edu|example|invalid|test)(?:[/?#:].*)?$/i;
const CALL_HOST_RE = /\b(?:https_get_[a-z0-9_]+|WinHttpConnect)\s*\(([^)]*)\)/g;

function isAllowedNetworkHost(host) {
  const lower = host.toLowerCase().replace(/\.$/, '');
  if (lower === '127.0.0.1' || lower === 'localhost') return true;
  if (lower === 'open-meteo.com' || lower.endsWith('.open-meteo.com')) return true;
  if (lower === 'openweathermap.org' || lower.endsWith('.openweathermap.org')) return true;
  return false;
}

function listAllFilesRecursive(dir) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      out.push(...listAllFilesRecursive(full));
    } else {
      out.push(full);
    }
  }
  return out;
}

function checkCanonicalChangelogRelease(repoRoot, failHard) {
  const rel = 'scripts/changelog-release.mjs';
  const full = path.join(repoRoot, rel);
  if (!fs.existsSync(full)) {
    failHard('CHANGELOG_SCRIPT_DRIFT', `Missing canonical '${rel}'`);
    return;
  }
  const actual = crypto.createHash('sha256').update(fs.readFileSync(full)).digest('hex');
  if (actual !== CANONICAL_CHANGELOG_RELEASE_SHA256) {
    failHard(
      'CHANGELOG_SCRIPT_DRIFT',
      `'${rel}' SHA-256 mismatch (expected ${CANONICAL_CHANGELOG_RELEASE_SHA256}, got ${actual}); restore verbatim without edits (LF line endings)`,
    );
  }
}

function checkRustNetworkHosts(parsedProdRust, failHard) {
  const reported = new Set();
  for (const f of parsedProdRust) {
    for (const s of f.strings) {
      let m;
      URL_HOST_RE.lastIndex = 0;
      while ((m = URL_HOST_RE.exec(s)) !== null) {
        const host = m[1];
        if (!isAllowedNetworkHost(host)) {
          const key = `${f.rel}:${host.toLowerCase()}`;
          if (!reported.has(key)) {
            reported.add(key);
            failHard(
              'NETWORK_HOST_FORBIDDEN',
              `${f.rel} references non-allowlisted host '${host}' (allowed: open-meteo.com, openweathermap.org, loopback)`,
            );
          }
        }
      }
      if (BARE_DOMAIN_RE.test(s)) {
        const host = s.split(/[/?#:]/)[0];
        if (!isAllowedNetworkHost(host)) {
          const key = `${f.rel}:${host.toLowerCase()}`;
          if (!reported.has(key)) {
            reported.add(key);
            failHard(
              'NETWORK_HOST_FORBIDDEN',
              `${f.rel} references non-allowlisted domain '${host}' (allowed: open-meteo.com, openweathermap.org, loopback)`,
            );
          }
        }
      }
    }

    let cm;
    CALL_HOST_RE.lastIndex = 0;
    while ((cm = CALL_HOST_RE.exec(f.prodRaw)) !== null) {
      const litRe = /"([^"]+)"/g;
      let lm;
      while ((lm = litRe.exec(cm[1])) !== null) {
        const candidate = lm[1];
        if (candidate.startsWith('/') || candidate === 'GET' || candidate === 'POST') continue;
        if (!isAllowedNetworkHost(candidate) && /\./.test(candidate)) {
          const key = `${f.rel}:call:${candidate.toLowerCase()}`;
          if (!reported.has(key)) {
            reported.add(key);
            failHard(
              'NETWORK_HOST_FORBIDDEN',
              `${f.rel} calls HTTP client with non-allowlisted host '${candidate}'`,
            );
          }
        }
      }
    }
  }
}

function checkUpdaterBans(repoRoot, failHard) {
  for (const subDir of ['crates', 'assets']) {
    const dir = path.join(repoRoot, subDir);
    for (const abs of listAllFilesRecursive(dir)) {
      if (BINARY_EXTS.has(path.extname(abs).toLowerCase())) continue;
      const rel = toPosix(path.relative(repoRoot, abs));
      if (UPDATER_BAN_RES.some(({ re }) => re.test(rel))) {
        failHard('UPDATER_FORBIDDEN', `Forbidden updater file path '${rel}'`);
      }
      const text = fs.readFileSync(abs, 'utf8');
      for (const { re, label } of UPDATER_BAN_RES) {
        if (re.test(text)) {
          failHard('UPDATER_FORBIDDEN', `${rel} contains forbidden updater token '${label}'`);
        }
      }
    }
  }
}

function checkTrackedForbiddenMarkers(repoRoot, failHard) {
  let raw = '';
  try {
    raw = execFileSync('git', ['ls-files', '-z'], {
      cwd: repoRoot,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    });
  } catch {
    failHard('FORBIDDEN_MARKER', 'Unable to enumerate tracked files with `git ls-files -z`');
    return;
  }
  const files = raw.split('\0').filter(Boolean);
  const tokenRe = /[a-z0-9]+(?:-[a-z0-9]+)*/gi;
  for (const relRaw of files) {
    const rel = toPosix(relRaw);
    if (BINARY_EXTS.has(path.extname(rel).toLowerCase())) continue;
    const full = path.join(repoRoot, rel);
    if (!fs.existsSync(full)) continue;
    const lines = fs.readFileSync(full, 'utf8').split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
      const tokens = (lines[i].match(tokenRe) || []).map((t) => t.toLowerCase());
      let flagged = false;
      for (let j = 0; j < tokens.length; j += 1) {
        if (FORBIDDEN_TOKEN_HASHES.has(sha256Cached(tokens[j]))) {
          failHard('FORBIDDEN_MARKER', `${rel}:${i + 1} matches a forbidden token digest`);
          flagged = true;
          break;
        }
        if (
          j + 1 < tokens.length &&
          FORBIDDEN_BIGRAM_HASHES.has(sha256Cached(`${tokens[j]} ${tokens[j + 1]}`))
        ) {
          failHard('FORBIDDEN_MARKER', `${rel}:${i + 1} matches a forbidden phrase digest`);
          flagged = true;
          break;
        }
      }
      if (flagged) break;
    }
  }
}

function checkRustHardcodedLocale(parsedProdRust, failHard) {
  const armRe = /=>\s*"[^"]*[А-Яа-яЁё]|"\s*ru\s*"\s*=>|lang\s*==\s*"ru"/;
  for (const f of parsedProdRust) {
    if (
      f.rel === 'crates/seasonify-core/src/i18n.rs' ||
      f.rel.startsWith('crates/seasonify-core/src/config/')
    ) {
      continue;
    }
    const lines = f.prodRaw.split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
      if (armRe.test(lines[i])) {
        failHard(
          'RUST_HARDCODED_LOCALE',
          `${f.rel}:${i + 1} hardcodes locale branching or Cyrillic UI string instead of LocaleCatalog`,
        );
        break;
      }
    }
  }
}

export function checkReleaseAndOfflineGuards(repoRoot, parsedProdRust, failHard) {
  checkCanonicalChangelogRelease(repoRoot, failHard);
  checkRustNetworkHosts(parsedProdRust, failHard);
  checkRustHardcodedLocale(parsedProdRust, failHard);
  checkUpdaterBans(repoRoot, failHard);
  checkTrackedForbiddenMarkers(repoRoot, failHard);
}
