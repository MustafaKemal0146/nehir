// Nehir içerik betiği: sayfadaki <video>/<audio>/<source> adreslerini bildirir ve oynatıcıların
// üstüne küçük bir indirme düğmesi koyar: tıklayınca Video / MP3 menüsü; "Video"da çözünürlük listesi.
(() => {
  'use strict';
  if (window.__nehirContent) return;
  window.__nehirContent = true;

  const api = globalThis.browser ?? globalThis.chrome;
  function bestFromSrcset(srcset) {
    let bestUrl = '', bestW = -1;
    for (const part of String(srcset || '').split(',')) {
      const toks = part.trim().split(/\s+/);
      if (!toks[0]) continue;
      let w = 1;
      const d = toks[1] || '';
      if (/^\d+w$/i.test(d)) w = parseInt(d, 10);
      else if (/^[\d.]+x$/i.test(d)) w = parseFloat(d) * 1000;
      if (w > bestW) { bestW = w; bestUrl = toks[0]; }
    }
    return bestUrl;
  }
  function highResGuess(raw) {
    try {
      const u = new URL(raw, location.href);
      if (u.pathname === '/_next/image' && u.searchParams.get('url')) {
        return new URL(u.searchParams.get('url'), location.href).href;
      }
      if (u.hostname === 'pbs.twimg.com') {
        u.searchParams.set('name', 'orig');
        return u.href;
      }
      const wp = u.pathname.replace(/-\d{2,5}x\d{2,5}(\.[a-z0-9]{3,5})$/i, '$1');
      if (wp !== u.pathname) { u.pathname = wp; return u.href; }
      const wiki = u.pathname.replace(/^(\/.*?)\/thumb\/(.+)\/\d+px-[^/]+$/, '$1/$2');
      if (wiki !== u.pathname) { u.pathname = wiki; u.search = ''; return u.href; }
      return u.href;
    } catch { return raw; }
  }
  function imgExt(url) {
    try {
      const p = new URL(url, location.href).pathname;
      const m = p.match(/\.(png|jpe?g|webp|avif|svg|gif)$/i);
      if (!m) return '';
      const e = m[1].toLowerCase();
      return e === 'jpg' ? 'jpeg' : e;
    } catch { return ''; }
  }
  function collectPageImages() {
    const map = new Map();
    const add = (raw, w, h, alt) => {
      let url;
      try { url = new URL(raw, location.href).href; } catch { return; }
      if (!/^https?:/i.test(url)) return;
      const hi = highResGuess(url);
      const area = (w || 0) * (h || 0);
      const prev = map.get(hi) || map.get(url);
      if (prev && prev.area >= area) return;
      const entry = { url: hi, fallbackUrl: url, width: w || 0, height: h || 0, area, format: imgExt(hi) || imgExt(url), alt: String(alt || '').trim().slice(0, 80) };
      map.set(hi, entry);
    };
    document.querySelectorAll('picture source[srcset]').forEach((s) => {
      const best = bestFromSrcset(s.srcset);
      if (best) add(best, 0, 0, '');
    });
    document.querySelectorAll('img').forEach((img) => {
      const best = bestFromSrcset(img.getAttribute('srcset') || img.getAttribute('data-srcset'))
        || img.getAttribute('data-original') || img.getAttribute('data-lazy-src') || img.getAttribute('data-src')
        || img.currentSrc || img.src;
      if (best) add(best, img.naturalWidth, img.naturalHeight, img.alt);
    });
    document.querySelectorAll('meta[property="og:image"], meta[name="twitter:image"]').forEach((m) => {
      if (m.content) add(m.content, 0, 0, 'meta');
    });
    document.querySelectorAll('[style*="background"]').forEach((el) => {
      const m = /url\(\s*['"]?([^'")\s]+)['"]?\s*\)/i.exec(el.getAttribute('style') || '');
      if (m) add(m[1], 0, 0, '');
    });
    document.querySelectorAll('a[href]').forEach((a) => {
      if (imgExt(a.href)) add(a.href, 0, 0, a.textContent || '');
    });
    return [...map.values()].sort((a, b) => b.area - a.area).slice(0, 300);
  }
  api.runtime.onMessage.addListener((msg, sender, respond) => {
    if (sender.id !== api.runtime.id) return;
    if (msg.type === "pageLinks") {
      const links = new Map();
      for (const a of document.links) {
        if (/^https?:$/i.test(a.protocol) && a.href.length <= 8192) links.set(a.href, (a.textContent || "").trim().slice(0, 120));
        if (links.size === 500) break;
      }
      respond([...links]);
    } else if (msg.type === "pageImages") {
      respond(collectPageImages());
    }
  });
  const I = globalThis.NehirI18n;
  const send = (msg) => { try { return api.runtime.sendMessage(msg); } catch { return Promise.resolve(null); } };

  // ---- Adres bildirimi ----
  const seen = new Set();
  function scan() {
    const items = [];
    document.querySelectorAll('video, audio, source').forEach((el) => {
      const url = el.currentSrc || el.src;
      if (!url || !/^https?:/i.test(url) || seen.has(url)) return;
      seen.add(url);
      items.push({ url, type: el.type || '' });
    });
    if (items.length) send({ type: 'pageMedia', items });
  }
  scan();
  new MutationObserver(() => scan()).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['src'] });
  document.addEventListener('loadedmetadata', scan, true);
  document.addEventListener('playing', scan, true);

  // ---- Dosya özeti (SHA-256 vb.) bulma ----
  // Arka plan betiği, bu sayfadan başlatılan bir indirme için sorar. Sayfada dosya adının yakınında yazan özet
  // aranır; bulunamazsa sayfadaki SHA256SUMS / *.sha256 bağlantıları döndürülür (arka plan onları okur).
  const HEX = /(?:^|[^a-f0-9])([a-f0-9]{128}|[a-f0-9]{64}|[a-f0-9]{40}|[a-f0-9]{32})(?![a-f0-9])/gi;
  const ALGO_WORD = /\b(sha-?512|sha-?256|sha-?1|md5)\b/i;
  const SUMS_LINK = /(sha(256|512|1)?sums?|checksums?|md5sums?)(\.txt|\.asc)?$|\.(sha256|sha512|sha1|md5)(sum)?(\.txt)?$/i;
  const FILE_TOKEN = /[\w.+-]+\.(?:iso|img|zip|gz|tgz|xz|bz2|zst|7z|rar|tar|exe|msi|deb|rpm|dmg|pkg|appimage|apk|bin|run|jar|whl|msix|flatpak)\b/gi;
  const hashesIn = (line) => [...line.matchAll(HEX)].map((m) => m[1].toLowerCase());
  // 64/128 haneli değerler (SHA-256/512) kendi başına güvenilirdir; 32/40 hane (MD5/SHA-1, git commit kimliği de olabilir)
  // yalnızca satırda algoritma adı yazıyorsa kabul edilir.
  // Satırda dosya adı tam olarak geçiyor mu? ("server.iso", "live-server.iso" ya da "server.iso.sha256" içinde sayılmaz.)
  function hasName(low, names) {
    for (const n of names) {
      for (let i = low.indexOf(n); i >= 0; i = low.indexOf(n, i + 1)) {
        const before = low[i - 1] || '', after = low[i + n.length] || '', next = low[i + n.length + 1] || '';
        if (/[\w.-]/.test(before)) continue;
        if (/[\w-]/.test(after) || (after === '.' && /\w/.test(next))) continue;
        return true;
      }
    }
    return false;
  }
  function pick(hashes, context) {
    const word = (ALGO_WORD.exec(context) || [])[1]?.toLowerCase().replace('-', '');
    const byLen = { 32: 'md5', 40: 'sha1', 64: 'sha256', 128: 'sha512' };
    for (const len of [64, 128, 40, 32]) {
      const h = hashes.find((x) => x.length === len);
      if (!h) continue;
      if (len >= 64 || word === byLen[len]) return `${byLen[len]}:${h}`;
    }
    return null;
  }
  function findChecksum(filename, url) {
    const names = new Set();
    const add = (n) => { n = String(n || '').trim().toLowerCase(); if (n.length >= 3) names.add(n); };
    add(filename);
    try { add(decodeURIComponent(new URL(url).pathname.split('/').pop())); } catch {}
    const text = document.body ? document.body.innerText : '';
    if (!text || text.length > 4_000_000) return { checksum: null, links: [] };
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i++) {
      const low = lines[i].toLowerCase();
      if (!hasName(low, names)) continue;
      // Aynı satır, sonra yakın satırlar (tablolarda özet çoğu zaman alt/üst satırdadır).
      for (const j of [i, i + 1, i - 1, i + 2, i + 3, i - 2]) {
        if (j < 0 || j >= lines.length) continue;
        // Yan satır başka bir dosyanın adını taşıyorsa onun özetidir, bizim değil.
        if (j !== i && [...lines[j].matchAll(FILE_TOKEN)].some((m) => !names.has(m[0].toLowerCase()))) continue;
        const ctx = [lines[j - 1], lines[j], lines[j + 1]].filter(Boolean).join(' ');
        const c = pick(hashesIn(lines[j]), ctx);
        if (c) return { checksum: c, links: [] };
      }
    }
    // Sayfada tek bir SHA-256/512 varsa ve sayfa özetten söz ediyorsa (tek dosyalık indirme sayfaları).
    const all = [...new Set(hashesIn(text).filter((h) => h.length >= 64))];
    if (all.length === 1 && /sha-?(256|512)|checksum|sağlama|hash/i.test(text)) {
      return { checksum: `${all[0].length === 64 ? 'sha256' : 'sha512'}:${all[0]}`, links: [] };
    }
    const links = [...document.querySelectorAll('a[href]')]
      .map((a) => a.href)
      .filter((h) => /^https?:/i.test(h) && SUMS_LINK.test(h.split(/[?#]/)[0]))
      .sort((a, b) => [...names].some((n) => b.toLowerCase().includes(n)) - [...names].some((n) => a.toLowerCase().includes(n)));
    return { checksum: null, links: [...new Set(links)].slice(0, 4) };
  }
  api.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (msg?.type !== 'findChecksum') return false;
    try { sendResponse(findChecksum(msg.filename, msg.url)); } catch { sendResponse({ checksum: null, links: [] }); }
    return false;
  });

  // ---- İndirme düğmesi ----
  let enabled = false;
  let sniff = true;
  const streams = new Map();
  const streamFor = new WeakMap();
  let page = location.href;
  let activeHls = null;
  // Çarpıyla kapatılan sayfa adresi. Yalnızca bu sayfa yüklemesi için geçerlidir (kalıcı değil):
  // sayfa yenilenince ya da başka videoya geçilince (adres değişince) düğme geri gelir.
  let closedFor = null;

  const ICON_DL = '<svg width="26" height="26" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><clipPath id="c"><circle cx="64" cy="64" r="62"/></clipPath><g clip-path="url(#c)"><rect width="128" height="72" fill="#1f5cff"/><circle cx="64" cy="46" r="20" fill="#ffffff"/><path d="M0 62C22 42 40 44 64 58C88 44 106 42 128 62V128H98L72 92L56 128H0Z" fill="#0b2478"/><path d="M62 57C80 64 84 70 66 77C40 87 34 98 46 128H108C78 104 82 92 92 82C104 69 90 60 66 57Z" fill="#8fd3ff"/></g></svg>';
  const box = document.createElement('div');
  box.style.cssText = 'all:initial;position:fixed;z-index:2147483647;display:none;';
  const root = box.attachShadow({ mode: 'closed' });
  root.innerHTML = `
    <style>
      *{box-sizing:border-box;font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
      .wrap{position:relative;width:34px;height:34px}
      .main{all:unset;box-sizing:border-box;width:34px;height:34px;border-radius:10px;cursor:pointer;display:grid;place-items:center;color:#fff;
        background:#fff;box-shadow:0 2px 10px rgba(0,0,0,.45);transition:transform .12s,filter .12s}
      .main:hover{transform:scale(1.07);filter:brightness(1.1)}
      .x{all:unset;box-sizing:border-box;position:absolute;top:-7px;right:-7px;width:18px;height:18px;border-radius:50%;cursor:pointer;display:grid;place-items:center;
        background:#0f1624;color:#c9d3e6;border:1px solid rgba(255,255,255,.18);opacity:0;transition:opacity .12s}
      .wrap:hover .x,.x:focus-visible{opacity:1}
      .x:hover{background:#e5484d;color:#fff;border-color:transparent}
      .menu{position:absolute;top:40px;right:0;min-width:236px;max-height:340px;overflow-y:auto;padding:6px;border-radius:12px;white-space:nowrap;
        background:rgba(15,22,36,.97);border:1px solid rgba(255,255,255,.12);box-shadow:0 10px 30px rgba(0,0,0,.5);display:none}
      .menu.open{display:block}
      .head{display:flex;align-items:center;gap:8px;font-size:11px;font-weight:700;letter-spacing:.06em;text-transform:uppercase;color:#7f8ca6;padding:6px 10px 4px}
      .back{all:unset;cursor:pointer;color:#9fb0cc;display:grid;place-items:center;width:20px;height:20px;border-radius:6px}
      .back:hover{background:rgba(255,255,255,.1);color:#fff}
      .item{all:unset;box-sizing:border-box;width:100%;display:flex;align-items:center;gap:10px;padding:9px 10px;border-radius:8px;cursor:pointer;color:#e8edf6;font-size:13px;font-weight:500}
      .item:hover{background:rgba(255,255,255,.09)}
      .item svg{flex:none;color:#4aa3ff}
      .item.audio svg{color:#ffb454}
      .item .sub{margin-left:auto;color:#8b97ad;font-size:12px;font-variant-numeric:tabular-nums;padding-left:14px}
      .item.best{font-weight:700}
      .note{color:#8b97ad;font-size:12px;padding:8px 10px}
      .spin{display:inline-block;width:12px;height:12px;border:2px solid #3b4a68;border-top-color:#4aa3ff;border-radius:50%;margin-right:8px;vertical-align:-2px;animation:r .8s linear infinite}
      @keyframes r{to{transform:rotate(360deg)}}
      .toast{position:absolute;top:3px;right:42px;padding:7px 12px;border-radius:9px;font-size:12.5px;font-weight:600;color:#fff;white-space:nowrap;
        background:rgba(15,22,36,.96);border:1px solid rgba(255,255,255,.14);box-shadow:0 4px 16px rgba(0,0,0,.45);display:none}
      .toast.show{display:block}
      .toast.ok{border-color:#2ea043;color:#7ee2a0}
      .toast.bad{border-color:#e5484d;color:#ff9aa5}
    </style>
    <div class="wrap">
      <div class="toast"></div>
      <button class="main" type="button" aria-label="Nehir">
        ${ICON_DL}
      </button>
      <button class="x" type="button" aria-label="×">
        <svg width="9" height="9" viewBox="0 0 12 12"><path d="M2 2l8 8M10 2l-8 8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>
      </button>
      <div class="menu"></div>
    </div>`;
  const $ = (s) => root.querySelector(s);
  const menu = $('.menu');
  const mainBtn = $('.main');
  const toastEl = $('.toast');
  document.documentElement.appendChild(box);

  const ICON_OK = '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#0b2478" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>';
  const ICON_VIDEO = '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="13" height="14" rx="2"/><path d="M16 10l5-3v10l-5-3"/></svg>';
  const ICON_MUSIC = '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/></svg>';
  const ICON_BACK = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M15 5l-7 7 7 7"/></svg>';

  const el = (html) => { const d = document.createElement('div'); d.innerHTML = html.trim(); return d.firstElementChild; };
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmtSize = (n) => {
    if (!(n > 0)) return '';
    const u = ['B', 'KB', 'MB', 'GB']; let i = 0;
    while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
    return '~' + (n >= 100 || i === 0 ? n.toFixed(0) : n.toFixed(1)) + ' ' + u[i];
  };

  // ---- Menü görünümleri ----
  function showMain() {
    menu.innerHTML = `
      <div class="head">${esc(I.t('ovTitle'))}</div>
      <button class="item video" type="button" data-act="video">${ICON_VIDEO}<span>${esc(I.t('ovVideo'))}</span></button>
      <button class="item audio" type="button" data-act="audio">${ICON_MUSIC}<span>${esc(I.t('ovAudio'))}</span></button>`;
  }

  function currentTarget() {
    const src = current?.currentSrc || current?.src || '';
    const stream = streamFor.get(current);
    if (sniff && stream && streams.has(stream.url) && stream.src === src && stream.page === location.href) {
      return { direct: false, url: stream.pageOnly ? location.href : stream.url };
    }
    // blob: ve parçalı akışlarda sayfa adresi yt-dlp'ye verilir; düz dosyada doğrudan adres.
    const direct = /^https?:/i.test(src) && /\.(mp4|webm|mkv|mov|m4v|mp3|m4a|ogg)(\?|#|$)/i.test(src);
    return { direct, url: direct ? src : location.href };
  }

  let formatsToken = 0;
  async function showQuality() {
    const token = ++formatsToken;
    menu.innerHTML = `
      <div class="head"><button class="back" type="button" data-act="back" aria-label="${esc(I.t('ovBack'))}">${ICON_BACK}</button><span>${esc(I.t('ovQuality'))}</span></div>
      <button class="item best" type="button" data-act="q" data-q="best">${ICON_VIDEO}<span>${esc(I.t('ovBest'))}</span></button>
      <div class="note"><i class="spin"></i>${esc(I.t('ovLoading'))}</div>`;
    const { url } = currentTarget();
    const res = await send({ type: 'formats', url, referer: location.href });
    if (token !== formatsToken || !menu.classList.contains('open')) return; // kullanıcı başka yere geçti
    const note = menu.querySelector('.note');
    if (!note) return;
    let options = [];
    let message = '';
    if (res?.ok && Array.isArray(res.options) && res.options.length) {
      options = res.options;
    } else {
      // Liste alınamadı (yt-dlp yok, adres desteklenmiyor…): yaklaşık, en çok kullanılan çözünürlükler.
      options = [1080, 720, 480, 360].map((h) => ({ height: h, size: 0 }));
      message = res?.error === 'ytdlp_missing' ? I.t('ovNoYtdlp') : I.t('ovApprox');
    }
    note.remove();
    for (const o of options) {
      menu.append(el(`<button class="item" type="button" data-act="q" data-q="${o.height}">${ICON_VIDEO}<span>${o.height}p</span><span class="sub">${esc(fmtSize(o.size))}</span></button>`));
    }
    if (message) menu.append(el(`<div class="note">${esc(message)}</div>`));
  }

  function toast(text, kind) {
    toastEl.textContent = text;
    toastEl.className = 'toast show ' + kind;
    clearTimeout(toast.t);
    toast.t = setTimeout(() => { toastEl.className = 'toast'; }, 2600);
  }

  async function startDownload({ audio, quality }) {
    const { direct, url } = currentTarget();
    closeMenu();
    const res = await send({
      type: 'download', url, referer: location.href, kind: direct && !audio ? 'file' : 'video', audio, quality, title: document.title,
    });
    const ok = !!(res && res.ok);
    toast(ok ? I.t('ovSent') : I.t('ovFailed'), ok ? 'ok' : 'bad');
    mainBtn.innerHTML = ok ? ICON_OK : ICON_DL;
    setTimeout(() => { mainBtn.innerHTML = ICON_DL; }, 1800);
  }

  const labels = () => {
    $('.x').title = I.t('ovHide');
    mainBtn.title = I.t('ovTitle');
  };

  Promise.resolve(I.ready).then(() => send({ type: 'overlayState', startedAt: performance.timeOrigin })).then((s) => {
    if (s?.lang) I.setLang(s.lang);
    labels();
    enabled = s?.enabled ?? true;
    sniff = s?.sniff ?? true;
    for (const entry of s?.streams || []) remember(entry);
    refreshHls();
  });
  try {
    api.storage.onChanged.addListener((ch, area) => {
      if (area !== 'local') return;
      if (ch.settings) {
        enabled = ch.settings.newValue?.overlay ?? true;
        sniff = ch.settings.newValue?.sniff ?? true;
        if (!enabled || !sniff) resetHls();
        else refreshHls();
      }
      if (ch.appLanguage) { I.setLang(ch.appLanguage.newValue); labels(); }
    });
  } catch {}

  let current = null;
  let hideTimer = null;
  const closeMenu = () => { menu.classList.remove('open'); formatsToken++; };

  function resetHls() {
    streams.clear();
    activeHls = null;
    current = null;
    box.style.display = 'none';
    closeMenu();
  }

  function remember(stream) {
    if (!sniff || !/^https?:\/\//i.test(stream?.url)) return;
    if (page !== location.href) { resetHls(); page = location.href; }
    streams.set(stream.url, stream);
    if (streams.size > 40) streams.delete(streams.keys().next().value);
  }

  // Match an explicit source first. For MediaSource, avoid assigning an unrelated
  // playlist to a player when more than one video could own the request.
  function refreshHls() {
    if (page !== location.href) { resetHls(); page = location.href; }
    if (!enabled || !sniff || !streams.size || menu.classList.contains('open')) return;
    const videos = [...document.querySelectorAll('video')];
    const source = v => v.currentSrc || v.src || '';
    const playing = videos.filter(v => !v.paused && !v.ended);
    const candidates = playing.length ? playing : videos;
    const video = candidates.find(v => streams.has(source(v))) ||
      (candidates.length === 1 && /^(blob:|$)/i.test(source(candidates[0])) ? candidates[0] : null);
    if (!video) {
      if (current && current === activeHls) { box.style.display = 'none'; current = null; }
      activeHls = null;
      return;
    }
    const src = source(video);
    const previous = streamFor.get(video);
    const entry = streams.get(src) || (previous?.src === src && previous.page === page && streams.has(previous.url)
      ? previous : [...streams.values()].sort((a,b) => a.time - b.time)[0]);
    streamFor.set(video, { ...entry, src, page });
    activeHls = video;
    show(video);
  }

  api.runtime.onMessage.addListener((msg, sender) => {
    if (sender.id !== api.runtime.id || msg?.type !== 'hlsDetected') return;
    remember(msg.stream);
    refreshHls();
  });
  for (const event of ['playing', 'loadedmetadata', 'resize', 'emptied']) {
    document.addEventListener(event, refreshHls, true);
  }
  new MutationObserver(() => { if (streams.size) refreshHls(); })
    .observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['src'] });
  addEventListener('popstate', refreshHls);

  function place(video) {
    const r = video.getBoundingClientRect();
    if (!enabled || !video.isConnected || r.right <= 0 || r.left >= innerWidth || r.width < 240 || r.height < 140 || r.bottom < 0 || r.top > innerHeight) { box.style.display = 'none'; closeMenu(); return; }
    box.style.display = 'block';
    box.style.top = Math.max(10, r.top + 12) + 'px';
    box.style.left = Math.max(10, Math.min(innerWidth - 46, r.right - 46)) + 'px';
  }
  function show(video) {
    if (!enabled || (window.top !== window && video !== activeHls)) return;
    if (closedFor !== null) {
      if (closedFor === location.href) return; // bu video için kapatıldı
      closedFor = null;                          // başka videoya/sayfaya geçildi: geri gelsin
    }
    current = video;
    clearTimeout(hideTimer);
    place(video);
  }
  function scheduleHide() {
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => { if (!menu.classList.contains('open') && current !== activeHls) { box.style.display = 'none'; current = null; refreshHls(); } }, 1800);
  }

  document.addEventListener('mouseover', (e) => {
    const v = e.target instanceof Element ? e.target.closest('video') : null;
    if (v) show(v);
  }, true);
  document.addEventListener('mouseout', (e) => { if (e.target instanceof Element && e.target.closest('video')) scheduleHide(); }, true);
  box.addEventListener('mouseenter', () => clearTimeout(hideTimer));
  box.addEventListener('mouseleave', () => scheduleHide());
  addEventListener('scroll', () => { if (current) place(current); }, true);
  addEventListener('resize', () => { if (current) place(current); });
  document.addEventListener('click', (e) => { if (!e.composedPath().includes(box)) closeMenu(); }, true);

  mainBtn.addEventListener('click', (e) => {
    e.preventDefault(); e.stopPropagation();
    if (menu.classList.contains('open')) { closeMenu(); return; }
    showMain();
    menu.classList.add('open');
  });
  $('.x').addEventListener('click', (e) => {
    e.preventDefault(); e.stopPropagation();
    current = null;
    closedFor = location.href; // kalıcı değil: yenileyince ya da başka videoya geçince geri gelir
    box.style.display = 'none';
    closeMenu();
  });
  menu.addEventListener('click', (e) => {
    const item = e.target instanceof Element ? e.target.closest('[data-act]') : null;
    if (!item || !current) return;
    e.preventDefault(); e.stopPropagation();
    const act = item.dataset.act;
    if (act === 'back') showMain();
    else if (act === 'audio') startDownload({ audio: true });
    else if (act === 'video') {
      // Düz dosyalarda (mp4 vb.) çözünürlük seçeneği yoktur: doğrudan indir.
      if (currentTarget().direct) startDownload({ audio: false });
      else showQuality();
    } else if (act === 'q') startDownload({ audio: false, quality: item.dataset.q });
  });
})();
