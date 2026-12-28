// Tema seçimi. Derlenmiş uygulamada her tema kendi klasöründedir; geliştirmede kendi portunda.
export const DESIGNS = [['modern', 'Modern', 'Modern', 5181], ['renkli', 'Renkli', 'Colorful', 5182], ['ilk', 'Sade', 'Simple', 5173], ['klasik', '98 modu', '98 mode', 5180]];
export const DEFAULT = 'modern';
const KEY = 'nehir.design';
export const HERE = import.meta.env.VITE_DESIGN || 'ilk';
const find = (id) => DESIGNS.find((d) => d[0] === id);
export function savedDesign() { try { const v = localStorage.getItem(KEY); return find(v) ? v : DEFAULT; } catch { return DEFAULT; } }
export const designUrl = (id) => (import.meta.env.DEV ? `http://localhost:${find(id)[3]}/${location.search}` : `${id === 'ilk' ? '' : `/${id}`}/index.html${location.search}`);
/** Seçimi kaydeder ve geçiş animasyonuyla o temaya gider (public/gecis.js). */
export function goDesign(id) {
  if (!find(id) || id === HERE) return;
  try { localStorage.setItem(KEY, id); } catch {}
  if (window.nehirGecis) window.nehirGecis.git(id, designUrl(id)); else location.replace(designUrl(id));
}
