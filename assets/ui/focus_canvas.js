function preview(instant = false) {
  cancelAnimationFrame(frame);
  const canvas = $("canvas"),
    ctx = canvas.getContext("2d"),
    layer = document.createElement("canvas");
  layer.width = 1426;
  layer.height = 428;
  const g = layer.getContext("2d"),
    dual = monitors() > 1,
    w = dual ? 440 : 713,
    x = (w - 224) / 2;
  ctx.setTransform(2, 0, 0, 2, 0, 0);
  g.scale(2, 2);
  const active = s.focus === 2 || (s.focus === 1 && dual);
  function desktop(left, width) {
    const bg = ctx.createLinearGradient(left, 0, left + width, 214);
    bg.addColorStop(0, "#284777");
    bg.addColorStop(1, "#da967b");
    ctx.fillStyle = bg;
    ctx.fillRect(left, 0, width, 214);
    ctx.fillStyle = "#ffdcac";
    ctx.beginPath();
    ctx.arc(left + width * 0.74, 62, 28, 0, 7);
    ctx.fill();
    for (let i = 0; i < 3; i++) {
      ctx.fillStyle = ["#594e77", "#343e60", "#142a46"][i];
      ctx.beginPath();
      ctx.moveTo(left, 214);
      for (let j = 0; j <= width; j++)
        ctx.lineTo(left + j, 108 + i * 31 + Math.sin(j * 0.023 + i * 3) * 25);
      ctx.lineTo(left + width, 214);
      ctx.fill();
    }
    ctx.fillStyle = "#13233c";
    ctx.fillRect(left, 194, width, 20);
    for (let i = 0; i < 6; i++) {
      ctx.fillStyle = ["#80bff7", "#ffd27b", "#82dfc4"][i % 3];
      ctx.fillRect(left + width / 2 - 48 + i * 17, 199, 10, 10);
    }
  }
  function paint() {
    desktop(0, w);
    if (dual) desktop(450, 263);
    ctx.globalAlpha = (opacity * s.opacity) / 100;
    ctx.drawImage(layer, 0, 0, 713, 214);
    ctx.globalAlpha = 1;
    ctx.fillStyle = "#f1f6fc";
    ctx.fillRect(x, 36, 224, 141);
    ctx.fillStyle = "#20304b";
    ctx.fillRect(x, 36, 224, 26);
    ctx.fillStyle = "white";
    ctx.font = "12px Segoe UI, sans-serif";
    ctx.fillText(tr("focus.activeWindow"), x + 11, 53);
    ctx.fillText("×", x + 205, 53);
    ctx.fillStyle = "#294764";
    ctx.font = "bold 16px Segoe UI, sans-serif";
    ctx.fillText(tr("focus.notes"), x + 16, 90);
    for (let i = 0; i < 4; i++) {
      ctx.fillStyle = "#9fb5cb";
      ctx.fillRect(x + 16, 104 + i * 13, [172, 145, 185, 97][i], 4);
    }
  }
  function frost() {
    g.clearRect(0, 0, 713, 214);
    g.save();
    g.beginPath();
    if (s.focus === 2) g.rect(0, 0, w, 214);
    if (dual && active) g.rect(450, 0, 263, 214);
    g.clip();
    g.fillStyle = "#c4e6fa";
    g.fillRect(0, 0, 713, 214);
    for (let i = 1; i < 470; i++) {
      const a = (i * 137.31) % 713,
        b = (i * i * 3.47) % 214,
        r = 2 + (i % 10);
      g.strokeStyle = i % 2 ? "#ffffff65" : "#639bc130";
      g.beginPath();
      for (let j = 0; j < 6; j++) {
        let t = (j * Math.PI) / 3 + i;
        g.moveTo(a, b);
        g.lineTo(a + Math.cos(t) * r, b + Math.sin(t) * r);
      }
      g.stroke();
    }
    if (s.doodles) {
      const drawDoodle = (cx, cy, r, isHeart) => {
        g.save();
        g.globalCompositeOperation = "destination-out";
        g.lineCap = "round";
        g.lineJoin = "round";
        g.lineWidth = 4;
        g.strokeStyle = "rgba(0,0,0,0.85)";
        g.translate(cx, cy);
        g.beginPath();
        if (isHeart) {
          for (let k = 0; k <= 32; k++) {
            const a = (k / 32) * Math.PI * 2;
            const hx = (16 * Math.sin(a) ** 3 * r) / 18;
            const hy = (-(13 * Math.cos(a) - 5 * Math.cos(2 * a) - 2 * Math.cos(3 * a) - Math.cos(4 * a)) * r) / 18;
            if (k === 0) g.moveTo(hx, hy);
            else g.lineTo(hx, hy);
          }
        } else {
          for (let k = 0; k < 6; k++) {
            const a = (k * Math.PI) / 3;
            const ca = Math.cos(a), sa = Math.sin(a);
            g.moveTo(0, 0);
            g.lineTo(ca * r, sa * r);
            const b0 = r * 0.56, bl = r * 0.28;
            g.moveTo(ca * b0, sa * b0);
            g.lineTo(ca * b0 + Math.cos(a - 0.8) * bl, sa * b0 + Math.sin(a - 0.8) * bl);
            g.moveTo(ca * b0, sa * b0);
            g.lineTo(ca * b0 + Math.cos(a + 0.8) * bl, sa * b0 + Math.sin(a + 0.8) * bl);
          }
        }
        g.stroke();
        g.restore();
      };
      if (s.focus === 2) {
        drawDoodle(52, 86, 20, false);
        drawDoodle(dual ? 386 : 636, 128, 22, true);
      }
      if (dual && active) {
        drawDoodle(530, 82, 21, true);
        drawDoodle(640, 146, 22, false);
      }
    }
    g.shadowColor = "white";
    g.shadowBlur = 38;
    g.fillStyle = "white";
    g.fillRect(x, 36, 224, 141);
    g.restore();
    g.clearRect(x, 36, 224, 141);
  }
  let opacity = 0,
    last = null;
  canvas.onpointerleave = () => (last = null);
  canvas.onpointermove = (e) => {
    const b = canvas.getBoundingClientRect(),
      a = ((e.clientX - b.left) * 713) / b.width,
      y = ((e.clientY - b.top) * 214) / b.height;
    const [u, v] = last || [a, y],
      steps = Math.ceil(Math.hypot(u - a, v - y) / 4) || 1;
    g.save();
    g.globalCompositeOperation = "destination-out";
    for (let i = 1; i <= steps; i++) {
      const X = u + ((a - u) * i) / steps,
        Y = v + ((y - v) * i) / steps,
        d = g.createRadialGradient(X, Y, 6, X, Y, 24);
      d.addColorStop(0, "#000");
      d.addColorStop(1, "#0000");
      g.fillStyle = d;
      g.fillRect(X - 24, Y - 24, 48, 48);
    }
    g.restore();
    last = [a, y];
    paint();
  };
  frost();
  const start = performance.now();
  function animate() {
    const elapsed = performance.now() - start,
      t = instant || !active ? 1 : Math.min(1, elapsed / (240 + s.delay * 10));
    opacity = t;
    paint();
    if (t < 1) frame = requestAnimationFrame(animate);
  }
  $("#status").textContent = !s.focus
    ? tr("focus.statusOff")
    : !active
      ? tr("focus.statusSecondMonitor")
      : tr("focus.statusSweep");
  animate();
}
const norm = (text) => text.trim().toLowerCase().replaceAll("\u0451", "\u0435");
const members = (i) => entities.filter((e) => e.p === i);
const filtered = () =>
  entities.filter(
    (e) =>
      (cat === 4 || cat === e.c) &&
      (pack < 0 || e.p === pack) &&
      norm(e.name).includes(norm(query)),
  );
