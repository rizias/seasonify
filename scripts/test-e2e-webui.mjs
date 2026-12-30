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

function parseArgs(argv) {
  let exe = '';
  let screenshotsDir = '';
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--exe' && argv[i + 1]) {
      exe = path.resolve(argv[++i]);
    } else if (argv[i] === '--screenshots' && argv[i + 1]) {
      screenshotsDir = path.resolve(argv[++i]);
    }
  }
  if (!exe) {
    const debugExe = path.join(repoRoot, 'target', 'debug', 'Seasonify.exe');
    const releaseExe = path.join(repoRoot, 'target', 'release', 'Seasonify.exe');
    exe = fs.existsSync(debugExe) ? debugExe : releaseExe;
  }
  return { exe, screenshotsDir };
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
  throw new Error('Playwright is not installed. Run npm install -g playwright or add it to node_modules.');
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

async function startServerProcess(exePath, dataDir, timeoutSec) {
  const child = spawn(
    exePath,
    ['--web-ui-test-server', dataDir, '--test-run', `${timeoutSec}s`],
    {
      cwd: repoRoot,
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true,
    },
  );
  let stderr = '';
  child.stderr.on('data', (chunk) => {
    stderr += chunk.toString('utf8');
  });

  const url = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error(`Timed out waiting for READY from ${exePath}. stderr=${stderr}`));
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
      reject(new Error(`Seasonify.exe exited early with code ${code}. stderr=${stderr}`));
    });
  });

  const parsed = new URL(url);
  return {
    child,
    url,
    origin: parsed.origin,
    token: parsed.searchParams.get('token') || '',
  };
}

async function stopServerProcess(proc) {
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

async function apiGetState(origin, token) {
  const res = await fetch(`${origin}/api/state`, {
    headers: { 'X-Seasonify-Token': token },
  });
  if (!res.ok) throw new Error(`GET /api/state returned ${res.status}`);
  return res.json();
}

async function waitFor(fn, label, timeoutMs = 6000, intervalMs = 150) {
  const deadline = Date.now() + timeoutMs;
  let lastErr = '';
  while (Date.now() < deadline) {
    try {
      const ok = await fn();
      if (ok) return;
    } catch (err) {
      lastErr = String(err);
    }
    await new Promise((r) => setTimeout(r, intervalMs));
  }
  throw new Error(`Timed out waiting for: ${label}${lastErr ? ` (${lastErr})` : ''}`);
}

function assert(cond, msg) {
  if (!cond) throw new Error(`E2E assertion failed: ${msg}`);
}

async function openVerifiedPage(browser, server) {
  const context = await browser.newContext({ viewport: { width: 960, height: 640 } });
  const page = await context.newPage();
  const errors = [];
  const externalRequests = [];
  page.on('pageerror', (e) => errors.push(`pageerror: ${e}`));
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(`console.error: ${m.text()}`);
  });
  await page.route('**/*', (route) => {
    const reqUrl = route.request().url();
    if (reqUrl.startsWith(server.origin) || reqUrl.startsWith('data:') || reqUrl.startsWith('blob:')) {
      return route.continue();
    }
    externalRequests.push(reqUrl);
    return route.abort();
  });
  await page.goto(server.url, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('header button.primary');
  await page.waitForTimeout(350);
  return { context, page, errors, externalRequests };
}

async function main() {
  const { exe, screenshotsDir } = parseArgs(process.argv.slice(2));
  assert(fs.existsSync(exe), `Seasonify.exe not found at ${exe}`);
  if (screenshotsDir) fs.mkdirSync(screenshotsDir, { recursive: true });

  const { chromium } = loadPlaywright();
  const executablePath = findBrowserExecutable();
  const browser = await chromium.launch({ headless: true, executablePath });
  const tmpDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'seasonify-e2e-'));

  let server1 = null;
  let server2 = null;
  try {
    server1 = await startServerProcess(exe, tmpDataDir, 60);
    assert((await fetch(`${server1.origin}/`)).status === 401, 'GET / without token must return 401');
    assert((await fetch(`${server1.origin}/api/state`)).status === 401, 'GET /api/state without token must return 401');
    assert((await fetch(`${server1.origin}/api/ping`)).status === 401, 'GET /api/ping without token must return 401');
    const pingRes = await fetch(`${server1.origin}/api/ping`, {
      headers: { 'X-Seasonify-Token': server1.token },
    });
    assert(pingRes.status === 200, `GET /api/ping with token must return 200, got ${pingRes.status}`);
    const favRes = await fetch(`${server1.origin}/favicon.ico`);
    assert(favRes.status === 200, `GET /favicon.ico must return 200, got ${favRes.status}`);
    assert((favRes.headers.get('content-type') || '').includes('icon'), 'favicon content-type must include icon');

    const s1 = await openVerifiedPage(browser, server1);
    const { page, errors, externalRequests } = s1;

    assert(new URL(page.url()).search === '', 'URL query token must be stripped via history.replaceState');

    const visual = await page.evaluate(() => {
      const app = document.getElementById('app');
      const ar = app.getBoundingClientRect();
      const cur = document.querySelector('aside [aria-current=page]');
      const btns = [...document.querySelectorAll('#app button')].filter((b) => b.offsetParent !== null);
      const clipped = btns.filter((b) => {
        const r = b.getBoundingClientRect();
        return r.right > ar.right + 1 || r.bottom > ar.bottom + 1;
      });
      const brandSvg = document.querySelector('header .brand svg')?.innerHTML || '';
      const snowSvg = document.querySelector('.w-card[data-do="set:weather:0"] svg')?.innerHTML || '';
      const verText = document.querySelector('.app-ver')?.textContent?.trim() || '';
      const aside = document.querySelector('aside');
      return {
        navBoxShadow: cur ? getComputedStyle(cur).boxShadow : '',
        clippedCount: clipped.length,
        snowflakesMatch: brandSvg.length > 0 && brandSvg === snowSvg,
        verText,
        asideOverflow: aside ? aside.scrollHeight > aside.clientHeight + 1 : true,
      };
    });
    assert(visual.navBoxShadow === 'none', `Expected no left fingernail boxShadow, got ${visual.navBoxShadow}`);
    assert(visual.clippedCount === 0, `Expected 0 clipped buttons, got ${visual.clippedCount}`);
    assert(visual.snowflakesMatch, 'Brand logo snowflake and Snow card snowflake SVG must match');
    assert(visual.verText.startsWith('v'), `Expected version badge in sidebar, got '${visual.verText}'`);
    assert(!visual.asideOverflow, 'Sidebar must not overflow vertically');

    const initState = await apiGetState(server1.origin, server1.token);
    assert(initState.localeStrings && typeof initState.localeStrings === 'object', 'Missing localeStrings in /api/state');
    assert(initState.builtinPresetNames && typeof initState.builtinPresetNames === 'object', 'Missing builtinPresetNames in /api/state');
    assert(
      Array.isArray(initState.availableLocales) &&
        initState.availableLocales.some((l) => l.code === 'en') &&
        initState.availableLocales.some((l) => l.code === 'ru'),
      'availableLocales must include en and ru',
    );
    for (const vp of [
      { width: 940, height: 620 },
      { width: 1360, height: 880 },
    ]) {
      await page.setViewportSize(vp);
      await page.waitForTimeout(80);
      const fills = await page.evaluate(() => {
        const r = document.getElementById('app').getBoundingClientRect();
        return { w: r.width, h: r.height, vw: window.innerWidth, vh: window.innerHeight };
      });
      assert(
        fills.w >= fills.vw - 2 && fills.h >= fills.vh - 2,
        `#app must fill viewport ${vp.width}x${vp.height}, got ${JSON.stringify(fills)}`,
      );
    }
    await page.setViewportSize({ width: 960, height: 640 });
    await page.waitForTimeout(80);

    if (screenshotsDir) {
      await page.screenshot({ path: path.join(screenshotsDir, 'ui-weather-snow.png') });
    }

    await page.click('[data-do="set:wind:2"]');
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      return st.effectiveScene?.weatherStyle === 'blizzard' && st.effectiveScene?.layers?.blizzardWind === true;
    }, 'blizzard sets weatherStyle and layers.blizzardWind=true');
    await page.click('[data-do="set:wind:0"]');
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      return st.effectiveScene?.weatherStyle === 'calm' && st.effectiveScene?.layers?.blizzardWind === false;
    }, 'calm clears layers.blizzardWind=false');
    for (const idx of [1, 2, 3, 4, 0]) {
      await page.click(`[data-do="set:weather:${idx}"]`);
      await page.waitForTimeout(100);
    }

    await page.click('aside button[data-do="go:1"]');
    await page.click('[data-do="toggle:ice"]');
    await page.click('[data-do="toggle:corners"]');
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      return st.effectiveScene?.composition?.includeBuiltinDecor === true;
    }, 'icicles/corners enable composition.includeBuiltinDecor');
    if (screenshotsDir) {
      await page.waitForTimeout(250);
      await page.screenshot({ path: path.join(screenshotsDir, 'ui-window-effects.png') });
    }

    await page.click('aside button[data-do="go:3"]');
    const doodleCount = await page.locator('[data-do="toggle:doodles"]').count();
    assert(doodleCount === 0, `Expected frost doodles toggle to be hidden, got ${doodleCount}`);
    await page.click('[data-do="open:focus"]');
    await page.click('[data-do="pick:focus:2"]');
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      return (
        st.effectiveScene?.composition?.inactiveFrost?.mode === 'inactiveMonitorsAndWindows' &&
        st.effectiveScene?.composition?.inactiveFrost?.doodlesEnabled === false
      );
    }, 'focus frost mode persisted with doodles disabled');
    const focusOverflow = await page.evaluate(() => {
      const main = document.querySelector('main');
      return main ? main.scrollHeight > main.clientHeight + 1 : true;
    });
    assert(!focusOverflow, 'Focus mode view must fit without vertical scrollbar');
    if (screenshotsDir) {
      await page.waitForTimeout(250);
      await page.screenshot({ path: path.join(screenshotsDir, 'ui-focus-mode.png') });
    }

    await page.click('aside button[data-do="go:4"]');
    await page.click('[data-do="set:cat:1"]');
    await waitFor(async () => (await page.locator('#results .item').count()) > 0, 'hedgehog-tale list rendered');
    const taleItems = await page.locator('#results .item button.name').allTextContents();
    assert(taleItems.length === 5, `Expected 5 entities in Hedgehog in the fog, got ${taleItems.length}: ${taleItems.join(', ')}`);
    assert(
      !taleItems.some((txt) => /Лесной ёжик|Woodland Hedgehog/i.test(txt)),
      `Plain woodland hedgehog must not be in Hedgehog in the fog: ${taleItems.join(', ')}`
    );
    await page.click('[data-do="set:cat:2"]');
    const critterItems = await page.locator('#results .item button.name').allTextContents();
    assert(
      critterItems.some((txt) => /Лесной ёжик|Woodland Hedgehog/i.test(txt)),
      `Expected plain woodland hedgehog in Pets and animals: ${critterItems.join(', ')}`
    );
    await page.click('[data-do="set:cat:0"]');
    await page.fill('#search', 'сова');
    await page.waitForTimeout(120);
    await page.click('#results .item:first-child button.name');
    await page.fill('#search', 'снегирь');
    await page.waitForTimeout(120);
    await page.click('#results .item:first-child button[data-do^="auto:"]');
    await page.fill('#search', 'дятел');
    await page.waitForTimeout(120);
    await page.click('#results .item:first-child button.name');
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      const wp = (st.sceneStatus?.entities || []).find((e) => e.entityId === 'forest.woodpecker');
      return Number(st.runtimeStatus?.liveEntities || 0) >= 3 && Number(wp?.liveTotal || 0) >= 1;
    }, 'real birds + woodpecker without tree spawned in ticking SimulationWorld', 8000);
    await page.fill('#search', '');
    await page.waitForTimeout(200);
    const residentsOverflow = await page.evaluate(() => {
      const main = document.querySelector('main');
      return main ? main.scrollHeight > main.clientHeight + 1 : true;
    });
    assert(!residentsOverflow, 'Residents view must fit without vertical scrollbar at 960x640');
    if (screenshotsDir) {
      await page.screenshot({ path: path.join(screenshotsDir, 'ui-residents.png') });
    }

    await page.click('aside button[data-do="go:5"]');
    const packChecks = await page.evaluate(() => ({
      enableSwitches: document.querySelectorAll('[data-do^="enable:"]').length,
      fakeAddButtons: document.querySelectorAll('[data-do="add"]').length,
      pickButtons: document.querySelectorAll('.pack [data-do^="show:"]').length,
    }));
    assert(packChecks.enableSwitches === 0, `Expected 0 pack mass-enable switches, got ${packChecks.enableSwitches}`);
    assert(packChecks.fakeAddButtons === 0, `Expected 0 fake add-pack buttons, got ${packChecks.fakeAddButtons}`);
    assert(packChecks.pickButtons > 0, 'Expected Pick species buttons in Packs view');
    await page.click('.pack button[data-do^="show:"]:not(.name)');
    await page.waitForSelector('#results');

    await page.click('aside button[data-do="go:6"]');
    const monitorsText = (await page.locator('main').textContent()) || '';
    assert(monitorsText.includes('Primary') && monitorsText.includes('1920'), `Expected real monitor info, got: ${monitorsText}`);
    assert(!monitorsText.includes('2560x1440'), `Monitors view must not show hardcoded 2560x1440: ${monitorsText}`);

    await page.click('header button[data-do="save"]');
    await page.fill('dialog input', 'Зимний тест');
    await page.click('dialog button[type="submit"]');
    await page.waitForSelector('header button[data-do="delete"]');
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      const active = st.presets.find((p) => p.id === st.activePresetId);
      return active?.name === 'Зимний тест';
    }, 'custom preset saved as active');

    await page.click('header button[data-do="open:lang"]');
    await page.click('[data-do^="pick:lang:"][data-code="en"]');
    await waitFor(async () => {
      const txt = await page.textContent('header button.primary');
      return txt?.trim() === 'Resume' || txt?.trim() === 'Pause';
    }, 'language switched to EN');
    await page.click('header button[data-do="open:preset"]');
    const enPresetLabels = await page.locator('.menu button[role="option"]').allTextContents();
    assert(enPresetLabels.some((lbl) => lbl.trim() === 'New Year'), `Expected "New Year" in EN preset menu, got: ${enPresetLabels.join(', ')}`);
    await page.locator('.menu button[role="option"]', { hasText: 'New Year' }).click();
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      return st.activePresetId === 'builtin-new-year';
    }, 'EN New Year menu item switched to builtin-new-year');
    assert(
      (await page.locator('header button[data-do="delete"]').count()) === 0,
      'Built-in New Year preset must not show Delete button in EN'
    );
    for (const navIdx of [1, 2, 6, 7, 0]) {
      await page.click(`aside button[data-do="go:${navIdx}"]`);
      await page.waitForTimeout(80);
    }
    await page.waitForTimeout(250);
    const afterNavState = await apiGetState(server1.origin, server1.token);
    assert(
      afterNavState.activePresetId === 'builtin-new-year',
      `Pure tab navigation must not mutate activePresetId, got ${afterNavState.activePresetId}`
    );
    await page.click('[data-do="set:weather:3"]');
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      return st.preferences?.weather?.enabled === true;
    }, 'local weather enables live weather polling');
    await page.click('header button[data-do="open:preset"]');
    await page.locator('.menu button[role="option"]', { hasText: 'New Year' }).click();
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      return st.activePresetId === 'builtin-new-year' && st.preferences?.weather?.enabled === false;
    }, 'switching to manual preset disables live weather');
    await page.click('header button[data-do="open:preset"]');
    await page.locator('.menu button[role="option"]', { hasText: 'Зимний тест' }).click();
    await waitFor(async () => {
      const st = await apiGetState(server1.origin, server1.token);
      const active = st.presets.find((p) => p.id === st.activePresetId);
      return active?.name === 'Зимний тест';
    }, 'switched back to custom preset after EN check');
    await page.click('header button[data-do="open:lang"]');
    await page.click('[data-do^="pick:lang:"][data-code="ru"]');
    await waitFor(async () => {
      const txt = await page.textContent('header button.primary');
      return txt?.trim() === 'Продолжить' || txt?.trim() === 'Пауза';
    }, 'language switched back to RU');

    await page.click('header button[data-do="pause"]');
    await waitFor(async () => (await apiGetState(server1.origin, server1.token)).preferences.userPaused === true, 'paused=true');
    await page.click('header button[data-do="pause"]');
    await waitFor(async () => (await apiGetState(server1.origin, server1.token)).preferences.userPaused === false, 'paused=false');

    assert(externalRequests.length === 0, `Unexpected external network requests: ${externalRequests.join(', ')}`);
    assert(errors.length === 0, `Browser errors in process #1: ${errors.join(' | ')}`);
    await s1.context.close();
    await stopServerProcess(server1);
    server1 = null;

    server2 = await startServerProcess(exe, tmpDataDir, 40);
    const s2 = await openVerifiedPage(browser, server2);
    await waitFor(async () => {
      const st = await apiGetState(server2.origin, server2.token);
      const active = st.presets.find((p) => p.id === st.activePresetId);
      return (
        active?.name === 'Зимний тест' &&
        st.effectiveScene?.composition?.inactiveFrost?.mode === 'inactiveMonitorsAndWindows' &&
        st.effectiveScene?.composition?.inactiveFrost?.doodlesEnabled === false &&
        Number(st.runtimeStatus?.liveEntities || 0) >= 2
      );
    }, 'preset, focus frost, doodles, and spawned birds persisted across restart', 8000);
    assert(await s2.page.locator('header button[data-do="delete"]').isVisible(), 'Delete button must be visible for persisted custom preset after restart');
    assert(s2.externalRequests.length === 0, `External requests in process #2: ${s2.externalRequests.join(', ')}`);
    assert(s2.errors.length === 0, `Browser errors in process #2: ${s2.errors.join(' | ')}`);
    await stopServerProcess(server2);
    server2 = null;
    await waitFor(async () => {
      const txt = await s2.page.textContent('#app');
      return /Seasonify (закрыт|has closed)/.test(txt || '');
    }, 'shutdown banner shown when engine stops', 8000);
    await s2.context.close();

    console.log('E2E_WEBUI_PASS: 2 process runs, auth 401, ping 200/shutdown banner, fluid viewport, woodpecker w/o tree, packs UX, 0 external requests, 0 console/page errors, persistence verified.');
  } finally {
    await stopServerProcess(server1);
    await stopServerProcess(server2);
    await browser.close();
    fs.rmSync(tmpDataDir, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
