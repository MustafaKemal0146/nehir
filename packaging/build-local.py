from pathlib import Path
import hashlib
import json
import shutil
import tempfile
import zipapp

root = Path(__file__).resolve().parents[1]
version = json.loads((root / 'crates/nehir-app/tauri.conf.json').read_text())['version']
output = root / 'dist' / f'Nehir-{version}-Kur.pyz'
output.parent.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory() as name:
    stage = Path(name)
    app = stage / 'app'
    app.mkdir()
    for binary in ['nehir', 'nehir-native-host', 'nehir-mcp']:
        shutil.copyfile(root / 'target/release' / binary, app / binary)
    shutil.copyfile(root / 'assets/nehir-256.png', app / 'nehir.png')
    shutil.copyfile(root / 'packaging/org.nehir.app.desktop', app / 'org.nehir.app.desktop')
    for browser in ['chrome', 'firefox']:
        shutil.copytree(root / 'extension/dist' / browser, app / 'extension/dist' / browser)
    shutil.copyfile(root / 'packaging/local-install.py', stage / '__main__.py')
    (stage / 'version').write_text(version)
    hashes = {str(p.relative_to(stage)): hashlib.sha256(p.read_bytes()).hexdigest()
              for p in app.rglob('*') if p.is_file()}
    (stage / 'files.json').write_text(json.dumps(hashes))
    zipapp.create_archive(stage, output, interpreter='/usr/bin/python3', compressed=True)
print(output)
