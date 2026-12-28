import { px, putPx } from './pixel.js';
import { t, getLanguage } from './i18n.js';

export const $ = (sel, root = document) => root.querySelector(sel);
/** Yalnızca arayüzü ilgilendiren tercihler bu bilgisayarda saklanır. */
export const store = { get: (k, d) => { try { return localStorage.getItem('nehir.' + k) ?? d; } catch { return d; } }, set: (k, v) => { try { localStorage.setItem('nehir.' + k, v); } catch {} } };
export const animOn = () => store.get('anim', 'on') !== 'off';
export function setAnim(on) { store.set('anim', on ? 'on' : 'off'); dispatchEvent(new Event('nehir-anim')); }
export const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
/** h('div.sinif', {onclick, title}, ...çocuklar): metin her zaman güvenli eklenir. */
export function h(spec, props, ...kids) {
  const [tag, ...cls] = spec.split('.');
  const e = document.createElement(tag || 'div');
  if (cls.length) e.className = cls.join(' ');
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null) continue;
    if (k === 'html') e.innerHTML = v; else if (k in e) e[k] = v; else e.setAttribute(k, v);
  }
  e.append(...kids.flat().filter((x) => x != null && x !== false));
  return e;
}
export const ico = (name, size = 16) => h('span.ico', { html: px(name, size) });

// ---------- Biçimlendirme ----------
export function fmtSize(n) {
  if (!(n > 0)) return '—';
  const u = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return (n >= 100 || i === 0 ? n.toFixed(0) : n.toFixed(1)) + ' ' + u[i];
}
export const fmtSpeed = (b) => (b > 0 ? fmtSize(b) + t('speedUnit') : '');
export function fmtEta(sec) {
  if (!isFinite(sec) || sec <= 0) return '';
  const H = Math.floor(sec / 3600), M = Math.floor((sec % 3600) / 60), S = Math.floor(sec % 60);
  const [a, b, c] = getLanguage() === 'tr' ? ['sa', 'dk', 'sn'] : ['h', 'm', 's'];
  return H ? `${H}${a} ${M}${b}` : M ? `${M}${b} ${S}${c}` : `${S}${c}`;
}
export function fmtDate(ts, long) {
  if (!ts) return '—';
  const d = new Date(ts * 1000), today = new Date().toDateString() === d.toDateString();
  if (long) return d.toLocaleString(getLanguage(), { dateStyle: 'medium', timeStyle: 'short' });
  return today ? d.toLocaleTimeString(getLanguage(), { hour: '2-digit', minute: '2-digit' }) : d.toLocaleDateString(getLanguage(), { day: 'numeric', month: 'short' });
}

// ---------- Bildirim balonu ----------
export function toast(text, kind = '', actions = []) {
  const box = h(`div.toast.${kind || 'info'}`, null, ico(kind === 'ok' ? 'check' : kind === 'bad' ? 'alert' : 'drop'), h('span', null, text));
  for (const a of [actions].flat()) box.append(h('button.btn', { onclick: () => { a.fn(); box.remove(); } }, a.label));
  box.append(h('button.close', { title: t('close'), onclick: () => box.remove() }, '×'));
  $('#toasts').append(box);
  while ($('#toasts').children.length > 4) $('#toasts').firstChild.remove();
  setTimeout(() => box.remove(), [actions].flat().length ? 9000 : 4500);
}
export const toastError = (e) => toast(String(e) === 'invalid_checksum' ? t('ck.invalid') : `${t('toast.error')}: ${e}`, 'bad');
export const guard = (fn) => async (...a) => { try { return await fn(...a); } catch (e) { toastError(e); } };

// ---------- Pencereler ----------
/** Klasik pencere: başlık çubuğundan sürüklenir, düğmeler altta. buttons: [{label, fn, main, left, keep}] */
export function win({ id, title, icon = 'drop', body = [], buttons = [], cls = '', sticky = false, onclose }) {
  document.getElementById(id)?.close();
  const bar = h('div.win-bar', null, ico(icon), h('span', null, title), sticky ? null : h('button', { type: 'button', title: t('close'), onclick: () => dlg.close() }, '×'));
  const main = h('div.win-body', null, body), foot = h('div.win-foot');
  const dlg = h('dialog', { id: id || '', className: `win ${cls}` }, bar, main, foot);
  const setButtons = (list) => foot.replaceChildren(...list.map((b) => {
    if (b instanceof Node) return b;
    const e = h('button.btn', { type: 'button', className: `btn${b.main ? ' main' : ''}${b.left ? ' left' : ''}` }, b.label);
    e.onclick = async () => {
      if (!b.fn) return dlg.close();
      e.disabled = true;
      try { if ((await b.fn(e)) !== false && !b.keep) dlg.close(); } catch (err) { toastError(err); } finally { e.disabled = false; }
    };
    return e;
  }));
  setButtons(buttons);
  let grab = null, pos = [0, 0];
  bar.onpointerdown = (e) => { if (e.target.closest('button')) return; grab = [e.clientX - pos[0], e.clientY - pos[1]]; bar.setPointerCapture(e.pointerId); };
  bar.onpointermove = (e) => {
    if (!grab) return;
    const mx = (innerWidth - 80) / 2 + dlg.offsetWidth / 2 - 40, my = (innerHeight - dlg.offsetHeight) / 2;
    pos = [Math.max(-mx, Math.min(mx, e.clientX - grab[0])), Math.max(-my, Math.min(innerHeight - my - 60, e.clientY - grab[1]))];
    dlg.style.translate = `${pos[0]}px ${pos[1]}px`;
  };
  bar.onpointerup = bar.onpointercancel = () => { grab = null; };
  dlg.addEventListener('cancel', (e) => { if (sticky) e.preventDefault(); });
  dlg.addEventListener('close', () => { onclose?.(); dlg.remove(); });
  dlg.addEventListener('mousedown', (e) => { dlg._out = e.target === dlg; });
  dlg.addEventListener('click', (e) => { if (!sticky && dlg._out && e.target === dlg) dlg.close(); });
  document.body.append(dlg);
  dlg.showModal();
  return { dlg, main, foot, setButtons, close: () => dlg.close() };
}
export function ask(message, label, fn, extra) {
  return win({ id: 'dlg-ask', cls: 'small', title: 'Nehir', icon: 'alert', body: [h('div.ask', null, ico('alert', 32), h('div', null, h('p', null, message), extra))], buttons: [{ label: t('cancel') }, { label, main: true, fn }] });
}

// ---------- Form parçaları ----------
export const field = (label, control, hint) => h('div.field', null, h('label', { htmlFor: (control.id ||= `f${Math.random().toString(36).slice(2, 8)}`) }, label), control, hint ? h('p.hint', null, hint) : null);
export const row = (...k) => h('div.pair', null, ...k);
export const text = (value, props) => h('input', { type: 'text', spellcheck: false, autocomplete: 'off', ...props, value: value ?? '' });
export const check = (label, checked, onchange) => { const i = h('input', { type: 'checkbox', checked: !!checked, onchange }); const l = h('label.check', null, i, h('span', null, label)); l.input = i; return l; };
export const select = (opts, value, props) => { const s = h('select', props, opts.map(([v, n]) => new Option(n, v))); s.value = String(value); return s; };
export function range(min, max, value) {
  const o = h('output'), i = h('input', { type: 'range', min, max, value, oninput: () => { putPx(o, i.value, 2); } });
  putPx(o, value, 2);
  const w = h('div.range', null, i, o); w.input = i; return w;
}
export const group = (title, ...k) => h('fieldset', null, h('legend', null, title), ...k);
export function tabs(list, start = 0) {
  const bar = h('div.tabs', { role: 'tablist' }), pages = h('div.pages');
  list.forEach(([name, ...kids], i) => {
    const page = h('div.page', { hidden: i !== start }, kids);
    bar.append(h('button', { type: 'button', role: 'tab', ariaSelected: String(i === start), onclick: (e) => {
      [...bar.children].forEach((b) => { b.ariaSelected = String(b === e.currentTarget); });
      [...pages.children].forEach((p) => { p.hidden = p !== page; });
    } }, name));
    pages.append(page);
  });
  return h('div.sheet', null, bar, pages);
}
