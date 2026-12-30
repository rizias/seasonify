import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, '..');
const require = createRequire(import.meta.url);

function resolveExe(argv) {
  const idx = argv.indexOf('--exe');
  if (idx >= 0 && argv[idx + 1]) return path.resolve(argv[idx + 1]);
  const releaseExe = path.join(repoRoot, 'target', 'release', 'Seasonify.exe');
  const debugExe = path.join(repoRoot, 'target', 'debug', 'Seasonify.exe');
  return fs.existsSync(releaseExe) ? releaseExe : debugExe;
}

function loadPlaywright() {
  try {
    return require('playwright');
  } catch {}
  try {
    const npmBin = process.platform === 'win32' ? 'npm.cmd' : 'npm';
    const root = execFileSync(npmBin, ['root', '-g'], { encoding: 'utf8', shell: process.platform === 'win32' }).trim();
    const candidate = path.join(root, 'playwright');
    if (fs.existsSync(candidate)) return require(candidate);
  } catch {}
  const globalRoot = path.join(process.env.APPDATA || '', 'npm', 'node_modules', 'playwright');
  if (fs.existsSync(globalRoot)) return require(globalRoot);
  throw new Error('Playwright is not installed. Run npm install --global playwright.');
}

function findBrowserExecutable() {
  const candidates = [
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
    path.join(process.env.LOCALAPPDATA || '', 'Google/Chrome/Application/chrome.exe'),
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
  ];
  return candidates.find((p) => p && fs.existsSync(p));
}

async function startServer(exePath, dataDir) {
  const child = spawn(
    exePath,
    ['--web-ui-test-server', dataDir, '--test-run', '60s'],
    { cwd: repoRoot, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true },
  );
  let stderr = '';
  child.stderr.on('data', (chunk) => {
    stderr += chunk.toString('utf8');
  });
  const url = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error(`Timed out waiting for READY. stderr=${stderr}`));
    }, 15000);
    const rl = readline.createInterface({ input: child.stdout });
    rl.on('line', (line) => {
      if (line.startsWith('READY ')) {
        clearTimeout(timer);
        rl.close();
        resolve(line.slice(6).trim());
      }
    });
    child.on('exit', (code) => {
      clearTimeout(timer);
      rl.close();
      reject(new Error(`Seasonify.exe exited with code ${code}. stderr=${stderr}`));
    });
  });
  const parsed = new URL(url);
  return { child, url, origin: parsed.origin, token: parsed.searchParams.get('token') || '' };
}

async function stopServer(proc) {
  if (!proc || proc.child.exitCode !== null) return;
  await new Promise((resolve) => {
    const timer = setTimeout(() => {
      try {
        proc.child.kill('SIGKILL');
      } catch {}
      resolve();
    }, 3000);
    proc.child.once('exit', () => {
      clearTimeout(timer);
      resolve();
    });
    try {
      proc.child.kill();
    } catch {
      clearTimeout(timer);
      resolve();
    }
  });
}

async function apiGetState(server) {
  const res = await fetch(`${server.origin}/api/state`, {
    headers: { 'X-Seasonify-Token': server.token },
  });
  if (!res.ok) throw new Error(`GET /api/state returned ${res.status}`);
  return res.json();
}

async function waitFor(fn, label, timeoutMs = 8000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if (await fn()) return;
    } catch {}
    await new Promise((r) => setTimeout(r, 120));
  }
  throw new Error(`Timed out waiting for: ${label}`);
}

async function captureLocale(browser, exe, locale) {
  const outDir = path.join(repoRoot, 'docs', 'screenshots', locale);
  fs.mkdirSync(outDir, { recursive: true });
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), `seasonify-shots-${locale}-`));
  let server = null;
  try {
    server = await startServer(exe, tmpDir);
    const context = await browser.newContext({
      viewport: { width: 960, height: 640 },
      deviceScaleFactor: 2,
    });
    const page = await context.newPage();
    await page.route('**/*', (route) => {
      const u = route.request().url();
      if (u.startsWith(server.origin) || u.startsWith('data:') || u.startsWith('blob:')) {
        return route.continue();
      }
      return route.abort();
    });
    await page.goto(server.url, { waitUntil: 'domcontentloaded' });
    await page.waitForSelector('header button.primary');
    await page.waitForTimeout(350);

    if (locale === 'en') {
      await page.click('header button[data-do="open:lang"]');
      await page.click('[data-do^="pick:lang:"][data-code="en"]');
      await waitFor(async () => {
        const txt = (await page.textContent('header button.primary')) || '';
        return txt.trim() === 'Pause' || txt.trim() === 'Resume';
      }, 'language switched to EN');
      await page.waitForTimeout(300);
    }

    await page.screenshot({ path: path.join(outDir, 'ui-weather-snow.png') });

    await page.click('aside button[data-do="go:1"]');
    await page.click('[data-do="toggle:ice"]');
    await page.click('[data-do="toggle:corners"]');
    await page.waitForTimeout(450);
    await page.screenshot({ path: path.join(outDir, 'ui-window-effects.png') });

    await page.click('aside button[data-do="go:3"]');
    await page.click('[data-do="open:focus"]');
    await page.click('[data-do="pick:focus:2"]');
    await page.waitForTimeout(450);
    await page.screenshot({ path: path.join(outDir, 'ui-focus-mode.png') });

    await page.click('aside button[data-do="go:4"]');
    await page.click('[data-do="set:cat:0"]');
    const searchQueries = locale === 'en' ? ['owl', 'bullfinch', 'woodpecker'] : ['сова', 'снегирь', 'дятел'];
    await page.fill('#search', searchQueries[0]);
    await page.waitForTimeout(150);
    await page.click('#results .item:first-child button.name');
    await page.fill('#search', searchQueries[1]);
    await page.waitForTimeout(150);
    await page.click('#results .item:first-child button[data-do^="auto:"]');
    await page.fill('#search', searchQueries[2]);
    await page.waitForTimeout(150);
    await page.click('#results .item:first-child button.name');
    await waitFor(async () => {
      const st = await apiGetState(server);
      return Number(st.runtimeStatus?.liveEntities || 0) >= 3;
    }, `live entities spawned for ${locale}`);
    await page.fill('#search', '');
    await page.waitForTimeout(250);
    await page.screenshot({ path: path.join(outDir, 'ui-residents.png') });

    await page.click('aside button[data-do="go:7"]');
    await page.waitForTimeout(300);
    const sysOverflow = await page.evaluate(() => {
      const main = document.querySelector('main');
      return main ? main.scrollHeight > main.clientHeight + 1 : true;
    });
    if (sysOverflow) {
      throw new Error(`System view overflows vertically in locale '${locale}' at 960x640`);
    }
    await page.screenshot({ path: path.join(outDir, 'ui-system.png') });

    await context.close();
  } finally {
    await stopServer(server);
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

async function main() {
  const exe = resolveExe(process.argv.slice(2));
  if (!fs.existsSync(exe)) throw new Error(`Seasonify.exe not found at ${exe}`);
  const { chromium } = loadPlaywright();
  const browser = await chromium.launch({ headless: true, executablePath: findBrowserExecutable() });
  try {
    await captureLocale(browser, exe, 'ru');
    await captureLocale(browser, exe, 'en');
    console.log('SCREENSHOTS_CAPTURED: docs/screenshots/ru (5) and docs/screenshots/en (5)');
  } finally {
    await browser.close();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
