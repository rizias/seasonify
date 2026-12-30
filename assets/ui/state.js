const root = document.documentElement;
if (!getComputedStyle(document.documentElement).getPropertyValue("--background").trim()) {
  Object.entries({
    background: "#10161f",
    card: "#192331",
    "card-border": "#2b394a",
    border: "#344355",
    foreground: "#f0f5fc",
    "muted-foreground": "#acbdd1",
    primary: "#93dbfa",
    "primary-foreground": "#092438",
    success: "#86e4bd",
    warning: "#ffcf89",
    error: "#ffa7ab",
  }).forEach(([key, value]) => root.style.setProperty("--" + key, value));
}

"use strict";
const $ = (s) => document.querySelector(s),
  esc = (s) =>
    String(s).replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll('"', "&quot;");
const CITIES = [
  { name: "London", cc: "GB" },
  { name: "New York", cc: "US" },
  { name: "Berlin", cc: "DE" },
  { name: "Tokyo", cc: "JP" },
  { name: "Moscow", cc: "RU" },
];
let packs = [];
let entities = [];
let presets = [];
let savedCustomCity = "";
let localeStrings = {};
let builtinPresetNames = {};
let availableLocales = [];
const defaults = () => ({
  all: true,
  monitors: [true],
  fullscreen: true,
  capture: false,
  battery: false,
  start: false,
  persist: true,
  language: "en",
  limit: 512,
});
function defaultScene() {
  return {
    weather: 0,
    density: 55,
    wind: 0,
    time: 0,
    city: 0,
    provider: 0,
    drifts: true,
    depth: 12,
    bar: false,
    slide: false,
    brush: true,
    ice: false,
    drip: false,
    corners: false,
    storm: false,
    rainbow: false,
    lights: false,
    tree: false,
    autoRegion: true,
    calendar: 2,
    focus: 0,
    delay: 15,
    opacity: 65,
    doodles: false,
    size: 100,
    activity: "moderate",
    counts: {},
  };
}
let s = defaultScene(),
  sys = defaults(),
  current = 0,
  dirty = false,
  paused = false,
  page = 0,
  cat = 0,
  pack = -1,
  query = "",
  timer,
  frame,
  hasKey = false;
function tr(key, ...args) {
  let text = Object.hasOwn(localeStrings, key) ? localeStrings[key] : key;
  for (let i = 0; i < args.length; i++) {
    text = text.replaceAll("{" + i + "}", String(args[i]));
  }
  return text;
}
const pages = () => [
  tr("nav.weather"),
  tr("nav.windowEffects"),
  tr("nav.holidays"),
  tr("nav.focus"),
  tr("nav.residents"),
  tr("nav.packs"),
  tr("nav.monitors"),
  tr("nav.system"),
];
const icons = [
  "M7 18a5 5 0 1 1 2-9 6 6 0 0 1 11 3 3 3 0 0 1 0 6ZM4 5l1 1M10 2v2M2 11h1",
  "M5 4h14q3 0 3 3v10q0 3-3 3H5q-3 0-3-3V7q0-3 3-3ZM2 9h20M6 6.5h.2M9 6.5h.2",
  "M20 12v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8M2 7h20v5H2ZM12 22V7M12 7H8.5a2.5 2.5 0 1 1 0-5C11 2 12 7 12 7ZM12 7h3.5a2.5 2.5 0 1 0 0-5C13 2 12 7 12 7Z",
  "M9 3H3v6m12-6h6v6M3 15v6h6m12-6v6h-6M7 8h10v8H7Z",
  "M2 19q5-2 8-11 5-9 10 0l3 1-4 2Q17 22 2 19Zm3-3 7-3m4-6h.1",
  "M3 7l9-5 9 5v10l-9 5-9-5ZM3 7l9 5 9-5m-9 5v10M8 5l9 5",
  "M2 4h20v13H2ZM12 17v4m-5 0h10",
  "M3 6h5m5 0h8M3 17h10m5 0h3M8 4h5v4H8Zm5 11h5v4h-5Z",
  "",
  "M6 9l6 6 6-6",
  "M5 12l5 5L20 7",
  "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM3 12h18M12 3a13 13 0 0 1 0 18M12 3a13 13 0 0 0 0 18",
  "M12 2a10 10 0 0 0-3.2 19.5c.5.1.7-.2.7-.5v-1.7c-2.8.6-3.4-1.3-3.4-1.3-.5-1.1-1.1-1.5-1.1-1.5-.9-.6.1-.6.1-.6 1 .1 1.5 1 1.5 1 .9 1.5 2.4 1.1 3 .8.1-.7.3-1.1.6-1.4-2.2-.2-4.6-1.1-4.6-4.9 0-1.1.4-2 1-2.7-.1-.3-.4-1.3.1-2.7 0 0 .8-.3 2.8 1a9.5 9.5 0 0 1 5 0c1.9-1.3 2.8-1 2.8-1 .5 1.4.2 2.4.1 2.7.6.7 1 1.6 1 2.7 0 3.8-2.3 4.7-4.6 4.9.4.3.7.9.7 1.9V21c0 .3.2.6.7.5A10 10 0 0 0 12 2Z",
];
function crystalLogo(n = 22) {
  let arms = "";
  for (let k = 0; k < 6; k++) {
    const deg = k * 60;
    arms += `<g transform="rotate(${deg} 12 12)"><line x1="12" y1="12" x2="12" y2="2.6"/><polyline points="9.6,5.8 12,8.1 14.4,5.8"/><polyline points="10.2,3.9 12,5.6 13.8,3.9"/></g>`;
  }
  return `<svg width="${n}" height="${n}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true">${arms}<circle cx="12" cy="12" r="2.2" fill="none"/></svg>`;
}
const weatherIcons = [
  '<path d="M12 3v18M4.2 7.5l15.6 9M19.8 7.5l-15.6 9"/><circle cx="12" cy="12" r="2"/>',
  '<path d="M7 15a4 4 0 1 1 1.2-7.8A5 5 0 0 1 17.5 9a3.5 3.5 0 0 1-.5 6.9M9 18l-1 3M13 18l-1 3M17 18l-1 3"/>',
  '<path d="M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10ZM2 21c0-3 1.85-5.36 5.08-6"/>',
  '<path d="M12 21s-6-5.3-6-10a6 6 0 1 1 12 0c0 4.7-6 10-6 10Z"/><circle cx="12" cy="11" r="2.2"/>',
  '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
];
const wIcon = (i, n = 16) =>
  i === 0
    ? crystalLogo(n)
    : `<svg width="${n}" height="${n}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true">${weatherIcons[i]}</svg>`;
const icon = (i, n = 18) =>
  i === 8
    ? crystalLogo(n)
    : i === 12
      ? `<svg width="${n}" height="${n}" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="${icons[i]}"/></svg>`
      : `<svg width="${n}" height="${n}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true"><path d="${icons[i]}"/></svg>`;
const btn = (a, label, cls = "", attrs = "") =>
  `<button type="button" class="${cls}" data-do="${a}" ${attrs}>${label}</button>`;
const state = (k) => (Object.hasOwn(sys, k) ? sys : s);
const sw = (a, v, label) =>
  btn(
    a,
    '<span class="ui-switch-thumb"></span>',
    "ui-switch",
    `role="switch" aria-label="${esc(label)}" aria-checked="${!!v}"`,
  );
const line = (label, a, v) => `<label class="line">${label}${sw(a, v, label)}</label>`;
const toggle = (k, key) => line(tr(key), "toggle:" + k, state(k)[k]);
const range = (k, title, min, max, u = "%") =>
  `<label class="range"><span class="row">${title}<output class="push">${state(k)[k]} ${u}</output></span><input type="range" min="${min}" max="${max}" value="${state(k)[k]}" data-key="${k}" data-unit="${u}"></label>`;
const cadence = ["rare", "moderate", "frequent"];
const group = (key, list, selected = s[key], disabled = false) =>
  `<div class="group ${disabled ? "muted" : ""}">${list.map((label, i) => btn("set:" + key + ":" + i, label, "", `aria-pressed="${selected === i}" ${disabled ? "disabled" : ""}`)).join("")}</div>`;
const notice = (msg) => {
  clearTimeout(timer);
  $("#toast").textContent = msg;
  timer = setTimeout(() => ($("#toast").textContent = ""), 2400);
};
const monitors = () => sys.monitors.filter(Boolean).length;
function liveWeatherKind() {
  if (!liveWeather) return 0;
  const code = Number(liveWeather.weatherCode);
  if (Number.isFinite(code) && code > 0) {
    if (
      (code >= 51 && code <= 67) ||
      (code >= 80 && code <= 82) ||
      (code >= 95 && code <= 99) ||
      (code >= 200 && code <= 531)
    ) {
      return 1;
    }
    if ((code >= 71 && code <= 77) || code === 85 || code === 86 || (code >= 600 && code <= 622)) {
      return 0;
    }
  }
  return liveWeather.mappedStyle === "thaw" ? 1 : 0;
}
const kind = () => (s.weather === 3 ? liveWeatherKind() : s.weather);
const weatherNames = () => [
  tr("weather.modeSnow"),
  tr("weather.modeRain"),
  tr("weather.modeLeaves"),
  tr("weather.modeLocal"),
  tr("weather.modeOff"),
];
const names = () =>
  presets.map((name, i) => {
    const id = presetIds[i];
    if (id && Object.hasOwn(builtinPresetNames, id)) return builtinPresetNames[id];
    if (name === "My scene") return tr("preset.myScene");
    return name;
  });
const packNames = () => packs;
const menus = () => ({
  preset: names(),
  city: [
    tr("city.london"),
    tr("city.newYork"),
    tr("city.berlin"),
    tr("city.tokyo"),
    tr("city.moscow"),
  ],
  provider: [tr("weather.providerOpenMeteo"), tr("weather.providerOwm")],
  focus: [tr("focus.modeOff"), tr("focus.modeOther"), tr("focus.modeAll")],
  lang: availableLocales.map((l) => `${l.nativeName} (${String(l.code).toUpperCase()})`),
});
const selected = (k) =>
  k === "preset"
    ? dirty
      ? -1
      : current
    : k === "city" && !s.autoRegion && savedCustomCity
      ? -1
      : k === "lang"
        ? Math.max(
            0,
            availableLocales.findIndex((l) => l.code === sys.language),
          )
        : s[k];
function trigger(k, width) {
  const list = menus()[k];
  const label =
    k === "city" && !s.autoRegion && savedCustomCity
      ? savedCustomCity
      : (list[selected(k)] ?? tr("header.modifiedScene"));
  return btn(
    "open:" + k,
    "<span>" + esc(label) + "</span>" + icon(9, 14),
    "trigger",
    `style="width:${width}px" aria-haspopup="listbox" aria-expanded="false" title="${esc(label)}"`,
  );
}
function langTrigger() {
  const code = String(sys.language || "en").toUpperCase();
  return btn(
    "open:lang",
    icon(11, 14) + "<span>" + esc(code) + "</span>" + icon(9, 12),
    "trigger lang-trigger",
    `aria-haspopup="listbox" aria-expanded="false" aria-label="${esc(tr("header.languageAria"))}" title="${esc(tr("header.languageAria"))}"`,
  );
}
const menu = $(".menu");
let anchor = null;
function closeMenu(restore = false) {
  if (!anchor) return;
  anchor.setAttribute("aria-expanded", "false");
  if (restore) anchor.focus();
  anchor = null;
  menu.hidden = true;
}
function openMenu(el, k) {
  const same = el === anchor;
  closeMenu();
  if (same) return;
  anchor = el;
  anchor.setAttribute("aria-expanded", "true");
  const r = el.getBoundingClientRect();
  const extra = k === "lang" ? `<div class="menu-note">${esc(tr("header.langHint"))}</div>` : "";
  menu.innerHTML =
    menus()
      [k].map((label, i) => {
        const codeAttr = k === "lang" ? ` data-code="${esc(availableLocales[i]?.code || "")}"` : "";
        return btn(
          "pick:" + k + ":" + i,
          esc(label) + (selected(k) === i ? icon(10, 14) : ""),
          "",
          `role="option" aria-selected="${i === selected(k)}"${codeAttr}`,
        );
      })
      .join("") + extra;
  menu.style.minWidth = (k === "lang" ? 196 : r.width) + "px";
  const menuW = Math.max(r.width, k === "lang" ? 196 : 0);
  const left = k === "lang" ? Math.max(8, r.right - menuW) : r.left;
  menu.style.left = left + "px";
  menu.style.top = r.bottom + 4 + "px";
  menu.hidden = false;
  (menu.querySelector("[aria-selected=true]") || menu.firstElementChild)?.focus();
}
document.addEventListener("pointerdown", (e) => {
  if (anchor && !menu.contains(e.target) && !anchor.contains(e.target)) closeMenu();
});
document.addEventListener("keydown", (e) => {
  if (!anchor) return;
  if (e.key === "Escape" || e.key === "Tab") closeMenu(true);
  else if (["ArrowDown", "ArrowUp"].includes(e.key)) {
    e.preventDefault();
    const items = [...menu.querySelectorAll('[role="option"]')];
    if (!items.length) return;
    items[
      (items.indexOf(document.activeElement) + (e.key === "ArrowDown" ? 1 : -1) + items.length) %
        items.length
    ].focus();
  }
});
const amount = (e) => s.counts[e.id] ?? 0;

function allocation() {
  let remaining = sys.limit,
    wanted = 0;
  const actual = {};
  for (const e of entities
    .filter(amount)
    .sort((a, b) => Number(amount(a) === "auto") - Number(amount(b) === "auto"))) {
    const n = amount(e) === "auto" ? Number(!e.summer) : amount(e);
    wanted += n;
    actual[e.id] = Math.min(n, remaining);
    remaining -= actual[e.id];
  }
  return { actual, wanted, total: sys.limit - remaining };
}
const isCustomPreset = () => (IS_LIVE ? !presetBuiltIn[current] : false);
