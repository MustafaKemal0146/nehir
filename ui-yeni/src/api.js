// Tauri komutlarına ince katman. Tarayıcıda (Tauri dışında) açılırsa örnek verilerle çalışır:
// arayüzü uygulamayı derlemeden geliştirmek ve denemek için.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

const real = {
  list: () => invoke('list_downloads'),
  add: (urls, video, quality, checksum) => invoke('add_downloads', { urls, video, quality: quality || null, checksum: checksum || null }),
  pause: (id) => invoke('pause', { id }),
  resume: (id) => invoke('resume', { id }),
  cancel: (id) => invoke('cancel', { id }),
  remove: (id, deleteFile) => invoke('remove', { id, deleteFile }),
  pauseAll: () => invoke('pause_all'),
  resumeAll: () => invoke('resume_all'),
  clearFinished: () => invoke('clear_finished'),
  getSettings: () => invoke('get_settings'),
  setSettings: (settings) => invoke('set_settings', { settings }),
  status: () => invoke('get_status'),
  openFile: (id) => invoke('open_file', { id }),
  openFolder: (id) => invoke('open_folder', { id }),
  installYtdlp: () => invoke('install_ytdlp'),
  pickFolder: () => invoke('pick_folder'),
  registerHost: () => invoke('register_native_host'),
  copyText: (text) => invoke('copy_text', { text }),
  netInspect: () => invoke('net_inspect'),
  netApply: (tcp, wifi) => invoke('net_apply', { tcp, wifi }),
  netRevert: (tcp, wifi) => invoke('net_revert', { tcp, wifi }),
  readClipboard: () => invoke('read_clipboard'),
  verify: (id, expected) => invoke('verify_checksum', { id, expected: expected || null }),
  getAfterAll: () => invoke('get_after_all'),
  setAfterAll: (action) => invoke('set_after_all', { action }),
  answerAfterAll: (now) => invoke('answer_after_all', { now }),
  renew: (id,url) => invoke('renew',{id,url}),
  limit: (id,kbps) => invoke('set_limit',{id,kbps}),
  scan: (url,depth,types,local) => invoke('scan_site',{url,depth,types,local}),
  stopScan: () => invoke('stop_scan'),
  checkUpdate: manual => invoke('check_update',{manual}),
  installUpdate: tag => invoke('install_update',{tag}),
  openExtensionFolder: () => invoke('open_extension_folder'),
  listAgentDownloads: (limit, offset) => invoke('list_agent_downloads', { limit: limit ?? 100, offset: offset ?? 0 }),
  clearAgentDownloads: () => invoke('clear_agent_downloads'),
  openAgentFile: (path) => invoke('open_agent_file', { path }),
  openAgentFolder: (path) => invoke('open_agent_folder', { path }),
  mcpStatus: () => invoke('mcp_status'),
  mcpInstall: (target) => invoke('mcp_install', { target }),
  mcpUninstall: (target) => invoke('mcp_uninstall', { target }),
  mcpPrintConfig: (format) => invoke('mcp_print_config', { format }),
  scanPageImages: (url, minWidth, minHeight, formats) => invoke('scan_page_images', { url, minWidth: minWidth ?? null, minHeight: minHeight ?? null, formats: formats || [] }),
  on: (event, cb) => listen(event, (e) => cb(e.payload)),
  win: {
    minimize: () => getCurrentWindow().minimize(),
    toggleMaximize: () => getCurrentWindow().toggleMaximize(),
    close: () => getCurrentWindow().close(),
  },
};

// ---------- Örnek veri (yalnızca tarayıcıda) ----------
function makeMock() {
  const now = Math.floor(Date.now() / 1000);
  const uid = () => crypto.randomUUID();
  const wave = (i) => Math.sin(i * 2.1) * 0.6;
  const seg = (total, n, frac) => Array.from({ length: n }, (_, i) => {
    const size = Math.floor(total / n);
    const start = i * size, end = i === n - 1 ? total - 1 : start + size - 1;
    const f = frac >= 1 ? 1 : n === 1 ? frac : Math.max(0, Math.min(1, frac + (wave(i) - Array.from({ length: n }, (_, k) => wave(k)).reduce((a, b) => a + b) / n) * Math.min(frac, 1 - frac)));
    return { start, end, received: Math.floor((end - start + 1) * f) };
  });
  const GB = 1024 ** 3, MB = 1024 ** 2;
  const items = [
    { file_name: 'ubuntu-24.04.2-desktop-amd64.iso', category: 'archive', state: 'downloading', total: 6.1 * GB, frac: 0.42, speed: 38 * MB, n: 8 },
    { file_name: 'Büyük Nehir Belgeseli [aB3dE].mp4', category: 'video', state: 'downloading', total: 820 * MB, frac: 0.68, speed: 12 * MB, n: 4, kind: 'video', stage: 'video' },
    { file_name: 'konferans-sunumu.pdf', category: 'document', state: 'completed', total: 18 * MB, frac: 1, speed: 0, n: 8, ck: true },
    { file_name: 'lofi-mix-2025.mp3', category: 'music', state: 'completed', total: 96 * MB, frac: 1, speed: 0, n: 8 },
    { file_name: 'obs-studio_31.0_amd64.deb', category: 'program', state: 'paused', total: 120 * MB, frac: 0.31, speed: 0, n: 8 },
    { file_name: 'veri-seti.tar.zst', category: 'archive', state: 'queued', total: -1, frac: 0, speed: 0, n: 8 },
    { file_name: 'yedek-2024.zip', category: 'archive', state: 'failed', total: 2.4 * GB, frac: 0.12, speed: 0, n: 8, error: 'Sunucu HTTP 403 döndürdü' },
    { file_name: 'yarim-kalan-arsiv.zip', category: 'archive', state: 'waiting', total: 800 * MB, frac: 0.37, speed: 0, n: 8, error: 'Ağ hatası: error sending request' },
    { file_name: 'kapak.png', category: 'image', state: 'completed', total: 3 * MB, frac: 1, speed: 0, n: 1, ck: false },
  ].filter(() => !new URLSearchParams(location.search).has('bos')).concat(new URLSearchParams(location.search).has('long') ? [
    { file_name: 'https://www.netflix.com/watch/80014330?trackId=264293154&tctx=1%2C0%2C73dfcf43-28de-4d3b-8562-149233c040e0_113718699%2CeyJwYWdlSWQiOiJQU19IYjcwOGRkNi0wMTI4LTRkM2ItODU2Mi0xNDkyMzNjMDQwZTBfTDFfTjExIn0', category: 'video', state: 'failed', total: -1, frac: 0, speed: 0, n: 1, kind: 'video', error: 'ERROR: Unsupported URL: https://www.netflix.com/watch/80014330?trackId=264293154&tctx=1%2C0%2C73dfcf43-28de-4d3b-8562-149233c040e0_113718699%2CeyJwYWdlSWQiOiJQU19IYjcwOGRkNi0wMTI4LTRkM2ItODU2Mi0xNDkyMzNjMDQwZTBfTDFfTjExIn0' }
  ].map((x) => ({ ...x })) : []).map((m, i) => {
    const total = Math.floor(m.total);
    return {
      id: uid(), url: m.file_name.startsWith('http') ? m.file_name : `https://example.com/files/${encodeURIComponent(m.file_name)}`, file_name: m.file_name,
      dir: `/home/kullanici/İndirilenler/${m.category}`, kind: m.kind || 'file', category: m.category, state: m.state,
      total_bytes: total, received_bytes: total > 0 ? Math.floor(total * m.frac) : 0, speed: m.speed,
      segments: ['downloading', 'paused', 'failed', 'waiting'].includes(m.state) ? seg(total, m.n, m.frac) : [], segment_count: m.n, supports_ranges: true,
      error: m.error || null, stage: m.stage || null, created_at: now - i * 5400, finished_at: m.state === 'completed' ? now - i * 60 : null,
      protocol: m.kind === 'video' ? null : i === 0 ? 'HTTP/2' : 'HTTP/1.1',
      checksum_expected: m.ck != null ? 'sha256:' + (m.ck ? '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08' : '0'.repeat(64)) : null,
      checksum_actual: m.ck != null ? 'sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08' : null,
      checksum_ok: m.ck ?? null,
    };
  });
  const params = new URLSearchParams(location.search);
  let afterAll = 'none';
  const listeners = new Map();
  const emit = (ev, payload) => (listeners.get(ev) || []).forEach((cb) => cb(payload));
  let settings = {
    download_dir: '/home/kullanici/İndirilenler', categorize: true, max_connections: 8, max_concurrent: 3, speed_limit_kbps: 0,
    port: 48213, capture_extensions: 'zip rar 7z iso deb pdf mp4 mkv mp3'.split(' '), language: 'auto', monitor_clipboard: true,
    automatic_connections: true, speed_enabled: false, timer: null, auto_update: true,
    notifications: true, ytdlp_path: '', video_quality: 'best', close_to_tray: true, autostart: false,
    http_version: 'auto', onboarded: !params.has('onboard'),
  };
  setInterval(() => {
    for (const d of items) {
      if (d.state !== 'downloading') continue;
      if (d.total_bytes <= 0) continue;
      d.base ??= d.speed;
      d.speed = d.base * (0.8 + Math.random() * 0.4);
      d.received_bytes = Math.min(d.total_bytes, d.received_bytes + d.speed * 0.5);
      if (d.received_bytes >= d.total_bytes) Object.assign(d, { state: 'completed', speed: 0, stage: null, finished_at: Math.floor(Date.now() / 1000) });
      d.segments = seg(d.total_bytes, d.segment_count, d.received_bytes / d.total_bytes);
      emit('download-updated', { ...d });
      if (d.state === 'completed') emit('download-completed', { ...d });
    }
  }, 500);
  return {
    list: async () => items.map((d) => ({ ...d })),
    add: async (urls, video, quality) => { for (const u of urls) { const d = { id: uid(), url: u, file_name: u.split('/').pop() || 'indirme', dir: settings.download_dir, kind: video ? 'video' : 'file', category: video ? 'video' : 'other', state: 'queued', total_bytes: -1, received_bytes: 0, speed: 0, segments: [], segment_count: 8, supports_ranges: false, error: null, stage: null, created_at: Math.floor(Date.now() / 1000), finished_at: null }; items.unshift(d); emit('download-updated', { ...d }); } },
    pause: async (id) => { const d = items.find((x) => x.id === id); if (d) { d.state = 'paused'; d.speed = 0; emit('download-updated', { ...d }); } },
    resume: async (id) => { const d = items.find((x) => x.id === id); if (d) { d.error = null; if (d.total_bytes < 0) { d.total_bytes = 640 * MB; d.supports_ranges = true; } d.state = 'downloading'; d.speed = d.base = 10 * MB; emit('download-updated', { ...d }); } },
    cancel: async (id) => { const d = items.find((x) => x.id === id); if (d) { d.state = 'cancelled'; d.speed = 0; emit('download-updated', { ...d }); } },
    remove: async (id) => { const i = items.findIndex((x) => x.id === id); if (i >= 0) { items.splice(i, 1); emit('download-removed', id); } },
    pauseAll: async () => items.forEach((d) => d.state === 'downloading' && real_noop(d, 'paused', emit)),
    resumeAll: async () => items.forEach((d) => d.state === 'paused' && real_noop(d, 'downloading', emit)),
    clearFinished: async () => { for (const d of [...items]) if (['completed', 'cancelled', 'failed'].includes(d.state)) { items.splice(items.indexOf(d), 1); emit('download-removed', d.id); } },
    getSettings: async () => ({ ...settings }),
    setSettings: async (s) => { settings = { ...s }; emit('settings-changed', settings); return settings; },
    status: async () => ({ version: '2.0.1', language: new URLSearchParams(location.search).get('lang') || (settings.language === 'auto' ? ((navigator.language || 'en').toLowerCase().startsWith('tr') ? 'tr' : 'en') : settings.language), ytdlp: false, port: 48213, listening: true, extension_path: '/opt/nehir/extension/chrome', extensions_seen: { chrome: Math.floor(Date.now() / 1000) - 20 } }),
    openFile: async () => {}, openFolder: async () => {},
    installYtdlp: async () => { await new Promise((r) => setTimeout(r, 900)); },
    pickFolder: async () => '/home/kullanici/Videolar',
    registerHost: async () => ['Google Chrome', 'Brave'],
    copyText: async (text) => navigator.clipboard?.writeText(text),
    netInspect: async () => ({
      helper_installed: true, bbr_available: true, vpn_in_route: new URLSearchParams(location.search).has('vpn'), wifi_present: true,
      tcp_ok: false, tcp_applied: false, wifi_applied: false,
      items: [
        { id: 'congestion', key: 'net.ipv4.tcp_congestion_control', current: 'bbr', recommended: 'bbr', ok: true },
        { id: 'qdisc', key: 'net.core.default_qdisc', current: 'fq', recommended: 'fq', ok: true },
        { id: 'rmem_max', key: 'net.core.rmem_max', current: '4194304', recommended: '33554432', ok: false },
        { id: 'wmem_max', key: 'net.core.wmem_max', current: '4194304', recommended: '33554432', ok: false },
        { id: 'tcp_rmem', key: 'net.ipv4.tcp_rmem', current: '4096 131072 33554432', recommended: '4096 131072 33554432', ok: true },
        { id: 'tcp_wmem', key: 'net.ipv4.tcp_wmem', current: '4096 16384 4194304', recommended: '4096 65536 33554432', ok: false },
        { id: 'slow_start_idle', key: 'net.ipv4.tcp_slow_start_after_idle', current: '1', recommended: '0', ok: false },
        { id: 'mtu_probing', key: 'net.ipv4.tcp_mtu_probing', current: '0', recommended: '1', ok: false },
      ],
      ifaces: [
        { name: 'wlo1', kind: 'wifi', driver: 'iwlwifi', up: true, speed_mbps: null, mtu: 1500, default_route: true },
        { name: 'enp3s0', kind: 'ethernet', driver: 'r8169', up: false, speed_mbps: null, mtu: 1500, default_route: false },
      ],
    }),
    netApply: async () => { await new Promise((r) => setTimeout(r, 600)); },
    netRevert: async () => { await new Promise((r) => setTimeout(r, 600)); },
    readClipboard: async () => '',
    verify: async (id, expected) => {
      if (expected && !/^(?:(md5|sha-?1|sha-?256|sha-?512)\s*:\s*)?([a-f0-9]{32}|[a-f0-9]{40}|[a-f0-9]{64}|[a-f0-9]{128})$/i.test(expected.trim())) throw 'invalid_checksum';
      const d = items.find((x) => x.id === id); if (!d) return;
      d.stage = 'verifying'; emit('download-updated', { ...d });
      setTimeout(() => { d.stage = null; d.checksum_actual = 'sha256:' + 'ab12'.repeat(16); d.checksum_ok = expected ? false : null; emit('download-updated', { ...d }); }, 900);
    },
    getAfterAll: async () => afterAll,
    setAfterAll: async (a) => { afterAll = a; emit('after-all-changed', a); if (params.has('countdown') && a !== 'none') setTimeout(() => emit('after-all-countdown', { action: a, seconds: 60 }), 300); return a; },
    answerAfterAll: async (now) => { if (!now) { afterAll = 'none'; emit('after-all-changed', 'none'); } },
    renew: async (id) => { const d = items.find((x) => x.id === id); if (d) { d.error = null; d.state = 'downloading'; d.speed = d.base = 9 * MB; emit('download-updated', { ...d }); } },
    limit: async (id, kbps) => { const d = items.find((x) => x.id === id); if (d) { d.limit_kbps = kbps; emit('download-updated', { ...d }); } },
    checkUpdate: async (manual) => manual ? { tag: 'v9.9.9 (örnek)', kind: 'deb', notes: 'Bu pencere örnek veriyle açıldı.\n\n• Güncelleme notları burada görünür.' } : null,
    installUpdate: async () => { await new Promise((r) => setTimeout(r, 1500)); },
    scan: async (url, depth, types) => { await new Promise((r) => setTimeout(r, 1200)); const base = /^https?:/.test(url) ? url.replace(/\/$/, '') : 'https://example.com'; const x = types.split(/[\s,]+/).filter(Boolean); return Array.from({ length: 9 }, (_, i) => `${base}/arsiv/bolum-${String(i + 1).padStart(2, '0')}.${x[i % x.length] || 'zip'}`); }, stopScan: async () => {},
    openExtensionFolder: async () => {},
    listAgentDownloads: async () => [{ id: 'mock-1', agent_name: 'claude-code', tool: 'download_image', source_url: 'https://example.com/hero.png', file_name: 'hero.png', output_dir: '/home/kullanici/Proje', output_path: '/home/kullanici/Proje/hero.png', media_type: 'image', format: 'png', size_bytes: 420000, width: 1920, height: 1080, cached: false, state: 'completed', created_at: now - 120 }],
    clearAgentDownloads: async () => {},
    openAgentFile: async () => {},
    openAgentFolder: async () => {},
    mcpStatus: async () => ({ nehir_mcp_path: '/usr/bin/nehir-mcp', tools: [{ name: 'yt-dlp', ok: true }, { name: 'ffmpeg', ok: true }, { name: 'ffprobe', ok: true }, { name: 'chromium', ok: true }], agents: [{ agent: 'claude', display_name: 'Claude Code', cli_installed: true, configured: false, config_path: '~/.claude.json' }, { agent: 'codex', display_name: 'OpenAI Codex CLI', cli_installed: true, configured: false, config_path: '~/.codex/config.toml' }, { agent: 'agy', display_name: 'Google Antigravity (agy)', cli_installed: true, configured: false, config_path: '~/.gemini/config/mcp_config.json' }, { agent: 'gemini', display_name: 'Gemini CLI', cli_installed: false, configured: false, config_path: '~/.gemini/settings.json' }], allowed_dirs: ['/home/kullanici/İndirilenler'] }),
    mcpInstall: async () => ({ ok: true }),
    mcpUninstall: async () => ({ ok: true }),
    mcpPrintConfig: async (fmt) => fmt === 'toml' ? '[mcp_servers.nehir]\ncommand = "/usr/bin/nehir-mcp"\nargs = []\n' : '{\n  "mcpServers": {\n    "nehir": { "command": "/usr/bin/nehir-mcp", "args": [] }\n  }\n}',
    scanPageImages: async () => [],
    on: async (event, cb) => { listeners.set(event, [...(listeners.get(event) || []), cb]); return () => {}; },
    win: { minimize: async () => {}, toggleMaximize: async () => {}, close: async () => {} },
  };
}
function real_noop(d, state, emit) { d.state = state; if (state === 'paused') d.speed = 0; else d.speed = 10 * 1024 ** 2; emit('download-updated', { ...d }); }

export const api = isTauri ? real : makeMock();
