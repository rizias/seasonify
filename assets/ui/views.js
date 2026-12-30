function header() {
  $("header").innerHTML =
    `<div class="brand">${icon(8, 22)}Seasonify</div>${trigger("preset", isCustomPreset() ? 176 : 204)}${btn("save", esc(tr("header.saveAs")))}${isCustomPreset() ? btn("delete", esc(tr("header.delete")), "quiet bad") : ""}${btn("reset", esc(tr("header.reset")), "quiet push")}${langTrigger()}${btn("pause", esc(paused ? tr("header.resume") : tr("header.pause")), "primary")}`;
}
function activeWeatherLabel() {
  const k = kind();
  if (s.weather === 3) {
    const resolved = liveWeather && liveWeather.resolvedCity ? String(liveWeather.resolvedCity) : "";
    const cityName =
      resolved ||
      (s.autoRegion
        ? tr("weather.modeLocal")
        : savedCustomCity || menus().city[s.city] || CITIES[s.city]?.name || "");
    return cityName + " · " + weatherNames()[k];
  }
  return weatherNames()[k];
}
function summary() {
  const { total } = allocation();
  const k = kind();
  const coverTag =
    k === 0 && s.drifts
      ? tr("footer.drifts")
      : k === 2 && s.drifts
        ? tr("footer.leavesOnWindows")
        : "";
  const features = [
    !s.density || k === 4 ? weatherNames()[4] : weatherNames()[k] + " " + s.density + "%",
    coverTag,
    s.focus === 2 || (s.focus && monitors() > 1) ? tr("footer.focus") : "",
    s.lights || s.tree ? tr("footer.newYear") : "",
  ].filter(Boolean);
  const liveCount = IS_LIVE && liveStatus ? Number(liveStatus.liveEntities ?? total) : total;
  $("footer").innerHTML =
    `<b>${esc(tr("footer.nowOnScreen"))}</b><span class="${paused ? "warn" : "good"}">●</span>${esc(paused ? tr("footer.paused") : features.join(" · "))}<span class="push accent">${esc(tr("footer.objects"))}: ${paused ? 0 : liveCount}</span><span>${esc(tr("footer.monitors"))}: ${monitors()}</span>`;
}
function stage(height, banner = "") {
  const pill =
    page === 0
      ? `<span class="stage-pill"><i></i>${esc(tr("weather.activePrefix"))}${esc(activeWeatherLabel())}</span>`
      : "";
  return `<div class="stage" style="height:${height}px"><canvas width="1426" height="${height * 2}" aria-label="${esc(pages()[page])}"></canvas>${pill}${banner}</div>`;
}
function buildLiveWeatherSummary() {
  const providerLabel = s.provider && hasKey ? "OpenWeatherMap" : "Open-Meteo";
  if (liveWeather && liveWeather.errorMessage) {
    return { cls: "warn", text: esc(liveWeather.errorMessage) };
  }
  if (
    liveWeather &&
    liveWeather.resolvedCity &&
    (typeof liveWeather.temperatureC === "number" || liveWeather.conditionLabel)
  ) {
    const tempPart =
      typeof liveWeather.temperatureC === "number"
        ? `${liveWeather.temperatureC > 0 ? "+" : ""}${liveWeather.temperatureC} °C`
        : "";
    const condPart = [liveWeather.conditionLabel || "", tempPart].filter(Boolean).join(", ");
    return {
      cls: "good",
      text: `${esc(liveWeather.resolvedCity)}${condPart ? " · " + esc(condPart) : ""} · ${providerLabel}`,
    };
  }
  if (s.weather === 3) {
    return { cls: "hint", text: esc(tr("weather.statusPending")) + " · " + providerLabel };
  }
  return { cls: "hint", text: esc(tr("weather.statusManual")) };
}
function weatherView() {
  const city = s.weather === 3,
    rain = kind() === 1 || city,
    none = kind() === 4;
  const wind =
    [
      [tr("weather.windCalm"), tr("weather.windWind"), tr("weather.windBlizzard")],
      [tr("weather.windCalm"), tr("weather.windWind"), tr("weather.windHeavyRain")],
      [tr("weather.windCalm"), tr("weather.windBreeze"), tr("weather.windGusts")],
    ][kind()] || [tr("weather.windCalm"), tr("weather.windWind")];
  const cards = weatherNames()
    .map((label, i) => {
      const on = s.weather === i;
      return `<button type="button" class="w-card" role="radio" aria-checked="${on}" data-do="set:weather:${i}"><span class="w-card-top">${wIcon(i, 16)}<span class="w-card-dot"></span></span><span class="w-card-label" title="${esc(label)}">${esc(label)}</span></button>`;
    })
    .join("");
  const weatherSummary = buildLiveWeatherSummary();
  const cityCard = city
    ? `<div class="box" style="padding:7px 12px;display:flex;flex-direction:column;gap:4px">
        <div class="row" style="gap:10px;align-items:flex-end">
          <div><span class="field-label">${esc(tr("weather.cityLabel"))}</span><div class="row" style="gap:6px">${trigger("city", 150)}${btn("locate", esc(tr("weather.detectBtn")))}</div></div>
          <div><span class="field-label">${esc(tr("weather.serviceLabel"))}</span><div class="row" style="gap:6px">${trigger("provider", 218)}${s.provider ? btn("key", esc(hasKey ? tr("weather.changeKey") : tr("weather.enterKey"))) : ""}</div></div>
          <small class="${s.provider && !hasKey ? "warn" : "good"} push" style="padding-bottom:8px;white-space:nowrap">${s.provider && !hasKey ? esc(tr("weather.noKeyHint")) : ""}</small>
        </div>
        <small id="weather-live-summary" class="${weatherSummary.cls}">${weatherSummary.text}</small>
      </div>`
    : "";
  const timeLabels = [tr("weather.timeAuto"), tr("weather.timeDay"), tr("weather.timeNight")];
  const bottom = none
    ? `<div class="cols">
        <div class="box stack" style="gap:6px;justify-content:center">
          <h2>${esc(tr("weather.precipOffTitle"))}</h2>
          <small>${esc(tr("weather.precipOffDesc"))}</small>
        </div>
        <div class="box stack" style="gap:8px"><h2>${esc(tr("weather.timeTitle"))}</h2>${group("time", timeLabels)}</div>
      </div>`
    : `<div class="cols">
        <div class="box stack" style="gap:5px;padding:8px 12px">${range("density", tr("weather.density"), 0, 100)}<h2>${esc(tr("weather.windTitle"))}</h2>${group("wind", wind, s.wind)}</div>
        <div class="box stack" style="gap:6px;padding:8px 12px"><h2>${esc(tr("weather.timeTitle"))}</h2>${group("time", timeLabels)}<small>${esc(tr("weather.timeHint"))}</small></div>
      </div>
      ${rain ? `<div class="cols box" style="padding:0 12px;min-height:36px">${toggle("storm", "weather.storm")}${toggle("rainbow", "weather.rainbow")}</div>` : ""}`;
  return `<div class="stack" style="gap:7px">
    <div class="weather-label"><span>${esc(tr("weather.activeMode"))}</span></div>
    <div class="weather-radios" role="radiogroup" aria-label="${esc(tr("weather.activeMode"))}">${cards}</div>
    ${cityCard}
    ${stage(city ? 92 : rain && !none ? 182 : none ? 242 : 226)}
    ${bottom}
  </div>`;
}
function lineOpt(label, a, v, disabled) {
  return `<label class="line ${disabled ? "disabled" : ""}">${label}${btn(a, '<span class="ui-switch-thumb"></span>', "ui-switch", `role="switch" aria-label="${esc(label)}" aria-checked="${!!(v && !disabled)}" ${disabled ? "disabled" : ""}`)}</label>`;
}
function stageBannerHtml() {
  const k = kind();
  if (k === 1)
    return `<div class="stage-banner"><span>${esc(tr("effects.bannerRain"))}</span>${btn("set:weather:0", esc(tr("effects.switchToSnow")))}</div>`;
  if (k === 2)
    return `<div class="stage-banner"><span>${esc(tr("effects.bannerLeaves"))}</span>${btn("set:weather:0", esc(tr("effects.switchToSnow")))}</div>`;
  if (k === 4)
    return `<div class="stage-banner"><span>${esc(tr("effects.bannerOff"))}</span>${btn("set:weather:0", esc(tr("effects.switchToSnow")))}</div>`;
  return "";
}
function snowView() {
  const k = kind(),
    isSnow = k === 0,
    isLeaves = k === 2,
    isRain = k === 1,
    canCover = isSnow || isLeaves;
  const leftTitle = isLeaves ? tr("effects.leftLeaves") : tr("effects.leftSnow");
  const driftLabel = isLeaves ? tr("effects.driftLeaves") : tr("effects.driftSnow");
  const barLabel = isLeaves ? tr("effects.barLeaves") : tr("effects.barSnow");
  const depthLabel = isLeaves ? tr("effects.depthLeaves") : tr("effects.depthSnow");
  return `<div class="stack">
    ${stage(194, stageBannerHtml())}
    <div class="cols">
      <div class="box">
        <h2>${esc(leftTitle)}</h2>
        ${lineOpt(driftLabel, "toggle:drifts", s.drifts, !canCover)}
        <div class="${canCover && s.drifts ? "" : "muted"}">${range("depth", depthLabel, 4, 16, "px")}</div>
        ${lineOpt(barLabel, "toggle:bar", s.bar, !canCover)}
        ${lineOpt(tr("effects.slide"), "toggle:slide", s.slide, !isSnow)}
        ${lineOpt(tr("effects.brush"), "toggle:brush", s.brush, !canCover)}
      </div>
      <div class="box">
        <h2>${esc(tr("effects.rightTitle"))}</h2>
        ${lineOpt(tr("effects.icicles"), "toggle:ice", s.ice, !isSnow)}
        ${lineOpt(tr("effects.drips"), "toggle:drip", s.drip, !(isSnow || isRain))}
        ${lineOpt(tr("effects.corners"), "toggle:corners", s.corners, false)}
        <br>
        ${
          isRain
            ? btn("go:0", esc(tr("effects.rainLink")), "quiet accent")
            : `<small>${esc(isSnow ? tr("effects.hintSnow") : isLeaves ? tr("effects.hintLeaves") : tr("effects.hintOff"))}</small>`
        }
      </div>
    </div>
  </div>`;
}
function holidayView() {
  return `<div class="stack">
    <h1>${esc(pages()[2])}</h1>
    <div class="box stack">
      <h2>${esc(tr("holidays.policyTitle"))}</h2>
      ${group("calendar", [tr("holidays.byCalendar"), tr("holidays.always"), tr("holidays.off")])}
    </div>
    <div class="box stack" style="gap:4px">
      <div class="row"><h2>${esc(tr("holidays.winterTitle"))}</h2><small class="push">${esc(tr("holidays.winterDates"))}</small></div>
      <div>${toggle("lights", "holidays.lights")}${toggle("tree", "holidays.tree")}</div>
      <small>${esc(tr("holidays.manualHint"))}</small>
    </div>
    <small>${esc(tr("holidays.packsHint"))}</small>
  </div>`;
}
function focusView() {
  return `<div class="stack" style="gap:8px"><h1>${esc(tr("focus.title"))}</h1><div class="row">${esc(tr("focus.area"))}<div class="push">${trigger("focus", 520)}</div></div>
<canvas class="focus-canvas" width="1426" height="428" aria-label="${esc(pages()[3])}"></canvas>
<div class="row"><small id="status"></small>${btn("freeze", esc(tr("focus.restore")), "push")}</div>
<div class="cols">${range("delay", tr("focus.delay"), 3, 120, tr("focus.sec"))}${range("opacity", tr("focus.opacity"), 15, 95)}</div></div>`;
}
function catalog() {
  const birdTotal = entities.filter((e) => e.c === 0).length;
  return `<div class="stack" style="gap:6px">${group("cat", [tr("residents.catBirds", birdTotal), tr("residents.catTale"), tr("residents.catAnimals"), tr("residents.catProps"), tr("residents.catAll")], cat)}
<div class="row"><input type="search" id="search" style="flex:1;height:30px" placeholder="${esc(tr("residents.searchPlaceholder"))}" value="${esc(query)}">${pack >= 0 ? btn("clear", esc(tr("residents.packFilter", packNames()[pack] || "")), "accent", 'style="height:30px;font-size:12px"') : ""}${btn("one", esc(tr("residents.oneEach")), "", 'style="height:30px"')}${btn("off", esc(tr("residents.turnAllOff")), "", 'style="height:30px"')}</div>
<div class="row"><small>${esc(tr("residents.hint"))}</small><small class="push accent">${esc(tr("residents.scope"))}</small></div>
<div id="results"></div>
<div class="row" style="font-size:12px"><label class="row">${esc(tr("residents.size"))}<input style="width:95px" type="range" min="80" max="160" value="${s.size}" data-key="size" data-unit="%"><output style="width:43px">${s.size} %</output></label><span class="push">${esc(tr("residents.frequency"))}</span>${group("activity", [tr("residents.freqRare"), tr("residents.freqModerate"), tr("residents.freqFrequent")], cadence.indexOf(s.activity))}</div></div>`;
}
function results() {
  const node = $("#results"),
    scroll = node.scrollTop,
    { actual } = allocation();
  node.innerHTML =
    filtered()
      .map((e) => {
        const n = amount(e),
          a = esc(e.name),
          auto = n === "auto",
          id = e.id;
        const badge = e.summer
          ? auto
            ? tr("residents.summerInactive")
            : n
              ? tr("residents.manualEnabled")
              : tr("residents.summerSpecies")
          : "";
        return `<div class="item ${n ? "on" : ""}">${btn("flip:" + id, `<span class="dot"></span><span>${a}${badge ? "<small>" + esc(badge) + "</small>" : ""}</span>`, "name", `role="checkbox" aria-checked="${!!n}" title="${esc(packNames()[e.p] || "")}"`)}
${btn("auto:" + id, esc(tr("residents.auto")), "", `aria-pressed="${auto}" aria-label="${esc(tr("residents.auto"))}: ${a}"`)}
${btn("less:" + id, "−", "step", `aria-label="${esc(tr("residents.decrease"))}: ${a}" ${!n ? "disabled" : ""}`)}<span class="num ${n ? "accent" : "hint"}">${auto ? actual[id] : n}</span>${btn("more:" + id, "+", "step", `aria-label="${esc(tr("residents.increase"))}: ${a}" ${n === 20 ? "disabled" : ""}`)}</div>`;
      })
      .join("") || `<small>${esc(tr("residents.noMatches"))}</small>`;
  node.scrollTop = scroll;
}
function manager() {
  return `<div class="row">${btn("folder", esc(tr("packs.openFolder")), "primary")}${btn("reload", esc(tr("packs.reload")))}</div>
<div class="row" style="height:40px"><h2>${esc(tr("packs.installed", packs.length))}</h2><small class="push">${esc(tr("packs.availableHint"))}</small></div>
${packs
  .map((_, i) => {
    const title = packNames()[i],
      list = members(i),
      n = list.filter(amount).length,
      isBuiltIn = packMeta[i] ? !!packMeta[i].builtIn : false;
    return `<div class="pack">${btn("show:" + i, esc(title), "name accent")}<small>${esc(isBuiltIn ? tr("packs.builtIn") : tr("packs.external"))}</small><span class="${n ? "good" : "hint"}">${esc(tr("packs.countOf", n, list.length))}</span>${btn("show:" + i, esc(tr("packs.pickSpecies")))}${btn("off:" + i, esc(tr("residents.turnAllOff")), "", n ? "" : "disabled")}</div>`;
  })
  .join("")}<small>${esc(tr("packs.footerHint"))}</small>`;
}
function displays() {
  return `<div class="stack"><h1>${esc(pages()[6])}</h1><div class="box">${toggle("all", "monitors.all")}${sys.monitors
    .map((v, i) => {
      const m = liveStatus?.monitors?.[i];
      const label = m
        ? `${esc(m.friendlyName)} (${m.widthPx}×${m.heightPx}, ${m.scalePct}%)`
        : esc(tr("monitors.fallback", String(i + 1)));
      return line(label, "monitor:" + i, v);
    })
    .join("")}</div><p>${esc(tr("monitors.hint"))}</p><div class="row">${btn("go:3", esc(tr("monitors.previewFocus")))}</div></div>`;
}
function system() {
  return `<div class="stack"><h1>${esc(pages()[7])}</h1><div class="box">${toggle("fullscreen", "system.fullscreen")}${toggle("capture", "system.capture")}${toggle("battery", "system.battery")}${toggle("start", "system.start")}${toggle("persist", "system.persist")}${range("limit", tr("system.limit"), 64, 2048, "")}</div><small>${esc(tr("system.hint"))}</small></div>`;
}
function changed() {
  header();
  summary();
  scheduleLiveSync(120);
}
function render() {
  closeMenu();
  cancelAnimationFrame(frame);
  root.lang = sys.language;
  document.title = "Seasonify | " + tr("app.title");
  const headings = {
    0: tr("nav.groupScene"),
    4: tr("nav.groupWorld"),
    6: tr("nav.groupDevice"),
  };
  $("aside").innerHTML =
    pages()
      .map(
        (name, i) =>
          (headings[i] ? "<small>" + esc(headings[i]) + "</small>" : "") +
          btn("go:" + i, icon(i) + esc(name), "", i === page ? 'aria-current="page"' : ""),
      )
      .join("") +
    `<div class="aside-footer">${btn("github", icon(12, 16) + "GitHub", "quiet github-btn", `aria-label="GitHub"`)}<span class="app-ver" title="Seasonify">v${esc(appVersion)}</span></div>`;
  $("main").innerHTML = [
    weatherView,
    snowView,
    holidayView,
    focusView,
    catalog,
    manager,
    displays,
    system,
  ][page]();
  if (page === 4) results();
  if (page === 3) preview();
  if (page < 2) simulate();
  header();
  summary();
}
let mode;
function ask(action) {
  mode = action;
  const input = $("dialog input");
  const [title, desc, submit] = {
    save: [tr("dialog.saveTitle"), tr("dialog.saveDesc"), tr("dialog.saveBtn")],
    delete: [
      tr("dialog.deleteTitle"),
      tr("dialog.deleteDesc", names()[current] || ""),
      tr("dialog.deleteBtn"),
    ],
    reset: [tr("dialog.resetTitle"), tr("dialog.resetDesc"), tr("dialog.resetBtn")],
    key: [tr("dialog.keyTitle"), tr("dialog.keyDesc"), tr("dialog.keyBtn")],
  }[action];
  $("dialog h2").textContent = title;
  $("dialog p").textContent = desc;
  $("dialog .primary").textContent = submit;
  $("dialog [data-do]").textContent = tr("dialog.cancel");
  input.disabled = input.hidden = !["save", "key"].includes(action);
  input.type = action === "key" ? "password" : "text";
  input.value = "";
  input.setAttribute("aria-label", title);
  $("dialog span").textContent = "";
  $("dialog").showModal();
}
$("#form").onsubmit = (e) => {
  e.preventDefault();
  const input = $("dialog input"),
    value = input.value.trim();
  if (!input.disabled && !value) {
    $("dialog span").textContent = tr("dialog.emptyError");
    return;
  }
  if (mode === "save") {
    if (names().some((n) => norm(n) === norm(value))) {
      $("dialog span").textContent = tr("dialog.duplicateError");
      return;
    }
    input.value = "";
    $("dialog").close();
    cancelPendingSync();
    void apiFetch("POST", "/api/presets", { action: "create", name: value })
      .then((d) => {
        renderWithoutSync(d);
        notice(tr("toast.presetSaved"));
      })
      .catch(() => notice(tr("toast.presetSaveFailed")));
    return;
  } else if (mode === "delete") {
    const delId = presetIds[current];
    if (!delId) return;
    input.value = "";
    $("dialog").close();
    cancelPendingSync();
    void apiFetch("POST", "/api/presets", { action: "delete", presetId: delId })
      .then((d) => {
        renderWithoutSync(d);
        notice(tr("toast.presetDeleted"));
      })
      .catch(() => notice(tr("toast.presetDeleteFailed")));
    return;
  } else if (mode === "reset") {
    input.value = "";
    $("dialog").close();
    cancelPendingSync();
    void apiFetch("POST", "/api/reset")
      .then((d) => {
        page = 0;
        renderWithoutSync(d);
        notice(tr("toast.settingsReset"));
      })
      .catch(() => notice(tr("toast.settingsResetFailed")));
    return;
  } else {
    input.value = "";
    $("dialog").close();
    cancelPendingSync();
    void apiFetch("POST", "/api/weather/key", { apiKey: value })
      .then((d) => {
        savedApiKey = value;
        hasKey = !!value;
        renderWithoutSync(d);
        notice(tr("toast.keySaved"));
      })
      .catch(() => notice(tr("toast.keySaveFailed")));
    return;
  }
};
document.addEventListener("input", (e) => {
  const el = e.target,
    k = el.dataset.key;
  if (el.id === "search") {
    query = el.value;
    if (query && pack < 0 && cat !== 4) {
      cat = 4;
      for (const button of document.querySelectorAll('[data-do^="set:cat:"]'))
        button.setAttribute("aria-pressed", button.dataset.do === "set:cat:4");
    }
    results();
    return;
  }
  if (el.type !== "range") return;
  state(k)[k] = +el.value;
  el.parentElement.querySelector("output").textContent = el.value + " " + el.dataset.unit;
  changed();
  if (page === 3) preview(k === "opacity");
});
