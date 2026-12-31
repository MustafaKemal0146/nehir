<div align="center">

<img src="assets/nehir-256.png" alt="Nehir" width="120" height="120">

# Nehir + MCP

### *Not drop by drop. Like a river.*

**A fast, multi-connection download manager for Linux, with an MCP server for your AI agents.**

It captures downloads and videos from your browser, fetches them over up to 32 parallel connections, and grabs video and music from 1000+ sites including YouTube. With **Nehir MCP**, agents such as Claude Code and Codex CLI use it for you: they search for videos, download and cut them, and screenshot web pages.

[![Release](https://img.shields.io/github/v/release/MustafaKemal0146/nehir?style=for-the-badge&color=1f6feb)](https://github.com/MustafaKemal0146/nehir/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-2ea043?style=for-the-badge)](LICENSE)
[![Platform: Linux](https://img.shields.io/badge/platform-Linux-fcc624?style=for-the-badge&logo=linux&logoColor=black)](#-installation)
[![Rust](https://img.shields.io/badge/Rust-%23000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?style=for-the-badge&logo=tauri&logoColor=white)](https://tauri.app)

[**Download**](https://github.com/MustafaKemal0146/nehir/releases/latest) · [Installation](#-installation) · [Usage](#-usage) · [MCP / AI Agents](docs/MCP.md) · [Architecture](docs/ARCHITECTURE.md) · [Türkçe](README.md)

<br>

<img src="docs/screenshots/tema-modern-en.png" alt="Nehir main window" width="860">

</div>

---

## ✨ Why Nehir?

The extension captures browser downloads and sends them to Nehir for parallel transfer.

| | |
|---|---|
| ⚡ **Multi-connection downloads** | Splits a file into 1–32 parts and downloads them in parallel. An idle connection splits the biggest remaining part and takes half of it, so speed does not drop at the end. |
| ⏯️ **Pause and resume** | Survives closing the app or rebooting; it continues by itself where it stopped. |
| 🛡️ **File verification** | If the site lists a SHA-256 (or SHA-512, SHA-1, MD5), the extension finds it on the page or in a `SHA256SUMS` file, and the file is verified automatically when it finishes. You can also paste one. |
| 🔀 **Smart protocol** | Files download over many HTTP/1.1 connections; if the server limits connections, Nehir switches to HTTP/2 and continues with a normal download. |
| 💾 **Disk pre-allocation** | The file's space is reserved up front (`fallocate`): less fragmentation, and a full disk is reported at the start, not hours later. |
| 🌐 **Network-loss tolerant** | When the connection drops, the download goes to "Waiting for network" and resumes by itself when the network is back or the computer wakes from sleep. |
| 🧩 **Browser extension** | One extension for Chrome, Brave, Edge, Chromium, Vivaldi, Opera and Firefox. Captures browser downloads and forwards cookies and `Referer` (sites that need a login work). |
| 🎬 **Download any video** | YouTube, Vimeo, X, Instagram, TikTok, Twitch, Dailymotion and 1000+ more through `yt-dlp`, including HLS (`.m3u8`) and DASH (`.mpd`) streams. |
| 🎚️ **Resolution picker** | Choose "Video" on the button over the player and see the real resolutions with **estimated sizes**: `2160p ~299 MB`, `1080p ~58 MB`… |
| 🎵 **Download as MP3** | One click from the same menu. Lands in the `Music` folder. |
| 🗂️ **Automatic organising** | Files go to `Videos`, `Music`, `Documents`, `Archives`, `Programs`, `Images`. Partial files live in a hidden folder, so your download folder stays clean. |
| 🚦 **Queue and speed limit** | Choose how many downloads run at once and the total speed. |
| 🔔 **Tray, clipboard, notifications** | Lives in the system tray and tells you when a downloadable link is on the clipboard. Notifications have **Open**, **Show in folder** and **Retry** buttons. |
| 🌙 **When downloads finish** | Put the computer to sleep, shut it down or quit Nehir. A 60-second countdown you can cancel appears first. |
| 🧭 **Setup wizard** | On first launch it walks you through the download folder, the browser extension (it opens the extensions page and tells you when it connects) and `yt-dlp`. |
| 🌍 **Turkish and English** | The language follows your computer's language automatically. |
| 🛜 **Network optimisation** | Inspects TCP/IP (BBR, buffers) and Wi-Fi driver settings; applies them with your approval and reverts in one click. [Details](#-network-optimisation) |
| 🔒 **Secure bridge** | Only browser extensions can talk to the local bridge. [Details](#-security) |
| 🖼️ **Image downloader** | Discovers PNG, JPEG, WebP, AVIF, SVG, and GIF images on webpages with natural resolution checks and high-res URL upgrades from both the browser extension and desktop UI. |
| 🤖 **Nehir MCP Server** | Headless `nehir-mcp` server for Claude Code, OpenAI Codex CLI, Google Antigravity (`agy`), and Gemini CLI (21 tools, storyboards, subtitles, Chromium screenshots, attribution manifests). [Guide](docs/MCP.md) · [Skill](skills/nehir/SKILL.md) |

## 🤖 Nehir MCP: let your agent do the fetching

<p align="center"><img src="docs/screenshots/mcp-akis-en.svg" alt="Your request to the agent becomes search, downloads, screenshots and edit-ready files through Nehir MCP" width="900"></p>

Leave source gathering for your videos to your agent. `nehir-mcp` runs on your computer and writes only to folders you allow:

```sh
nehir-mcp install claude --allow-dir "$HOME/Videos/project"   # or: codex, agy, gemini, all
```

- **Find and download:** searches YouTube by words; downloads video, audio or just the time range you pick. Tried with YouTube and X posts.
- **Screenshots:** a whole page, or a heading with the text under it.
- **Prepare for editing:** storyboards and frames, subtitles, trimming, conversion to H.264/AAC MP4.
- **Keep the source:** on request it writes `nehir-manifest.json` next to the file.

Not every site cooperates: pages that require a sign-in or show a robot check give no result, so look at a screenshot before using it. X posts are captured through the official embed address. The Flatpak package does not include the MCP server. [Setup and tool list](docs/MCP.md)

## Usage tests

<p align="center"><img src="docs/screenshots/kullanim-testleri-en.svg" alt="Download time on four servers over a 700 Mbps line: a 53 MB file took 8.3 seconds with a normal download and 1.4 seconds with Nehir" width="900"></p>

Even on a fast line you wait when the server limits speed per connection. On such servers Nehir needed a fifth to a sixth of the time (3 seconds instead of 16.7). On a Turkish mirror where a normal download was already fast there was no real difference. Both methods produced identical files.

## Themes

Choose **Settings → General → App theme**. Downloads continue while you switch themes.

<table>
<tr>
<td width="50%"><img src="docs/screenshots/tema-modern-en.png" alt="Modern"><br><b>Modern</b><br>The default theme plots live speed as a wave.</td>
<td width="50%"><img src="docs/screenshots/tema-renkli-en.png" alt="Colorful"><br><b>Colorful</b><br>Colour-coded cards distinguish file types.</td>
</tr>
<tr>
<td width="50%"><img src="docs/screenshots/tema-sade-en.png" alt="Simple"><br><b>Simple</b><br>Find categories and actions in the sidebar.</td>
<td width="50%"><img src="docs/screenshots/tema-98-en.png" alt="98 mode"><br><b>98 mode</b><br>Watch individual connections in a classic table and block map.</td>
</tr>
</table>

## Adding downloads and changing settings

<img src="docs/screenshots/ekle-en.png" alt="Add download" width="49%"> <img src="docs/screenshots/ayarlar-en.png" alt="Settings" width="49%">

## 📦 Installation

**Nehir 2.0 ships for Linux x86_64 only.** Development for Windows has ended. The final Windows release was [1.2.0](https://github.com/MustafaKemal0146/nehir/releases/tag/v1.2.0).

### 1. Install the app

Download the file for your distribution from the [release page](https://github.com/MustafaKemal0146/nehir/releases/tag/v2.1.0). Run the matching command in the download directory.

| Linux | Command |
|---|---|
| Ubuntu / Debian | `sudo apt install ./nehir_2.1.0_amd64.deb` |
| Fedora | `sudo dnf install ./nehir-2.1.0-1.x86_64.rpm` |
| openSUSE Tumbleweed | `sudo zypper install ./nehir-2.1.0-1.x86_64.rpm` |
| Arch Linux | `sudo pacman -U ./nehir-bin-2.1.0-1-x86_64.pkg.tar.zst` |
| Flatpak | `flatpak install --user --bundle ./nehir-2.1.0-x86_64.flatpak` |

To verify the signed checksums before installation, run `packaging/install.sh v2.1.0` from a trusted checkout. With Flatpak, open Nehir first. Tray integration, network tuning and browser auto-launch are unavailable. [Test matrix and package differences (Turkish)](docs/LINUX.md).

Nehir checks for updates at startup at most once every 24 hours. Check manually in Settings at any time. The **Install** button verifies the signature and installs the new version: DEB, RPM and Arch packages ask for your system password, a per-user install under `~/.local/opt` does not. The Flatpak package has no button.

When HLS (.m3u8) is detected, the Nehir button appears automatically over the matching video. Update and reload the extension as well. All four themes display formatted Markdown release notes.

### 2. Load the browser extension

Native packages put the extension in `/usr/share/nehir/extension/`.

**Chrome / Brave / Edge / Chromium:**
1. Open `chrome://extensions` and turn on **Developer mode**.
2. Click **Load unpacked** and choose:
   ```
   /usr/share/nehir/extension/chrome
   ```

**Firefox:** `about:debugging` → *This Firefox* → *Load Temporary Add-on* → `/usr/share/nehir/extension/firefox/manifest.json`.
The Firefox package is ready but has been tested less than the Chromium-based ones.

> Store releases (Chrome Web Store / Firefox AMO) are planned. Until then use the method above. The folder is fixed, so updating the app updates the extension too (just press **reload** in the browser).

For Flatpak, extract the extension ZIP from the release page into a permanent directory and use it in the steps above.

### 3. Install `yt-dlp` for videos

Open Nehir → **Settings → Video → Install yt-dlp**. It installs into your home (`~/.local/share/nehir/bin`) in one click, together with `deno`, which YouTube needs. Merging audio and video requires `ffmpeg` (`sudo apt install ffmpeg`).

## 🚀 Usage

- **Regular downloads:** click a file in your browser; the extension captures it and Nehir downloads it. If the app is closed, the extension starts it.
- **Video / music:** hover a player and press the blue button → **Video** (pick a resolution) or **Music (MP3)**.
- **Right-click:** on a link → *Download with Nehir*. On the page background → *Download this page's video / as MP3*.
- **Add manually:** **Add** in the app (or `Ctrl+N`) and paste an address. Dragging a link onto the window works too.
- **Extension popup:** the toolbar icon shows the media on the page and download progress.
- **File verification:** click a download to open its details: the result and the computed checksum are there; paste an expected checksum and press **Verify**.
- **When done:** the power button in the top bar offers *Sleep / Shut down / Quit Nehir*; it runs once.

## 🛜 Network optimisation

The **Network optimisation** tool inspects your computer's network settings and shows what can be improved:

- **TCP/IP:** congestion control (BBR), packet queue (`fq`), TCP buffer ceilings, slow start after idle, MTU probing. Each setting shows its *current* and *recommended* value; anything already good is left alone.
- **Wi-Fi driver:** power saving causes latency and low speed on some drivers (e.g. `iwlwifi`); it can be turned off in one click.
- **VPN warning:** if your internet route goes through a VPN/tunnel (WireGuard, Cloudflare WARP…) it tells you; that is often what slows you down most.

<p align="center"><img src="docs/screenshots/ag-en.png" alt="Network optimisation panel" width="480"></p>

BBR controls the sender. Enabling it on the receiving computer does not speed up downloads from a remote server.

**Safety:** nothing changes without your approval. An administrator password is requested (`pkexec`, polkit). Everything written is fixed and documented ([`packaging/nehir-nettune`](packaging/nehir-nettune)): `/etc/sysctl.d/99-nehir-tcp.conf` and (for Wi-Fi) `/etc/NetworkManager/conf.d/99-nehir-wifi.conf`. Original values are backed up; **Revert** restores them all, and so does removing the package.

## 🧠 How it works

```
 Browser ── extension ──►  127.0.0.1:48213  ◄── Nehir (Rust)
 (captures downloads,       local bridge         multi-part engine · queue
  adds cookies + Referer)   (extensions only)    yt-dlp · ffmpeg · persistent state
```

- **Engine** (`nehir-core`): HTTP `Range` multi-part downloads, retry with back-off on network errors (429/503), switching to HTTP/2 when the server limits connections, single-stream fallback when ranges are unsupported, `fallocate` pre-allocation, resumable part state on disk, checksum verification at the end.
- **Bridge:** the extension posts downloads to the app through a tiny HTTP API on `127.0.0.1`.
- **Native host** (`nehir-host`): lets the browser start the app when it is closed. No URLs or cookies pass through it.
- **Network tuning** (`nettune`): inspects the system read-only; the writing is done only with the user's approval by a small privileged helper.
- **UI:** Tauri 2, Vite and four JavaScript themes.

More: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)

## 🔒 Security

- The bridge listens on **`127.0.0.1` only**.
- Only `chrome-extension://` / `moz-extension://` origins (or requests carrying the extension's custom header) are accepted; **ordinary web pages cannot drive the app**. The `Host` header is verified too (against DNS rebinding).
- The extension **cannot choose the save folder**; only the app decides.
- Cookies are used only for the matching download and are not sent to a different host on a cross-host redirect.
- User data (settings, records) is written with `0600` permissions.

If you find a security issue please follow [SECURITY.md](SECURITY.md) instead of opening a public issue.

## 🛠️ Building from source

```bash
# System dependencies (Debian / Ubuntu / Zorin)
sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev libxdo-dev build-essential pkg-config curl
# Rust (https://rustup.rs) and Node.js 20+ are required too

git clone https://github.com/MustafaKemal0146/nehir && cd nehir

cargo test                              # engine, manager and bridge tests
(cd ui && npm ci && npm run build) # UI
node extension/build.mjs                # extension → extension/dist/{chrome,firefox}
cargo run -p nehir-app                  # run the app

# build a .deb
cargo build --release -p nehir-app -p nehir-host
packaging/build-deb.sh                  # → dist/nehir_<version>_amd64.deb
```

To try the UI without building the app: `cd ui && npm run dev`. Outside Tauri it opens with sample data.

## 🗺️ Roadmap

- [ ] Flathub and AppImage packages
- [ ] Chrome Web Store and Firefox AMO releases
- [x] Network optimisation (TCP/IP + Wi-Fi)
- [x] Sleep / shut down when downloads finish
- [x] File integrity verification (SHA-256, SHA-512, SHA-1, MD5)
- [x] First-run setup wizard
- [x] Scheduler ("start at 02:00")
- [ ] Playlist and channel downloads
- [ ] Subtitles, cover art and MP3 tags
- [ ] Download history and search
- [x] Bulk-download every link on a page

Got an idea or request? [Open an issue](https://github.com/MustafaKemal0146/nehir/issues).

## ⚠️ Responsibility

Nehir is a download tool. Respecting the copyright of what you download and the terms of the sites you use is **your responsibility**. DRM-protected content (Netflix, Disney+, etc.) is not supported and will not be.

## 🙏 Thanks

- [**yt-dlp**](https://github.com/yt-dlp/yt-dlp): the video extraction engine
- [**Tauri**](https://tauri.app): the desktop shell

## 📄 License

[MIT](LICENSE) © Mustafa Kemal Çıngıl
