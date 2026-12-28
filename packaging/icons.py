"""Render all shipped icons from assets/nehir.svg with librsvg."""
from pathlib import Path
import struct
import subprocess
import re

root = Path(__file__).resolve().parents[1]
svg = root / 'assets/nehir.svg'
icons = root / 'crates/nehir-app/icons'
sizes = [16, 32, 48, 96, 128, 256, 512]
images = {}
for size in sizes:
    image = subprocess.check_output(['rsvg-convert', '-w', str(size), '-h', str(size), svg])
    assert struct.unpack('>II', image[16:24]) == (size, size)
    images[size] = image
    (root / f'assets/nehir-{size}.png').write_bytes(image)
    if size in (16, 32, 48, 128):
        (root / f'extension/src/icons/icon{size}.png').write_bytes(image)
    if size in (32, 128):
        (icons / f'{size}x{size}.png').write_bytes(image)
(icons / 'icon.png').write_bytes(images[512])
for theme in ['ui', 'ui-modern', 'ui-yeni', 'ui-renkli']:
    (root / theme / 'src/logo.png').write_bytes(images[256])

frames = sizes[:-1]
header = struct.pack('<HHH', 0, 1, len(frames))
offset = len(header) + 16 * len(frames)
for size in frames:
    n = len(images[size])
    header += struct.pack('<BBBBHHII', size % 256, size % 256, 0, 0, 1, 32, n, offset)
    offset += n
(icons / 'icon.ico').write_bytes(header + b''.join(images[s] for s in frames))

# Content scripts cannot rely on the page allowing extension image URLs.
overlay = root / 'extension/src/content.js'
logo = svg.read_text().strip().replace('<svg ', '<svg width="26" height="26" ')
text, n = re.subn(r"  const ICON_DL = .*?;", f"  const ICON_DL = '{logo}';", overlay.read_text(), count=1)
assert n == 1
overlay.write_text(text)
