const IS_LIVE = location.protocol === "http:" || location.protocol === "https:";
const LIVE_TOKEN = IS_LIVE ? new URLSearchParams(location.search).get("token") || "" : "";
if (IS_LIVE && location.search) { try { history.replaceState(null, "", "/"); } catch {} }
let presetIds = [], presetBuiltIn = [], packIds = [], packMeta = [], entityMeta = [], monitorKeys = [];
let syncTimer = null, syncBusy = false, syncSeq = 0, syncDirty = false, hydrating = false;
let liveStatus = null, liveWeather = null, appVersion = "0.1.0", savedApiKey = "";
let savedLanguagePref = "system", liveCountryCode = "US";
let lastServerSig = "", lastMonitorSig = "", lastWeatherSig = "";
function serverStateSig(d) {
  const p = d.preferences;
  return [!!p?.userPaused, d.activePresetId || "", d.resolvedLanguage || "", d.presets?.length || 0, !!d.hasActivePreview].join("|");
}
function monitorSig(d) {
  return JSON.stringify((d.runtimeStatus?.monitors || []).map((m) => [m.displayKey, m.widthPx, m.heightPx, m.scalePct]));
}
function weatherSig(w) {
  return w ? [w.state, w.resolvedCity, w.temperatureC, w.conditionLabel, w.weatherCode, w.mappedStyle, w.errorMessage].join("|") : "";
}
function applyPresetList(d) {
  if (!Array.isArray(d.presets) || !d.presets.length) return;
  presetIds = d.presets.map((p) => p.id);
  presetBuiltIn = d.presets.map((p) => !!p.builtIn);
  presets.length = 0;
  d.presets.forEach((p) => presets.push(p.name));
  const idx = presetIds.indexOf(d.activePresetId);
  current = idx >= 0 ? idx : 0;
}
function applyMonitorState(d) {
  if (!Array.isArray(d.runtimeStatus?.monitors) || !d.runtimeStatus.monitors.length) return;
  monitorKeys = d.runtimeStatus.monitors.map((m) => m.displayKey);
  const sel = d.preferences?.monitors;
  if (!sel || sel.mode === "all") {
    sys.all = true;
    sys.monitors = monitorKeys.map(() => true);
  } else {
    const keys = new Set((sel.keys || []).map((k) => JSON.stringify(k)));
    sys.monitors = monitorKeys.map((k) => keys.has(JSON.stringify(k)));
    if (!sys.monitors.some(Boolean)) sys.monitors = monitorKeys.map(() => true);
    sys.all = sys.monitors.every(Boolean);
  }
}
function updateLiveWeatherDom() {
  const el = document.getElementById("weather-live-summary");
  if (el && typeof buildLiveWeatherSummary === "function") {
    const info = buildLiveWeatherSummary();
    el.className = info.cls;
    el.textContent = info.text.replaceAll("&amp;", "&").replaceAll("&lt;", "<").replaceAll("&quot;", '"');
  }
  const pill = document.querySelector(".stage-pill");
  if (pill && page === 0 && s.weather === 3 && typeof activeWeatherLabel === "function") {
    pill.innerHTML = `<i></i>${esc(tr("weather.activePrefix"))}${esc(activeWeatherLabel())}`;
  }
  summary();
}
function cancelPendingSync() {
  syncSeq += 1;
  clearTimeout(syncTimer);
  syncTimer = null;
  syncDirty = false;
}
async function apiFetch(method, path, body) {
  const opts = {
    method,
    headers: { "X-Seasonify-Token": LIVE_TOKEN },
  };
  if (body !== undefined) {
    opts.headers["Content-Type"] = "application/json";
    opts.body = JSON.stringify(body);
  }
  const res = await fetch(path, opts);
  if (!res.ok) throw new Error("HTTP " + res.status);
  return res.json();
}
function localizeCatalog() {
  if (packMeta.length) {
    packs.length = 0;
    packMeta.forEach((p) => packs.push(p.names?.[sys.language] || p.names?.en || p.packId));
  }
  if (entityMeta.length) {
    entities.forEach((ent, idx) => {
      const meta = entityMeta[idx];
      if (!meta) return;
      ent.name = meta.names?.[sys.language] || meta.names?.en || meta.id;
    });
  }
}
function mapCat(catStr) {
  if (catStr === "bird") return 0;
  if (
    catStr === "groundCritter" ||
    catStr === "mammal" ||
    catStr === "pet" ||
    catStr === "insect" ||
    catStr === "reptile" ||
    catStr === "amphibian" ||
    catStr === "aquatic"
  )
    return 2;
  if (
    catStr === "flora" ||
    catStr === "structure" ||
    catStr === "vehicle" ||
    catStr === "prop" ||
    catStr === "holiday"
  )
    return 3;
  return 2;
}
function hydrateFromServer(data) {
  if (!data || !data.preferences) return;
  const prevHydrating = hydrating;
  hydrating = true;
  try {
    liveStatus = data.runtimeStatus || null;
    liveWeather = (data.runtimeStatus && data.runtimeStatus.liveWeather) || null;
    if (data.appVersion) appVersion = String(data.appVersion);
    if (data.localeStrings && typeof data.localeStrings === "object") {
      localeStrings = data.localeStrings;
    }
    if (data.builtinPresetNames && typeof data.builtinPresetNames === "object") {
      builtinPresetNames = data.builtinPresetNames;
    }
    if (Array.isArray(data.availableLocales) && data.availableLocales.length) {
      availableLocales = data.availableLocales;
    } else if (Array.isArray(data.runtimeStatus?.availableLocales)) {
      availableLocales = data.runtimeStatus.availableLocales;
    }
    paused = !!data.preferences.userPaused;
    savedApiKey = (data.preferences.weather && data.preferences.weather.openweatherApiKey) || "";
    savedLanguagePref = data.preferences.language || "system";
    liveCountryCode = (data.preferences.weather && data.preferences.weather.countryCode) || "US";
    hasKey = !!savedApiKey;
    if (typeof data.resolvedLanguage === "string" && data.resolvedLanguage) {
      sys.language = data.resolvedLanguage;
    } else if (availableLocales.some((l) => l.code === data.preferences.language)) {
      sys.language = data.preferences.language;
    } else {
      sys.language = "en";
    }
    sys.fullscreen = !!data.preferences.pauseOnFullscreen;
    sys.capture = !!data.preferences.excludeFromCapture;
    sys.battery = !!data.preferences.batterySaver;
    sys.start = !!data.preferences.autostartHkcu;
    sys.persist = data.preferences.persistWorld !== false;
    sys.limit = Number(data.preferences.maxEntities) || 512;
    applyMonitorState(data);
    if (Array.isArray(data.faunaPacks) && data.faunaPacks.length) {
      packMeta = data.faunaPacks;
      packIds = data.faunaPacks.map((p) => p.packId);
    }
    if (Array.isArray(data.entityCatalog) && data.entityCatalog.length) {
      entityMeta = data.entityCatalog;
      entities.length = 0;
      data.entityCatalog.forEach((e) => {
        const pIdx = packIds.indexOf(e.packId);
        const nonWinter =
          Array.isArray(e.seasons) && e.seasons.length > 0 && !e.seasons.includes("winter");
        entities.push({
          id: entities.length,
          entityId: e.id,
          packId: e.packId,
          c: e.packId === "hedgehog-tale" ? 1 : mapCat(e.category),
          p: pIdx >= 0 ? pIdx : 0,
          name: e.names?.[sys.language] || e.names?.en || e.id,
          summer: nonWinter,
        });
      });
    }
    localizeCatalog();
    applyPresetList(data);
    const sc = data.effectiveScene;
    if (sc) {
      const pMap = { snow: 0, auto: 0, rain: 1, leaves: 2, off: 4 };
      const isLive = data.preferences.weather?.enabled && sc.composition?.styleSource === "live";
      s.weather = isLive ? 3 : (pMap[sc.precipitation] ?? 0);
      s.density = Number(sc.intensityPct ?? 55);
      s.wind = sc.weatherStyle === "blizzard" ? 2 : sc.weatherStyle === "thaw" ? 1 : 0;
      s.time = sc.solarRhythm === "alwaysDay" ? 1 : sc.solarRhythm === "alwaysEvening" ? 2 : 0;
      s.depth = Math.max(4, Math.min(24, Number(sc.driftHeightPx ?? 9)));
      if (sc.layers) {
        s.drifts = !!sc.layers.windowAccumulation;
        s.bar = !!sc.layers.taskbarAccumulation;
        s.slide = !!sc.layers.slabSliding;
        s.brush = !!sc.layers.cursorSnowBrush;
        s.ice = !!sc.layers.iciclesAndShards;
        s.drip = !!sc.layers.icicleDrips;
        s.corners = !!sc.layers.cornerFrost;
        s.storm = !!sc.layers.stormCloud;
        s.rainbow = !!sc.layers.postRainRainbow;
        s.lights = !!sc.layers.holidayGarlands;
        s.tree = !!sc.layers.spruceTree;
      }
      s.calendar = sc.holidayPolicy === "alwaysOn" ? 1 : sc.holidayPolicy === "off" ? 2 : 0;
      const frost = sc.composition?.inactiveFrost || {};
      s.focus =
        frost.mode === "inactiveMonitorsAndWindows"
          ? 2
          : frost.mode === "inactiveMonitors"
            ? 1
            : 0;
      s.delay = Number(frost.delaySec ?? data.preferences.inactiveFrostDelaySec ?? 15);
      s.opacity = Number(frost.opacityPct ?? data.preferences.inactiveFrostOpacityPct ?? 65);
      s.doodles = false;
      s.size = Number(sc.creatureScalePct ?? 100);
      const cad = sc.composition?.ambientCadence || data.preferences.ambientCadence || "always";
      s.activity = cad === "rare" ? "rare" : cad === "occasional" ? "moderate" : "frequent";
      const nextCounts = {};
      const mixPacks = sc.composition?.content?.packs || [];
      for (const pk of mixPacks) {
        for (const [eid, rule] of Object.entries(pk.entities || {})) {
          const ent = entities.find((item) => item.entityId === eid);
          if (!ent) continue;
          if (rule.mode === "auto") nextCounts[ent.id] = "auto";
          else if ((rule.mode === "desktop" || rule.mode === "perMonitor") && rule.count > 0)
            nextCounts[ent.id] = rule.count;
        }
      }
      s.counts = nextCounts;
    }
    if (data.preferences.weather) {
      s.provider = data.preferences.weather.provider === "open-weather-map" ? 1 : 0;
      s.autoRegion = data.preferences.weather.autoDetectRegion !== false;
      const savedCityRaw = String(data.preferences.weather.city || "").trim();
      const idx = CITIES.findIndex((c) => c.name.toLowerCase() === savedCityRaw.toLowerCase());
      if (idx >= 0) {
        s.city = idx;
        savedCustomCity = "";
      } else if (savedCityRaw && !s.autoRegion) {
        savedCustomCity = savedCityRaw;
      } else {
        savedCustomCity = "";
      }
    }
    dirty = !!data.hasActivePreview;
    lastServerSig = serverStateSig(data);
    lastMonitorSig = monitorSig(data);
    lastWeatherSig = weatherSig(liveWeather);
  } finally {
    hydrating = prevHydrating;
  }
}
function buildLivePatch() {
  const precipList = ["snow", "rain", "leaves", "snow", "off"];
  const windList = ["calm", "thaw", "blizzard"];
  const timeList = ["autoSolar", "alwaysDay", "alwaysEvening"];
  const holList = ["autoNewYear", "alwaysOn", "off"];
  const frostList = ["off", "inactiveMonitors", "inactiveMonitorsAndWindows"];
  const cadList =
    s.activity === "rare" ? "rare" : s.activity === "moderate" ? "occasional" : "always";
  const counts = {};
  for (const [idStr, val] of Object.entries(s.counts)) {
    const ent = entities[Number(idStr)];
    if (!ent || !ent.entityId) continue;
    counts[ent.entityId] = val === "auto" ? "auto" : Number(val);
  }
  const monitors =
    sys.all || !monitorKeys.length
      ? { mode: "all" }
      : { mode: "only", keys: monitorKeys.filter((_, idx) => sys.monitors[idx]) };
  return {
    paused,
    preferences: {
      maxEntities: sys.limit,
      pauseOnFullscreen: sys.fullscreen,
      excludeFromCapture: sys.capture,
      batterySaver: sys.battery,
      autostartHkcu: sys.start,
      persistWorld: sys.persist,
      monitors,
      language: savedLanguagePref,
      inactiveFrostMode: frostList[s.focus] || "off",
      inactiveFrostDelaySec: s.delay,
      inactiveFrostOpacityPct: s.opacity,
      inactiveFrostDoodles: false,
      ambientCadence: cadList,
      weather: {
        enabled: s.weather === 3,
        provider: s.provider ? "open-weather-map" : "open-meteo",
        autoDetectRegion: s.autoRegion,
        countryCode: s.autoRegion || savedCustomCity ? liveCountryCode : (CITIES[s.city] || CITIES[0]).cc,
        city: s.autoRegion ? "" : savedCustomCity || (CITIES[s.city] || CITIES[0]).name,
        openweatherApiKey: savedApiKey,
      },
    },
    scene: {
      precipitation: precipList[s.weather] || "snow",
      weatherStyle: windList[s.wind] || "calm",
      intensityPct: s.density,
      solarRhythm: timeList[s.time] || "autoSolar",
      driftHeightPx: Math.max(4, Math.min(16, s.depth)),
      windowAccumulation: s.drifts,
      taskbarAccumulation: s.bar,
      slabSliding: s.slide,
      cursorSnowBrush: s.brush,
      iciclesAndShards: s.ice,
      icicleDrips: s.drip,
      cornerFrost: s.corners,
      stormCloud: s.storm,
      postRainRainbow: s.rainbow,
      holidayGarlands: s.lights,
      spruceTree: s.tree,
      holidayPolicy: holList[s.calendar] || "autoNewYear",
      inactiveFrostMode: frostList[s.focus] || "off",
      inactiveFrostDelaySec: s.delay,
      inactiveFrostOpacityPct: s.opacity,
      inactiveFrostDoodles: false,
      creatureScalePct: Math.max(80, Math.min(160, s.size)),
      ambientCadence: cadList,
      liveWeatherStyle: s.weather === 3,
      counts,
    },
  };
}
function renderWithoutSync(data) {
  hydrating = true;
  try {
    hydrateFromServer(data);
    render();
  } finally {
    hydrating = false;
  }
}
function scheduleLiveSync(delayMs = 120, extraPatch = null) {
  if (!IS_LIVE || hydrating) return;
  const seq = ++syncSeq;
  syncDirty = true;
  clearTimeout(syncTimer);
  const myTimer = setTimeout(async () => {
    if (syncTimer === myTimer) syncTimer = null;
    if (seq !== syncSeq) return;
    if (syncBusy) { if (seq === syncSeq) scheduleLiveSync(120, extraPatch); return; }
    syncBusy = true;
    try {
      const payload = extraPatch || buildLivePatch();
      const d = await apiFetch("PATCH", "/api/state", payload);
      if (seq !== syncSeq) return;
      const prevDirty = dirty;
      const prevSig = lastServerSig;
      const prevMonSig = lastMonitorSig;
      liveStatus = d.runtimeStatus || liveStatus;
      liveWeather = d.runtimeStatus?.liveWeather || liveWeather;
      dirty = !!d.hasActivePreview;
      if (d.preferences) paused = !!d.preferences.userPaused;
      applyPresetList(d);
      applyMonitorState(d);
      const nextSig = serverStateSig(d);
      const nextMonSig = monitorSig(d);
      if (!d.resolvedLanguage || d.resolvedLanguage === sys.language) lastServerSig = nextSig;
      const uiIdle = !anchor && !$("dialog")?.open && document.activeElement?.id !== "search";
      if (page !== 6 || nextMonSig === prevMonSig) lastMonitorSig = nextMonSig;
      else if (uiIdle) {
        lastMonitorSig = nextMonSig;
        render();
      }
      lastWeatherSig = weatherSig(liveWeather);
      syncDirty = false;
      if (prevDirty !== dirty || prevSig !== lastServerSig) header();
      updateLiveWeatherDom();
    } catch {
      if (seq === syncSeq) {
        syncDirty = false;
        notice(tr("toast.lostConnection"));
      }
    } finally {
      syncBusy = false;
    }
  }, delayMs);
  syncTimer = myTimer;
}
async function switchLivePreset(presetId) {
  cancelPendingSync();
  try {
    renderWithoutSync(await apiFetch("PATCH", "/api/state", { switchPresetId: presetId }));
  } catch {
    notice(tr("toast.switchPresetFailed"));
  }
}
async function switchLiveLanguage(code) {
  savedLanguagePref = code;
  cancelPendingSync();
  try {
    renderWithoutSync(await apiFetch("PATCH", "/api/state", { preferences: { language: code } }));
  } catch {
    notice(tr("toast.switchLangFailed"));
  }
}
async function reloadLivePacks() {
  cancelPendingSync();
  try {
    await apiFetch("POST", "/api/packs/reload");
    setTimeout(async () => {
      try {
        const d = await apiFetch("GET", "/api/state");
        renderWithoutSync(d);
        notice(tr("toast.packsReloaded", packs.length));
      } catch {}
    }, 1200);
  } catch {
    notice(tr("toast.packsReloadFailed"));
  }
}
async function detectLiveWeather() {
  cancelPendingSync();
  try {
    const d = await apiFetch("POST", "/api/weather/detect");
    renderWithoutSync(d);
    notice(tr("toast.detectStarted"));
  } catch {
    notice(tr("toast.detectFailed"));
  }
}
if (IS_LIVE) {
  let pingFailures = 0;
  let closedByEngine = false;
  const showShutdownScreen = () => {
    if (closedByEngine) return;
    closedByEngine = true;
    clearInterval(pollTimer);
    clearInterval(pingTimer);
    cancelAnimationFrame(frame);
    try {
      window.close();
    } catch {}
    const appEl = document.getElementById("app");
    if (appEl) {
      appEl.style.display = "grid";
      appEl.style.gridTemplate = "1fr / 1fr";
      appEl.style.placeItems = "center";
      appEl.innerHTML = `<div class="stack" style="text-align:center;gap:6px;padding:24px"><h1>Seasonify</h1><p class="hint">${esc(tr("shutdown.message"))}</p></div>`;
    }
  };
  apiFetch("GET", "/api/state")
    .then((d) => renderWithoutSync(d))
    .catch(() => render());
  const pollTimer = setInterval(async () => {
    if (syncBusy || syncTimer || syncDirty || closedByEngine) return;
    const seqAtStart = syncSeq;
    try {
      const d = await apiFetch("GET", "/api/state");
      if (seqAtStart !== syncSeq || syncBusy || syncTimer || syncDirty || closedByEngine) return;
      const nextServerSig = serverStateSig(d);
      const nextMonSig = monitorSig(d);
      const nextWeatherSig = weatherSig(d.runtimeStatus?.liveWeather || null);
      liveStatus = d.runtimeStatus || liveStatus;
      liveWeather = d.runtimeStatus?.liveWeather || liveWeather;
      const uiIdle = !anchor && !$("dialog")?.open && document.activeElement?.id !== "search";
      if (nextServerSig !== lastServerSig) {
        if (uiIdle) {
          renderWithoutSync(d);
          return;
        }
        paused = !!d.preferences?.userPaused;
        header();
        summary();
      }
      if (nextMonSig !== lastMonitorSig) {
        applyMonitorState(d);
        if (page === 6) {
          if (uiIdle) {
            renderWithoutSync(d);
            return;
          }
        } else {
          lastMonitorSig = nextMonSig;
        }
      }
      if (nextWeatherSig !== lastWeatherSig) {
        lastWeatherSig = nextWeatherSig;
        updateLiveWeatherDom();
      } else {
        summary();
      }
    } catch {}
  }, 2500);
  const pingTimer = setInterval(async () => {
    if (closedByEngine) return;
    try {
      const res = await fetch("/api/ping", {
        headers: { "X-Seasonify-Token": LIVE_TOKEN },
        cache: "no-store",
      });
      if (res.status === 503) {
        showShutdownScreen();
        return;
      }
      pingFailures = res.ok ? 0 : pingFailures + 1;
    } catch {
      pingFailures += 1;
    }
    if (pingFailures >= 2) showShutdownScreen();
  }, 1500);
} else {
  render();
}
