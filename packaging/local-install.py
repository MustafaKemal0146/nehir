"""Build a self-contained, per-user Nehir installer with python3 -m zipapp."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

HOME = Path.home()
TR = os.environ.get("LANG", "").startswith("tr")


def install(archive):
    version = archive.read("version").decode().strip()
    if not all(part.isdecimal() for part in version.split(".")):
        raise ValueError("version")
    base = HOME / ".local/opt" / ("nehir-" + version)
    link = HOME / ".local/bin/nehir"
    desktop = HOME / ".local/share/applications/org.nehir.app.desktop"
    settings = HOME / ".config/nehir/settings.json"
    history = HOME / ".local/share/nehir/downloads.json"
    for path in [base, link, desktop, settings, history]:
        if path.exists() or path.is_symlink():
            raise FileExistsError(f"Mevcut dosya korunuyor / Existing file kept: {path}")
    base.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=base.parent) as folder:
        stage = Path(folder)
        payload = stage / "app"
        for name, digest in json.loads(archive.read("files.json")).items():
            target = stage / name
            if not target.resolve().is_relative_to(payload):
                raise ValueError(name)
            data = archive.read(name)
            if hashlib.sha256(data).hexdigest() != digest:
                raise ValueError(name)
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        for name in ["nehir", "nehir-native-host", "nehir-mcp"]:
            binary = payload / name
            binary.chmod(0o755)
            libs = subprocess.check_output(["ldd", binary], env=dict(os.environ, LC_ALL="C"), text=True)
            if "not found" in libs:
                raise RuntimeError(libs)
        entry = (payload / "org.nehir.app.desktop").read_text()
        entry = entry.replace("Exec=nehir %U", f'Exec="{base}/nehir" %U').replace("Icon=nehir\n", f"Icon={base}/nehir.png\n")
        for f in (link, desktop, settings):
            f.parent.mkdir(parents=True, exist_ok=True)
        with (stage / "settings").open("x") as f:
            json.dump({"language": "tr", "onboarded": False}, f)
        (stage / "settings").chmod(0o600)
        made = []
        try:
            payload.rename(base)
            link.symlink_to(base / "nehir")
            made.append(link)
            with desktop.open("x") as f:
                made.append(desktop)
                f.write(entry)
            os.link(stage / "settings", settings)
            made.append(settings)
        except Exception:
            for f in made:
                f.unlink()
            if not payload.exists():
                base.rename(payload)
            raise
    if shutil.which("update-desktop-database"):
        subprocess.run(["update-desktop-database", str(desktop.parent)], check=False)
    print(f"Nehir {version} · {base}")
    if "--no-launch" not in sys.argv:
        subprocess.Popen([base / "nehir"], start_new_session=True, stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


if __name__ == "__main__":
    if os.geteuid() == 0:
        sys.exit("Bu kurulumu normal kullanıcı olarak çalıştırın. / Run as a regular user.")
    with zipfile.ZipFile(sys.argv[0]) as package:
        install(package)
