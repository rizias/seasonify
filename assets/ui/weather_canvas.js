function simulate() {
  const canvas = $("canvas"),
    g = canvas.getContext("2d"),
    W = 713,
    H = canvas.height / 2,
    effects = page === 1;
  const sin = Math.sin,
    cos = Math.cos,
    pi = Math.PI;
  const particles = Array.from({ length: 220 }, () => ({
    x: Math.random() * W,
    y: Math.random() * H,
    r: 0.4 + Math.random(),
    phase: Math.random() * 6,
  }));
  const left = effects ? 202 : 435,
    top = effects ? 46 : H * 0.28,
    width = effects ? 309 : 187;
  const swept = new Float32Array(W),
    taskbarSweep = new Float32Array(W);
  let last = performance.now(),
    time = 0,
    slideTime = 0,
    previous = null;
  const targetNight = () =>
    s.time === 0
      ? Number(new Date().getHours() < 7 || new Date().getHours() >= 19)
      : Number(s.time === 2);
  let night = targetNight();
  g.scale(2, 2);
  function rect(x, y, w, h, color, r = 0) {
    g.fillStyle = color;
    if (!r) return g.fillRect(x, y, w, h);
    g.beginPath();
    g.roundRect(x, y, w, h, r);
    g.fill();
  }
  function oval(x, y, w, h, color, angle = 0) {
    g.beginPath();
    g.ellipse(x, y, w, h, angle, 0, 2 * pi);
    g.fillStyle = color;
    g.fill();
  }
  function poly(color, ...points) {
    g.beginPath();
    for (let i = 0; i < points.length; i += 2) g.lineTo(points[i], points[i + 1]);
    g.fillStyle = color;
    g.fill();
  }
  function glow(x, y, r, color) {
    const grad = g.createRadialGradient(x, y, 0, x, y, r);
    grad.addColorStop(0, color);
    grad.addColorStop(1, "transparent");
    oval(x, y, r, r, grad);
  }
  function sky() {
    const fill = g.createLinearGradient(0, 0, 0, H);
    fill.addColorStop(0, "#548cbd");
    fill.addColorStop(0.8, "#ffdebc");
    rect(0, 0, W, H, fill);
    g.globalAlpha = night;
    const dusk = g.createLinearGradient(0, 0, 0, H);
    dusk.addColorStop(0, "#0c193c");
    dusk.addColorStop(1, "#664c79");
    rect(0, 0, W, H, dusk);
    for (let i = 0; i < 60; i++)
      oval((i * 77.7) % W, (i * i * 9.93) % (H * 0.55), 0.9, 0.9, "#fff");
    g.globalAlpha = 1;
    const x = effects ? 596 : 152,
      y = H * 0.28;
    glow(x, y, 63, "#fff5bba0");
    oval(x, y, 19, 19, "#fff5cc");
    g.globalAlpha = night;
    oval(x + 8, y - 5, 16, 16, "#202d53");
    g.globalAlpha = 1;
    if (s.rainbow && (s.weather === 3 || kind() === 1)) {
      g.save();
      g.globalAlpha = 0.48;
      g.lineWidth = 4;
      ["#ff7777", "#ffab65", "#fff276", "#7fe69b", "#77d3ff", "#9281ff"].forEach((color, i) => {
        g.strokeStyle = color;
        g.beginPath();
        g.arc(278, H * 0.85, H * 0.71 - i * 4, pi, 2 * pi);
        g.stroke();
      });
      g.restore();
    }
    if (s.storm && (s.weather === 3 || kind() === 1)) {
      for (let i = 0; i < 16; i++)
        oval(
          ((time * 18 + i * 61) % 985) - 135,
          4 + 10 * sin(i * 8),
          87,
          24 + 8 * sin(i),
          "#253853aa",
        );
      const f = time % 5;
      if (f < 0.28) {
        g.globalAlpha = 0.5 * sin((pi * f) / 0.28);
        poly("white", 360, 18, 342, 58, 355, 55, 339, 94, 371, 45, 358, 47, 371, 18);
        rect(0, 0, W, H, "#daeaff66");
        g.globalAlpha = 1;
      }
    }
  }
  function hills() {
    const snow = kind() === 0,
      leaves = kind() === 2;
    for (let i = 0; i < 3; i++) {
      g.beginPath();
      g.moveTo(0, H);
      for (let x = 0; x <= W + 4; x += 4)
        g.lineTo(
          x,
          H * (0.54 + i * 0.14 + 0.1 * sin(x * 0.016 + i * 2) + 0.052 * sin(x * 0.035 + i)),
        );
      g.lineTo(W, H);
      g.fillStyle = ["#637b99", "#385675", snow ? "#c5deed" : leaves ? "#aa643b" : "#426960"][i];
      g.fill();
    }
    for (let i = 0; i < 34; i++) {
      const x = (i * 93) % W,
        r = H * (0.07 + 0.07 * (i % 4)),
        y = H * (0.85 + 0.08 * cos(i));
      for (let j = 0; j < 3; j++) {
        const z = y - r + j * r * 0.23,
          d = r * (0.16 + j * 0.05);
        poly(
          leaves ? ["#a4492b", "#cf7135", "#783f38"][i % 3] : "#183750",
          x,
          z,
          x - d,
          z + r * 0.53,
          x + d,
          z + r * 0.53,
        );
        if (snow)
          poly(
            "#e3f2ff",
            x,
            z,
            x - d * 0.8,
            z + r * 0.37,
            x,
            z + r * 0.26,
            x + d * 0.7,
            z + r * 0.38,
          );
      }
    }
    const x = effects ? 68 : 236,
      y = H * 0.83;
    rect(x, y - 38, 88, 39, "#703e39");
    for (let j = 0; j < 6; j++) rect(x, y - 34 + j * 6, 88, 1, "#482529");
    rect(x + 64, y - 65, 9, 25, "#412f34");
    poly("#352b3c", x - 11, y - 34, x + 22, y - 66, x + 66, y - 66, x + 99, y - 34);
    if (snow)
      poly(
        "#f1fbff",
        x - 12,
        y - 35,
        x + 22,
        y - 69,
        x + 68,
        y - 69,
        x + 100,
        y - 35,
        x + 94,
        y - 35,
        x + 65,
        y - 62,
        x + 24,
        y - 62,
        x - 5,
        y - 35,
      );
    rect(x + 36, y - 28, 15, 28, "#332637");
    for (const d of [9, 61]) {
      rect(x + d, y - 28, 17, 17, "#ffce87");
      rect(x + d + 8, y - 28, 1, 17, "#824623");
      rect(x + d, y - 20, 17, 1, "#824623");
      glow(x + d + 8, y - 20, 38, "rgba(255,178,71," + (0.1 + 0.85 * night) + ")");
    }
    rect(0, 0, W, H, "rgba(12,21,59," + night * 0.31 + ")");
  }
  function windowScene() {
    const h = effects ? 91 : H * 0.53;
    g.save();
    g.translate(left, top);
    rect(0, 4, width, h, "#09173444", 8);
    rect(0, 0, width, h, "#eaf3fa", 7);
    rect(0, 0, width, 21, "#263b56", 6);
    rect(0, 14, width, 7, "#263b56");
    for (let j = 0; j < 3; j++) oval(width - 14 - j * 13, 10, 2.5, 2.5, "#c8d8e9");
    rect(10, 30, width * 0.2, h - 40, "#b4d2e7", 4);
    for (let i = 0; i < 3; i++)
      rect(width * 0.28, 32 + i * 11, width * (0.59 - i * 0.08), 4, i ? "#b4c6da" : "#5f88a8", 2);
    if (h > 100) rect(width * 0.28, 71, width * 0.34, 16, "#82b2d8", 4);
    g.restore();
    if (effects) {
      rect(0, H - 18, W, 18, "#102137ed");
      for (let i = 0; i < 7; i++)
        rect(290 + i * 20, H - 14, 10, 10, ["#9ac7ff", "#f4bd6e", "#82eac2"][i % 3], 2);
    }
  }
  function precipitation(dt) {
    const type = kind();
    if (type === 4) return;
    const density = s.density / 100,
      wind = [0, 1, 2.25][s.wind],
      rain = type === 1;
    const count = Math.round(density * [220, 210, 66][type]);
    for (let i = 0; i < count; i++) {
      const p = particles[i],
        angle = time * 2 + p.phase;
      const vy = (0.7 + p.r * 0.45) * (0.55 + density) * [34, 242, 42][type];
      const vx =
        (rain ? -1 : 1) *
        (wind * (rain ? 109 : 61) * (1 + 0.4 * sin(time * 1.6) + 0.15 * sin(angle)) +
          (rain ? 64 : sin(angle) * (type === 2 ? 24 : 8)));
      p.x = (p.x + vx * dt + W + 30) % (W + 30);
      p.y = (p.y + vy * dt) % (H + 30);
      const x = p.x - 15,
        y = p.y - 15;
      if (rain) {
        g.beginPath();
        g.moveTo(x, y);
        g.lineTo(x - vx * 0.042, y - vy * 0.042);
        g.strokeStyle = "#d9f4ffc9";
        g.lineWidth = p.r;
        g.stroke();
      } else if (!type) oval(x, y, p.r * 1.65, p.r * 1.65, "#ffffffed");
      else
        oval(
          x,
          y,
          5 * p.r,
          1 + 2 * Math.abs(sin(angle * 2)),
          ["#f5a139", "#c53d1f", "#ffca55"][i % 3],
          angle,
        );
    }
  }
  function cap(start, end, y, depth, dt, mask, isLeaves = false) {
    if (isLeaves) {
      for (let x = start + 6; x <= end - 6; x += 9) {
        mask[x] = Math.max(0, mask[x] - dt * 0.24);
        const keep = 1 - mask[x];
        if (keep < 0.08) continue;
        const h = depth * 0.55 * keep;
        oval(
          x,
          y - h * (0.4 + 0.35 * Math.abs(sin(x * 0.17))),
          5.5,
          2.8,
          ["#f09b37", "#c44524", "#e5bd4b", "#9b4f26"][Math.floor(x / 9) % 4],
          sin(x * 0.13) * 0.5,
        );
      }
      return;
    }
    g.beginPath();
    g.moveTo(start, y);
    for (let x = start; x <= end; x++) {
      mask[x] = Math.max(0, mask[x] - dt * 0.24);
      g.lineTo(
        x,
        y -
          depth *
            (1 - mask[x]) *
            (0.86 + 0.09 * sin(x * 0.1 + time) + 0.05 * cos(x * 0.21 - time)),
      );
    }
    g.lineTo(end, y);
    g.fillStyle = "#f7fcff";
    g.fill();
  }
  function surfaces(dt) {
    const k = kind(),
      isSnow = k === 0,
      isLeaves = k === 2,
      isRain = k === 1;
    if ((isSnow || isLeaves) && s.drifts)
      cap(left, left + width, top, s.depth, dt, swept, isLeaves);
    if ((isSnow || isLeaves) && s.bar)
      cap(0, W - 1, H - 18, 9, dt, taskbarSweep, isLeaves);
    if (isSnow && s.slide) {
      slideTime = (slideTime + dt) % 3.2;
      const a = Math.min(1, slideTime / 1.5);
      g.save();
      g.translate(left + width - 39 + 84 * a, top - 5 + 180 * a * a);
      g.rotate(a * 2);
      rect(-30, -6, 60, 11, "#e5f7ff", 5);
      g.restore();
    } else slideTime = 0;
    for (let i = 0; i < 15; i++) {
      const x = left + 8 + i * 21,
        y = top + 1,
        h = 12 + 15 * Math.abs(sin(i * 15));
      if (isSnow && s.ice) {
        poly("#a3e0ffcc", x - 6, y, x, y + h, x + 5, y);
        poly("#fff9", x - 4, y, x, y + h, x - 1, y);
      }
      if ((isSnow || isRain) && s.drip && i % 2 === 0) {
        const drop = y + (isSnow && s.ice ? h : 0) + 145 * ((time * 1.1 + i * 0.36) % 1) ** 2;
        oval(x, drop, 2.6, 4.2, "#349fd9");
        oval(x - 1, drop, 1, 2, "white");
      }
    }
    if (s.corners)
      for (const x of [0, W])
        for (const y of [0, H]) {
          const rad = g.createRadialGradient(x, y, 6, x, y, 128);
          rad.addColorStop(0, "rgba(220, 244, 255, 0.56)");
          rad.addColorStop(0.45, "rgba(198, 232, 250, 0.24)");
          rad.addColorStop(1, "rgba(198, 232, 250, 0)");
          g.fillStyle = rad;
          g.fillRect(x ? W - 128 : 0, y ? H - 128 : 0, 128, 128);
          g.save();
          g.translate(x, y);
          g.scale(x ? -1 : 1, y ? -1 : 1);
          g.strokeStyle = "rgba(235, 248, 255, 0.42)";
          g.lineWidth = 1;
          g.lineCap = "round";
          for (let i = 0; i < 6; i++) {
            const angle = 0.16 + i * 0.22;
            const len = 34 + (i % 3) * 16 + sin(i * 2.1) * 6;
            g.save();
            g.rotate(angle);
            g.beginPath();
            g.moveTo(2, 0);
            g.lineTo(len, 0);
            for (let j = 14; j < len - 6; j += 12) {
              const twig = 4 + (1 - j / len) * 6;
              g.moveTo(j, 0);
              g.lineTo(j + twig * 0.7, -twig);
              g.moveTo(j, 0);
              g.lineTo(j + twig * 0.7, twig);
            }
            g.stroke();
            g.restore();
          }
          g.restore();
        }
  }
  canvas.onpointerleave = () => (previous = null);
  canvas.onpointermove = (e) => {
    const x = e.offsetX,
      y = e.offsetY;
    if (!effects || !s.brush) return;
    const mask =
      s.drifts && Math.abs(y - top) < s.depth + 9
        ? swept
        : s.bar && Math.abs(y - H + 18) < 16
          ? taskbarSweep
          : null;
    if (!mask) {
      previous = null;
      return;
    }
    const from = previous?.mask === mask ? previous.x : x;
    const lo = Math.min(x, from),
      hi = Math.max(x, from);
    for (let j = Math.max(0, Math.floor(lo - 24)); j < Math.min(W, hi + 24); j++) {
      const distance = Math.max(lo - j, j - hi, 0);
      mask[j] = Math.max(mask[j], Math.min(1, (24 - distance) / 8));
    }
    previous = { mask, x };
  };
  function draw(now) {
    const dt = Math.max(0, Math.min(0.06, (now - last) / 1000));
    last = now;
    time += dt;
    night += (targetNight() - night) * (1 - Math.exp(-dt * 5));
    sky();
    hills();
    windowScene();
    precipitation(dt);
    if (effects) surfaces(dt);
    frame = requestAnimationFrame(draw);
  }
  draw(last);
}
