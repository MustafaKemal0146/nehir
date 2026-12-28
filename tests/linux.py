import hashlib
import io
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest

verify = runpy.run_path('packaging/nehir-update')['verified']
public = runpy.run_path('crates/nehir-app/src/scan.py')['public']


class LinuxTests(unittest.TestCase):
    def test_scan_blocked(self):
        for url in ('http://127.0.0.1/', 'http://2130706433', 'http://192.168.1.1', 'http://[::1]', 'file:///tmp', 'http://169.254.169.254'):
            with self.assertRaises((ValueError, OSError)):
                public(url)

    def test_crawl_filters_depth_and_robots(self):
        from unittest.mock import patch
        from email.message import Message
        from urllib.parse import urlsplit
        scan = runpy.run_path('crates/nehir-app/src/scan.py')['scan']
        pages = {
            '/robots.txt': 'User-agent: *\nDisallow: /blocked',
            '/': '<a href="/one.zip">A</a><a href="/next">Next</a><a href="/blocked">No</a><a href="https://other.org/two.zip">Cross</a>',
            '/next': '<a href="/three.zip">B</a>'
        }
        class Response:
            status = 200
            headers = Message()
            headers['Content-Type'] = 'text/html'
            def __init__(self, path):
                self.path = path
            def read(self, size):
                return pages[self.path].encode()[:size]
        class Fake:
            def __init__(self, *args, **kwargs):
                pass
            def request(self, method, path, **kwargs):
                self.path = path
            def getresponse(self):
                return Response(self.path)
            def close(self):
                pass
        with patch.dict(scan.__globals__, {'HTTPConnection': Fake, 'public': lambda url: (urlsplit(url), None)}), patch('time.sleep'):
            self.assertEqual(scan('http://example.org/', 0, ('.zip',), True), ['http://example.org/one.zip'])
            self.assertEqual(scan('http://example.org/', 1, ('.zip',), True), ['http://example.org/one.zip', 'http://example.org/three.zip'])

    def test_signed_package(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            def openssl(*args):
                subprocess.run(['openssl', *args], cwd=root, check=True)
            openssl('genpkey', '-algorithm', 'ED25519', '-out', 'key')
            openssl('pkey', '-in', 'key', '-pubout', '-out', 'pub')
            data = b'demo package'
            sums = (hashlib.sha256(data).hexdigest()+'  nehir_1.3.0_amd64.deb\n').encode()
            (root / 'hash').write_bytes(sums)
            openssl('pkeyutl', '-sign', '-inkey', 'key', '-rawin', '-in', 'hash', '-out', 'signature')
            signed = (root / 'signature').read_bytes()+len(sums).to_bytes(4, 'big')+sums+data
            def check(payload):
                with tempfile.TemporaryDirectory() as work:
                    return verify(io.BytesIO(payload), Path(work), '1.3.0', 'amd64', root / 'pub').read_bytes()
            self.assertEqual(check(signed), data)
            for bad in [signed[:-1], signed+b'x', bytes(64)+signed[64:], signed[:50]]:
                with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                    check(bad)


if __name__ == '__main__':
    unittest.main()
