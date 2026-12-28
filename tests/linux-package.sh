#!/usr/bin/env bash
# Only in a disposable Docker container with the packages mounted at /pkgs.
set -euo pipefail
[[ -f /.dockerenv && -d /pkgs && $EUID == 0 ]]
case $1 in
 deb) apt-get install --no-install-recommends -y /pkgs/*.deb ;;
 arch) pacman -U --noconfirm /pkgs/*.pkg.tar.zst ;;
 suse) zypper --non-interactive --no-refresh install --allow-unsigned-rpm --no-recommends /pkgs/*.rpm ;;
 fedora) dnf -y --setopt=install_weak_deps=False install /pkgs/*.rpm ;;
 *) exit 2 ;;
esac
echo INSTALLED
find /etc /usr -iname '*nehir*' ! -type d >/tmp/files
ldd /usr/bin/nehir >/tmp/links
if grep 'not found' /tmp/links; then exit 1; fi
echo LINKED
export DISPLAY=:88 HOME=/tmp/testhome XDG_RUNTIME_DIR=/tmp/testrun
mkdir -p "$HOME/.config/nehir" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
printf '{"onboarded":true,"close_to_tray":false,"port":48399,"monitor_clipboard":false,"auto_update":false}' >"$HOME/.config/nehir/settings.json"
echo 'tester:x:12486:12486:Test:/tmp/testhome:/bin/sh' >>/etc/passwd
chown -R 12486:12486 "$HOME" "$XDG_RUNTIME_DIR"
Xvfb :88 -screen 0 1100x760x24 -nolisten tcp &
sleep 1
export GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1
# Nested user namespaces are blocked in standard Docker. Local test UI only.
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
python3 -c 'import os; os.setgroups([]); os.setgid(12486); os.setuid(12486); os.chdir(os.environ["HOME"]); os.execlp("dbus-run-session","dbus-run-session","--","/usr/bin/nehir")' &
app=$!
sleep 6
xdotool search --onlyvisible --name Nehir getwindowgeometry
python3 -c 'import json,urllib.request as u; assert json.load(u.urlopen(u.Request("http://127.0.0.1:48399/ping",headers={"X-Nehir-Extension":"chrome"}),timeout=3))["app"]=="Nehir"'
echo OPENED
xdotool mousemove 1034 60 click 1
sleep 1
kill "$app" 2>/dev/null || true
case $1 in
 deb) apt-get purge -y nehir ;;
 arch) pacman -R --noconfirm nehir-bin ;;
 suse) zypper --non-interactive --no-refresh remove nehir ;;
 fedora) dnf remove -y nehir ;;
esac
while read -r f; do if [[ -e $f || -L $f ]]; then echo "Leftover $f"; exit 1; fi; done </tmp/files
echo REMOVED
