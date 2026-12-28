// Nehir'in piksel simgeleri: 16×16 ızgaraya birkaç şekille çizilir, dış çizgi kendiliğinden eklenir.
// Şekiller: r = dikdörtgen (x y en boy renk), c = daire (mx my yarıçap renk), t = sağa bakan üçgen (x y boy renk), p = noktalar.
const COLORS = {
  k: '#10211f', w: '#ffffff', T: '#008a8f', t: '#7fd6d2', Y: '#ffc93c', y: '#c98612', l: '#ffe9a3',
  R: '#f0502d', G: '#8d9a95', g: '#d5dcd8', B: '#3a6fd8', E: '#37a35a', D: '#33474a', P: '#d9487d',
};
const X = Array.from({ length: 10 }, (_, i) => `r ${2 + i} ${3 + i} 3 1 R;r ${11 - i} ${3 + i} 3 1 R`).join(';');
const diag = (x, y, n, w, c, dx = 1) => Array.from({ length: n }, (_, i) => `r ${x + i * dx} ${y + i} ${w} 1 ${c}`).join(';');

const S = {
  add: 'r 6 2 4 12 T;r 2 6 12 4 T;r 6 2 1 4 t;r 2 6 5 1 t',
  play: 't 3 2 12 E;r 3 3 1 10 w',
  pause: 'r 3 2 4 12 Y;r 9 2 4 12 Y;r 3 2 1 12 l;r 9 2 1 12 l;r 6 2 1 12 y;r 12 2 1 12 y',
  x: X,
  trash: 'r 6 1 4 1 G;r 2 2 12 2 G;r 3 4 10 10 g;r 5 6 1 6 G;r 8 6 1 6 G;r 11 6 1 6 G;r 3 4 10 1 w',
  broom: `${diag(13, 1, 7, 2, 'y', -1)};r 4 8 5 2 R;r 3 10 6 2 Y;r 1 12 8 2 Y;r 3 12 1 2 y;r 6 11 1 3 y`,
  clock: 'c 7.5 7.5 6.6 T;c 7.5 7.5 4.7 w;r 7 4 1 5 k;r 8 8 3 1 R;r 7 1 2 1 Y',
  scan: `c 6.5 6.5 5.6 D;c 6.5 6.5 4 t;r 4 4 2 1 w;r 4 5 1 1 w;${diag(10, 10, 4, 3, 'y')}`,
  gear: 'c 7.5 7.5 5.2 G;r 6 1 4 14 G;r 1 6 14 4 G;r 3 3 2 2 G;r 11 3 2 2 G;r 3 11 2 2 G;r 11 11 2 2 G;r 6 1 1 3 g;r 1 6 3 1 g;c 7.5 7.5 2.6 Y',
  plug: 'r 5 1 2 4 G;r 9 1 2 4 G;r 3 5 10 4 T;r 3 5 10 1 t;r 5 9 6 2 T;r 7 11 2 4 D',
  net: 'r 1 11 3 3 T;r 5 8 3 6 T;r 9 5 3 9 T;r 13 2 2 12 Y;r 1 11 1 3 t;r 5 8 1 6 t;r 9 5 1 9 t',
  power: 'c 7.5 8.5 6 R;c 7.5 8.5 3.7 .;r 5 1 6 6 .;r 7 1 2 7 R',
  moon: 'c 7 8 6.2 Y;c 10 5.6 5 .',
  exit: 'r 2 1 8 14 y;r 3 2 6 12 Y;r 7 7 1 2 k;r 10 7 4 2 R;r 12 6 1 4 R',
  folder: 'r 1 3 6 3 y;r 1 5 14 9 Y;r 1 5 14 1 l;r 1 13 14 1 y',
  folderOpen: 'r 1 3 6 3 y;r 1 4 12 9 y;r 3 7 12 7 Y;r 3 7 12 1 l;r 2 10 1 4 Y',
  video: 'r 1 2 14 12 D;r 4 3 8 10 t;p 2 3 w;p 2 6 w;p 2 9 w;p 2 12 w;p 13 3 w;p 13 6 w;p 13 9 w;p 13 12 w;r 6 5 2 6 R;r 8 6 1 4 R;r 9 7 1 2 R',
  music: 'r 5 2 9 2 P;r 5 2 2 11 P;r 12 2 2 9 P;r 2 11 5 3 P;r 9 9 5 3 P;r 5 2 9 1 w',
  doc: 'r 3 1 10 14 w;r 10 1 3 3 g;r 5 5 6 1 B;r 5 7 6 1 B;r 5 9 6 1 B;r 5 11 4 1 B',
  archive: 'r 2 2 12 12 Y;r 2 2 12 1 l;r 2 13 12 1 y;p 7 2 D;p 8 3 D;p 7 4 D;p 8 5 D;p 7 6 D;p 8 7 D;r 6 8 4 4 D;r 7 9 2 2 w',
  program: 'r 1 2 14 12 w;r 1 2 14 3 T;r 12 3 2 1 R;r 3 7 4 5 t;r 9 7 4 1 G;r 9 9 4 1 G;r 9 11 3 1 G',
  image: 'r 1 2 14 12 t;r 10 4 2 2 Y;r 1 10 14 4 E;r 4 7 3 3 E;r 3 8 5 2 E;r 10 8 2 2 E;r 1 2 14 1 w',
  other: 'r 3 1 10 14 g;r 10 1 3 3 G;r 6 6 4 1 D;r 9 7 1 2 D;r 7 9 2 1 D;r 7 11 2 1 D',
  check: `${diag(2, 7, 5, 3, 'E')};${diag(12, 3, 8, 3, 'E', -1)}`,
  shield: 'r 2 2 12 6 T;r 3 8 10 3 T;r 5 11 6 2 T;r 7 13 2 1 T;r 2 2 6 6 t;p 5 7 w;p 6 8 w;p 7 9 w;p 8 8 w;p 9 7 w;p 10 6 w;p 11 5 w;p 7 8 w;p 8 7 w;p 9 6 w;p 10 5 w',
  alert: 'r 7 1 2 2 Y;r 6 3 4 2 Y;r 5 5 6 2 Y;r 4 7 8 2 Y;r 3 9 10 2 Y;r 2 11 12 3 Y;r 7 5 2 5 k;r 7 11 2 2 k',
  link: 'r 1 6 7 5 T;r 3 8 3 1 .;r 8 6 7 5 T;r 10 8 3 1 .;r 6 8 4 1 Y',
  copy: 'r 2 1 8 10 g;r 5 4 9 11 w;r 7 7 5 1 B;r 7 9 5 1 B;r 7 11 3 1 B',
  open: 'r 1 4 10 10 w;r 1 4 10 2 T;r 8 1 7 2 R;r 13 1 2 7 R;r 11 3 2 2 R;r 9 5 2 2 R;r 7 7 2 2 R',
  gauge: 'c 7.5 8.5 6.6 D;c 7.5 8.5 4.8 w;r 1 12 14 4 .;r 2 11 12 2 D;r 7 6 1 4 R;r 8 5 1 2 R;r 9 4 1 1 R',
  drop: 'r 7 1 2 2 T;r 6 3 4 2 T;r 5 5 6 2 T;r 4 7 8 5 T;r 5 12 6 2 T;r 6 6 1 5 t;r 5 8 1 3 t',
};

const cache = new Map();
function grid(name) {
  const g = Array.from({ length: 16 }, () => Array(16).fill(''));
  const set = (x, y, c) => { if (x >= 0 && y >= 0 && x < 16 && y < 16) g[y][x] = c === '.' ? '' : c; };
  for (const op of (S[name] || S.other).split(';')) {
    const [k, ...a] = op.split(' ');
    const c = a.pop(), n = a.map(Number);
    if (k === 'r') for (let y = 0; y < n[3]; y++) for (let x = 0; x < n[2]; x++) set(n[0] + x, n[1] + y, c);
    else if (k === 'p') set(n[0], n[1], c);
    else if (k === 't') for (let i = 0; i < n[2] / 2; i++) for (let y = 0; y < n[2] - 2 * i; y++) { set(n[0] + 2 * i, n[1] + i + y, c); set(n[0] + 2 * i + 1, n[1] + i + y, c); }
    else if (k === 'c') for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) if ((x - n[0]) ** 2 + (y - n[1]) ** 2 <= n[2] ** 2) set(x, y, c);
  }
  const full = (x, y) => g[y]?.[x] && g[y][x] !== 'o';
  for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) if (!g[y][x] && (full(x - 1, y) || full(x + 1, y) || full(x, y - 1) || full(x, y + 1))) g[y][x] = 'o';
  return g;
}

/** Simgeyi SVG olarak verir. Boy 16'nın katı olursa kenarlar tam oturur. */
export function px(name, size = 16) {
  let body = cache.get(name);
  if (!body) {
    body = '';
    const g = grid(name);
    for (let y = 0; y < 16; y++) for (let x = 0; x < 16;) {
      const c = g[y][x]; let w = 1;
      while (x + w < 16 && g[y][x + w] === c) w++;
      if (c) body += `<rect x="${x}" y="${y}" width="${w}" height="1" fill="${c === 'o' ? 'var(--px-line)' : COLORS[c]}"/>`;
      x += w;
    }
    cache.set(name, body);
  }
  return `<svg class="px" width="${size}" height="${size}" viewBox="0 0 16 16" shape-rendering="crispEdges" aria-hidden="true">${body}</svg>`;
}
export const catIcon = (c) => (c === 'document' ? 'doc' : S[c] ? c : 'other');

// ---------- Piksel yazı: gösterge rakamları ve yazı logosu (7 satır) ----------
const G = {
  0: '01110 10001 10011 10101 11001 10001 01110', 1: '00100 01100 00100 00100 00100 00100 01110', 2: '01110 10001 00001 00110 01000 10000 11111',
  3: '11110 00001 00001 01110 00001 00001 11110', 4: '00010 00110 01010 10010 11111 00010 00010', 5: '11111 10000 11110 00001 00001 10001 01110',
  6: '00110 01000 10000 11110 10001 10001 01110', 7: '11111 00001 00010 00100 01000 01000 01000', 8: '01110 10001 10001 01110 10001 10001 01110',
  9: '01110 10001 10001 01111 00001 00010 01100', '.': '0 0 0 0 0 0 1', '-': '000 000 000 111 000 000 000', '%': '11001 11010 00010 00100 01000 01011 10011',
  N: '10001 11001 11001 10101 10011 10011 10001', e: '0000 0000 0110 1001 1111 1000 0111', h: '1000 1000 1110 1001 1001 1001 1001', i: '1 0 1 1 1 1 1', r: '000 000 101 110 100 100 100',
};
/** Yazıyı piksel harflerle SVG olarak verir; scale tam sayı olunca her nokta ekrana oturur. */
export function pxText(str, scale) {
  // Büyük boyda çizgiler yarım nokta kalınlaşır.
  const bold = scale >= 4 ? 0.5 : 0;
  let x = 0, body = '';
  for (const ch of String(str)) {
    const rowsOf = (G[ch] || G['-']).split(' ');
    rowsOf.forEach((r, y) => { for (const m of r.matchAll(/1+/g)) body += `<rect x="${x + m.index}" y="${y}" width="${m[0].length + (ch === '%' ? 0 : bold)}" height="1"/>`; });
    x += rowsOf[0].length + 1 + (ch === '%' ? 1 : bold);
  }
  return `<svg class="px" role="img" aria-label="${String(str).replace(/[^\w.%-]/g, '')}" width="${(x - 1) * scale}" height="${7 * scale}" viewBox="0 0 ${x - 1} 7" fill="currentColor" shape-rendering="crispEdges">${body}</svg>`;
}
export function putPx(e, str, scale) { const k = `${str}|${scale}`; if (e.dataset.px7 !== k) { e.dataset.px7 = k; e.innerHTML = pxText(str, scale); } }

// ---------- Piksel manzara (boş liste, sihirbaz, hakkında) ----------
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
const DAY = { sky: ['#0b6a73', '#2f9a9b', '#86cfc4', '#ffe2a0'], sun: '#fff6d6', far: '#3d8f8a', mid: '#1d6a5e', near: '#0f4a43', water: ['#0c7f88', '#35b3b3', '#b9efe6'] };
const NIGHT = { sky: ['#071a22', '#0b2d38', '#14505a', '#2c7a78'], sun: '#f4f1d0', far: '#10474c', mid: '#0a3236', near: '#062224', water: ['#07333c', '#0e5a62', '#6fd0c8'] };
const hash = (x, y) => { const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453; return n - Math.floor(n); };

export function paintRiver(canvas, tick = 0, night = false) {
  const W = canvas.width, H = canvas.height, c = canvas.getContext('2d'), P = night ? NIGHT : DAY;
  const hz = Math.round(H * 0.46);
  const dot = (x, y, col) => { c.fillStyle = col; c.fillRect(x, y, 1, 1); };
  for (let y = 0; y < hz; y++) {
    const v = (y / hz) * (P.sky.length - 1), i = Math.floor(v), f = v - i;
    for (let x = 0; x < W; x++) dot(x, y, P.sky[f * 16 > BAYER[(y % 4) * 4 + (x % 4)] + 0.5 ? Math.min(i + 1, P.sky.length - 1) : i]);
  }
  const sx = Math.round(W * 0.68), sy = Math.round(hz * 0.62), sr = Math.max(4, Math.round(Math.min(W, H) * 0.09));
  for (let y = -sr; y <= sr; y++) for (let x = -sr; x <= sr; x++) if (x * x + y * y <= sr * sr) dot(sx + x, sy + y, P.sun);
  for (let x = 0; x < W; x++) {
    const far = Math.round(hz - 5 - Math.sin(x * 0.09) * 4 - Math.sin(x * 0.21 + 1) * 2);
    c.fillStyle = P.far; c.fillRect(x, far, 1, hz - far + 1);
    const mid = Math.round(hz - 1 - Math.max(0, Math.sin(x * 0.06 + 2.2) * 5));
    c.fillStyle = P.mid; c.fillRect(x, mid, 1, H - mid);
  }
  for (let y = hz; y < H; y++) {
    const d = (y - hz) / (H - hz);
    const mx = W / 2 + Math.sin(d * 5.2) * W * 0.16 * (1 - d * 0.5) + W * 0.1 * (1 - d);
    const half = 1.5 + Math.pow(d, 1.35) * W * 0.36;
    for (let x = 0; x < W; x++) {
      const off = x - mx;
      if (Math.abs(off) <= half) {
        const row = Math.floor(y - tick * (0.4 + d)), len = 3 + Math.round(d * 6);
        const h = hash(Math.floor((x + row * 3) / len), row);
        dot(x, y, P.water[h > 0.9 ? 2 : h > 0.6 ? 1 : 0]);
      } else if (Math.abs(off) <= half + 1.2) dot(x, y, P.water[2]);
      else if (hash(x, y) > 0.9 - d * 0.25) dot(x, y, P.near);
    }
  }
}
