// Run after building the extension, from ui/. Use a disposable profile and local data.
import { chromium } from 'playwright-core';
import assert from 'node:assert/strict';
import { createServer } from 'vite';
import { resolve } from 'node:path';

const ext = resolve('../extension/dist/chrome');
function fixture(req, res, next) {
  if (req.url === '/player') {
    res.setHeader('Content-Type', 'text/html');
    res.end('<video width="540" height="300"></video>');
  } else if (req.url.startsWith('/playlist')) {
    res.setHeader('Content-Type', req.url.includes('m3u8') ? 'text/plain' : 'application/vnd.apple.mpegurl');
    res.end('#EXTM3U\n');
  } else next();
}
const server = await createServer({ configFile: false, server: { host: "127.0.0.1", port: 5191 }, plugins: [{ name: "fixture", configureServer(s) { s.middlewares.use(fixture); } }] });
await server.listen();
let browser;
try {
  browser = await chromium.launchPersistentContext('', {
    headless: true, channel: 'chromium', executablePath: process.env.CHROMIUM,
    args: ['--disable-extensions-except=' + ext, '--load-extension=' + ext],
  });
  const p = await browser.newPage();
  p.setDefaultTimeout(8000);
  const url = server.resolvedUrls.local[0];
  await p.goto(url);
  const result = await p.evaluate(async () => {
    const { releaseNotes } = await import('/src/release-notes.js');
    const notes = releaseNotes('# Heading\n\n**Bold**\n\n|a|b|\n|---|---|\n|1|2|\n\n[link](https://example.org) [bad](javascript:alert)\n\n<img src=x onerror=alert(1)>\n\n![x](https://example.org/test.png)');
    return ['h1', 'strong', 'table', 'a[href]', 'script,iframe,img,[onerror],[href^="javascript:"]'].map(q => notes.querySelectorAll(q).length);
  });
  assert.deepEqual(result, [1,1,1,1,0]);
  const button = p.locator('html > div[style*="2147483647"]');
  for (const playlist of ['/playlist', '/playlist.m3u8?test=1']) {
    await p.goto(url + 'player');
    assert.equal(await p.locator('video').count(), 1);
    await button.waitFor({state: 'attached'});
    assert(!await button.isVisible());
    await p.evaluate(path => fetch(path).then(r => r.text()), playlist);
    await button.waitFor();
    const r = await button.boundingBox();
    assert(r.x > 480 && r.y < 45);
    await p.mouse.click(r.x + 34, r.y - 4);
    await button.waitFor({state: 'hidden'});
  }
  console.log('Markdown and HLS overlay OK');
} finally {
  await browser?.close();
  await server.close();
}
