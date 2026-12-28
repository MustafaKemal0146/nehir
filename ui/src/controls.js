import { releaseNotes } from './release-notes.js';
import { api } from './api.js';
import { t } from './i18n.js';

function node(tag, text, cls) {
  const e = document.createElement(tag);
  if (text) e.textContent = text;
  if (cls) e.className = cls;
  return e;
}
function input(type, value) {
  const e = node('input');
  e.type = type;
  if (type === 'checkbox') e.checked = value;
  else e.value = value;
  return e;
}
function field(text, control) {
  const wrap = node('label', '', control.type === 'checkbox' ? 'check' : 'field');
  wrap.append(control, node('span', text));
  return wrap;
}
function button(label, fn, cls) {
  const b = node('button', t(label), cls);
  b.type = 'button';
  b.onclick = async () => {
    b.disabled = true;
    try { await fn(); }
    catch (e) {
      const p = node('p', t('toast.error') + ' · ' + String(e), 'err-text');
      b.parentElement?.before(p);
    } finally { b.disabled = false; }
  };
  return b;
}
function modal(title) {
  const dlg = node('dialog'), body = node('div'), actions = node('div', '', 'buttons');
  actions.append(button('cancel', () => dlg.close()));
  dlg.append(node('h3', title), body, actions);
  document.body.append(dlg);
  dlg.onclose = () => dlg.remove();
  dlg.showModal();
  return { dlg, body, actions };
}
export function ask(message, action, fn) {
  const { dlg, actions } = modal(message);
  actions.append(button(action, async () => { await fn(); dlg.close(); }, 'primary'));
}

export function renew(d) {
  const { dlg, actions, body } = modal(t('renew_link'));
  const url = input('url', '');
  url.placeholder = 'https://';
  body.append(node('p', d.file_name), field(t('paste'), url));
  if (d.referer && d.error === 'renew_link') {
    body.append(node('p', t('captureAgain'), 'hint'));
    actions.append(button('source', async () => { await api.renew(d.id, null); dlg.close(); }));
  }
  actions.append(button('resume', async () => {
    await api.renew(d.id, url.value.trim()); dlg.close();
  }, 'primary'));
}
export function speed(d) {
  const { dlg, actions, body } = modal(t('settings.speed'));
  const amount = input('number', (d.limit_kbps || 0) / 1024);
  amount.min = 0; amount.step = 'any';
  body.append(node('p', d.file_name || d.url), amount);
  actions.append(button('save', async () => {
    if (!amount.checkValidity()) return amount.reportValidity();
    await api.limit(d.id, Math.round(Number(amount.value) * 1024)); dlg.close();
  }, 'primary'));
}

export function timerFields(body, s, downloads) {
  const timer = s.timer;
  const enabled = input('checkbox', !!timer);
  const start = input('time', timer?.start ?? '01:00'), stop = input('time', timer?.stop ?? '07:00');
  const box = node('div'), days = [], ids = [];
  body.append(field(t('timer'), enabled), box);
  enabled.onchange = () => { box.hidden = !enabled.checked; };
  enabled.onchange();
  box.append(node('p', t('missed'), 'hint'), field(t('startAt'), start), field(t('stopAt'), stop));
  const week = node('div', '', 'week');
  for (const i of [1,2,3,4,5,6,0]) {
    const day = input('checkbox', timer?.days.includes(i) ?? true);
    week.append(field(new Date(2023, 0, 1+i).toLocaleDateString(document.documentElement.lang, { weekday:'short' }), day));
    days.push([i, day]);
  }
  box.append(week, node('p', t('allQueue'), 'hint'));
  const list = node('div', '', 'picker');
  for (const d of downloads.values()) {
    if (['completed','cancelled'].includes(d.state)) continue;
    const row = input('checkbox', timer?.ids.includes(d.id));
    ids.push([d.id,row]); list.append(field(d.file_name || d.url, row));
  }
  box.append(list);
  const selected = rows => rows.filter(([,c]) => c.checked).map(([k]) => k);
  return () => enabled.checked ? { days:selected(days), start:start.value, stop:stop.value, ids:selected(ids) } : null;
}
export async function checkUpdate(manual) {
  const update = await api.checkUpdate(manual);
  if (!update) {
    if (manual) modal(t('latest'));
    return;
  }
  const { dlg, body, actions } = modal('Nehir ' + update.tag);
  actions.firstChild.textContent = t('later');
  body.append(releaseNotes(update.notes, 'release-notes'));
  actions.append(button('skip', async () => {
    await api.setSettings({ ...await api.getSettings(), skipped_version:update.tag }); dlg.close();
  }));
  if (['deb', 'rpm', 'arch', 'local'].includes(update.kind)) actions.append(button('install', async () => {
    dlg.oncancel = e => e.preventDefault();
    actions.querySelectorAll('button').forEach(b => b.disabled = true);
    const status = node('p', t('updating'));
    body.append(status);
    try { await api.installUpdate(update.tag); }
    catch { status.textContent = t('updateError'); }
    finally { dlg.oncancel = null; actions.querySelectorAll('button').forEach(b => b.disabled = false); }
  }, 'primary'));
  else body.append(node('p', t('manual') + ' https://github.com/MustafaKemal0146/nehir/releases/tag/v' + update.tag));
}
export function scanSite(openAdd) {
  const { dlg, body, actions } = modal(t('scan'));
  const url = input('url',''), types = input('text','pdf,zip,mp4'), depth = input('number',1), local = input('checkbox',true);
  url.placeholder = 'https://'; depth.min = 0; depth.max = 3;
  const results = node('div','','picker'), note = node('p',t('bounds'),'hint');
  body.append(field(t('startUrl'),url), field(t('types'),types),field(t('depth'),depth),field(t('local'),local),note,results);
  let scanning = false;
  dlg.addEventListener('close', () => { if (scanning) api.stopScan(); });
  const add = button('add', () => {
    const selected = [...results.querySelectorAll(':checked')].map(c => c.value);
    if (selected.length) { dlg.close(); openAdd(selected.join('\n')); }
  }, 'primary');
  actions.append(button('scan', async () => {
    if (!depth.reportValidity()) return;
    scanning = true; note.textContent = t('scanning'); results.replaceChildren();
    try {
      const urls = await api.scan(url.value, Number(depth.value), types.value, local.checked);
      note.textContent = t('found') + ' ' + urls.length;
      for (const link of urls) {
        const c = input('checkbox', false); c.value = link;
        results.append(field(link,c));
      }
    } catch { note.textContent = t('scanError'); }
    finally { scanning = false; }
  }), add);
}
