import { api, isTauri } from './api.js';
import { expandUrls } from './batch.js';
import { t, setLanguage, applyI18n } from './i18n.js';
import { icon, hydrateIcons } from './icons.js';
import { Wave } from './wave.js';
import { store, animOn, setAnim, $, h, ico, toast, toastError, guard, ask, check, text, fmtSize, fmtSpeed, fmtEta, fmtDate } from './ui.js';
import { openAdd, openRenew, openScan, openTimer, openSettings, openUpdate, openNet, openBrowser, openCountdown, openAbout, openWizard, installYtdlp, connected } from './dialogs.js';
import { openAgentDownloads, openImageCollector } from '../../ui/src/mcp-ui.js';

// ---------- Durum ----------
const downloads = new Map(), rows = new Map(), sel = new Set();
const CATS = ['video', 'music', 'document', 'archive', 'program', 'image', 'other'];
const ACTIVE = new Set(['probing', 'downloading', 'processing']), WAITING = new Set(['queued', 'paused', 'waiting']);
let settings = null, filter = 'all', cat = '', query = '', focusId = null, anchor = null, afterAction = 'none', open = false, shown = [], wave = null;
let sort = { key: 'date', dir: -1 };

const tr = () => document.documentElement.lang === 'tr';
const pct = (d) => (d.state === 'completed' ? 100 : d.total_bytes > 0 ? Math.min(100, (d.received_bytes / d.total_bytes) * 100) : 0);
const pctText = (n) => (tr() ? `%${Math.floor(n)}` : `${Math.floor(n)}%`);
const etaSec = (d) => (d.speed > 0 && d.total_bytes > 0 ? (d.total_bytes - d.received_bytes) / d.speed : 0);
const picked = () => [...sel].map((id) => downloads.get(id)).filter(Boolean);
const current = () => downloads.get(focusId);
const put = (e, s) => { if (e.textContent !== s) e.textContent = s; };

const DRM = /(netflix|primevideo|disneyplus|hbomax|max\.com|spotify|tv\.apple|hulu|paramountplus)/i;
function errorText(d) {
  const e = String(d.error || '');
  if (['file_changed', 'renew_link'].includes(e)) return t(e);
  if (e === 'ytdlp_missing') return t('ytdlpMissing');
  const disk = /^disk_full:(\d+):(\d+)$/.exec(e);
  if (disk) return Number(disk[2]) > 0 ? t('err.diskFull', { need: fmtSize(Number(disk[1])), free: fmtSize(Number(disk[2])) }) : t('err.diskFullShort');
  if (e === 'checksum_read_failed') return t('err.checksumRead');
  if (/unsupported url/i.test(e)) return DRM.test(d.url) ? t('err.drm') : t('err.unsupported');
  if (/http error 403|forbidden|sign in|login/i.test(e)) return t('err.forbidden');
  return e.length > 160 ? e.slice(0, 157) + '…' : e;
}
function stateText(d) {
  if (d.stage === 'verifying') return t('stage.verifying');
  if (['processing', 'downloading'].includes(d.state) && d.stage) return d.stage.startsWith('format:') ? `${t('stage.format')}: ${d.stage.slice(7)}` : t('stage.' + d.stage);
  return t('state.' + d.state);
}

// ---------- İşlemler ----------
const can = {
  resume: (d) => ['paused', 'failed'].includes(d.state), pause: (d) => ACTIVE.has(d.state) || d.state === 'queued' || d.state === 'waiting',
  cancel: (d) => !['completed', 'cancelled'].includes(d.state), renew: (d) => ['paused', 'failed'].includes(d.state) && !!d.segments?.length, open: (d) => d.state === 'completed',
};
const restarts = (d) => d.kind === 'file' && d.state === 'downloading' && !d.supports_ranges;
const each = (l, fn) => guard(async () => { for (const d of l) await fn(d.id); })();
const act = {
  resume: (l = picked()) => {
    const c = l.find((d) => d.error === 'file_changed');
    if (c && l.length === 1) return ask(t('restart'), t('add'), () => api.add([c.url], false, null, c.checksum_expected));
    return each(l.filter((d) => can.resume(d) && d.error !== 'file_changed'), api.resume);
  },
  pause: (l = picked()) => { l = l.filter(can.pause); return l.some(restarts) ? ask(t('restartWarning'), t('pause'), () => each(l, api.pause)) : each(l, api.pause); },
  cancel: (l = picked()) => each(l.filter(can.cancel), api.cancel),
  remove: (l = picked()) => {
    if (!l.length) return;
    const del = l.some(can.open) ? check(t('rm.file'), false) : null, run = l.some((d) => ACTIVE.has(d.state)) ? h('p.hint', null, t('rm.active')) : null;
    ask(l.length === 1 ? t('rm.one', { f: l[0].file_name || l[0].url }) : t('rm.many', { n: l.length }), t('delete'),
      async () => { for (const d of l) await api.remove(d.id, d.state === 'completed' && !!del?.input.checked); }, del || run ? h('div', null, run, del) : null);
  },
  open: (d = current()) => d && can.open(d) && guard(() => api.openFile(d.id))(),
  folder: (d = current()) => d && guard(() => api.openFolder(d.id))(),
  pauseAll: () => ([...downloads.values()].some(restarts) ? ask(t('restartWarning'), t('pauseAll'), () => api.pauseAll()) : guard(() => api.pauseAll())()),
  copy: (s) => guard(async () => { await api.copyText(s); toast(t('ck.copied'), 'ok'); })(),
};

// ---------- Menü ----------
let menu = null, menuBtn = null;
function closeMenu() { menu?.remove(); menu = null; menuBtn?.classList.remove('open'); menuBtn = null; }
function openMenu(items, x, y, btn) {
  closeMenu(); menuBtn = btn || null; btn?.classList.add('open');
  menu = h('div.menu', { role: 'menu' }, items.filter((i) => i !== undefined).map((i) => (!i ? h('hr') : i.hint ? h('p', null, i.hint) : i.head ? h('strong', null, i.head)
    : h('button', { type: 'button', role: i.on === undefined ? 'menuitem' : 'menuitemradio', disabled: !!i.off, className: i.bad ? 'bad' : '', onclick: () => { closeMenu(); i.fn(); } },
      h('span.ico', { html: i.icon ? icon(i.icon, 17) : '' }), h('span', null, i.label), i.on ? ico('check', 16) : i.key ? h('kbd', null, i.key) : null))));
  document.body.append(menu);
  const r = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(x, innerWidth - r.width - 8))}px`; menu.style.top = `${Math.max(8, Math.min(y, innerHeight - r.height - 8))}px`;
}
const dropdown = (b, items) => { b.onclick = (e) => { e.stopPropagation(); const r = b.getBoundingClientRect(); menuBtn === b ? closeMenu() : openMenu(items(), r.left, r.bottom + 6, b); }; };
const afterItems = () => [{ head: t('after.title') }, ...[['none', 'x'], ['sleep', 'moon'], ['shutdown', 'power'], ['quit', 'exit']].map(([a, ic]) => ({ icon: ic, label: t('after.' + a), on: afterAction === a, fn: guard(async () => { afterAction = await api.setAfterAll(a); paintHero(); }) })), { hint: t('after.hint') }];
const moreItems = () => [{ icon: 'image', label: tr() ? 'Görsel Topla' : 'Collect Images', fn: () => openImageCollector(api, tr() ? 'tr' : 'en', toast) }, { icon: 'plug', label: tr() ? 'Ajan İndirmeleri' : 'Agent Downloads', fn: () => openAgentDownloads(api, tr() ? 'tr' : 'en') }, null,
  { icon: 'scan', label: t('scan'), fn: openScan }, { icon: 'clock', label: t('timer'), fn: guard(() => openTimer(downloads)) }, null,
  { icon: 'net', label: t('net.title'), fn: openNet }, { icon: 'plug', label: t('browser.title'), fn: openBrowser }, { icon: 'drop', label: t('settings.wizard'), fn: guard(openWizard) }, null,
  { icon: 'sliders', label: t('set.anim'), on: animOn(), fn: () => setAnim(!animOn()) }, null,
  { icon: 'arrow', label: t('m.update'), fn: () => openUpdate(true) }, { icon: 'alert', label: t('m.about'), fn: openAbout }];
function rowMenu(e) {
  const l = picked(), d = current(), one = l.length === 1;
  openMenu([one && can.open(d) ? { icon: 'open', label: t('open'), fn: () => act.open(d) } : undefined, one && can.open(d) ? { icon: 'folder', label: t('folder'), fn: () => act.folder(d) } : undefined,
    l.some(can.resume) ? { icon: 'play', label: t('resume'), fn: () => act.resume() } : undefined, l.some(can.pause) ? { icon: 'pause', label: t('pause'), fn: () => act.pause() } : undefined,
    one && can.renew(d) ? { icon: 'link', label: t('renew_link'), fn: () => openRenew(d) } : undefined, one ? { icon: 'copy', label: t('m.copyUrl'), fn: () => act.copy(d.url) } : undefined,
    one ? { icon: 'sliders', label: t('in.more'), fn: () => { open = true; renderSide(); } } : undefined, null,
    l.some(can.cancel) ? { icon: 'x', label: t('tb.cancel'), fn: () => act.cancel() } : undefined, { icon: 'trash', label: t('delete'), key: 'Del', bad: true, fn: () => act.remove() }], e.clientX, e.clientY);
}

// ---------- Süzgeçler ----------
const FILTERS = { all: () => true, active: (d) => ACTIVE.has(d.state), queued: (d) => WAITING.has(d.state), completed: (d) => d.state === 'completed', failed: (d) => d.state === 'failed' };
const LABEL = { all: 'nav.all', active: 'f.active', queued: 'f.queued', completed: 'f.completed', failed: 'nav.failed' };
function renderFilters() {
  const all = [...downloads.values()].filter((d) => !cat || d.category === cat);
  $('#filters').replaceChildren(...Object.keys(FILTERS).map((k) => { const n = all.filter(FILTERS[k]).length; return h('button', { type: 'button', role: 'tab', ariaSelected: String(filter === k), onclick: () => { filter = k; renderFilters(); renderList(); } }, t(LABEL[k]), n ? h('span', null, String(n)) : null); }));
  $('#btn-type').classList.toggle('set', !!cat);
  $('#btn-type').replaceChildren(cat ? t('cat.' + cat) : t('f.type'), ico('down', 14));
  $('#btn-clear').disabled = ![...downloads.values()].some((d) => ['completed', 'cancelled', 'failed'].includes(d.state));
  $('#btn-pause-all').disabled = ![...downloads.values()].some(can.pause); $('#btn-resume-all').disabled = ![...downloads.values()].some((d) => d.state === 'paused');
}
const SORTS = { date: ['col.date', -1, (d) => d.created_at], name: ['col.name', 1, (d) => (d.file_name || d.url).toLocaleLowerCase()], size: ['col.size', -1, (d) => d.total_bytes], state: ['col.state', -1, pct], speed: ['col.speed', -1, (d) => d.speed] };

// ---------- Liste: satırın kendisi ilerleme çubuğudur ----------
const ext = (d) => { const m = /\.([a-z0-9]{1,4})$/i.exec(d.file_name || ''); return m ? m[1].toUpperCase() : ''; };
const BTN = { pause: ['pause', 'pause', (d) => act.pause([d])], play: ['play', 'resume', (d) => act.resume([d])], open: ['open', 'open', (d) => act.open(d)], folder: ['folder', 'folder', (d) => act.folder(d)], trash: ['trash', 'delete', (d) => act.remove([d])] };
function buildRow(id) {
  const r = h('div.row', { role: 'option' }, h('i.fill'), h('div.tile'), h('div.txt', null, h('b'), h('span')), h('div.pct'), h('div.acts'));
  r.dataset.id = id; return r;
}
function updateRow(d) {
  let r = rows.get(d.id); if (!r) { r = buildRow(d.id); rows.set(d.id, r); }
  const [fill, tile, txt, right, acts] = r.children, verify = d.stage === 'verifying', bad = d.state === 'failed' || (d.checksum_ok === false && !verify);
  const st = verify ? 'downloading' : bad ? 'failed' : d.state, tk = d.category + ext(d);
  if (r.dataset.s !== st) r.dataset.s = st;
  if (tile.dataset.k !== tk) { tile.dataset.k = tk; tile.dataset.c = d.category; tile.replaceChildren(ext(d) ? h('span', null, ext(d)) : ico(d.category, 20)); }
  put(txt.firstChild, d.file_name || d.url); txt.firstChild.title = d.url;
  const partial = can.cancel(d) && d.total_bytes > 0, p = pct(d);
  fill.style.transform = `scaleX(${partial ? p / 100 : 0})`;
  r.classList.toggle('busy', verify || (ACTIVE.has(d.state) && d.total_bytes <= 0) || d.state === 'processing');
  let meta;
  if (d.state === 'downloading' && !verify) meta = [d.stage ? stateText(d) : fmtSpeed(d.speed), d.stage ? fmtSpeed(d.speed) : '', `${fmtSize(d.received_bytes)} / ${fmtSize(d.total_bytes)}`, etaSec(d) ? `${fmtEta(etaSec(d))} ${t('eta')}` : ''];
  else if (d.state === 'failed') meta = [errorText(d)];
  else if (d.state === 'completed' && !verify) meta = [d.checksum_ok === false ? t('ck.bad') : d.checksum_ok ? t('ck.ok') : t('state.completed'), fmtSize(d.total_bytes), fmtDate(d.finished_at || d.created_at)];
  else meta = [stateText(d), d.total_bytes > 0 ? `${fmtSize(d.received_bytes)} / ${fmtSize(d.total_bytes)}` : ''];
  put(txt.lastChild, meta.filter(Boolean).join('  ·  ')); txt.lastChild.title = d.state === 'waiting' ? t('err.waiting') : d.error || '';
  put(right, partial ? pctText(p) : '');
  const want = [can.open(d) ? 'folder' : null, 'trash', can.pause(d) ? 'pause' : can.resume(d) ? 'play' : null, can.open(d) ? 'open' : null].filter(Boolean), key = want + document.documentElement.lang;
  if (acts.dataset.k !== key) { acts.dataset.k = key; acts.replaceChildren(...want.map((k) => h('button.round.ghost', { type: 'button', title: t(BTN[k][1]), className: `round ghost ${k === 'open' ? 'launch' : k}`, onclick: () => BTN[k][2](downloads.get(d.id)) }, ico(BTN[k][0], 17)))); }
}
function renderList() {
  const val = SORTS[sort.key][2];
  shown = [...downloads.values()].filter((d) => FILTERS[filter](d) && (!cat || d.category === cat) && (!query || `${d.file_name} ${d.url}`.toLowerCase().includes(query)));
  shown.sort((a, b) => { const x = val(a), y = val(b); return (typeof x === 'string' ? x.localeCompare(y) : x - y) * sort.dir || b.created_at - a.created_at; });
  const vis = new Set(shown.map((d) => d.id));
  for (const id of [...sel]) if (!vis.has(id)) sel.delete(id);
  if (!vis.has(focusId)) focusId = sel.values().next().value ?? null;
  shown.forEach(updateRow);
  const list = $('#list'), want = shown.map((d) => rows.get(d.id));
  if (!want.length && downloads.size) want.push(h('p.none', null, t('st.none')));
  if (list.children.length !== want.length || want.some((r, i) => list.children[i] !== r)) list.replaceChildren(...want);
  $('#empty').hidden = downloads.size > 0; list.hidden = $('#bar').hidden = !downloads.size;
  paintSelection();
}
function paintSelection() {
  for (const [id, r] of rows) { r.classList.toggle('sel', sel.has(id)); r.ariaSelected = String(sel.has(id)); }
  const l = picked(), m = $('#multi'); m.hidden = l.length < 2;
  if (l.length > 1) m.replaceChildren(h('span', null, t('st.sel', { n: l.length })), ...[['play', 'resume', act.resume, can.resume], ['pause', 'pause', act.pause, can.pause], ['trash', 'delete', act.remove, () => true]].filter((x) => l.some(x[3])).map(([i, k, fn]) => h('button', { type: 'button', onclick: () => fn() }, ico(i, 16), t(k))), h('button', { type: 'button', title: t('close'), onclick: () => { sel.clear(); paintSelection(); } }, ico('x', 16)));
  renderSide();
}
function pick(id, { ctrl, shift } = {}) {
  if (shift && anchor) { const ids = shown.map((d) => d.id), [a, b] = [ids.indexOf(anchor), ids.indexOf(id)].sort((x, y) => x - y); if (!ctrl) sel.clear(); ids.slice(Math.max(0, a), b + 1).forEach((x) => sel.add(x)); }
  else { if (ctrl) sel.has(id) ? sel.delete(id) : sel.add(id); else { sel.clear(); sel.add(id); } anchor = id; }
  focusId = id; paintSelection();
}
function wireList() {
  const list = $('#list'), idOf = (e) => e.target.closest('.row')?.dataset.id;
  list.addEventListener('click', (e) => {
    if (e.target.closest('.acts')) return;
    const id = idOf(e); if (!id) { sel.clear(); open = false; return paintSelection(); }
    const multi = e.ctrlKey || e.metaKey || e.shiftKey;
    if (!multi) open = !(open && focusId === id && sel.size === 1);
    pick(id, { ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey });
  });
  list.addEventListener('dblclick', (e) => { const d = downloads.get(idOf(e)); if (d && !e.target.closest('.acts')) act.open(d); });
  list.addEventListener('contextmenu', (e) => { e.preventDefault(); const id = idOf(e); if (!id) return; if (!sel.has(id)) pick(id); else { focusId = id; renderSide(); } rowMenu(e); });
  list.addEventListener('keydown', (e) => {
    if (e.target !== list) return;
    const i = shown.findIndex((d) => d.id === focusId), go = { ArrowDown: i + 1, ArrowUp: i < 0 ? 0 : i - 1, Home: 0, End: shown.length - 1 }[e.key];
    if (go !== undefined) { e.preventDefault(); const d = shown[Math.max(0, Math.min(shown.length - 1, go))]; if (d) { pick(d.id, { shift: e.shiftKey }); rows.get(d.id).scrollIntoView({ block: 'nearest' }); } }
    else if (e.key === 'Delete') act.remove();
    else if (e.key === 'Enter') { const d = current(); if (d && can.open(d)) act.open(d); else if (d) { open = true; renderSide(); } }
    else if (e.key === ' ') { e.preventDefault(); picked().some(can.pause) ? act.pause() : act.resume(); }
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') { e.preventDefault(); shown.forEach((d) => sel.add(d.id)); focusId ??= shown[0]?.id; open = false; paintSelection(); }
  });
}

// ---------- Ayrıntı: her bağlantı halkanın bir yayı ----------
const NS = 'http://www.w3.org/2000/svg';
const segsOf = (d) => (d.state === 'completed' ? Array(Math.max(1, d.segments?.length || d.segment_count || 1)).fill(1) : d.segments?.length ? d.segments.map((s) => Math.min(1, s.received / (s.end - s.start + 1))) : [pct(d) / 100]);
function ring(n) {
  const s = document.createElementNS(NS, 'svg'); s.setAttribute('viewBox', '0 0 200 200'); s.dataset.n = n;
  const gap = n > 1 ? Math.min(0.13, 1.4 / n) : 0.0001, R = 84;
  for (const c of ['track', 'arc']) for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2 - Math.PI / 2 + gap / 2, b = ((i + 1) / n) * Math.PI * 2 - Math.PI / 2 - gap / 2, p = document.createElementNS(NS, 'path');
    p.setAttribute('d', `M${100 + R * Math.cos(a)} ${100 + R * Math.sin(a)}A${R} ${R} 0 ${b - a > Math.PI ? 1 : 0} 1 ${100 + R * Math.cos(b)} ${100 + R * Math.sin(b)}`);
    p.setAttribute('pathLength', 100); p.setAttribute('class', c); s.append(p);
  }
  return s;
}
const algo = (s) => ({ md5: 'MD5', sha1: 'SHA-1', sha256: 'SHA-256', sha512: 'SHA-512' }[String(s || '').split(':')[0]] || '');
const hex = (s) => String(s || '').split(':').pop();
let sideKey = '';
function renderSide() {
  const d = current(), side = $('#side'), on = open && d && sel.size === 1;
  side.hidden = !on; document.body.classList.toggle('side', !!on);
  if (!on) { sideKey = ''; return; }
  const segs = segsOf(d), key = [d.id, d.state, d.stage, d.error, d.checksum_actual, d.checksum_ok, d.limit_kbps, segs.length, document.documentElement.lang].join('|');
  if (key !== sideKey) { const top = sideKey.split('|')[0] === d.id ? side.scrollTop : 0; sideKey = key; side.replaceChildren(...buildSide(d, segs.length)); side.scrollTop = top; }
  side.querySelectorAll('.arc').forEach((p, i) => { p.setAttribute('stroke-dasharray', `${segs[i] * 100} 200`); p.style.opacity = segs[i] > 0 ? 1 : 0; });
  put($('#s-pct'), d.total_bytes > 0 || d.state === 'completed' ? pctText(pct(d)) : '—');
  put($('#s-sub'), ACTIVE.has(d.state) && d.speed > 0 ? fmtSpeed(d.speed) : stateText(d));
  put($('#s-size'), d.state === 'completed' ? fmtSize(d.total_bytes) : `${fmtSize(d.received_bytes)} / ${fmtSize(d.total_bytes)}`);
}
function buildSide(d, n) {
  const line = (k, v, copy) => h('div', null, h('dt', null, k), h('dd', null, v instanceof Node ? v : h('span', { title: v }, v), copy ? h('button.mini', { type: 'button', title: t('ck.copy'), onclick: () => act.copy(copy) }, ico('copy', 15)) : null));
  const btn = (ic, k, fn, main) => h('button', { type: 'button', className: `btn${main ? ' main' : ''}`, onclick: fn }, ico(ic, 16), t(k));
  const btns = [], e = String(d.error || '');
  if (d.state === 'failed' && d.kind === 'video' && !/unsupported url|disk_full/i.test(e)) { const b = btn('arrow', e === 'ytdlp_missing' ? 'settings.ytdlpInstall' : 'ytdlpUpdate', async () => { if (await installYtdlp(b)) guard(() => api.resume(d.id))(); }, true); btns.push(b); }
  else if (can.resume(d)) btns.push(btn('play', 'resume', () => act.resume([d]), true));
  if (can.pause(d)) btns.push(btn('pause', 'pause', () => act.pause([d]), true));
  if (can.open(d)) btns.push(btn('open', 'open', () => act.open(d), true), btn('folder', 'folder', () => act.folder(d)));
  if (can.renew(d)) btns.push(btn('link', 'renew_link', () => openRenew(d))); else if (can.cancel(d)) btns.push(btn('x', 'tb.cancel', () => act.cancel([d])));
  const conn = d.kind === 'video' ? 'yt-dlp' : ['queued', 'probing'].includes(d.state) ? '—' : d.single_server || !d.supports_ranges ? t('single') : t('in.conns', { n });
  const out = [h('div.side-head', null, h('h3', null, d.file_name || d.url), h('button.round.ghost', { type: 'button', title: t('close'), onclick: () => { open = false; renderSide(); } }, ico('x', 17))),
    h('div.ring', { className: `ring ${d.checksum_ok === false ? 'failed' : d.state}` }, ring(n), h('div', null, h('b', { id: 's-pct' }), h('span', { id: 's-sub' }))),
    ['failed', 'waiting'].includes(d.state) ? h('p.note', { className: `note ${d.state}` }, d.state === 'waiting' ? t('err.waiting') : errorText(d)) : null, h('div.acts2', null, btns),
    h('dl', null, line(t('info.size'), h('span', { id: 's-size' })), line(t('info.conn'), [conn, d.protocol].filter(Boolean).join(' · ')), line(t('info.added'), fmtDate(d.created_at, true)), d.finished_at ? line(t('info.finished'), fmtDate(d.finished_at, true)) : null, line(t('detail.path'), `${d.dir}/${d.file_name}`), line(t('detail.url'), d.url, d.url))];
  if (can.cancel(d)) {
    const now = (d.limit_kbps || 0) / 1024, set = (n2) => guard(async () => { await api.limit(d.id, Math.round(n2 * 1024)); toast(t('toast.saved'), 'ok'); })();
    const custom = h('input', { type: 'number', min: 0, step: 'any', value: now, ariaLabel: t('speed.this'), onchange: () => { if (custom.reportValidity()) set(Number(custom.value)); } });
    out.push(h('section', null, h('h4', null, `${t('tab.speed')} (${t('mb')})`), h('div.seg', null, [0, 1, 5, 10].map((v) => h('button', { type: 'button', ariaPressed: String(v === now), onclick: () => set(v) }, v ? String(v) : '∞')), custom)));
  } else if (can.open(d)) {
    const busy = d.stage === 'verifying', i = text('', { placeholder: 'SHA-256, SHA-1, MD5…', ariaLabel: t('ck.expected') }), run = guard(() => api.verify(d.id, i.value.trim() || null));
    i.onkeydown = (ev) => { if (ev.key === 'Enter') run(); };
    out.push(h('section', null, h('h4', null, t('tab.check')), busy ? h('p.hint.busy', null, t('stage.verifying')) : d.checksum_ok != null ? h('p', { className: `note ${d.checksum_ok ? 'completed' : 'failed'}` }, d.checksum_ok ? t('ck.okLong') : t('ck.badLong')) : null,
      h('dl', null, d.checksum_expected && d.checksum_ok === false ? line(t('ck.expected'), hex(d.checksum_expected), hex(d.checksum_expected)) : null, d.checksum_actual && !busy ? line(algo(d.checksum_actual), hex(d.checksum_actual), hex(d.checksum_actual)) : null),
      busy ? null : h('div.pair', null, i, h('button.btn', { type: 'button', onclick: run }, t('ck.verify'))), busy || d.checksum_actual ? null : h('button.btn', { type: 'button', onclick: guard(() => api.verify(d.id, null)) }, t('ck.compute'))));
  }
  return out.filter(Boolean);
}

// ---------- Üst alan ----------
function paintHero() {
  const live = [...downloads.values()].filter((d) => ACTIVE.has(d.state)), s = live.reduce((a, d) => a + (d.speed || 0), 0), left = Math.max(0, ...live.map(etaSec));
  put($('#h-speed'), s > 0 ? fmtSpeed(s) : live.length ? t('state.probing') : t('hero.calm'));
  put($('#h-sub'), live.length ? [t('hero.one', { n: live.length }), left ? t('hero.left', { t: fmtEta(left) }) : ''].filter(Boolean).join(', ') : t('hero.calmSub'));
  const b = $('#btn-after'), k = afterAction + document.documentElement.lang;
  if (b.dataset.k !== k) { b.dataset.k = k; b.classList.toggle('armed', afterAction !== 'none'); b.replaceChildren(ico({ sleep: 'moon', quit: 'exit' }[afterAction] || 'power', 16), h('span', null, afterAction === 'none' ? t('hero.after') : t('after.on.' + afterAction)), ico('down', 14)); }
  return s;
}
function quickLimit() {
  const s = $('#quick-limit'), cur = settings.speed_enabled ? settings.speed_limit_kbps : 0;
  s.replaceChildren(new Option(t('unlimited'), 0), ...[...new Set([1024, 2048, 5120, 10240, 20480, cur])].filter(Boolean).sort((a, b) => a - b).map((n) => new Option(`${+(n / 1024).toFixed(2)} ${t('mb')}`, n)));
  s.value = cur;
  s.onchange = guard(async () => { const x = await api.getSettings(), v = Number(s.value); settings = await api.setSettings({ ...x, speed_enabled: !!v, speed_limit_kbps: v || x.speed_limit_kbps }); });
}
// Tek kutu: yazı ararsa süzer, adres gelirse indirir.
function wireOmni() {
  const q = $('#q'), urls = () => { try { return expandUrls(q.value.replace(/\s+/g, '\n')); } catch { return []; } };
  const sync = () => { const isUrl = /^https?:\/\//i.test(q.value.trim()); $('#omni-go').hidden = $('#omni-opt').hidden = !isUrl; $('#omni').classList.toggle('url', isUrl); $('#omni-go').disabled = isUrl && !urls().length; query = isUrl ? '' : q.value.trim().toLowerCase(); renderList(); };
  q.oninput = sync;
  q.onkeydown = (e) => { if (e.key === 'Escape') { q.value = ''; sync(); q.blur(); } };
  $('#omni-opt').onclick = () => { openAdd(q.value.trim().replace(/\s+/g, '\n')); q.value = ''; sync(); };
  $('#omni').onsubmit = async (e) => {
    e.preventDefault(); const u = urls(); if (!u.length) return;
    // Video adreslerinde kalite sorulsun diye ayrıntılı pencere açılır.
    if (/youtu\.?be|vimeo|dailymotion|twitch|tiktok|instagram|facebook|fb\.watch|twitter|\/\/(www\.)?x\.com|reddit|bilibili|\.m3u8|\.mpd/i.test(u.join(' '))) return $('#omni-opt').click();
    try { await api.add(u, false, null, null); toast(t('toast.added'), 'ok'); q.value = ''; sync(); } catch (err) { toastError(err); }
  };
}

// ---------- Tema, dil, başlangıç ----------
const dark = matchMedia('(prefers-color-scheme: dark)');
function applyTheme() { const v = store.get('mtheme', 'system'); document.documentElement.dataset.theme = v === 'system' ? (dark.matches ? 'night' : 'day') : v; }
async function applyLanguage() {
  try { setLanguage((await api.status()).language); } catch { setLanguage('tr'); }
  applyI18n(); renderFilters(); renderList(); quickLimit(); paintHero();
}
async function paintLamp() { try { const st = await api.status(); $('#btn-browser .lamp').classList.toggle('on', Object.values(st.extensions_seen || {}).some(connected)); } catch {} }

async function main() {
  hydrateIcons(); applyTheme(); dark.addEventListener('change', applyTheme); addEventListener('nehir-theme', () => { applyTheme(); wave.draw(); });
  settings = await api.getSettings();
  for (const d of await api.list()) downloads.set(d.id, d);
  wave = new Wave($('#wave'));
  await applyLanguage(); wireList(); wireOmni();
  if (!isTauri) { document.title = 'Nehir (önizleme)'; const s = paintHero(); for (let i = 0; i < 63; i++) wave.push(s * (0.76 + 0.2 * Math.cos((62 - i) / 6) + 0.08 * Math.sin(i / 2.1))); }

  const soon = () => { renderFilters(); renderList(); paintHero(); };
  await api.on('download-updated', (d) => { const o = downloads.get(d.id); downloads.set(d.id, d); if (!o || o.state !== d.state || o.category !== d.category || o.file_name !== d.file_name) soon(); else { updateRow(d); if (d.id === focusId) renderSide(); } });
  await api.on('download-removed', (id) => { downloads.delete(id); sel.delete(id); rows.get(id)?.remove(); rows.delete(id); soon(); });
  await api.on('download-completed', (d) => { if (settings?.notifications) toast(`${t('toast.completed')}: ${d.file_name}`, 'ok', [{ label: t('open'), fn: () => act.open(downloads.get(d.id) || d) }, { label: t('folder'), fn: () => act.folder(d) }]); });
  await api.on('settings-changed', (s) => { settings = s; applyLanguage(); });
  await api.on('clipboard-url', (u) => toast(t('toast.clipboard'), '', { label: t('add'), fn: () => openAdd(u) }));
  await api.on('open-add-dialog', () => openAdd());
  await api.on('after-all-changed', (a) => { afterAction = a || 'none'; paintHero(); });
  await api.on('after-all-countdown', openCountdown);
  await api.on('after-all-failed', () => toast(t('after.failed'), 'bad'));
  try { afterAction = (await api.getAfterAll()) || 'none'; } catch {}

  $('#btn-add').onclick = $('#empty-add').onclick = () => openAdd();
  $('#btn-settings').onclick = guard(() => openSettings()); $('#btn-browser').onclick = openBrowser;
  $('#btn-pause-all').onclick = act.pauseAll; $('#btn-resume-all').onclick = guard(() => api.resumeAll()); $('#btn-clear').onclick = guard(() => api.clearFinished());
  dropdown($('#btn-more'), moreItems); dropdown($('#btn-after'), afterItems);
  const setCat = (c) => { cat = c; renderFilters(); renderList(); };
  dropdown($('#btn-type'), () => [{ icon: 'all', label: t('f.any'), on: !cat, fn: () => setCat('') }, null, ...CATS.map((c) => ({ icon: c, label: t('cat.' + c), on: cat === c, fn: () => setCat(c) }))]);
  dropdown($('#btn-sort'), () => Object.entries(SORTS).map(([k, [l, dir]]) => ({ label: t(l), on: sort.key === k, fn: () => { sort = { key: k, dir: sort.key === k ? -sort.dir : dir }; renderList(); } })));
  $('#win-min').onclick = () => api.win.minimize(); $('#win-max').onclick = () => api.win.toggleMaximize(); $('#win-close').onclick = () => api.win.close();
  document.addEventListener('click', (e) => { if (menu && !menu.contains(e.target)) closeMenu(); });
  addEventListener('blur', closeMenu); addEventListener('resize', closeMenu);
  document.addEventListener('keydown', (e) => {
    const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (k === 'escape' && menu) return closeMenu();
    if (document.querySelector('dialog[open]')) return;
    if (k === 'escape' && open) { open = false; renderSide(); }
    if (mod && k === 'n') { e.preventDefault(); openAdd(); }
    if (mod && (k === 'f' || k === 'l')) { e.preventDefault(); $('#q').focus(); $('#q').select(); }
  });
  document.addEventListener('paste', (e) => { if (e.target.closest?.('input, textarea, dialog')) return; const s = e.clipboardData?.getData('text/plain')?.trim() || ''; if (/^https?:\/\//i.test(s)) openAdd(s); });
  let depth = 0; const drop = (on) => { document.body.classList.toggle('dropping', on); document.body.dataset.drop = t('drop.here'); };
  document.addEventListener('dragenter', () => { depth++; drop(true); }); document.addEventListener('dragleave', () => { if (--depth <= 0) { depth = 0; drop(false); } });
  document.addEventListener('dragover', (e) => e.preventDefault());
  document.addEventListener('drop', (e) => { e.preventDefault(); depth = 0; drop(false); const s = e.dataTransfer?.getData('text/uri-list') || e.dataTransfer?.getData('text/plain') || ''; if (/^https?:\/\/\S+$/i.test(s.split('\n')[0].trim())) openAdd(s.trim()); });
  setInterval(() => wave.push(paintHero()), 1000); paintLamp(); setInterval(paintLamp, 5000);
  if (isTauri) openUpdate(false);
  if (settings.onboarded === false) openWizard().catch(toastError);
}
main().finally(() => window.nehirGecis?.hazir());
