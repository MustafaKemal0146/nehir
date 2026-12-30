// Shared AI / MCP & Agent Downloads UI helper (imported by all 4 Nehir themes).
import './mcp-ui.css';

const txt = (lang) => lang === 'tr' ? {
  agentTitle: 'Ajan İndirmeleri',
  agentIntro: 'Yapay zekâ ajanlarının (Claude Code, Codex, Antigravity, Gemini CLI) Nehir MCP üzerinden indirdiği dosyalar burada ayrı olarak izlenir.',
  empty: 'Henüz ajan indirmesi yok.',
  refresh: 'Yenile',
  clear: 'Temizle',
  openFile: 'Aç',
  openFolder: 'Klasör',
  cached: 'önbellek',
  close: 'Kapat',
  mcpTitle: 'Yapay Zekâ / MCP',
  mcpIntro: 'Ajanları tek tıkla Nehir MCP sunucusuna bağlayın. Ajanlar yalnızca aşağıda izin verdiğiniz klasörlere yazabilir; tarayıcı çerezleri asla aktarılmaz.',
  connect: 'Bağlan',
  disconnect: 'Bağlantıyı kes',
  connected: 'Bağlı',
  notConnected: 'Bağlı değil',
  cliMissing: 'CLI yok (dosya modu)',
  allowedDirs: 'İzinli Klasörler',
  addDir: 'Klasör ekle',
  remove: 'Kaldır',
  defaultDirNote: 'Ana indirme klasörü otomatik olarak izinlidir.',
  tools: 'Bağımlılıklar',
  snippet: 'Diğer MCP istemcileri için yapılandırma',
  copyJson: 'JSON kopyala',
  copyToml: 'TOML kopyala',
  copied: 'Kopyalandı',
  imgTitle: 'Görsel Topla',
  imgIntro: 'Bir sayfadaki görselleri doğal çözünürlükleriyle tespit edin ve seçtiklerinizi Nehir indirme kuyruğuna ekleyin.',
  scan: 'Görselleri tara',
  scanning: 'Taranıyor…',
  minWidth: 'Min genişlik',
  allSizes: 'Tümü',
  allFormats: 'Tüm formatlar',
  selectAll: 'Görünenleri seç',
  downloadSelected: 'Seçilenleri indir',
  noImages: 'Uygun görsel bulunamadı.',
  urlPh: 'https://ornek.com/duyuru',
  found: 'Bulunan görsel',
} : {
  agentTitle: 'Agent Downloads',
  agentIntro: 'Assets downloaded by AI agents (Claude Code, Codex, Antigravity, Gemini CLI) via Nehir MCP are tracked separately here.',
  empty: 'No agent downloads yet.',
  refresh: 'Refresh',
  clear: 'Clear',
  openFile: 'Open',
  openFolder: 'Folder',
  cached: 'cached',
  close: 'Close',
  mcpTitle: 'AI / MCP',
  mcpIntro: 'Connect AI agents to Nehir MCP with one click. Agents can only write inside authorized folders; browser cookies are never exposed.',
  connect: 'Connect',
  disconnect: 'Disconnect',
  connected: 'Connected',
  notConnected: 'Not connected',
  cliMissing: 'CLI missing (file mode)',
  allowedDirs: 'Allowed Directories',
  addDir: 'Add folder',
  remove: 'Remove',
  defaultDirNote: 'The main download folder is automatically allowed.',
  tools: 'Dependencies',
  snippet: 'Configuration for other MCP clients',
  copyJson: 'Copy JSON',
  copyToml: 'Copy TOML',
  copied: 'Copied',
  imgTitle: 'Collect Images',
  imgIntro: 'Discover images on a webpage with natural resolution checks and queue selected items in Nehir.',
  scan: 'Scan images',
  scanning: 'Scanning…',
  minWidth: 'Min width',
  allSizes: 'All',
  allFormats: 'All formats',
  selectAll: 'Select visible',
  downloadSelected: 'Download selected',
  noImages: 'No matching images found.',
  urlPh: 'https://example.com/announcement',
  found: 'Images found',
};

const mk = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

const fmtSize = (n) => {
  if (!(n > 0)) return '—';
  const u = ['B', 'KB', 'MB', 'GB'];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return (n >= 100 || i === 0 ? n.toFixed(0) : n.toFixed(1)) + ' ' + u[i];
};

const fmtTime = (ts, lang) => {
  if (!ts) return '';
  try { return new Date(ts * 1000).toLocaleString(lang === 'tr' ? 'tr-TR' : 'en-US', { dateStyle: 'short', timeStyle: 'short' }); }
  catch { return ''; }
};

function makeModal(title, closeLabel) {
  const dlg = document.createElement('dialog');
  dlg.style.cssText = 'max-width:740px;width:92vw;border-radius:14px;border:1px solid rgba(128,128,128,.3);padding:18px;background:var(--bg,var(--surface,#141b29));color:var(--fg,var(--ink,#e8edf6));box-shadow:0 20px 60px rgba(0,0,0,.45);';
  const head = mk('div', 'nehir-mcp-row');
  head.style.marginBottom = '10px';
  const h = mk('strong', null, title);
  h.style.fontSize = '16px';
  const x = mk('button', 'nehir-mcp-btn', closeLabel);
  x.type = 'button';
  x.onclick = () => dlg.close();
  head.append(h, x);
  const body = mk('div');
  dlg.append(head, body);
  dlg.addEventListener('close', () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();
  return { dlg, body };
}

export async function openAgentDownloads(api, lang = 'tr') {
  const L = txt(lang);
  const { body } = makeModal(L.agentTitle, L.close);
  const intro = mk('p', 'nehir-mcp-meta', L.agentIntro);
  const bar = mk('div', 'nehir-mcp-filters');
  const btnRef = mk('button', 'nehir-mcp-btn', L.refresh);
  const btnClr = mk('button', 'nehir-mcp-btn', L.clear);
  bar.append(btnRef, btnClr);
  const list = mk('div', 'nehir-mcp-list');
  body.append(intro, bar, list);

  const load = async () => {
    list.textContent = '';
    const items = (await api.listAgentDownloads(100, 0)) || [];
    if (!items.length) {
      list.append(mk('p', 'nehir-mcp-meta', L.empty));
      return;
    }
    for (const r of items) {
      const card = mk('div', 'nehir-mcp-card');
      const top = mk('div', 'nehir-mcp-row');
      top.append(
        mk('span', 'nehir-mcp-badge', r.agent_name || 'agent'),
        mk('strong', null, r.file_name || r.source_url),
        mk('span', `nehir-mcp-badge ${r.state === 'failed' ? 'bad' : 'ok'}`, r.cached ? L.cached : r.state),
      );
      const dims = r.width && r.height ? `${r.width}×${r.height}` : '';
      const dur = r.duration_sec ? `${r.duration_sec.toFixed(1)}s` : '';
      const meta1 = mk('div', 'nehir-mcp-meta', [r.tool, r.media_type, dims, dur, fmtSize(r.size_bytes), fmtTime(r.created_at, lang)].filter(Boolean).join(' · '));
      const meta2 = mk('div', 'nehir-mcp-meta', r.source_url);
      const meta3 = r.output_dir ? mk('div', 'nehir-mcp-meta', r.output_dir) : null;
      card.append(top, meta1, meta2);
      if (meta3) card.append(meta3);
      if (r.error) card.append(mk('div', 'nehir-mcp-meta', r.error));
      if (r.output_path) {
        const acts = mk('div', 'nehir-mcp-filters');
        const bf = mk('button', 'nehir-mcp-btn', L.openFile);
        bf.onclick = () => api.openAgentFile(r.output_path).catch(() => {});
        const bd = mk('button', 'nehir-mcp-btn', L.openFolder);
        bd.onclick = () => api.openAgentFolder(r.output_path).catch(() => {});
        acts.append(bf, bd);
        card.append(acts);
      }
      list.append(card);
    }
  };
  btnRef.onclick = load;
  btnClr.onclick = async () => { await api.clearAgentDownloads(); await load(); };
  await load();
}

export async function renderMcpSettings(container, api, lang = 'tr', onToast = () => {}) {
  const L = txt(lang);
  container.textContent = '';
  const intro = mk('p', 'nehir-mcp-meta', L.mcpIntro);
  container.append(intro);

  const report = await api.mcpStatus();
  const settings = await api.getSettings();

  // Agents
  const agentsBox = mk('div', 'nehir-mcp-list');
  agentsBox.style.maxHeight = 'none';
  for (const a of report.agents || []) {
    const card = mk('div', 'nehir-mcp-card');
    const row = mk('div', 'nehir-mcp-row');
    row.append(
      mk('strong', null, a.display_name),
      mk('span', `nehir-mcp-badge ${a.configured ? 'ok' : 'muted'}`, a.configured ? L.connected : L.notConnected),
    );
    if (!a.cli_installed) row.append(mk('span', 'nehir-mcp-badge muted', L.cliMissing));
    const btn = mk('button', `nehir-mcp-btn ${a.configured ? '' : 'primary'}`, a.configured ? L.disconnect : L.connect);
    btn.type = 'button';
    btn.onclick = async () => {
      btn.disabled = true;
      try {
        if (a.configured) await api.mcpUninstall(a.agent);
        else await api.mcpInstall(a.agent);
        await renderMcpSettings(container, api, lang, onToast);
      } catch (e) {
        onToast(String(e), 'bad');
        btn.disabled = false;
      }
    };
    row.append(btn);
    card.append(row, mk('div', 'nehir-mcp-meta', a.config_path));
    agentsBox.append(card);
  }
  container.append(agentsBox);

  // Allowed directories
  const dirHead = mk('div', 'nehir-mcp-row');
  dirHead.style.marginTop = '12px';
  dirHead.append(mk('strong', null, L.allowedDirs));
  const addBtn = mk('button', 'nehir-mcp-btn', L.addDir);
  addBtn.type = 'button';
  addBtn.onclick = async () => {
    const p = await api.pickFolder();
    if (!p) return;
    const cur = await api.getSettings();
    const list = [...(cur.mcp_allowed_dirs || [])];
    if (!list.includes(p)) list.push(p);
    await api.setSettings({ ...cur, mcp_allowed_dirs: list });
    await renderMcpSettings(container, api, lang, onToast);
  };
  dirHead.append(addBtn);
  container.append(dirHead, mk('div', 'nehir-mcp-meta', `${L.defaultDirNote} (${settings.download_dir})`));

  const dirsWrap = mk('div', 'nehir-mcp-dirs');
  for (const d of settings.mcp_allowed_dirs || []) {
    const item = mk('div', 'nehir-mcp-dir');
    item.append(mk('code', null, d));
    const rm = mk('button', 'nehir-mcp-btn', L.remove);
    rm.type = 'button';
    rm.onclick = async () => {
      const cur = await api.getSettings();
      await api.setSettings({ ...cur, mcp_allowed_dirs: (cur.mcp_allowed_dirs || []).filter((x) => x !== d) });
      await renderMcpSettings(container, api, lang, onToast);
    };
    item.append(rm);
    dirsWrap.append(item);
  }
  container.append(dirsWrap);

  // Tool health badges
  const tHead = mk('div', 'nehir-mcp-row');
  tHead.style.marginTop = '10px';
  tHead.append(mk('strong', null, L.tools));
  const tBar = mk('div', 'nehir-mcp-filters');
  for (const tl of report.tools || []) {
    tBar.append(mk('span', `nehir-mcp-badge ${tl.ok ? 'ok' : 'bad'}`, `${tl.name}: ${tl.ok ? '✓' : '✗'}`));
  }
  container.append(tHead, tBar);

  // Generic config snippet
  const sHead = mk('div', 'nehir-mcp-row');
  sHead.style.marginTop = '10px';
  sHead.append(mk('strong', null, L.snippet));
  const jsonBtn = mk('button', 'nehir-mcp-btn', L.copyJson);
  const tomlBtn = mk('button', 'nehir-mcp-btn', L.copyToml);
  jsonBtn.type = tomlBtn.type = 'button';
  jsonBtn.onclick = async () => { await api.copyText(await api.mcpPrintConfig('json')); onToast(L.copied, 'ok'); };
  tomlBtn.onclick = async () => { await api.copyText(await api.mcpPrintConfig('toml')); onToast(L.copied, 'ok'); };
  sHead.append(jsonBtn, tomlBtn);
  const pre = mk('pre', 'nehir-mcp-pre', await api.mcpPrintConfig('json'));
  container.append(sHead, pre);
}

export async function openMcpDialog(api, lang = 'tr', onToast = () => {}) {
  const L = txt(lang);
  const { body } = makeModal(L.mcpTitle, L.close);
  await renderMcpSettings(body, api, lang, onToast);
}

export async function openImageCollector(api, lang = 'tr', onToast = () => {}) {
  const L = txt(lang);
  const { dlg, body } = makeModal(L.imgTitle, L.close);
  body.append(mk('p', 'nehir-mcp-meta', L.imgIntro));

  const row = mk('div', 'nehir-mcp-filters');
  const urlIn = mk('input');
  urlIn.type = 'url';
  urlIn.placeholder = L.urlPh;
  urlIn.style.cssText = 'flex:1;min-width:220px;padding:6px 9px;border-radius:7px;border:1px solid rgba(128,128,128,.35);background:transparent;color:inherit;';
  const goBtn = mk('button', 'nehir-mcp-btn primary', L.scan);
  goBtn.type = 'button';
  row.append(urlIn, goBtn);

  const fRow = mk('div', 'nehir-mcp-filters');
  const minW = mk('select');
  [[0, L.allSizes], [400, '≥ 400px'], [800, '≥ 800px'], [1280, '≥ 1280px'], [1920, '≥ 1920px']].forEach(([v, l]) => minW.append(new Option(l, String(v))));
  const fmtSel = mk('select');
  [['', L.allFormats], ['png', 'PNG'], ['jpeg', 'JPEG'], ['webp', 'WebP'], ['avif', 'AVIF'], ['svg', 'SVG'], ['gif', 'GIF']].forEach(([v, l]) => fmtSel.append(new Option(l, v)));
  const allLbl = mk('label');
  const allChk = mk('input'); allChk.type = 'checkbox';
  allLbl.style.cssText = 'display:flex;align-items:center;gap:5px;font-size:12px;';
  allLbl.append(allChk, mk('span', null, L.selectAll));
  const dlBtn = mk('button', 'nehir-mcp-btn primary', L.downloadSelected);
  dlBtn.disabled = true;
  fRow.append(minW, fmtSel, allLbl, dlBtn);

  const info = mk('p', 'nehir-mcp-meta');
  const grid = mk('div', 'nehir-img-grid');
  body.append(row, fRow, info, grid);

  let cards = [];
  const sync = () => {
    const mw = Number(minW.value) || 0;
    const fmt = fmtSel.value;
    let visible = 0, checked = 0;
    for (const c of cards) {
      const show = (mw === 0 || (c.im.width || 0) >= mw) && (!fmt || c.im.format === fmt);
      c.el.hidden = !show;
      if (show) { visible++; if (c.chk.checked) checked++; }
    }
    dlBtn.disabled = checked === 0;
    if (cards.length) info.textContent = `${L.found}: ${visible}`;
  };
  minW.onchange = fmtSel.onchange = () => { allChk.checked = false; sync(); };
  allChk.onchange = () => { for (const c of cards) if (!c.el.hidden) c.chk.checked = allChk.checked; sync(); };

  goBtn.onclick = async () => {
    const u = urlIn.value.trim();
    if (!/^https?:\/\//i.test(u)) { urlIn.focus(); return; }
    goBtn.disabled = true;
    info.textContent = L.scanning;
    grid.textContent = '';
    cards = [];
    try {
      const found = await api.scanPageImages(u, Number(minW.value) || null, null, fmtSel.value ? [fmtSel.value] : []);
      if (!found?.length) { info.textContent = L.noImages; return; }
      for (const im of found) {
        const card = mk('label', 'nehir-img-card');
        const chk = mk('input'); chk.type = 'checkbox'; chk.onchange = sync;
        const pic = mk('img'); pic.src = im.url; pic.loading = 'lazy'; pic.alt = im.alt || '';
        const dims = im.width && im.height ? `${im.width}×${im.height}` : '';
        const lbl = [dims, (im.format || '').toUpperCase()].filter(Boolean).join(' · ') || 'IMG';
        card.title = im.url;
        card.append(chk, pic, mk('span', null, lbl));
        grid.append(card);
        cards.push({ el: card, chk, im });
      }
      sync();
    } catch (e) {
      info.textContent = String(e);
    } finally {
      goBtn.disabled = false;
    }
  };
  dlBtn.onclick = async () => {
    const urls = cards.filter((c) => !c.el.hidden && c.chk.checked).map((c) => c.im.url);
    if (!urls.length) return;
    await api.add(urls, false, null, null);
    onToast(`${urls.length} ✓`, 'ok');
    dlg.close();
  };
  urlIn.focus();
}
