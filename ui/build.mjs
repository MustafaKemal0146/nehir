// Dört tasarımı tek pakete derler: dist/ (ilk), dist/klasik, dist/modern, dist/renkli.
// Bağımlılıklar yalnızca ui/node_modules'tan gelir; diğer klasörlerde npm install gerekmez.
import { build } from 'vite';
import { fileURLToPath } from 'node:url';
const at = (p) => fileURLToPath(new URL(p, import.meta.url));
await build({ root: at('.') });
for (const [id, dir] of [['klasik', 'ui-yeni'], ['modern', 'ui-modern'], ['renkli', 'ui-renkli']]) {
  await build({
    root: at(`../${dir}`), configFile: false, base: './', publicDir: at('./public'),
    define: { 'import.meta.env.VITE_DESIGN': JSON.stringify(id) },
    resolve: { alias: [{ find: /^(@fontsource-variable|@tauri-apps)\//, replacement: `${at('./node_modules')}/$1/` }] },
    // Gömülü (data:) yazı tipleri uygulamanın CSP'sine takılır, hepsi dosya olarak kalsın.
    build: { outDir: at(`./dist/${id}`), target: 'es2022', emptyOutDir: true, assetsInlineLimit: 0 },
  });
}
// Only the project's bundled theme previews are allowed inside release notes.
const { mkdir, copyFile, readdir } = await import('node:fs/promises');
await mkdir(at('./dist/screenshots'), { recursive: true });
for (const name of await readdir(at('../docs/screenshots'))) {
  if (/^tema-.*\.png$/.test(name)) await copyFile(at('../docs/screenshots/' + name), at('./dist/screenshots/' + name));
}
