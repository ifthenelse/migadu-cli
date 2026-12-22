// Dot-matrix background for the project site: a starry sky over halftone Alpine ridges (Migadu is Swiss).
// Dots light up near the pointer. Honours prefers-reduced-motion (one still frame, no pointer effects).
(() => {
  const canvas = document.getElementById("ascii");
  if (!canvas || !canvas.getContext) return;
  const ctx = canvas.getContext("2d");
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const STEP = 8, REACH = 120;
  let w = 0, h = 0, dots = [], stars = [], pointer = { x: -1e4, y: -1e4 }, raf = 0;

  // Deterministic noise, so the landscape is the same after every resize.
  const rand = (a, b) => { const s = Math.sin(a * 127.1 + b * 311.7) * 43758.5453; return s - Math.floor(s); };
  const noise = (x, seed) => { const i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f); return rand(i, seed) * (1 - u) + rand(i + 1, seed) * u; };

  // Ridge layers, back to front: [height of the crest as a share of the screen, roughness, seed, brightness]
  const LAYERS = [[0.34, 0.18, 3, 0.42], [0.24, 0.14, 11, 0.30], [0.14, 0.10, 29, 0.38]];

  function seed() {
    dots = []; stars = [];
    for (let x = STEP / 2; x < w; x += STEP) {
      const crest = LAYERS.map(([top, rough, s]) => h - h * top + h * rough * (0.5 - noise(x / 140, s)) + h * rough * 0.4 * (0.5 - noise(x / 34, s + 1)));
      for (let y = STEP / 2; y < h; y += STEP) {
        let k = LAYERS.length - 1;
        while (k >= 0 && y < crest[k]) k--; // front-most layer covering this cell
        if (k < 0) continue;
        const depth = Math.min(1, (y - crest[k]) / (h * 0.13));
        const r = Math.max(0.6, 2.6 * (1 - depth) + (rand(x, y) - 0.5));
        dots.push({ x, y, r, a: LAYERS[k][3] * (1 - depth * 0.6) });
      }
    }
    const n = Math.round((w * h) / 14000);
    for (let i = 0; i < n; i++) stars.push({ x: rand(i, 1) * w, y: rand(i, 2) * h * 0.6, r: rand(i, 3) < 0.1 ? 2 : 1, a: 0.2 + rand(i, 4) * 0.4, p: rand(i, 5) * 6 });
    // One bright four-pointed star, as dots.
    for (let d = -4; d <= 4; d++) {
      const r = 2.6 - Math.abs(d) * 0.45;
      stars.push({ x: w * 0.88 + d * STEP, y: h * 0.16, r, a: 0.6, p: 0 }, { x: w * 0.88, y: h * 0.16 + d * STEP, r, a: 0.6, p: 0 });
    }
  }

  function resize() {
    const dpr = Math.min(devicePixelRatio || 1, 2);
    w = innerWidth; h = innerHeight;
    canvas.width = w * dpr; canvas.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    seed(); start();
  }

  function dot(d, twinkle) {
    const dist = Math.hypot(d.x - pointer.x, d.y - pointer.y), lit = dist < REACH ? 1 - dist / REACH : 0;
    ctx.globalAlpha = Math.min(1, d.a * twinkle + lit * 0.6);
    ctx.beginPath(); ctx.arc(d.x, d.y, d.r + lit, 0, 7); ctx.fill();
  }

  function frame(now) {
    ctx.clearRect(0, 0, w, h);
    ctx.fillStyle = "#b0aea5";
    for (const d of dots) dot(d, 1);
    for (const s of stars) dot(s, still.matches || !s.p ? 1 : 0.7 + 0.3 * Math.sin(now / 900 + s.p));
    ctx.globalAlpha = 1;
    if (!still.matches) raf = requestAnimationFrame(frame);
  }

  function start() { cancelAnimationFrame(raf); if (still.matches) frame(0); else raf = requestAnimationFrame(frame); }

  addEventListener("pointermove", (e) => { if (!still.matches) { pointer.x = e.clientX; pointer.y = e.clientY; } });
  addEventListener("pointerleave", () => { pointer.x = pointer.y = -1e4; });
  addEventListener("resize", resize);
  document.addEventListener("visibilitychange", () => (document.hidden ? cancelAnimationFrame(raf) : start()));
  still.addEventListener("change", start);
  resize();
})();
