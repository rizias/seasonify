import fs from 'node:fs';
import path from 'node:path';

export function toPosix(relPath) {
  return relPath.replace(/\\/g, '/');
}

export function listFiles(
  dir,
  ext = '',
  excludeDirs = new Set(['obj', 'bin', 'target', 'dist', '.git']),
) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    if (ent.isDirectory()) {
      if (!excludeDirs.has(ent.name)) {
        out.push(...listFiles(path.join(dir, ent.name), ext, excludeDirs));
      }
    } else if (!ext || ent.name.endsWith(ext)) {
      out.push(path.join(dir, ent.name));
    }
  }
  return out;
}

export function scanRustTokenEnd(src, idx) {
  const len = src.length;
  const ch = src[idx];
  const next = idx + 1 < len ? src[idx + 1] : '';

  if (ch === '/' && next === '/') {
    let i = idx + 2;
    while (i < len && src[i] !== '\n') i++;
    return { kind: 'comment', end: i };
  }

  if (ch === '/' && next === '*') {
    let i = idx + 2;
    let depth = 1;
    while (i < len && depth > 0) {
      if (src[i] === '/' && src[i + 1] === '*') {
        depth++;
        i += 2;
      } else if (src[i] === '*' && src[i + 1] === '/') {
        depth--;
        i += 2;
      } else {
        i++;
      }
    }
    return { kind: 'comment', end: i };
  }

  if (ch === 'r' || (ch === 'b' && next === 'r')) {
    let i = ch === 'b' ? idx + 2 : idx + 1;
    let hashes = 0;
    while (i < len && src[i] === '#') {
      hashes++;
      i++;
    }
    if (i < len && src[i] === '"') {
      const contentStart = i + 1;
      i++;
      const closing = '"' + '#'.repeat(hashes);
      const closeIdx = src.indexOf(closing, i);
      if (closeIdx === -1) {
        return { kind: 'string', value: src.slice(contentStart), end: len };
      }
      return {
        kind: 'string',
        value: src.slice(contentStart, closeIdx),
        end: closeIdx + closing.length,
      };
    }
  }

  if (ch === '"' || (ch === 'b' && next === '"')) {
    let i = ch === 'b' ? idx + 2 : idx + 1;
    let val = '';
    while (i < len) {
      if (src[i] === '\\' && i + 1 < len) {
        val += src[i + 1];
        i += 2;
      } else if (src[i] === '"') {
        i++;
        break;
      } else {
        val += src[i];
        i++;
      }
    }
    return { kind: 'string', value: val, end: i };
  }

  if (ch === "'") {
    if (src[idx + 1] === '\\' && idx + 3 < len) {
      const closeQuote = src.indexOf("'", idx + 2);
      if (closeQuote !== -1 && closeQuote - idx <= 12) {
        return { kind: 'char', end: closeQuote + 1 };
      }
    } else if (idx + 2 < len && src[idx + 2] === "'") {
      return { kind: 'char', end: idx + 3 };
    }
  }

  return null;
}

export function stripRustCfgTestItems(src) {
  const len = src.length;
  let out = '';
  let i = 0;

  while (i < len) {
    const tok = scanRustTokenEnd(src, i);
    if (tok) {
      out += src.slice(i, tok.end);
      i = tok.end;
      continue;
    }

    if (src[i] === '#' && src[i + 1] === '[') {
      const attrMatch = /^#\[\s*cfg\s*\(\s*test\s*\)\s*\]/.exec(src.slice(i));
      if (attrMatch) {
        let j = i + attrMatch[0].length;
        while (j < len) {
          while (j < len && /\s/.test(src[j])) j++;
          const cTok = scanRustTokenEnd(src, j);
          if (cTok && cTok.kind === 'comment') {
            j = cTok.end;
            continue;
          }
          if (src[j] === '#' && src[j + 1] === '[') {
            let bracketDepth = 1;
            j += 2;
            while (j < len && bracketDepth > 0) {
              const innerTok = scanRustTokenEnd(src, j);
              if (innerTok) {
                j = innerTok.end;
                continue;
              }
              if (src[j] === '[') bracketDepth++;
              else if (src[j] === ']') bracketDepth--;
              j++;
            }
            continue;
          }
          break;
        }
        let braceDepth = 0;
        let sawBrace = false;
        while (j < len) {
          const itemTok = scanRustTokenEnd(src, j);
          if (itemTok) {
            j = itemTok.end;
            continue;
          }
          if (src[j] === '{') {
            sawBrace = true;
            braceDepth++;
            j++;
          } else if (src[j] === '}') {
            braceDepth--;
            j++;
            if (sawBrace && braceDepth === 0) break;
          } else if (!sawBrace && src[j] === ';') {
            j++;
            break;
          } else {
            j++;
          }
        }
        i = j;
        continue;
      }
    }

    out += src[i];
    i++;
  }

  return out;
}

export function lexRustCodeAndStrings(prodSrc) {
  const strings = [];
  let codeOnly = '';
  let i = 0;
  const len = prodSrc.length;
  while (i < len) {
    const tok = scanRustTokenEnd(prodSrc, i);
    if (tok) {
      if (tok.kind === 'string') {
        strings.push(tok.value);
        codeOnly += '""';
      } else {
        codeOnly += ' ';
      }
      i = tok.end;
    } else {
      codeOnly += prodSrc[i];
      i++;
    }
  }
  return { codeOnly, strings };
}

export function extractBracedBody(codeOnly, headerRegex) {
  const m = headerRegex.exec(codeOnly);
  if (!m) return null;
  const openIdx = codeOnly.indexOf('{', m.index + m[0].length - 1);
  if (openIdx === -1) return null;
  let depth = 1;
  let i = openIdx + 1;
  while (i < codeOnly.length && depth > 0) {
    if (codeOnly[i] === '{') depth++;
    else if (codeOnly[i] === '}') depth--;
    i++;
  }
  return depth === 0 ? codeOnly.slice(openIdx + 1, i - 1) : null;
}
