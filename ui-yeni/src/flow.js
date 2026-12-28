// Akış paneli: her bağlantı bir dere. Dere kendi parçasının bloklarını doldurur, sonra hepsi tek nehirde birleşir.
// Biten parçanın deresi kurur. Blok görünümü eski disk birleştirme haritalarına selamdır.
import { animOn } from './ui.js';
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
const FPS = 24;

export class Flow {
  constructor(canvas) {
    this.cv = canvas; this.c = canvas.getContext('2d'); this.d = null; this.t = 0; this.last = 0; this.raf = 0;
    this.ro = new ResizeObserver(() => { this.size(); this.draw(); });
    this.ro.observe(canvas);
  }
  size() {
    const r = this.cv.getBoundingClientRect(), k = devicePixelRatio || 1;
    this.w = r.width; this.h = r.height;
    this.cv.width = Math.round(r.width * k); this.cv.height = Math.round(r.height * k);
    this.c.setTransform(k, 0, 0, k, 0, 0);
  }
  colors() {
    const s = getComputedStyle(this.cv), v = (n) => s.getPropertyValue(n).trim();
    return { bed: v('--bed'), a: v('--water'), b: v('--water2'), foam: v('--foam'), hot: v('--hot'), dim: v('--dim'), ok: v('--ok'), wait: v('--wait'), bad: v('--bad') };
  }
  set(d) {
    this.d = d;
    this.draw();
    const run = this.running();
    if (run && !this.raf) { this.last = 0; this.raf = requestAnimationFrame((n) => this.tick(n)); }
  }
  running() { return !!this.d && this.d.state === 'downloading' && !reduce.matches && animOn() && this.w > 0; }
  tick(now) {
    this.raf = 0;
    if (!this.running()) return;
    if (now - this.last >= 1000 / FPS) { this.t += Math.min(0.1, (now - (this.last || now)) / 1000); this.last = now; this.draw(); }
    this.raf = requestAnimationFrame((n) => this.tick(n));
  }
  lanes() {
    const d = this.d;
    if (d.state === 'completed') return Array.from({ length: Math.max(1, d.segments?.length || d.segment_count || 1) }, () => 1);
    if (d.segments?.length) return d.segments.map((s) => Math.min(1, s.received / (s.end - s.start + 1)));
    return [d.total_bytes > 0 ? Math.min(1, d.received_bytes / d.total_bytes) : 0];
  }
  draw() {
    const { c, w, h, d } = this;
    if (!d || !w || !h) return;
    c.clearRect(0, 0, w, h);
    const C = this.colors(), L = this.lanes(), n = L.length;
    const live = d.state === 'downloading', done = d.state === 'completed';
    const wet = done ? C.ok : d.state === 'failed' ? C.bad : live ? C.a : C.wait;
    const labels = h / n >= 12, lx = labels ? 58 : 6;
    const lane = Math.min(32, (h - 6) / n), top = (h - lane * n) / 2;
    const merge = Math.min(300, Math.max(90, w * 0.24)), x1 = w - merge, x2 = w - 26;
    const bw = Math.max(5, Math.min(11, Math.round(lane * 0.62))), gap = 2, bh = Math.max(2, Math.floor(lane - 3));
    const cols = Math.max(4, Math.floor((x1 - lx - 6) / (bw + gap)));
    const thick = Math.max(1.6, Math.min(9, (h * 0.34) / n));
    c.font = '500 11px "Archivo Variable", sans-serif';
    c.textBaseline = 'middle';
    // Kuru yataklar altta kalsın diye önce çizilir.
    const order = L.map((f, i) => i).sort((a, b) => (this.flows(L[a], live) ? 1 : 0) - (this.flows(L[b], live) ? 1 : 0));
    for (const i of order) {
      const y = top + lane * (i + 0.5), ty = h / 2 + (i - (n - 1) / 2) * thick, on = this.flows(L[i], live);
      c.beginPath(); c.moveTo(x1, y); c.bezierCurveTo(x1 + merge * 0.42, y, x1 + merge * 0.36, ty, x2 - 14, ty); c.lineTo(x2, ty);
      c.lineWidth = on || done ? thick + 0.5 : Math.max(1, thick * 0.4);
      c.strokeStyle = done ? C.ok : on ? (i % 2 ? C.b : C.a) : C.bed;
      c.stroke();
    }
    L.forEach((f, i) => {
      const y = top + lane * i + (lane - bh) / 2, my = Math.round(y + bh / 2), fill = f * cols, head = Math.floor(fill);
      if (labels) {
        c.fillStyle = C.dim; c.textAlign = 'right'; c.fillText(String(i + 1), 16, my);
        c.fillText(`${Math.floor(f * 100)}%`, 50, my);
      }
      for (let k = 0; k < cols; k++) {
        const x = lx + k * (bw + gap);
        c.fillStyle = k < head ? (live && i % 2 ? C.b : wet) : C.bed;
        c.fillRect(x, Math.round(y), bw, bh);
        if (k === head && f < 1 && live) { c.fillStyle = C.hot; c.fillRect(x, Math.round(y), bw, bh); }
      }
      if (this.flows(f, live) && animOn()) this.drops(i, y + bh / 2, h / 2 + (i - (n - 1) / 2) * thick, { x1, x2, merge, C, n, sz: Math.max(2, Math.min(4, Math.round(thick * 0.55))) });
    });
    // Nehrin ağzı: tek dosya.
    const mh = Math.max(18, thick * n + 12);
    c.fillStyle = done ? C.ok : live ? C.hot : C.dim;
    c.fillRect(x2, h / 2 - mh / 2, 4, mh);
    c.fillRect(x2 - 4, h / 2 - mh / 2, 8, 3); c.fillRect(x2 - 4, h / 2 + mh / 2 - 3, 8, 3);
  }
  flows(f, live) { return live && f < 1; }
  drops(i, y, ty, { x1, x2, merge, C, n, sz }) {
    const c = this.c, m = n > 16 ? 3 : 7;
    c.fillStyle = C.foam;
    for (let k = 0; k < m; k++) {
      const u = (this.t * (0.42 + ((i * 7) % 5) * 0.03) + k / m + i * 0.137) % 1, v = 1 - u;
      const X = v ** 3 * x1 + 3 * v * v * u * (x1 + merge * 0.42) + 3 * v * u * u * (x1 + merge * 0.36) + u ** 3 * (x2 - 14);
      const Y = v ** 3 * y + 3 * v * v * u * y + 3 * v * u * u * ty + u ** 3 * ty;
      const z = Math.max(1, sz - ((k + i) % 3)), off = (((k * 5 + i * 3) % 3) - 1) * sz * 0.5;
      c.fillRect(Math.round(X), Math.round(Y - z / 2 + off), z, z);
    }
  }
}

/** Araç çubuğundaki hız göstergesi: son örnekler piksel sütunları olarak. */
export class Meter {
  constructor(canvas, len = 480) { this.cv = canvas; this.v = Array(len).fill(0); new ResizeObserver(() => this.draw()).observe(canvas); }
  push(x) { this.v.push(x); this.v.shift(); this.draw(); }
  draw() {
    const cv = this.cv, r = cv.getBoundingClientRect(), k = devicePixelRatio || 1;
    if (!r.width) return;
    cv.width = Math.round(r.width * k); cv.height = Math.round(r.height * k);
    const c = cv.getContext('2d'); c.scale(k, k);
    const s = getComputedStyle(cv), n = Math.floor(r.width / 4), v = this.v.slice(-n), max = Math.max(1, ...v) * 1.12, rows = Math.floor(r.height / 4);
    const on = s.getPropertyValue('--lcd-on').trim(), off = s.getPropertyValue('--lcd-off').trim(), hot = s.getPropertyValue('--lcd-hot').trim();
    v.forEach((x, i) => {
      const f = x > 0 ? Math.max(1, Math.round((x / max) * rows)) : 0;
      for (let y = 0; y < rows; y++) { c.fillStyle = y < f ? (y === f - 1 ? hot : on) : off; c.fillRect(i * 4, r.height - (y + 1) * 4 + 1, 3, 3); }
    });
  }
}
