function setCount(e, n) {
  if (n) s.counts[e.id] = n;
  else delete s.counts[e.id];
}
document.addEventListener("click", (event) => {
  const button = event.target.closest("[data-do]");
  if (!button) return;
  const [a, b, c] = button.dataset.do.split(":"),
    i = Number(b);
  $("#toast").textContent = "";
  if (a === "cancel") return $("dialog").close();
  if (["save", "delete", "reset", "key"].includes(a)) return ask(a);
  if (a === "pause") {
    paused = !paused;
    header();
    summary();
    if (IS_LIVE) {
      if (syncTimer || syncDirty) scheduleLiveSync(0);
      else scheduleLiveSync(0, { paused });
    }
    return;
  }
  if (a === "open") return openMenu(button, b);
  if (a === "pick") {
    closeMenu();
    if (b === "preset") {
      current = +c;
      if (IS_LIVE && presetIds[current]) {
        void switchLivePreset(presetIds[current]);
        return;
      }
    } else if (b === "lang") {
      const code = button.dataset.code || availableLocales[+c]?.code || "en";
      if (IS_LIVE) {
        void switchLiveLanguage(code);
        return;
      }
      sys.language = code;
      if (typeof localizeCatalog === "function") localizeCatalog();
      render();
      return;
    } else if (b === "city") {
      savedCustomCity = "";
      s.city = +c;
      s.autoRegion = false;
      liveCountryCode = CITIES[s.city]?.cc || "US";
    } else {
      s[b] = +c;
    }
    render();
    changed();
    return;
  } else if (a === "github") {
    window.open("https://github.com/rizias/seasonify", "_blank", "noopener");
    return;
  } else if (a === "freeze") return preview(true);
  else if (a === "folder") {
    if (IS_LIVE) {
      void apiFetch("POST", "/api/packs/open-folder").catch(() => {});
      return notice(tr("toast.folderOpened"));
    }
    return;
  } else if (a === "reload") {
    if (IS_LIVE) {
      void reloadLivePacks();
      return;
    }
    return;
  } else if (a === "go") {
    page = i;
    render();
    return;
  } else if (a === "show") {
    pack = i;
    cat = 4;
    page = 4;
    query = "";
    render();
    return;
  } else if (a === "clear") {
    pack = -1;
    query = "";
    render();
    return;
  } else if (a === "set") {
    if (b === "cat") {
      cat = +c;
      pack = -1;
      render();
      return;
    } else if (b === "activity") s.activity = cadence[+c];
    else {
      s[b] = +c;
      if (b === "weather") {
        if (s.weather === 2) s.drifts = true;
        if (s.weather !== 0) s.slide = false;
      }
    }
  } else if (a === "toggle") {
    const st = state(b);
    st[b] = !st[b];
    if (b === "all") sys.monitors = sys.monitors.map((_, idx) => sys.all || idx === 0);
    if (b === "tree") {
      const spruce = entities.find((item) => item.entityId === "flora.spruce-tree");
      if (spruce) setCount(spruce, st[b] ? 1 : 0);
    }
    if (["lights", "tree"].includes(b) && st[b] && s.calendar === 2) {
      s.calendar = 1;
      notice(tr("toast.decorAlways"));
    }
    if (page === 3 && b === "doodles") {
      render();
      changed();
      return;
    }
  } else if (a === "monitor") {
    if (sys.monitors[i] && monitors() === 1) return notice(tr("toast.keepOneMonitor"));
    sys.monitors[i] = !sys.monitors[i];
    sys.all = sys.monitors.every(Boolean);
  } else if (a === "locate") {
    if (IS_LIVE) {
      void detectLiveWeather();
      return;
    }
    s.city = 0;
  } else if (["one", "off", "enable"].includes(a)) {
    const list = b === undefined ? filtered() : members(i);
    if (!list.length) return;
    const n = a === "off" || (a === "enable" && list.some(amount)) ? 0 : 1;
    list.forEach((e) => setCount(e, n));
  } else {
    const e = entities[i];
    if (!e) return;
    const n = amount(e),
      value = n === "auto" ? allocation().actual[i] : n;
    setCount(
      e,
      a === "flip"
        ? n
          ? 0
          : 1
        : a === "auto"
          ? n === "auto"
            ? 0
            : "auto"
          : a === "more"
            ? Math.min(20, value + 1)
            : Math.max(0, value - 1),
    );
    const hasSeasonalTree = entities.some((item) => item.entityId === "flora.seasonal-tree" && amount(item));
    if (amount(e) && e.entityId === "forest.woodpecker" && !hasSeasonalTree && !s.tree)
      notice(tr("toast.woodpeckerNoTree"));
    if (amount(e) && e.entityId === "vehicle.winter-snowplow" && !s.bar)
      notice(tr("toast.plowNoTaskbar"));
    changed();
    results();
    return;
  }
  render();
  changed();
});
