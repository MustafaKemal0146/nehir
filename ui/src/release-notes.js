import { marked } from 'marked';
import DOMPurify from 'dompurify';
import { invoke } from '@tauri-apps/api/core';
import './release-notes.css';

// Release bodies are external input. Never render embedded HTML or load remote images.
export function releaseNotes(text, themeClass = 'notes') {
  const box = document.createElement('div');
  box.className = themeClass + ' release-markdown';
  const source = String(text || '');
  if (source.length > 100000) { box.textContent = source; return box; }
  try {
    const html = marked.parse(source, { async: false, gfm: true, renderer: Object.assign(new marked.Renderer(), {
      html() { return ''; },
    }) });
    const content = DOMPurify.sanitize(html, {
      RETURN_DOM_FRAGMENT: true,
      ALLOWED_TAGS: 'p br hr h1 h2 h3 h4 h5 h6 strong em del a blockquote pre code ul ol li table thead tbody tr th td img'.split(' '),
      ALLOWED_ATTR: ['href', 'src', 'alt', 'title', 'start'],
      ALLOW_DATA_ATTR: false, ALLOW_ARIA_ATTR: false,
    });
    for (const img of content.querySelectorAll('img')) {
      const match = /^https:\/\/raw\.githubusercontent\.com\/MustafaKemal0146\/nehir\/(?:main|v\d+\.\d+\.\d+)\/docs\/screenshots\/(tema-(?:modern|renkli|sade|98)(?:-en)?\.png)$/.exec(img.getAttribute('src'));
      if (match) img.src = '/screenshots/' + match[1];
      else img.replaceWith(img.alt || '');
    }
    for (const a of content.querySelectorAll('a')) {
      const href = a.getAttribute('href') || '';
      let url;
      try { url = new URL(href); } catch {}
      if (url?.protocol !== 'https:' || url.username || url.password) { a.replaceWith(...a.childNodes); continue; }
      a.title = url.href;
      a.target = '_blank';
      a.rel = 'noopener noreferrer';
      if (window.__TAURI_INTERNALS__) {
        a.addEventListener('click', e => {
          e.preventDefault();
          invoke('open_release_url', { url: url.href }).catch(() => a.replaceWith(url.href));
        });
        a.addEventListener('auxclick', e => e.preventDefault());
      }
    }
    box.append(content);
  } catch { box.textContent = source; }
  return box;
}
