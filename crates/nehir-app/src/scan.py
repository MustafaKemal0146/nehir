"""Bounded, read-only HTTP crawler. DNS answers are pinned to each connection."""
from collections import deque
from html.parser import HTMLParser
from http.client import HTTPConnection, HTTPSConnection, HTTPException
from ipaddress import ip_address
import json
import socket
import sys
import time
from urllib.parse import urljoin, urlsplit, urldefrag
from urllib.robotparser import RobotFileParser


def public(url):
    u = urlsplit(url)
    if (len(url) > 4096 or u.scheme not in ('http', 'https') or not u.hostname
            or u.username is not None or u.port not in (None, 80, 443)
            or '\\' in url or '%' in u.hostname or not url.isascii()
            or any(ord(c) < 33 or ord(c) == 127 for c in url)):
        raise ValueError('url')
    port = u.port or (443 if u.scheme == 'https' else 80)
    records = socket.getaddrinfo(u.hostname, port, socket.AF_INET, socket.SOCK_STREAM)
    if not records:
        raise ValueError('dns')
    for record in records:
        addr = ip_address(record[4][0])
        if not addr.is_global or addr.is_multicast or addr.is_reserved:
            raise ValueError('private')
    return u, records[0][4]


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links = []

    def handle_starttag(self, tag, attrs):
        if tag == 'a' and len(self.links) < 500:
            href = dict(attrs).get('href')
            if href and len(href) <= 4096:
                self.links.append(href)


def scan(start, depth, extensions, local):
    origin = urlsplit(start).hostname
    pending = deque([(start, 0)])
    rules, seen, results = {}, set(), set()
    remaining, requests = 8 * 1024**2, 60
    last = 0

    def fetch(url, delay=0.5):
        nonlocal remaining, requests, last
        if requests <= 0 or remaining <= 0:
            raise ValueError('budget')
        requests -= 1
        time.sleep(max(0, last + delay - time.monotonic()))
        last = time.monotonic()
        u, address = public(url)
        connection = (HTTPSConnection if u.scheme == 'https' else HTTPConnection)(u.hostname, u.port, timeout=5)
        connection._create_connection = lambda *a, **kw: socket.create_connection(address, timeout=5)
        try:
            path = (u.path or '/') + ('?' + u.query if u.query else '')
            connection.request('GET', path, headers={'User-Agent': 'Nehir', 'Accept-Encoding': 'identity'})
            r = connection.getresponse()
            limit = min(remaining, 1024**2)
            data = r.read(limit + 1)
            remaining -= len(data)
            if len(data) > limit:
                raise ValueError('size')
            return r.status, r.headers.get_content_type(), data.decode('utf-8', 'replace')
        finally:
            connection.close()

    while pending and len(seen) < 30 and requests > 0 and remaining > 0:
        url, level = pending.popleft()
        if url in seen:
            continue
        seen.add(url)
        try:
            u = urlsplit(url)
            site = (u.scheme, u.netloc)
            if site not in rules:
                code, _, txt = fetch(urljoin(url, '/robots.txt'))
                parser = RobotFileParser()
                if code in (404, 410):
                    parser.allow_all = True
                elif code == 200:
                    parser.parse(txt.splitlines())
                rules[site] = parser
            rule = rules[site]
            if not rule.can_fetch('Nehir', url):
                continue
            rate = rule.request_rate('Nehir')
            delay = max(0.5, rule.crawl_delay('Nehir') or 0, rate.seconds / max(1, rate.requests) if rate else 0)
            if delay > 10:
                continue
            code, content, body = fetch(url, delay)
            # No automatic redirects, including redirects to private addresses.
            if code != 200 or content != 'text/html':
                continue
            page = Links()
            page.feed(body)
            for href in page.links:
                link = urldefrag(urljoin(url, href)).url
                v = urlsplit(link)
                if v.scheme not in ('http', 'https') or not v.hostname or local and v.hostname != origin:
                    continue
                if v.path.lower().endswith(extensions):
                    if len(results) < 500 and link not in results:
                        public(link)
                        results.add(link)
                elif level < min(3, depth) and len(pending) < 100 and link not in seen:
                    pending.append((link, level + 1))
        except (HTTPException, ValueError, OSError):
            continue
    return sorted(results)


if __name__ == '__main__':
    start, depth, types, local = sys.argv[1:]
    extensions = tuple('.' + t.strip().lower().lstrip('.') for t in types.split(',') if t.strip())
    if not extensions or len(types) > 512:
        sys.exit(1)
    public(start)
    print(json.dumps(scan(start, int(depth), extensions, local == 'true')))
