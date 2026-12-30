import { api, isTauri } from './api.js';
import { t, setLanguage, applyI18n } from './i18n.js';
import { px, catIcon, putPx } from './pixel.js';
import { Flow, Meter } from './flow.js';
import { store, animOn, setAnim, $, h, ico, esc, toast, toastError, guard, ask, field, check, text, fmtSize, fmtSpeed, fmtEta, fmtDate } from './ui.js';
import { openAdd, openRenew, openScan, openTimer, openSettings, openUpdate, openNet, openBrowser, openCountdown, openAbout, openWizard, installYtdlp, connected, scene } from './dialogs.js';
import { openAgentDownloads, openImageCollector } from '../../ui/src/mcp-ui.js';

// ---------- Durum ----------
const downloads = new Map(), rows = new Map(), sel = new Set();
const CATS = ['video', 'music', 'document', 'archive', 'program', 'image', 'other'];
const ACTIVE = new Set(['probing', 'downloading', 'processing']);
const WAITING = new Set(['queued', 'paused', 'waiting']);
let settings = null, filter = 'all', query = '', focusId = null, anchor = null, afterAction = 'none';
let sort = { key: 'date', dir: -1 }, tab = 'flow', shown = [];

const pct = (d) => (d.state === 'completed' ? 100 : d.total_bytes > 0 ? Math.min(100, (d.received_bytes / d.total_bytes) * 100) : 0);
const etaSec = (d) => (d.speed > 0 && d.total_bytes > 0 ? (d.total_bytes - d.received_bytes) / d.speed : 0);
const picked = () => [...sel].map((id) => downloads.get(id)).filter(Boolean);
const current = () => downloads.get(focusId);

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
  resume: (d) => ['paused', 'failed'].includes(d.state) && d.error !== 'file_changed',
  pause: (d) => ACTIVE.has(d.state) || d.state === 'queued' || d.state === 'waiting',
  cancel: (d) => !['completed', 'cancelled'].includes(d.state),
  renew: (d) => ['paused', 'failed'].includes(d.state) && !!d.segments?.length,
  open: (d) => d.state === 'completed',
};
const restarts = (d) => d.kind === 'file' && d.state === 'downloading' && !d.supports_ranges;
const each = (list, fn) => guard(async () => { for (const d of list) await fn(d.id); })();
const act = {
  resume: (l = picked()) => {
    const changed = l.find((d) => d.error === 'file_changed');
    if (changed && l.length === 1) return ask(t('restart'), t('add'), () => api.add([changed.url], false, null, changed.checksum_expected));
    return each(l.filter(can.resume), api.resume);
  },
  pause: (l = picked()) => { l = l.filter(can.pause); return l.some(restarts) ? ask(t('restartWarning'), t('pause'), () => each(l, api.pause)) : each(l, api.pause); },
  cancel: (l = picked()) => each(l.filter(can.cancel), api.cancel),
  remove: (l = picked()) => {
    if (!l.length) return;
    const del = l.some(can.open) ? check(t('rm.file'), false) : null;
    ask(l.length === 1 ? t('rm.one', { f: l[0].file_name || l[0].url }) : t('rm.many', { n: l.length }), t('delete'),
      async () => { for (const d of l) await api.remove(d.id, d.state === 'completed' && !!del?.input.checked); },
      h('div', null, l.some((d) => ACTIVE.has(d.state)) ? h('p.hint', null, t('rm.active')) : null, del));
  },
  open: (d = current()) => d && can.open(d) && guard(() => api.openFile(d.id))(),
  folder: (d = current()) => d && guard(() => api.openFolder(d.id))(),
  pauseAll: () => ([...downloads.values()].some(restarts) ? ask(t('restartWarning'), t('pauseAll'), () => api.pauseAll()) : guard(() => api.pauseAll())()),
  resumeAll: () => guard(() => api.resumeAll())(),
  clear: () => guard(() => api.clearFinished())(),
  copyUrl: (d = current()) => d && guard(async () => { await api.copyText(d.url); toast(t('ck.copied'), 'ok'); })(),
  all: () => { shown.forEach((d) => sel.add(d.id)); focusId ??= shown[0]?.id ?? null; paintSelection(); },
};

// ---------- Araç çubuğu ----------
const TOOLS = [
  ['add', 'add', 'tb.add', () => openAdd()], 0,
  ['resume', 'play', 'resume', () => act.resume(), () => picked().some((d) => can.resume(d) || d.error === 'file_changed')],
  ['pause', 'pause', 'pause', () => act.pause(), () => picked().some(can.pause)],
  ['cancel', 'x', 'tb.cancel', () => act.cancel(), () => picked().some(can.cancel)],
  ['remove', 'trash', 'delete', () => act.remove(), () => sel.size > 0],
  ['clear', 'broom', 'tb.clear', () => act.clear(), () => [...downloads.values()].some((d) => ['completed', 'cancelled', 'failed'].includes(d.state))], 0,
  ['timer', 'clock', 'tb.timer', () => guard(() => openTimer(downloads))()],
  ['scan', 'scan', 'tb.scan', () => openScan()],
  ['settings', 'gear', 'nav.settings', () => guard(() => openSettings())()],
];
function buildToolbar() {
  $('#toolbar').replaceChildren(...TOOLS.map((x) => (x ? h('button', { type: 'button', id: 'tb-' + x[0], title: x[0] === 'clear' ? t('clearFinished') : t(x[2]), onclick: x[3], html: `${px(x[1], 32)}<span>${esc(t(x[2]))}</span>` }) : h('i.sep'))));
  syncToolbar();
}
function syncToolbar() { for (const x of TOOLS) if (x && x[4]) $('#tb-' + x[0]).disabled = !x[4](); }

// ---------- Menüler ----------
let menu = null, menuBtn = null;
function closeMenu() { menu?.remove(); menu = null; menuBtn?.classList.remove('open'); menuBtn = null; }
/** items: null = ayraç; {icon, label, key, fn, on, off, head, hint} */
function openMenu(items, x, y, btn, up = false) {
  closeMenu();
  menuBtn = btn || null; btn?.classList.add('open');
  menu = h('div.menu', { role: 'menu' }, items.filter((i) => i !== undefined).map((i) => {
    if (!i) return h('hr');
    if (i.hint) return h('p', null, i.hint);
    if (i.head) return h('strong', null, i.head);
    return h('button', { type: 'button', role: i.on === undefined ? 'menuitem' : 'menuitemradio', disabled: !!i.off, onclick: () => { closeMenu(); i.fn(); } },
      h('span.ico', { html: i.on ? px('check') : i.icon ? px(i.icon) : '' }), h('span', null, i.label), i.key ? h('kbd', null, i.key) : null);
  }));
  document.body.append(menu);
  const r = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(4, Math.min(x, innerWidth - r.width - 4))}px`;
  menu.style.top = `${Math.max(4, Math.min(up ? y - r.height : y, innerHeight - r.height - 4))}px`;
}
const afterItems = () => [{ head: t('after.title') }, ...[['none', 'x'], ['sleep', 'moon'], ['shutdown', 'power'], ['quit', 'exit']].map(([a, icon]) => ({
  icon, label: t('after.' + a), on: afterAction === a, fn: guard(async () => { afterAction = await api.setAfterAll(a); paintStatus(); }) })), { hint: t('after.hint') }];
const MENUS = {
  'm.tasks': () => [{ icon: 'add', label: t('m.new'), key: 'Ctrl+N', fn: () => openAdd() }, { icon: 'scan', label: t('scan'), fn: openScan }, null, { label: t('m.selectAll'), key: 'Ctrl+A', fn: act.all }, null, { icon: 'exit', label: t('m.closeWin'), fn: () => api.win.close() }],
  'm.downloads': () => [{ icon: 'play', label: t('resumeAll'), fn: act.resumeAll }, { icon: 'pause', label: t('pauseAll'), fn: act.pauseAll }, { icon: 'broom', label: t('clearFinished'), fn: act.clear }, null, { icon: 'clock', label: t('timer') + '…', fn: guard(() => openTimer(downloads)) }, null, ...afterItems()],
  'm.view': () => [{ label: t('m.pane'), on: !document.body.classList.contains('nopane'), key: 'F4', fn: togglePane }, { label: t('set.anim'), on: animOn(), fn: () => setAnim(!animOn()) }, null, ...['day', 'night', 'system'].map((v) => ({ label: t('m.' + v), on: store.get('theme', 'day') === v, fn: () => { store.set('theme', v); applyTheme(); } }))],
  'm.tools': () => [{ icon: 'image', label: document.documentElement.lang === 'tr' ? 'Görsel Topla…' : 'Collect Images…', fn: () => openImageCollector(api, document.documentElement.lang === 'tr' ? 'tr' : 'en', toast) }, { icon: 'plug', label: document.documentElement.lang === 'tr' ? 'Ajan İndirmeleri…' : 'Agent Downloads…', fn: () => openAgentDownloads(api, document.documentElement.lang === 'tr' ? 'tr' : 'en') }, null, { icon: 'plug', label: t('browser.title') + '…', fn: openBrowser }, { icon: 'net', label: t('net.title') + '…', fn: openNet }, null, { icon: 'drop', label: t('settings.wizard') + '…', fn: guard(openWizard) }, { icon: 'gear', label: t('nav.settings') + '…', fn: guard(() => openSettings()) }],
  'm.help': () => [{ icon: 'drop', label: t('m.update') + '…', fn: () => openUpdate(true) }, { icon: 'doc', label: t('m.about'), fn: openAbout }],
};
function buildMenubar() {
  $('#menubar').replaceChildren(...Object.keys(MENUS).map((k) => {
    const b = h('button', { type: 'button' }, t(k));
    const show = () => { const r = b.getBoundingClientRect(); openMenu(MENUS[k](), r.left, r.bottom, b); };
    b.onclick = (e) => { e.stopPropagation(); menuBtn === b ? closeMenu() : show(); };
    b.onpointerenter = () => { if (menuBtn && menuBtn !== b && menuBtn.parentElement === b.parentElement) show(); };
    return b;
  }));
}
function rowMenu(e) {
  const l = picked(), d = current(), one = l.length === 1;
  openMenu([
    one && can.open(d) ? { icon: 'open', label: t('open'), fn: () => act.open() } : undefined,
    one ? { icon: 'folder', label: t('folder'), fn: () => act.folder(), off: !can.open(d) } : undefined,
    one ? null : undefined,
    { icon: 'play', label: t('resume'), fn: () => act.resume(), off: !l.some((x) => can.resume(x) || x.error === 'file_changed') },
    { icon: 'pause', label: t('pause'), fn: () => act.pause(), off: !l.some(can.pause) },
    { icon: 'x', label: t('tb.cancel'), fn: () => act.cancel(), off: !l.some(can.cancel) },
    one && can.renew(d) ? { icon: 'link', label: t('renew_link') + '…', fn: () => openRenew(d) } : undefined,
    one && can.cancel(d) ? { icon: 'gauge', label: t('tab.speed'), fn: () => setTab('speed') } : undefined,
    null,
    one ? { icon: 'copy', label: t('m.copyUrl'), fn: () => act.copyUrl() } : undefined,
    { icon: 'trash', label: t('delete'), key: 'Del', fn: () => act.remove() },
  ], e.clientX, e.clientY);
}

// ---------- Kategori ağacı ----------
const FILTERS = {
  all: () => true, active: (d) => ACTIVE.has(d.state), queued: (d) => WAITING.has(d.state), completed: (d) => d.state === 'completed', failed: (d) => d.state === 'failed',
  ...Object.fromEntries(CATS.map((c) => ['cat:' + c, (d) => d.category === c])),
};
function renderTree() {
  const all = [...downloads.values()];
  const item = (key, icon, label, sub) => {
    const n = all.filter(FILTERS[key]).length;
    return h('button', { type: 'button', className: `${sub ? 'sub ' : ''}${filter === key ? 'on' : ''}`, onclick: () => { filter = key; renderTree(); renderList(); } }, ico(icon), h('span', null, label), h('b', null, n ? String(n) : ''));
  };
  $('#tree').replaceChildren(
    item('all', filter === 'all' || filter.startsWith('cat:') ? 'folderOpen' : 'folder', t('nav.all')), ...CATS.map((c) => item('cat:' + c, catIcon(c), t('cat.' + c), true)), h('hr'),
    item('active', 'play', t('nav.active')), item('queued', 'pause', t('nav.queued')), item('completed', 'check', t('nav.completed')), item('failed', 'alert', t('nav.failed')));
}

// ---------- Liste ----------
const COLS = {
  name: (d) => (d.file_name || d.url).toLocaleLowerCase(), size: (d) => d.total_bytes, state: (d) => pct(d), speed: (d) => d.speed, eta: (d) => etaSec(d) || Infinity, date: (d) => d.created_at,
};
function renderHead() {
  $('#head').replaceChildren(...Object.keys(COLS).map((k) => h('button', { type: 'button', className: `c-${k}`, ariaSort: sort.key === k ? (sort.dir > 0 ? 'ascending' : 'descending') : 'none',
    onclick: () => { sort = { key: k, dir: sort.key === k ? -sort.dir : k === 'name' ? 1 : -1 }; renderHead(); renderList(); } }, h('span', null, t('col.' + k)), sort.key === k ? h('i', null, sort.dir > 0 ? '▲' : '▼') : null)));
}
function buildRow(d) {
  const r = h('div.row', { role: 'option' }, ...['name', 'size', 'state', 'speed', 'eta', 'date'].map((k) => h(`div.c-${k}`)));
  r.dataset.id = d.id;
  r.children[0].append(ico(catIcon(d.category)), h('span'));
  r.children[2].append(h('div.strip'), h('span'));
  return r;
}
const put = (e, s) => { if (e.textContent !== s) e.textContent = s; };
function updateRow(d) {
  let r = rows.get(d.id);
  if (!r) { r = buildRow(d); rows.set(d.id, r); }
  const [name, size, state, speed, eta, date] = r.children, title = d.file_name || d.url;
  if (r.dataset.cat !== d.category) { r.dataset.cat = d.category; name.firstChild.innerHTML = px(catIcon(d.category)); }
  put(name.lastChild, title); name.title = title === d.url ? title : `${title}\n${d.url}`;
  put(size, fmtSize(d.total_bytes)); put(speed, ACTIVE.has(d.state) ? fmtSpeed(d.speed) : ''); put(eta, ACTIVE.has(d.state) ? fmtEta(etaSec(d)) : ''); put(date, fmtDate(d.created_at));
  const verify = d.stage === 'verifying', busy = verify || (ACTIVE.has(d.state) && d.total_bytes <= 0) || d.state === 'processing';
  const bar = !busy && ['downloading', 'paused', 'waiting'].includes(d.state) && d.total_bytes > 0;
  const kind = verify ? 'downloading' : d.state;
  if (state.dataset.s !== kind) state.dataset.s = kind;
  const strip = state.firstChild;
  strip.hidden = !bar && !busy; strip.classList.toggle('busy', busy);
  if (bar) {
    const segs = d.segments?.length ? d.segments : [{ start: 0, end: d.total_bytes - 1, received: d.received_bytes }];
    if (strip.children.length !== segs.length) strip.replaceChildren(...segs.map(() => h('i', null, h('b'))));
    segs.forEach((s, i) => { const len = s.end - s.start + 1; strip.children[i].style.flexGrow = len; strip.children[i].firstChild.style.width = `${Math.min(100, (s.received / len) * 100)}%`; });
  } else if (strip.children.length) strip.replaceChildren();
  let label = bar && d.state !== 'waiting' ? `%${Math.floor(pct(d))}` : stateText(d);
  if (document.documentElement.lang !== 'tr' && label[0] === '%') label = label.slice(1) + '%';
  if (d.state === 'completed' && !verify && d.checksum_ok != null) label = d.checksum_ok ? t('ck.ok') : t('ck.bad');
  if (d.state === 'completed' && !verify) state.dataset.s = d.checksum_ok === false ? 'failed' : 'completed';
  put(state.lastChild, label);
  state.title = d.state === 'failed' ? errorText(d) : d.state === 'waiting' ? t('err.waiting') : stateText(d);
}
function renderList() {
  const val = COLS[sort.key];
  shown = [...downloads.values()].filter((d) => FILTERS[filter](d) && (!query || `${d.file_name} ${d.url}`.toLowerCase().includes(query)));
  shown.sort((a, b) => { const x = val(a), y = val(b); return (typeof x === 'string' ? x.localeCompare(y) : x === y ? 0 : x < y ? -1 : 1) * sort.dir || b.created_at - a.created_at; });
  const visible = new Set(shown.map((d) => d.id));
  for (const id of [...sel]) if (!visible.has(id)) sel.delete(id);
  if (!visible.has(focusId)) focusId = sel.values().next().value ?? null;
  shown.forEach(updateRow);
  const list = $('#list'), want = shown.map((d) => rows.get(d.id));
  if (!want.length && downloads.size) want.push(h('p.none', null, t('st.none')));
  if (list.children.length !== want.length || want.some((r, i) => list.children[i] !== r)) list.replaceChildren(...want);
  document.body.classList.toggle('blank', !downloads.size);
  $('#empty').hidden = downloads.size > 0; list.hidden = $('#head').hidden = !downloads.size;
  paintSelection();
}
function paintSelection() {
  for (const [id, r] of rows) { r.classList.toggle('sel', sel.has(id)); r.classList.toggle('focus', id === focusId); r.ariaSelected = String(sel.has(id)); }
  syncToolbar(); paintStatus(); renderPane();
}
function pick(id, { ctrl, shift } = {}) {
  if (shift && anchor) {
    const ids = shown.map((d) => d.id), [a, b] = [ids.indexOf(anchor), ids.indexOf(id)].sort((x, y) => x - y);
    if (!ctrl) sel.clear();
    ids.slice(Math.max(0, a), b + 1).forEach((x) => sel.add(x));
  } else {
    if (ctrl) sel.has(id) ? sel.delete(id) : sel.add(id); else { sel.clear(); sel.add(id); }
    anchor = id;
  }
  focusId = id;
  paintSelection();
}
function wireList() {
  const list = $('#list'), idOf = (e) => e.target.closest('.row')?.dataset.id;
  list.addEventListener('mousedown', (e) => { const id = idOf(e); if (id && e.button === 0) pick(id, { ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey }); else if (!id) { sel.clear(); focusId = null; paintSelection(); } });
  list.addEventListener('dblclick', (e) => { const d = downloads.get(idOf(e)); if (!d) return; if (can.open(d)) act.open(d); else { document.body.classList.remove('nopane'); setTab('flow'); } });
  list.addEventListener('contextmenu', (e) => { e.preventDefault(); const id = idOf(e); if (!id) return; if (!sel.has(id)) pick(id); else { focusId = id; paintSelection(); } rowMenu(e); });
  list.addEventListener('keydown', (e) => {
    const i = shown.findIndex((d) => d.id === focusId), go = { ArrowDown: i + 1, ArrowUp: i < 0 ? 0 : i - 1, Home: 0, End: shown.length - 1 }[e.key];
    if (go !== undefined) { e.preventDefault(); const d = shown[Math.max(0, Math.min(shown.length - 1, go))]; if (d) { pick(d.id, { shift: e.shiftKey }); rows.get(d.id).scrollIntoView({ block: 'nearest' }); } }
    else if (e.key === 'Delete') act.remove();
    else if (e.key === 'Enter') act.open();
    else if (e.key === ' ') { e.preventDefault(); picked().some(can.pause) ? act.pause() : act.resume(); }
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') { e.preventDefault(); act.all(); }
  });
}

// ---------- Ayrıntı paneli ----------
const TABS = [['flow', 'tab.flow'], ['info', 'tab.info'], ['speed', 'tab.speed'], ['check', 'tab.check']];
let paneKey = '', flow = null;
function setTab(k) { tab = k; document.body.classList.remove('nopane'); paneKey = ''; renderPane(); }
function togglePane() { document.body.classList.toggle('nopane'); store.set('pane', document.body.classList.contains('nopane') ? 'off' : 'on'); paneKey = ''; renderPane(); }
function renderPane() {
  if (document.body.classList.contains('nopane')) { flow?.set(null); return; }
  const d = current(), body = $('#pane-body');
  // Yapı yalnızca seçim, sekme ya da durum değişince kurulur; akış ilerledikçe sadece sayılar tazelenir.
  const key = d ? [d.id, tab, d.state, d.stage, d.error, d.kind, d.checksum_actual, d.checksum_ok, d.limit_kbps, document.documentElement.lang].join('|') : `none|${document.documentElement.lang}`;
  if (key !== paneKey) {
    paneKey = key;
    $('#tabs').replaceChildren(...TABS.map(([k, l]) => h('button', { type: 'button', role: 'tab', ariaSelected: String(k === tab), disabled: !d, onclick: () => setTab(k) }, t(l))));
    $('#pane-name').textContent = d ? d.file_name || d.url : '';
    flow?.set(null); flow?.ro.disconnect(); flow = null;
    body.className = d ? tab : 'none';
    body.replaceChildren(...(d ? PANES[tab](d) : [ico('drop', 32), h('p', null, t('pane.none'))]));
  }
  if (d && tab === 'flow') {
    const p = pct(d), known = d.total_bytes > 0 || d.state === 'completed';
    const n = known ? String(Math.floor(p)) : '--';
    putPx($('#f-pct'), document.documentElement.lang === 'tr' ? `%${n}` : `${n}%`, innerHeight < 620 ? 4 : innerHeight < 900 ? 6 : 8);
    put($('#f-size'), d.state === 'completed' ? fmtSize(d.total_bytes) : d.total_bytes > 0 ? `${fmtSize(d.received_bytes)} / ${fmtSize(d.total_bytes)}` : fmtSize(d.received_bytes));
    put($('#f-rate'), ACTIVE.has(d.state) && d.speed > 0 ? [fmtSpeed(d.speed), etaSec(d) ? `${fmtEta(etaSec(d))} ${t('eta')}` : ''].filter(Boolean).join(' · ') : stateText(d));
    flow.set(d);
  } else if (d && tab === 'info') put($('#i-size'), sizeLine(d));
}
const sizeLine = (d) => (d.state === 'completed' ? fmtSize(d.total_bytes) : `${fmtSize(d.received_bytes)} / ${fmtSize(d.total_bytes)}`);
const connLine = (d) => {
  const base = d.kind === 'video' ? 'yt-dlp' : d.single_server ? t('single') : d.supports_ranges ? `${t('detail.ranges')}, ${d.segments?.length || d.segment_count} ${t('parts')}` : ['queued', 'probing'].includes(d.state) ? '—' : t('detail.noRanges');
  return [base, d.protocol].filter(Boolean).join(' · ');
};
function fixes(d) {
  const out = [], e = String(d.error || '');
  if (d.state === 'failed' && d.kind === 'video' && !/unsupported url|disk_full/i.test(e)) {
    const b = h('button.btn.main', { type: 'button', onclick: async () => { if (await installYtdlp(b)) guard(() => api.resume(d.id))(); } }, e === 'ytdlp_missing' ? t('settings.ytdlpInstall') : t('ytdlpUpdate')); out.push(b);
  } else if (e === 'file_changed' || can.resume(d)) out.push(h('button.btn.main', { type: 'button', onclick: () => act.resume([d]) }, t('resume')));
  if (can.renew(d)) out.push(h('button.btn', { type: 'button', onclick: () => openRenew(d) }, t('renew_link')));
  if (can.open(d)) out.push(h('button.btn.main', { type: 'button', onclick: () => act.open(d) }, t('open')), h('button.btn', { type: 'button', onclick: () => act.folder(d) }, t('folder')));
  return out;
}
const algo = (s) => ({ md5: 'MD5', sha1: 'SHA-1', sha256: 'SHA-256', sha512: 'SHA-512' }[String(s || '').split(':')[0]] || '');
const hex = (s) => String(s || '').split(':').pop();
const PANES = {
  flow(d) {
    const cv = h('canvas'); flow = new Flow(cv);
    const msg = d.state === 'failed' ? errorText(d) : d.state === 'waiting' ? t('err.waiting') : '';
    const btns = fixes(d);
    return [h('div.stream', null, cv), h('div.mouth', { className: `mouth ${d.state}` }, h('div.big', null, h('b', { id: 'f-pct' })), h('span', { id: 'f-size' }), msg ? h('span.err', { title: d.error || '' }, msg) : null, h('span', { id: 'f-rate', hidden: !!msg }), btns.length ? h('div.pair', null, btns) : null)];
  },
  info(d) {
    const line = (k, v, extra) => h('div', null, h('dt', null, k), h('dd', null, v, extra));
    return [h('dl', null,
      line(t('detail.url'), h('span.sel-text', { title: d.url }, d.url), h('button.mini', { title: t('m.copyUrl'), onclick: () => act.copyUrl(d) }, ico('copy'))),
      line(t('detail.path'), h('span.sel-text', { title: `${d.dir}/${d.file_name}` }, `${d.dir}/${d.file_name}`)),
      line(t('info.size'), h('span', { id: 'i-size' }, sizeLine(d))), line(t('info.conn'), h('span', null, connLine(d))),
      line(t('info.added'), h('span', null, fmtDate(d.created_at, true))), d.finished_at ? line(t('info.finished'), h('span', null, fmtDate(d.finished_at, true))) : null,
      d.error ? line(t('info.error'), h('span.err', { title: d.error }, errorText(d))) : null)];
  },
  speed(d) {
    const now = (d.limit_kbps || 0) / 1024, i = h('input', { type: 'number', min: 0, step: 'any', value: now });
    const save = guard(async () => { if (!i.reportValidity()) return; await api.limit(d.id, Math.round(Number(i.value) * 1024)); toast(t('toast.saved'), 'ok'); });
    i.onkeydown = (e) => { if (e.key === 'Enter') save(); };
    const quick = [0, 1, 2, 5, 10, 20].map((n) => h('button.btn', { type: 'button', className: `btn${n === now ? ' on' : ''}`, onclick: () => { i.value = n; save(); } }, n ? `${n} ${t('mb')}` : t('unlimited')));
    const box = [ico('gauge', 48), h('div', null, field(`${t('speed.this')} (${t('mb')})`, h('div.pair', null, i, h('button.btn.main', { type: 'button', onclick: save }, t('speed.apply')))), h('div.pair.wrap', null, quick), h('p.hint', null, t('speed.hint')))];
    if (!can.cancel(d)) box[1].inert = true;
    return box;
  },
  check(d) {
    if (d.state !== 'completed') return [ico('shield', 48), h('div', null, h('p', null, t('check.wait')), d.checksum_expected ? h('p.hint', null, `${t('ck.expected')} · ${algo(d.checksum_expected)}: ${hex(d.checksum_expected)}`) : null)];
    const busy = d.stage === 'verifying', ok = d.checksum_ok;
    const hash = (label, v) => h('div.hash', null, h('span', null, `${label} · ${algo(v)}`), h('code', null, hex(v)), h('button.mini', { title: t('ck.copy'), onclick: guard(async () => { await api.copyText(hex(v)); toast(t('ck.copied'), 'ok'); }) }, ico('copy')));
    const i = text('', { placeholder: t('ck.placeholder'), ariaLabel: t('ck.expected') });
    const run = guard(() => api.verify(d.id, i.value.trim() || null));
    i.onkeydown = (e) => { if (e.key === 'Enter') run(); };
    return [ico(ok === false ? 'alert' : 'shield', 48), h('div', null,
      busy ? h('p.busy', null, t('stage.verifying')) : ok != null ? h(`p.${ok ? 'good' : 'err'}`, null, ok ? t('ck.okLong') : t('ck.badLong')) : null,
      ok === false && d.checksum_expected ? hash(t('ck.expected'), d.checksum_expected) : null, d.checksum_actual && !busy ? hash(t('ck.actual'), d.checksum_actual) : null,
      busy ? null : h('div.pair', null, i, h('button.btn.main', { type: 'button', onclick: run }, t('ck.verify')), d.checksum_actual ? null : h('button.btn', { type: 'button', onclick: guard(() => api.verify(d.id, null)) }, t('ck.compute'))))];
  },
};

// ---------- Hız göstergesi ve durum çubuğu ----------
let meter = null;
const totalSpeed = () => [...downloads.values()].reduce((a, d) => a + (ACTIVE.has(d.state) ? d.speed || 0 : 0), 0);
function paintMeter() {
  const s = totalSpeed(), [v, u] = s > 0 ? fmtSize(s).split(' ') : ['0', 'KB'];
  putPx($('#meter-v'), v, 3); $('#meter-u').textContent = u + t('speedUnit');
  meter.push(s);
}
function paintStatus() {
  const n = [...downloads.values()].filter((d) => ACTIVE.has(d.state)).length;
  $('#st-count').textContent = [t('st.items', { n: downloads.size }), n ? t('st.active', { n }) : '', sel.size > 1 ? t('st.sel', { n: sel.size }) : ''].filter(Boolean).join('  ·  ');
  const b = $('#st-after'), on = afterAction !== 'none', key = afterAction + document.documentElement.lang;
  if (b.dataset.k !== key) { b.dataset.k = key; b.classList.toggle('armed', on); b.replaceChildren(ico({ none: 'power', sleep: 'moon', shutdown: 'power', quit: 'exit' }[afterAction] || 'power'), h('span', null, on ? t('after.on.' + afterAction) : t('after.title'))); }
}
async function paintLamps() {
  try { const st = await api.status(); $('#st-browser .lamp').classList.toggle('on', Object.values(st.extensions_seen || {}).some(connected)); } catch {}
}
function quickLimit() {
  const s = $('#quick-limit'), cur = settings.speed_enabled ? settings.speed_limit_kbps : 0;
  s.replaceChildren(new Option(t('unlimited'), 0), ...[...new Set([1024, 2048, 5120, 10240, 20480, cur])].filter(Boolean).sort((a, b) => a - b).map((n) => new Option(`${+(n / 1024).toFixed(2)} ${t('mb')}`, n)));
  s.value = cur;
  s.onchange = guard(async () => { const x = await api.getSettings(), v = Number(s.value); settings = await api.setSettings({ ...x, speed_enabled: !!v, speed_limit_kbps: v || x.speed_limit_kbps }); });
}

// ---------- Tema ve dil ----------
const dark = matchMedia('(prefers-color-scheme: dark)');
function applyTheme() {
  const v = store.get('theme', 'day');
  document.documentElement.dataset.theme = v === 'system' ? (dark.matches ? 'night' : 'day') : v;
  meter?.draw(); flow?.draw();
}
dark.addEventListener('change', applyTheme);
addEventListener('nehir-anim', () => { if (flow) flow.set(current()); });
async function applyLanguage() {
  try { setLanguage((await api.status()).language); } catch { setLanguage('tr'); }
  applyI18n();
  $('#pane-x').title = t('pane.off'); $('#pane-x').textContent = '×';
  $('#empty-add').textContent = t('m.new');
  buildMenubar(); buildToolbar(); renderHead(); renderTree(); renderList(); quickLimit(); paintStatus();
}

// ---------- Başlangıç ----------
async function main() {
  document.querySelectorAll('[data-px]').forEach((e) => { e.innerHTML = px(e.dataset.px); });
  if (store.get('pane', 'on') === 'off') document.body.classList.add('nopane');
  applyTheme();
  meter = new Meter($('#meter-cv'));
  settings = await api.getSettings();
  for (const d of await api.list()) downloads.set(d.id, d);
  const first = [...downloads.values()].sort((a, b) => b.created_at - a.created_at).find((d) => d.state === 'downloading');
  if (first) { sel.add(first.id); focusId = anchor = first.id; }
  await applyLanguage();
  wireList(); scene($('#empty canvas'));
  if (!isTauri) { document.title = 'Nehir (önizleme)'; for (let i = 0; i < 480; i++) meter.push(totalSpeed() * (0.55 + 0.3 * Math.sin(i / 9) + 0.15 * Math.sin(i / 2.3))); }

  await api.on('download-updated', (d) => {
    const old = downloads.get(d.id);
    downloads.set(d.id, d);
    if (!old || old.state !== d.state || old.category !== d.category || old.file_name !== d.file_name) { renderTree(); renderList(); }
    else { updateRow(d); if (d.id === focusId) renderPane(); }
  });
  await api.on('download-removed', (id) => { downloads.delete(id); sel.delete(id); rows.get(id)?.remove(); rows.delete(id); renderTree(); renderList(); });
  await api.on('download-completed', (d) => { if (settings?.notifications) toast(`${t('toast.completed')}: ${d.file_name}`, 'ok', [{ label: t('open'), fn: () => act.open(downloads.get(d.id) || d) }, { label: t('folder'), fn: () => act.folder(d) }]); });
  await api.on('settings-changed', (s) => { settings = s; applyLanguage(); });
  await api.on('clipboard-url', (u) => toast(t('toast.clipboard'), '', { label: t('add'), fn: () => openAdd(u) }));
  await api.on('open-add-dialog', () => openAdd());
  await api.on('after-all-changed', (a) => { afterAction = a || 'none'; paintStatus(); });
  await api.on('after-all-countdown', openCountdown);
  await api.on('after-all-failed', () => toast(t('after.failed'), 'bad'));
  try { afterAction = (await api.getAfterAll()) || 'none'; } catch {}
  paintStatus();

  $('#empty-add').onclick = () => openAdd();
  $('#pane-x').onclick = togglePane;
  $('#st-net').onclick = openNet; $('#st-browser').onclick = openBrowser;
  $('#st-after').onclick = (e) => { e.stopPropagation(); const b = e.currentTarget, r = b.getBoundingClientRect(); menuBtn === b ? closeMenu() : openMenu(afterItems(), r.left, r.top - 2, b, true); };
  $('#win-min').onclick = () => api.win.minimize(); $('#win-max').onclick = () => api.win.toggleMaximize(); $('#win-close').onclick = () => api.win.close();
  $('#search').oninput = (e) => { query = e.target.value.trim().toLowerCase(); renderList(); };
  document.addEventListener('click', (e) => { if (menu && !menu.contains(e.target)) closeMenu(); });
  addEventListener('blur', closeMenu); addEventListener('resize', closeMenu);
  document.addEventListener('keydown', (e) => {
    const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (k === 'escape') closeMenu();
    if (document.querySelector('dialog[open]')) return;
    if (mod && k === 'n') { e.preventDefault(); openAdd(); }
    if (mod && k === 'f') { e.preventDefault(); $('#search').focus(); }
    if (k === 'f4' && !e.altKey) { e.preventDefault(); togglePane(); }
  });
  let depth = 0;
  document.addEventListener('dragenter', () => { depth++; document.body.classList.add('dropping'); document.body.dataset.drop = t('drop.here'); });
  document.addEventListener('dragleave', () => { if (--depth <= 0) { depth = 0; document.body.classList.remove('dropping'); } });
  document.addEventListener('dragover', (e) => e.preventDefault());
  document.addEventListener('drop', (e) => {
    e.preventDefault(); depth = 0; document.body.classList.remove('dropping');
    const s = e.dataTransfer?.getData('text/uri-list') || e.dataTransfer?.getData('text/plain') || '';
    if (/^https?:\/\/\S+$/i.test(s.split('\n')[0].trim())) openAdd(s.trim());
  });
  setInterval(paintMeter, 1000); paintMeter();
  paintLamps(); setInterval(paintLamps, 5000);
  if (isTauri) openUpdate(false);
  if (settings.onboarded === false) openWizard().catch(toastError);
}
main().finally(() => window.nehirGecis?.hazir());
