// Tema geçişi: yeni temanın renklerinde su ekranı doldurur, ortadaki nehir yükleme gibi dolar,
// yeni tema hazır olunca su çekilir. Dört tema da bu tek dosyayı kullanır.
// <head> içinde modül olmadan yüklenir: yeni sayfanın ilk karesi de kapalı çizilsin, beyaz parlama olmasın.
(() => {
  const TEMA = {
    ilk: ['#8ccbff', '#3d93f7', '#1565e0'],
    klasik: ['#8fe0d8', '#19a39c', '#04484f'],
    modern: ['#8fd3ff', '#5b8dff', '#1f5cff'],
    renkli: ['#ffbf1f', '#ff7db8', '#62b0ff', '#ff7a47'],
  };
  const DOLUS = 850, BEKLE = 450, CEKIL = 950, SABIR = 5000;
  const az = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const yumusak = (x) => (x < 0.5 ? 4 * x * x * x : 1 - (-2 * x + 2) ** 3 / 2), sinir = (x) => Math.max(0, Math.min(1, x));
  let mesgul = false;

  function perde(tema) {
    const renk = TEMA[tema], cv = document.createElement('canvas'), piksel = tema === 'klasik';
    cv.setAttribute('aria-hidden', 'true');
    cv.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;max-width:none;max-height:none;margin:0;padding:0;border:0;background:none;z-index:2147483647;visibility:visible;display:block';
    document.documentElement.append(cv);
    // Açık pencerelerin (dialog) de üstünde kalsın.
    const uste = () => { try { cv.popover = 'manual'; if (cv.matches(':popover-open')) cv.hidePopover(); cv.showPopover(); } catch {} };
    uste();
    const c = cv.getContext('2d');
    // su: 0 boş, 1 dolu. nehir: amblemdeki nehrin doluluğu. amblem: görünürlüğü.
    const ciz = (su, nehir, amblem, t) => {
      const w = innerWidth, h = innerHeight, k = Math.min(2, devicePixelRatio || 1);
      if (cv.width !== Math.round(w * k) || cv.height !== Math.round(h * k)) { cv.width = Math.round(w * k); cv.height = Math.round(h * k); }
      c.setTransform(k, 0, 0, k, 0, 0); c.clearRect(0, 0, w, h);
      if (az) { c.globalAlpha = su; c.fillStyle = renk[renk.length - 1]; c.fillRect(0, 0, w, h); c.globalAlpha = 1; }
      else renk.forEach((r, i) => {
        // Katmanlar art arda gelir, çekilirken de art arda iner.
        const n = renk.length - 1, gec = (i / n) * 0.3, p = yumusak(sinir((su - gec) / 0.7));
        if (p <= 0) return;
        c.fillStyle = r;
        if (p >= 1) { c.fillRect(0, 0, w, h); return; }
        const boy = Math.min(46, h * 0.07) * Math.sin(Math.PI * Math.min(1, p * 1.1 + 0.08)) + 5, y = h + boy * 2 - p * (h + boy * 4), adim = piksel ? 14 : 6;
        c.beginPath(); c.moveTo(0, h);
        for (let x = 0; x <= w + adim; x += adim) {
          let d = y + Math.sin(x / (w * 0.13 + i * 22) + t * 5 + i * 1.7) * boy + Math.sin(x / (w * 0.055 + 20) - t * 4 + i) * boy * 0.35;
          if (piksel) { d = Math.round(d / 14) * 14; c.lineTo(x, d); c.lineTo(x + adim, d); } else c.lineTo(x, d);
        }
        c.lineTo(w + adim, h); c.closePath(); c.fill();
      });
      if (amblem > 0) logo(w / 2, h / 2, Math.min(150, h * 0.26) * (0.8 + 0.2 * amblem), amblem, nehir);
    };
    const S = { tepe: new Path2D('M0 62C22 42 40 44 64 58C88 44 106 42 128 62V128H0Z'), nehir: new Path2D('M62 57C80 64 84 70 66 77C40 87 34 98 46 128H108C78 104 82 92 92 82C104 69 90 60 66 57Z') };
    function logo(x, y, boy, alfa, dolu) {
      c.save(); c.globalAlpha = alfa; c.translate(x - boy / 2, y - boy / 2); c.scale(boy / 128, boy / 128);
      c.fillStyle = '#fff'; c.beginPath(); c.arc(64, 64, 68, 0, 7); c.fill();
      c.beginPath(); c.arc(64, 64, 62, 0, 7); c.clip();
      c.fillStyle = '#1f5cff'; c.fillRect(0, 0, 128, 128);
      c.fillStyle = '#fff'; c.beginPath(); c.arc(64, 46, 20, 0, 7); c.fill();
      c.fillStyle = '#0b2478'; c.fill(S.tepe);
      c.fillStyle = '#2446a8'; c.fill(S.nehir);
      c.beginPath(); c.rect(0, 0, 128, 56 + 72 * dolu); c.clip(); c.fillStyle = '#8fd3ff'; c.fill(S.nehir);
      c.restore();
    }
    return { cv, ciz, uste };
  }
  // Pencere gizliyse kareler durur; geçiş yine de zamanında bitsin.
  const oynat = (sure, kare) => new Promise((bitti) => {
    const bas = performance.now(); let son = false;
    const bit = () => { if (!son) { son = true; kare(1, performance.now() / 1000); bitti(); } };
    setTimeout(bit, sure + 250);
    const f = (now) => { if (son) return; const p = sinir((now - bas) / sure); if (p >= 1) return bit(); kare(p, now / 1000); requestAnimationFrame(f); };
    requestAnimationFrame(f);
  });
  async function cek(p) {
    p.uste();
    await oynat(az ? 250 : CEKIL, (x, t) => p.ciz(1 - x, 1, sinir(1 - x * 4), t));
    p.cv.remove(); mesgul = false;
  }

  /** Perdeyi kapatır, sonra adrese gider. Sayfa açılmazsa perde kendiliğinden kalkar. */
  async function git(tema, adres) {
    if (mesgul || !TEMA[tema]) return;
    mesgul = true;
    const p = perde(tema);
    await oynat(az ? 200 : DOLUS, (x, t) => p.ciz(x, sinir((x - 0.6) / 0.4) * 0.35, sinir((x - 0.55) / 0.3), t));
    const u = new URL(adres, location.href); u.hash = 'gecis=' + tema;
    location.replace(u);
    setTimeout(() => cek(p), SABIR);
  }

  let hazir; const hazirOldu = new Promise((r) => { hazir = r; });
  const gelen = /^#gecis=(\w+)$/.exec(location.hash)?.[1];
  if (gelen) {
    history.replaceState(null, '', location.pathname + location.search);
    if (TEMA[gelen]) {
      mesgul = true;
      const p = perde(gelen); p.ciz(1, 0.35, 1, 0);
      const boyut = () => p.ciz(1, 0.35, 1, 0); addEventListener('resize', boyut);
      const yuklendi = new Promise((r) => { if (document.readyState === 'complete') r(); else addEventListener('load', r); });
      const dolum = oynat(BEKLE, (x, t) => p.ciz(1, 0.35 + 0.65 * yumusak(x), 1, t));
      Promise.race([Promise.all([yuklendi, hazirOldu.then(() => document.fonts?.ready), dolum]), new Promise((r) => setTimeout(r, SABIR))])
        .then(() => { removeEventListener('resize', boyut); return cek(p); });
    }
  }
  // Arayüz ilk listesini çizince hazir() çağırır.
  window.nehirGecis = { git, hazir };
})();
