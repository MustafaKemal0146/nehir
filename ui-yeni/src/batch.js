export function expandUrls(raw) {
  const urls = new Set();
  for (const line of raw.split('\n').map(s => s.trim()).filter(Boolean)) {
    const pattern = /\[(\d{1,8})-(\d{1,8})\]/;
    const match = pattern.exec(line);
    const start = Number(match?.[1] || 0), end = Number(match?.[2] || 0);
    if (end < start || end - start >= 500) throw Error('batch');
    for (let i = start; i <= end; i++) {
      const url = match ? line.replace(pattern, String(i).padStart(match[1].length, '0')) : line;
      if (!/^https?:\/\/\S+$/i.test(url) || !new URL(url).hostname || url.length > 8192) throw Error('batch');
      urls.add(url);
      if (urls.size > 500) throw Error('batch');
    }
  }
  return [...urls];
}
