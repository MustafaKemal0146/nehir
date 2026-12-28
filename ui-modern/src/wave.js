// Toplam hız bir su yüzeyi olarak çizilir: yükseklik gerçek hız geçmişidir, sağ kenar şimdidir.
import { animOn } from './ui.js';
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
const moving = () => animOn() && !reduce.matches;

export class Wave {
  constructor(cv, n = 60) {
    this.cv = cv; this.v = Array(n + 3).fill(0); this.max = 1; this.at = performance.now(); this.last = 0;
    new ResizeObserver(() => this.draw()).observe(cv);
    addEventListener('nehir-anim', () => this.start());
    document.addEventListener('visibilitychange', () => this.start());
    this.start();
  }
  push(x) { this.v.push(x); this.v.shift(); this.at = performance.now(); if (!moving()) this.draw(); }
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
    const c = cv.getContext('2d'), w = r.width, h = r.height, live = moving(), t = live ? now / 1000 : 0;
    c.setTransform(k, 0, 0, k, 0, 0); c.clearRect(0, 0, w, h);
    const top = Math.max(1, ...this.v); this.max += (top - this.max) * (live ? 0.06 : 1);
    const f = live ? Math.min(1, (now - this.at) / 1000) : 1, n = this.v.length - 3, step = w / (n - 1);
    const s = getComputedStyle(cv), col = (x) => s.getPropertyValue(x).trim();
    const layer = (lift, amp, len, speed, fill, line) => {
      const y = (i) => { const a = this.v[Math.max(0, Math.min(n + 2, i))] / this.max; const x = (i - 1 - f) * step; return h - 10 - lift - a * h * 0.46 - (live ? Math.sin(x / len + t * speed) * amp : 0); };
      c.beginPath(); c.moveTo(-step * 2, y(0));
      for (let i = 0; i < n + 2; i++) { const x = (i - 1 - f) * step; c.quadraticCurveTo(x, y(i), x + step / 2, (y(i) + y(i + 1)) / 2); }
      c.lineTo(w + step, y(n + 2));
      if (line) { const g = c.createLinearGradient(0, 0, w, 0); g.addColorStop(0.3, line + '00'); g.addColorStop(0.55, line); c.strokeStyle = g; c.lineWidth = 2; c.stroke(); }
      c.lineTo(w + step, h); c.lineTo(-step * 2, h); c.closePath(); c.fillStyle = fill; c.fill();
    };
    layer(12, 5, 46, 1.1, col('--wave1')); layer(0, 4, 34, -1.5, col('--wave2'), col('--crest'));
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
      if (i === 1) { c.strokeStyle = s.getPropertyValue('--crest'); c.lineWidth = 2; c.stroke(); }
    });
  };
  let last = 0;
  const loop = (n) => { if (!cv.isConnected) return; if (n - last > 32) { last = n; draw(n / 1000); } if (!reduce.matches) requestAnimationFrame(loop); };
  requestAnimationFrame(loop);
}
