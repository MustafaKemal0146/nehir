import { releaseNotes } from '../../ui/src/release-notes.js';
import { renderMcpSettings } from '../../ui/src/mcp-ui.js';
import { DESIGNS, HERE, goDesign } from './design.js';
import { api } from './api.js';
import { expandUrls } from './batch.js';
import { getLanguage, t } from './i18n.js';
import { paintRiver, putPx, pxText } from './pixel.js';
import { animOn, setAnim, h, ico, win, toast, toastError, guard, field, row, text, check, select, range, group, tabs, fmtSize } from './ui.js';

const isUrl = (s) => /^https?:\/\/\S+$/i.test(s.trim());
const badge = (ok, label) => h(`span.badge.${ok ? 'ok' : 'off'}`, null, h('i.lamp', { className: `lamp ${ok ? 'on' : ''}` }), label);
export const connected = (ts) => ts && Date.now() / 1000 - ts < 180;
export const isNight = () => document.documentElement.dataset.theme === 'night';

/** Canlı nehir manzarası; pencere kapanınca kendiliğinden durur. */
export function scene(canvas) {
  let n = 0;
  paintRiver(canvas, 0, isNight());
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const id = setInterval(() => {
    if (!canvas.isConnected) return clearInterval(id);
    if (canvas.offsetParent !== null && (animOn() || !canvas.closest('#empty'))) paintRiver(canvas, ++n, isNight());
  }, 160);
}

// ---------- yt-dlp kurulumu ----------
export async function installYtdlp(btn) {
  const un = await api.on('tool-install-progress', (p) => {
    const pct = p.total > 0 ? Math.min(100, Math.floor((p.done / p.total) * 100)) : null;
    btn.textContent = `${p.name} ${pct != null ? '%' + pct : fmtSize(p.done)} · ${p.step}/${p.steps}`;
    btn.style.setProperty('--fill', `${pct ?? 0}%`);
  });
  const old = btn.textContent;
  btn.disabled = true; btn.classList.add('filling'); btn.textContent = t('settings.installing');
  try { await api.installYtdlp(); toast(t('toast.ytdlpInstalled'), 'ok'); return true; }
  catch (e) { toastError(e); btn.textContent = old; return false; }
  finally { un?.(); btn.disabled = false; btn.classList.remove('filling'); }
}
function ytdlpLine(status, after) {
  const line = h('div.pair', null, badge(status.ytdlp, `${t('settings.ytdlp')}: ${status.ytdlp ? t('settings.ytdlpOk') : t('settings.ytdlpMissing')}`));
  if (!status.ytdlp) { const b = h('button.btn', { type: 'button', onclick: async () => { if (await installYtdlp(b)) after(); } }, t('settings.ytdlpInstall')); line.append(b); }
  return line;
}

// ---------- Ekle ----------
const VIDEO_HOSTS = /(^|\.)(youtube\.com|youtu\.be|vimeo\.com|dailymotion\.com|twitch\.tv|tiktok\.com|instagram\.com|facebook\.com|fb\.watch|twitter\.com|x\.com|reddit\.com|bilibili\.com)$/i;
const looksLikeVideo = (u) => { try { const x = new URL(u); return VIDEO_HOSTS.test(x.hostname) || /\.(m3u8|mpd)(\?|$)/i.test(x.pathname); } catch { return false; } };
const CHECKSUM = /^(?:(md5|sha-?1|sha-?256|sha-?512)\s*:\s*)?([a-f0-9]{32}|[a-f0-9]{40}|[a-f0-9]{64}|[a-f0-9]{128})$/i;

export async function openAdd(prefill = '') {
  let start = prefill;
  if (!start) { try { const c = (await api.readClipboard())?.trim?.() || ''; if (isUrl(c.split('\n')[0])) start = c; } catch {} }
  const urls = h('textarea', { rows: 4, spellcheck: false, placeholder: t('addDialog.placeholder'), value: start });
  const list = h('div.preview'), more = h('details', null, h('summary'), list);
  const video = check(t('addDialog.video'), false, () => sync(false));
  const quality = select(['default', 'best', '2160', '1440', '1080', '720', '480', 'audio'].map((q) => [q, t('q.' + q)]), 'default');
  const sum = text('', { placeholder: t('addDialog.checksumPh') });
  const qf = field(t('addDialog.quality'), quality), cf = field(t('addDialog.checksum'), sum, t('addDialog.checksumHint'));
  let ready = null;
  const go = h('button.btn.main', { type: 'button' }, t('addDialog.start'));
  const sync = (guess = true) => {
    if (guess) video.input.checked = urls.value.split('\n').some(looksLikeVideo);
    try { ready = expandUrls(urls.value); } catch { ready = null; }
    go.disabled = !ready?.length;
    more.hidden = ready?.length === 0;
    more.classList.toggle('bad', !ready);
    more.firstChild.textContent = ready ? `${t('preview')} · ${ready.length}` : t('invalidBatch');
    list.replaceChildren(...(ready || []).map((u) => h('div', null, u)));
    qf.hidden = !video.input.checked;
    cf.hidden = video.input.checked || ready?.length !== 1;
  };
  urls.oninput = () => sync();
  const w = win({ id: 'dlg-add', title: t('addDialog.title'), icon: 'add', buttons: [{ label: t('cancel') }, go],
    body: [field(t('detail.url'), urls, t('pattern')), more, video, qf, cf, h('p.hint', null, t('addDialog.hint'))] });
  go.onclick = async () => {
    const isVideo = video.input.checked, sumText = cf.hidden ? '' : sum.value.trim();
    if (sumText && !CHECKSUM.test(sumText)) { toast(t('ck.invalid'), 'bad'); sum.focus(); return; }
    go.disabled = true;
    try { await api.add(ready, isVideo, isVideo && quality.value !== 'default' ? quality.value : null, sumText || null); toast(t('toast.added'), 'ok'); w.close(); }
    catch (e) { toastError(e); go.disabled = false; }
  };
  urls.onkeydown = (e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !go.disabled) go.click(); };
  sync(); urls.focus(); urls.select();
}

// ---------- Bağlantıyı yenile ----------
export function openRenew(d) {
  const url = h('input', { type: 'url', placeholder: 'https://' });
  const buttons = [{ label: t('cancel') }];
  const canSource = d.referer && d.error === 'renew_link';
  if (canSource) buttons.push({ label: t('source'), fn: () => api.renew(d.id, null) });
  buttons.push({ label: t('resume'), main: true, fn: async () => { if (!isUrl(url.value)) { url.focus(); return false; } await api.renew(d.id, url.value.trim()); } });
  win({ id: 'dlg-renew', cls: 'small', title: t('renew_link'), icon: 'link', buttons, body: [h('p.fname', null, d.file_name), field(t('paste'), url, canSource ? t('captureAgain') : null)] });
  url.focus();
}

// ---------- Site tarama ----------
export function openScan() {
  const url = h('input', { type: 'url', placeholder: 'https://' }), types = text('pdf, zip, mp4');
  const depth = h('input', { type: 'number', min: 0, max: 3, value: 1 }), local = check(t('local'), true);
  const note = h('p.hint', null, t('bounds')), results = h('div.picker', { hidden: true });
  let busy = false;
  const picked = () => [...results.querySelectorAll('input:checked')].map((c) => c.value);
  const add = h('button.btn.main', { type: 'button', disabled: true, onclick: () => { const u = picked(); w.close(); openAdd(u.join('\n')); } }, t('scan.add'));
  const refresh = () => { add.disabled = !picked().length; };
  const all = check(t('scan.all'), true, () => { results.querySelectorAll('input').forEach((c) => { c.checked = all.input.checked; }); refresh(); });
  all.hidden = true;
  const w = win({ id: 'dlg-scan', title: t('scan'), icon: 'scan', onclose: () => { if (busy) api.stopScan(); },
    body: [field(t('startUrl'), url), h('div.cols', null, field(t('types'), types), field(t('depth'), depth)), local, note, all, results],
    buttons: [{ label: t('cancel') }, { label: t('scan.go'), keep: true, fn: async () => {
      if (!isUrl(url.value)) { url.focus(); note.textContent = t('scanError'); return; }
      if (!depth.reportValidity()) return;
      busy = true; note.textContent = t('scanning'); note.classList.add('busy'); results.hidden = all.hidden = true;
      try {
        const found = await api.scan(url.value.trim(), Number(depth.value), types.value, local.input.checked);
        note.textContent = `${t('found')}: ${found.length}`;
        results.replaceChildren(...found.map((u) => { const c = check(u, true, refresh); c.input.value = u; return c; }));
        results.hidden = all.hidden = !found.length; all.input.checked = true;
      } catch { note.textContent = t('scanError'); } finally { busy = false; note.classList.remove('busy'); refresh(); }
    } }, add] });
  url.focus();
}

// ---------- Zamanlayıcı ----------
export async function openTimer(downloads) {
  const s = await api.getSettings(), tm = s.timer;
  const start = h('input', { type: 'time', value: tm?.start ?? '01:00' }), stop = h('input', { type: 'time', value: tm?.stop ?? '07:00' });
  const days = [1, 2, 3, 4, 5, 6, 0].map((i) => { const c = check(new Date(2023, 0, 1 + i).toLocaleDateString(document.documentElement.lang, { weekday: 'short' }), tm?.days.includes(i) ?? true); c.day = i; return c; });
  const items = [...downloads.values()].filter((d) => !['completed', 'cancelled'].includes(d.state)).map((d) => { const c = check(d.file_name || d.url, tm?.ids.includes(d.id)); c.dl = d.id; return c; });
  const box = h('div.timer', null,
    h('div.clock', null, h('div', null, ico('play', 32), field(t('startAt'), start)), h('div.night'), h('div', null, ico('pause', 32), field(t('stopAt'), stop))),
    group(t('timer.days'), h('div.week', null, days)),
    items.length ? group(t('timer.items'), h('div.picker', null, items), h('p.hint', null, t('allQueue'))) : null,
    h('p.hint', null, t('missed')));
  const on = check(t('timer.on'), !!tm, () => { box.inert = !on.input.checked; });
  box.inert = !tm;
  win({ id: 'dlg-timer', title: t('timer'), icon: 'clock', body: [on, box], buttons: [{ label: t('cancel') }, { label: t('save'), main: true, fn: async () => {
    const timer = on.input.checked ? { days: days.filter((c) => c.input.checked).map((c) => c.day), start: start.value, stop: stop.value, ids: items.filter((c) => c.input.checked).map((c) => c.dl) } : null;
    await api.setSettings({ ...await api.getSettings(), timer });
    toast(t('toast.saved'), 'ok');
  } }] });
}

// ---------- Ayarlar ----------
export async function openSettings(start = 0) {
  const [s, status] = [await api.getSettings(), await api.status()];
  const lang = select([['auto', t('settings.langAuto')], ['tr', 'Türkçe'], ['en', 'English']], ['tr', 'en'].includes(s.language) ? s.language : 'auto');
  const dir = text(s.download_dir);
  const pick = h('button.btn', { type: 'button', onclick: guard(async () => { const p = await api.pickFolder(); if (p) dir.value = p; }) }, t('settings.choose'));
  const cat = check(t('settings.categorize'), s.categorize), clip = check(t('settings.clipboard'), s.monitor_clipboard), notif = check(t('settings.notifications'), s.notifications);
  const tray = check(t('settings.tray'), s.close_to_tray), auto = check(t('settings.autostart'), s.autostart);
  const autoConn = check(t('automatic'), s.automatic_connections), conn = range(1, 32, s.max_connections), conc = range(1, 10, s.max_concurrent);
  const limOn = check(t('enabled'), s.speed_enabled), lim = h('input', { type: 'number', min: 0, step: 'any', value: (s.speed_limit_kbps || 0) / 1024 });
  const http = select([['auto', t('settings.httpAuto')], ['http1', t('settings.http1')], ['http2', t('settings.http2')]], s.http_version || 'auto');
  const port = h('input', { type: 'number', min: 1024, max: 65535, value: s.port });
  const cap = h('textarea', { rows: 5, spellcheck: false, value: s.capture_extensions.join(' ') });
  const q = select([['best', t('settings.qualityBest')], ['2160', '4K (2160p)'], ['1440', '1440p'], ['1080', '1080p'], ['720', '720p'], ['480', '480p'], ['audio', t('settings.qualityAudio')]], s.video_quality);
  const design = select(DESIGNS.map(([v, tr, en]) => [v, getLanguage() === 'tr' ? tr : en]), HERE);
  const anim = check(t('set.anim'), animOn());
  const upd = check(t('updates'), s.auto_update);
  const wiz = h('button.btn', { type: 'button', onclick: () => { w.close(); openWizard(); } }, t('settings.wizard'));
  const now = h('button.btn', { type: 'button', onclick: () => openUpdate(true, now) }, t('checkNow'));
  const mcpBox = h('div.mcp-tab');
  renderMcpSettings(mcpBox, api, getLanguage(), toast).catch(() => {});
  const w = win({ id: 'dlg-settings', cls: 'sheetwin', title: t('settings.title'), icon: 'gear', body: [tabs([
    [t('settings.general'), h('div.cols', null, field(t('settings.language'), lang), field(t('settings.design'), design)), field(t('settings.dir'), row(dir, pick)), cat, notif, tray, auto, anim, h('p.hint', null, t('set.animHint')), wiz],
    [t('set.conn'), autoConn, h('div.cols', null, field(t('settings.connections'), conn), field(t('settings.concurrent'), conc)), group(t('set.limitOn'), h('div.cols', null, limOn, field(t('settings.speed'), lim))), field(t('settings.http'), http, t('settings.httpHint')), field(t('settings.port'), port, t('settings.portHint'))],
    [t('set.capture'), field(t('settings.capture'), cap, t('settings.captureHint')), clip],
    [t('settings.video'), field(t('settings.quality'), q), ytdlpLine(status, () => openSettings(3))],
    [t('set.update'), upd, h('p.hint', null, t('about.version', { v: status.version })), now],
    [getLanguage() === 'tr' ? 'Yapay Zekâ / MCP' : 'AI / MCP', mcpBox],
  ], start)], buttons: [{ label: t('cancel') }, { label: t('save'), main: true, fn: async () => {
    if (!port.reportValidity() || !lim.reportValidity()) return false;
    await api.setSettings({
      ...await api.getSettings(),
      language: lang.value, download_dir: dir.value.trim() || s.download_dir, categorize: cat.input.checked, monitor_clipboard: clip.input.checked,
      notifications: notif.input.checked, close_to_tray: tray.input.checked, autostart: auto.input.checked,
      max_connections: Number(conn.input.value), max_concurrent: Number(conc.input.value), automatic_connections: autoConn.input.checked,
      speed_enabled: limOn.input.checked, speed_limit_kbps: Math.round(Math.max(0, Number(lim.value) || 0) * 1024),
      http_version: http.value, port: Number(port.value) || s.port, capture_extensions: cap.value.split(/[\s,]+/).filter(Boolean),
      video_quality: q.value, auto_update: upd.input.checked,
    });
    if (anim.input.checked !== animOn()) setAnim(anim.input.checked);
    goDesign(design.value);
  } }] });
}

// ---------- Güncelleme ----------
export async function openUpdate(manual, btn) {
  if (btn) btn.disabled = true;
  let u;
  try { u = await api.checkUpdate(manual); } catch { if (manual) toast(t('updateError'), 'bad'); return; } finally { if (btn) btn.disabled = false; }
  if (!u) { if (manual) toast(t('latest'), 'ok'); return; }
  const note = h('p.hint');
  const buttons = [{ label: t('later') }, { label: t('skip'), fn: async () => { await api.setSettings({ ...await api.getSettings(), skipped_version: u.tag }); } }];
  if (['deb', 'rpm', 'arch', 'local'].includes(u.kind)) buttons.push({ label: t('install'), main: true, keep: true, fn: async () => {
    const hold = (e) => e.preventDefault(), all = w.dlg.querySelectorAll('button');
    w.dlg.addEventListener('cancel', hold); all.forEach((b) => { b.disabled = true; });
    note.textContent = t('updating'); note.classList.add('busy');
    try { await api.installUpdate(u.tag); } catch { note.textContent = t('updateError'); }
    finally { note.classList.remove('busy'); w.dlg.removeEventListener('cancel', hold); all.forEach((b) => { b.disabled = false; }); }
  } });
  else note.textContent = t('manual') + ' https://github.com/MustafaKemal0146/nehir/releases/tag/v' + u.tag;
  const w = win({ id: 'dlg-update', title: `Nehir ${u.tag}`, icon: 'drop', body: [releaseNotes(u.notes), note], buttons });
}

// ---------- Ağ optimizasyonu ----------
const bytes = (n) => (n >= 1048576 ? `${+(n / 1048576).toFixed(1)} MB` : n >= 1024 ? `${Math.round(n / 1024)} KB` : `${n} B`);
function netVal(id, v) {
  if (v == null) return '—';
  if (['rmem_max', 'wmem_max'].includes(id) && /^\d+$/.test(v)) return bytes(Number(v));
  if (['tcp_rmem', 'tcp_wmem'].includes(id)) { const m = Number(String(v).split(/\s+/).pop()); return Number.isFinite(m) ? `${t('net.col.max')} ${bytes(m)}` : v; }
  if (id === 'slow_start_idle' || id === 'mtu_probing') return v === '0' ? t('net.off') : t('net.on');
  return v;
}
export const openNet = guard(async () => {
  const r = await api.netInspect();
  const act = (label, fn, ok, main) => h('button.btn', { type: 'button', className: `btn${main ? ' main' : ''}`, onclick: async (e) => {
    e.currentTarget.disabled = true;
    try { await fn(); toast(t(ok), 'ok'); }
    catch (err) { const m = String(err); toast(m === 'cancelled' ? t('net.cancelled') : m === 'helper_missing' ? t('net.helperMissing') : `${t('toast.error')}: ${m}`, m === 'cancelled' ? '' : 'bad'); }
    openNet();
  } }, label);
  const ifaces = r.ifaces.map((i) => h('div.line', null, ico(i.kind === 'wifi' ? 'net' : i.kind === 'vpn' ? 'link' : 'plug'), h('strong', null, i.name),
    h('span.hint', null, [i.driver, i.up ? t('net.up') : t('net.down'), i.speed_mbps ? `${i.speed_mbps} Mb/s` : null, `MTU ${i.mtu}`].filter(Boolean).join(' · ')), i.default_route ? badge(true, t('net.defaultRoute')) : null));
  const table = h('table', null, h('thead', null, h('tr', null, ['setting', 'now', 'rec'].map((k) => h('th', null, t('net.col.' + k))), h('th'))),
    h('tbody', null, r.items.map((i) => h('tr', { title: t('nh.' + i.id), className: i.ok ? '' : 'bad' }, h('td', null, t('ni.' + i.id)), h('td', null, netVal(i.id, i.current)), h('td', null, netVal(i.id, i.recommended)), h('td', null, ico(i.ok ? 'check' : 'alert'))))));
  const tcp = r.helper_installed ? h('div.pair', null,
    !r.tcp_ok && act(t('net.apply'), () => api.netApply(true, false), 'net.done', true),
    r.tcp_applied && act(t('net.revert'), () => api.netRevert(true, false), 'net.reverted'),
    r.tcp_applied && badge(true, t('net.applied'))) : h('p.warn', null, t('net.helperMissing'));
  const wifi = r.wifi_present ? group(t('net.wifi'), h('p.hint', null, t('net.wifiText')), r.helper_installed ? h('div.pair', null,
    r.wifi_applied ? act(t('net.revert'), () => api.netRevert(false, true), 'net.reverted') : act(t('net.wifiApply'), () => api.netApply(false, true), 'net.done'),
    r.wifi_applied ? badge(true, t('net.applied')) : null, h('span.hint', null, t('net.wifiNote'))) : null) : null;
  win({ id: 'dlg-net', cls: 'wide', title: t('net.title'), icon: 'net', buttons: [{ label: t('close') }], body: [
    h('p.hint', null, t('net.intro')),
    group(t('net.connections'), ifaces, r.vpn_in_route ? h('p.warn', null, ico('alert'), t('net.vpnWarn')) : null),
    group(t('net.tcp'), table, h('p.hint', null, r.tcp_ok ? t('net.allOk') : t('net.someBad')), tcp), wifi, h('p.hint', null, t('net.foot'))] });
});

// ---------- Tarayıcı bağlantısı ----------
const BROWSERS = [['chrome', 'Chrome'], ['brave', 'Brave'], ['edge', 'Edge'], ['chromium', 'Chromium'], ['vivaldi', 'Vivaldi'], ['opera', 'Opera'], ['firefox', 'Firefox']];
const addressButtons = () => h('div.pair.wrap', null, ['chrome://extensions', 'edge://extensions', 'brave://extensions'].map((a) => h('button.btn', { type: 'button', onclick: guard(async () => { await api.copyText(a); toast(t('wiz.s2.addrCopied', { a }), 'ok'); }) }, ico('copy'), a)));
const pathLine = (p) => h('div.pair', null, h('code', null, p || '—'),
  h('button.btn', { type: 'button', onclick: guard(async () => { await api.copyText(p || ''); toast(t('ck.copied'), 'ok'); }) }, ico('copy'), t('browser.copy')),
  h('button.btn', { type: 'button', onclick: guard(() => api.openExtensionFolder()) }, ico('folder'), t('wiz.s2.folder')));
export const openBrowser = guard(async () => {
  const st = await api.status(), seen = st.extensions_seen || {};
  const result = h('p.hint');
  win({ id: 'dlg-browser', cls: 'wide', title: t('browser.title'), icon: 'plug', buttons: [{ label: t('close') }], body: [
    h('p.hint', null, t('browser.intro')),
    h('div.browsers', null, BROWSERS.filter(([k]) => seen[k] || ['chrome', 'firefox'].includes(k)).map(([k, n]) => h('div', null, h('strong', null, n), badge(connected(seen[k]), connected(seen[k]) ? t('browser.connected') : t('browser.waiting'))))),
    group(t('browser.step1'), pathLine(st.extension_path)),
    group(t('browser.step2'), h('p', null, t('browser.step2text')), h('p.hint', null, t('wiz.s2.addr')), addressButtons()),
    group(t('browser.step3'), h('p', null, t('browser.step3text')), h('button.btn.main', { type: 'button', onclick: guard(async () => { const r = await api.registerHost(); result.textContent = `${t('browser.registered')}: ${r.join(', ') || '—'}`; toast(t('toast.hostRegistered'), 'ok'); }) }, t('browser.register')), result)] });
});

// ---------- Bitince geri sayımı ----------
export function openCountdown({ action, seconds }) {
  let left = seconds;
  const num = h('b.count'), msg = h('p'), bar = h('i');
  const stop = (now) => { clearInterval(id); api.answerAfterAll(now); };
  const paint = () => { putPx(num, left, 12); msg.textContent = t('after.count.' + action, { n: left }); bar.style.width = `${(left / seconds) * 100}%`; };
  const w = win({ id: 'dlg-after', cls: 'small', sticky: true, title: t('after.countTitle'), icon: 'power', onclose: () => clearInterval(id),
    body: [h('div.countdown', null, num, msg, h('div.strip', null, bar))],
    buttons: [{ label: t('after.now'), fn: () => stop(true) }, { label: t('cancel'), main: true, fn: () => stop(false) }] });
  const id = setInterval(() => { left -= 1; if (left <= 0) w.close(); else paint(); }, 1000);
  w.dlg.addEventListener('cancel', () => { stop(false); w.close(); });
  paint(); w.foot.lastChild.focus();
}

// ---------- Hakkında ----------
export async function openAbout() {
  const st = await api.status().catch(() => ({}));
  const cv = h('canvas.scene', { width: 210, height: 84 });
  win({ id: 'dlg-about', cls: 'small about', title: t('m.about'), icon: 'drop', buttons: [{ label: t('close'), main: true }],
    body: [cv, h('h2', { html: pxText('Nehir', 5) }), h('p.motto', null, t('motto')), h('p', null, t('about.text')), h('p.hint', null, t('about.nod')), h('p.hint', null, t('about.version', { v: st.version || '—' }))] });
  scene(cv);
}

// ---------- Kurulum sihirbazı ----------
export async function openWizard() {
  const draft = { ...await api.getSettings() };
  let step = 0, timer = 0, token = 0;
  const cv = h('canvas', { width: 84, height: 200 }), page = h('div.wiz-page'), dots = h('div.wiz-dots');
  const w = win({ id: 'dlg-wizard', cls: 'wizard', sticky: true, title: t('wiz.title'), icon: 'drop', onclose: () => clearInterval(timer),
    body: [h('div.banner', null, h('div', null, h('strong', { html: pxText('Nehir', 5) }), h('span', null, t('motto'))), h('div.view', null, cv)), h('div.wiz-main', null, dots, page)] });
  scene(cv);
  const finish = async () => { await api.setSettings({ ...await api.getSettings(), download_dir: draft.download_dir, categorize: draft.categorize, onboarded: true }); };
  async function show() {
    const me = ++token;
    clearInterval(timer);
    const st = step === 1 || step === 2 ? await api.status().catch(() => ({})) : {};
    if (me !== token) return;
    dots.replaceChildren(...[0, 1, 2, 3].map((i) => h('i', { className: i < step ? 'done' : i === step ? 'on' : '' })), h('span', null, t('wiz.step', { i: step + 1, n: 4 })));
    if (step === 0) {
      const dir = text(draft.download_dir, { oninput: () => { draft.download_dir = dir.value.trim() || draft.download_dir; } });
      page.replaceChildren(h('h3', null, t('wiz.s1.title')), h('p', null, t('wiz.s1.text')),
        row(dir, h('button.btn', { type: 'button', onclick: guard(async () => { const p = await api.pickFolder(); if (p) { dir.value = p; draft.download_dir = p; } }) }, t('settings.choose'))),
        check(t('settings.categorize'), draft.categorize, (e) => { draft.categorize = e.target.checked; }));
    } else if (step === 1) {
      const live = h('div.live');
      const paint = (x) => { const ok = Object.values(x.extensions_seen || {}).some(connected); live.className = `live${ok ? ' ok' : ''}`; live.replaceChildren(h('i', { className: `lamp ${ok ? 'on' : 'wait'}` }), ok ? t('wiz.s2.ok') : t('wiz.s2.waiting')); };
      paint(st);
      page.replaceChildren(h('h3', null, t('wiz.s2.title')), h('p', null, t('wiz.s2.text')), live,
        h('ol', null, h('li', null, t('wiz.s2.l1'), addressButtons()), h('li', null, t('wiz.s2.l2')), h('li', null, t('wiz.s2.l3'), pathLine(st.extension_path))), h('p.hint', null, t('wiz.s2.firefox')));
      timer = setInterval(async () => { try { paint(await api.status()); } catch {} }, 2000);
    } else if (step === 2) page.replaceChildren(h('h3', null, t('wiz.s3.title')), h('p', null, t('wiz.s3.text')), ytdlpLine(st, show));
    else page.replaceChildren(h('h3', null, t('wiz.s4.title')), h('ul.tips', null, [['l1', 'plug'], ['l2', 'video'], ['l3', 'copy'], ['l4', 'shield']].map(([k, i]) => h('li', null, ico(i, 32), h('span', null, t('wiz.s4.' + k))))));
    w.setButtons([
      step ? { label: t('wiz.back'), keep: true, fn: () => { step--; return show(); } } : { label: t('wiz.skip'), fn: finish },
      step < 3 ? { label: t('wiz.next'), main: true, keep: true, fn: () => { step++; return show(); } } : { label: t('wiz.finish'), main: true, fn: finish }]);
  }
  show();
}
