// Nehir: her dosya kendi renginde bir akıntı, kalınlığı o anki hızı. Sağ kenar şimdidir.
import { animOn } from './ui.js';
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
const moving = () => animOn() && !reduce.matches;

export class Stream {
  constructor(cv, n = 70) {
    this.cv = cv; this.n = n; this.v = Array.from({ length: n + 3 }, () => new Map()); this.ids = new Map(); this.max = 1; this.at = performance.now(); this.last = 0;
    new ResizeObserver(() => this.draw()).observe(cv);
    addEventListener('nehir-anim', () => this.start());
    document.addEventListener('visibilitychange', () => this.start());
    this.start();
  }
  /** list: [kimlik, tür, hız] */
  push(list) {
    for (const [id, c] of list) this.ids.set(id, c);
    this.v.push(new Map(list.map(([id, , s]) => [id, s]))); this.v.shift();
    for (const id of [...this.ids.keys()]) if (!this.v.some((m) => m.has(id))) this.ids.delete(id);
    this.at = performance.now(); if (!moving()) this.draw();
  }
  start() { cancelAnimationFrame(this.raf); this.draw(); if (moving() && !document.hidden) this.raf = requestAnimationFrame((n) => this.tick(n)); }
  tick(now) {
    if (!moving() || document.hidden) return;
    if (now - this.last > 31) { this.last = now; this.draw(now); }
    this.raf = requestAnimationFrame((n) => this.tick(n));
  }
  draw(now = performance.now()) {
    const cv = this.cv, r = cv.getBoundingClientRect(), k = Math.min(2, devicePixelRatio || 1);
    if (!r.width) return;
    const W = Math.round(r.width * k), H = Math.round(r.height * k);
    if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; }
    const c = cv.getContext('2d'), w = r.width, h = r.height, live = moving(), t = live ? now / 1000 : 0, n = this.n, step = w / (n - 1);
    c.setTransform(k, 0, 0, k, 0, 0); c.clearRect(0, 0, w, h);
    const sums = this.v.map((m) => { let s = 0; for (const x of m.values()) s += x; return s; });
    this.max += (Math.max(1, ...sums) - this.max) * (live ? 0.06 : 1);
    const f = live ? Math.min(1, (now - this.at) / 1000) : 1, css = getComputedStyle(cv), X = (i) => (i - 1 - f) * step;
    const mid = (i) => h / 2 + (live ? Math.sin(X(i) / 70 + t * 0.9) * h * 0.05 : 0), low = 1.5;
    const ids = [...this.ids.keys()], base = this.v.map((m, i) => mid(i) - ((sums[i] / this.max) * h * 0.84) / 2), seen = {};
    if (!ids.length) { c.strokeStyle = css.getPropertyValue('--line'); c.lineWidth = 3; c.beginPath(); for (let x = 0; x <= w; x += 6) c.lineTo(x, h / 2 + Math.sin(x / 38 + t) * 4); c.stroke(); return; }
    for (const id of ids) {
      const cat = this.ids.get(id), size = this.v.map((m) => ((m.get(id) || 0) / this.max) * h * 0.84), top = base.slice(), bot = top.map((y, i) => y + size[i]);
      const again = (seen[cat] = (seen[cat] || 0) + 1);
      c.beginPath(); c.moveTo(X(0), top[0]);
      for (let i = 0; i < n + 2; i++) c.quadraticCurveTo(X(i), top[i], X(i) + step / 2, (top[i] + top[i + 1]) / 2);
      c.lineTo(X(n + 2), top[n + 2]); c.lineTo(X(n + 2), Math.max(top[n + 2], bot[n + 2] - low));
      for (let i = n + 2; i > 0; i--) c.quadraticCurveTo(X(i), Math.max(top[i], bot[i] - low), X(i) - step / 2, Math.max(top[i], (bot[i] + bot[i - 1]) / 2 - low));
      c.closePath(); c.globalAlpha = again % 2 ? 1 : 0.65; c.fillStyle = css.getPropertyValue(`--k-${cat}`) || css.getPropertyValue('--k-other'); c.fill(); c.globalAlpha = 1;
      bot.forEach((y, i) => { base[i] = y; });
    }
  }
}
/** Sihirbaz ve hakkında penceresi için kendi başına dalgalanan yüzey. */
export function scene(cv) {
  const draw = (t) => {
    const r = cv.getBoundingClientRect(), k = Math.min(2, devicePixelRatio || 1); if (!r.width) return;
    cv.width = r.width * k; cv.height = r.height * k; const c = cv.getContext('2d'); c.scale(k, k);
    const s = getComputedStyle(cv);
    ['--wave1', '--wave2', '--wave3'].forEach((v, i) => {
      c.beginPath(); c.moveTo(-8, r.height);
      for (let x = -8; x <= r.width + 8; x += 4) c.lineTo(x, r.height * (0.3 + i * 0.22) + Math.sin(x / (52 - i * 9) + t * (0.7 + i * 0.3) + i * 2) * (13 - i * 2) + Math.sin(x / 23 + t * 0.9) * 3);
      c.lineTo(r.width + 8, r.height); c.fillStyle = s.getPropertyValue(v); c.fill();
    });
  };
  let last = 0;
  const loop = (n) => { if (!cv.isConnected) return; if (n - last > 32) { last = n; draw(n / 1000); } if (!reduce.matches) requestAnimationFrame(loop); };
  requestAnimationFrame(loop);
}
