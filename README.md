<div align="center">

<img src="assets/nehir-256.png" alt="Nehir" width="120" height="120">

# Nehir + MCP

### *Damla damla değil, nehir gibi.*

**Linux için hızlı, çok bağlantılı indirme yöneticisi; yapay zekâ ajanların için MCP sunucusuyla birlikte.**

Tarayıcıdaki indirmeleri ve videoları yakalar, 32'ye kadar paralel bağlantıyla indirir; YouTube dahil 1000'den fazla siteden video ve müzik çeker. **Nehir MCP** ile Claude Code, Codex CLI gibi ajanlar aynı gücü senin yerine kullanır: video arar, indirir, keser ve web sayfalarının ekran görüntüsünü alır.

[![Sürüm](https://img.shields.io/github/v/release/MustafaKemal0146/nehir?style=for-the-badge&color=1f6feb&label=s%C3%BCr%C3%BCm)](https://github.com/MustafaKemal0146/nehir/releases/latest)
[![Lisans: MIT](https://img.shields.io/badge/lisans-MIT-2ea043?style=for-the-badge)](LICENSE)
[![Platform: Linux](https://img.shields.io/badge/platform-Linux-fcc624?style=for-the-badge&logo=linux&logoColor=black)](#-kurulum)
[![Rust](https://img.shields.io/badge/Rust-%23000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?style=for-the-badge&logo=tauri&logoColor=white)](https://tauri.app)

[**İndir**](https://github.com/MustafaKemal0146/nehir/releases/latest) · [Kurulum](#-kurulum) · [Nasıl kullanılır](#-nasıl-kullanılır) · [MCP / Yapay Zekâ](docs/MCP.tr.md) · [Mimari](docs/ARCHITECTURE.md) · [English](README.en.md)

<br>

<img src="docs/screenshots/tema-modern.png" alt="Nehir ana ekran" width="860">

</div>

---

## ✨ Neden Nehir?

Tarayıcı eklentisi indirmeyi yakalar ve paralel bağlantılarla indirmesi için Nehir’e gönderir.

| | |
|---|---|
| ⚡ **Çok bağlantılı indirme** | Dosyayı 1–32 parçaya bölüp paralel indirir. Boşta kalan bağlantı, en büyük kalan parçayı bölüp yarısını devralır, bu yüzden bitişe doğru yavaşlamaz. |
| ⏯️ **Duraklat ve devam et** | Uygulamayı kapatsan, bilgisayarı yeniden başlatsan bile kaldığı yerden, kendiliğinden sürer. |
| 🛡️ **Dosya doğrulama** | Sitede SHA-256 (ya da SHA-512, SHA-1, MD5) yazıyorsa eklenti onu sayfadan ya da `SHA256SUMS` dosyasından bulur; indirme bitince dosya otomatik doğrulanır. Elle de yapıştırılabilir. |
| 🔀 **Akıllı protokol** | Dosya çok bağlantılı HTTP/1.1 ile iner; sunucu bağlantı sayısını sınırlarsa Nehir HTTP/2'ye geçer ve parçalar tek bağlantıda sürer. |
| 💾 **Disk ön ayırma** | Dosyanın yeri baştan ayrılır (`fallocate`): parçalanma azalır, yer yetmezse indirme saatler sonra değil, en başta söylenir. |
| 🌐 **Ağ kopmasına dayanıklı** | Bağlantı gidince indirme "Ağ bekleniyor" durumuna geçer; ağ geri gelince ya da bilgisayar uykudan uyanınca kendiliğinden devam eder. |
| 🧩 **Tarayıcı eklentisi** | Chrome, Brave, Edge, Chromium, Vivaldi, Opera ve Firefox için tek eklenti. Tarayıcı indirmelerini yakalar, çerezleri ve `Referer`'i da taşır (giriş gerektiren siteler çalışır). |
| 🎬 **Her videoyu indir** | `yt-dlp` ile YouTube, Vimeo, X, Instagram, TikTok, Twitch, Dailymotion ve 1000'den fazla site. HLS (`.m3u8`) ve DASH (`.mpd`) akışları dahil. |
| 🎚️ **Çözünürlük seçici** | Videonun üstündeki düğmeden "Video" deyince gerçek çözünürlükler ve **tahmini boyutları** listelenir: `2160p ~299 MB`, `1080p ~58 MB`… |
| 🎵 **MP3 olarak indir** | Aynı menüden tek tıkla müzik. `Müzik/` klasörüne düşer. |
| 🗂️ **Otomatik düzen** | Dosyalar türüne göre `Videolar`, `Müzik`, `Belgeler`, `Sıkıştırılmış`, `Programlar`, `Resimler` klasörlerine yerleşir. Yarım dosyalar gizli klasörde tutulur, indirme klasörün kirlenmez. |
| 🚦 **Kuyruk ve hız sınırı** | Aynı anda kaç indirme çalışacağını ve toplam hızı sen belirlersin. |
| 🔔 **Tepsi, pano, bildirim** | Sistem tepsisinde yaşar. Panoya indirilebilir bir bağlantı kopyalayınca haber verir. Bildirimlerde **Aç**, **Klasörü göster** ve **Tekrar dene** düğmeleri vardır. |
| 🌙 **Bitince ne olsun?** | İndirmeler bitince bilgisayarı uyut, kapat ya da Nehir'den çık. Önce 60 saniyelik, iptal edilebilir bir geri sayım çıkar. |
| 🧭 **Kurulum sihirbazı** | İlk açılışta indirme klasörü, tarayıcı eklentisi (eklentiler sayfasını kendisi açar, bağlanınca haber verir) ve `yt-dlp` adım adım kurulur. |
| 🌍 **Türkçe ve İngilizce** | Dil bilgisayarının diline göre otomatik seçilir. |
| 🛜 **Ağ optimizasyonu** | TCP/IP (BBR, tamponlar) ve Wi-Fi sürücüsü ayarlarını inceler; onayınla uygular, tek tıkla geri alır. [Ayrıntı](#-ağ-optimizasyonu) |
| 🔒 **Güvenli köprü** | Eklenti ile uygulama arasındaki yerel köprüye yalnızca tarayıcı eklentileri erişebilir. [Ayrıntı](#-güvenlik) |
| 🖼️ **Görsel indirme** | Sayfalardaki PNG, JPEG, WebP, AVIF, SVG ve GIF görsellerini doğal çözünürlük doğrulaması ve yüksek çözünürlüklü sürüm bulma ile eklenti veya masaüstü arayüzünden toplu indirir. |
| 🤖 **Nehir MCP Server** | Claude Code, OpenAI Codex CLI, Google Antigravity (`agy`) ve Gemini CLI için arayüzsüz `nehir-mcp` sunucusu (21 araç, storyboard, altyazı, Chromium ekran görüntüsü, kaynak manifesti). [Rehber](docs/MCP.tr.md) · [Skill](skills/nehir/SKILL.md) |

## 🤖 Nehir MCP: ajanın senin için indirsin

<p align="center"><img src="docs/screenshots/mcp-akis.svg" alt="Ajana yazdığın istek Nehir MCP üzerinden arama, indirme, ekran görüntüsü ve kurguya hazır dosyalara dönüşür" width="900"></p>

Video hazırlarken kaynak toplamayı ajanına bırak. `nehir-mcp` bilgisayarında çalışır ve yalnız izin verdiğin klasörlere yazar:

```sh
nehir-mcp install claude --allow-dir "$HOME/Videolar/proje"   # ya da: codex, agy, gemini, all
```

- **Bul ve indir:** YouTube'da kelimeyle arar; video, ses ya da yalnız seçtiğin zaman aralığını indirir. YouTube ve X paylaşımlarıyla denendi.
- **Ekran görüntüsü:** tüm sayfayı ya da bir başlık ve altındaki metni yakalar.
- **Kurguya hazırla:** storyboard ve kare çıkarır, altyazıyı okur, kırpar, H.264/AAC MP4'e dönüştürür.
- **Kaynağı unutma:** istediğinde dosyanın yanına `nehir-manifest.json` yazar.

Her site izin vermez: giriş isteyen ya da robot doğrulaması gösteren sayfalarda sonuç alınamaz. Ekran görüntüsünü kullanmadan önce bak. X paylaşımlarını görüntülemek için resmî gömme adresi kullanılır. MCP sunucusu Flatpak paketinde yok. [Kurulum ve araç listesi](docs/MCP.tr.md)

## Kullanım testleri

<p align="center"><img src="docs/screenshots/kullanim-testleri.svg" alt="700 Mbps internette dört sunucuda indirme süresi: 53 MB'lık dosya normal indirmeyle 8,3 saniyede, Nehir ile 1,4 saniyede indi" width="900"></p>

İnternet hızlı olsa da sunucu bağlantı başına hızı kısıyorsa bekliyorsun. Böyle sunucularda Nehir 5-6 kat kısa sürede indirdi (16,7 saniye yerine 3). Normal indirmenin zaten hızlı olduğu Türkiye aynasında kayda değer fark çıkmadı. Her dosyada iki yöntemin indirdiği içerik birebir aynıydı.

## Temalar

**Ayarlar → Genel → Uygulama teması** yolundan görünümü değiştir. Tema geçişi sırasında indirmeler sürer.

<table>
<tr>
<td width="50%"><img src="docs/screenshots/tema-modern.png" alt="Modern"><br><b>Modern</b><br>Varsayılan tema, anlık hızı dalga grafiğinde gösterir.</td>
<td width="50%"><img src="docs/screenshots/tema-renkli.png" alt="Renkli"><br><b>Renkli</b><br>Dosya türlerini renkli kartlarla ayırt et.</td>
</tr>
<tr>
<td width="50%"><img src="docs/screenshots/tema-sade.png" alt="Sade"><br><b>Sade</b><br>Kategorilere ve işlemlere yan menüden ulaş.</td>
<td width="50%"><img src="docs/screenshots/tema-98.png" alt="98 modu"><br><b>98 modu</b><br>Parçaların ilerleyişini klasik tablo ve bağlantı haritasında izle.</td>
</tr>
</table>

## İndirme ekleme ve ayarlar

<img src="docs/screenshots/ekle.png" alt="İndirme ekle" width="49%"> <img src="docs/screenshots/ayarlar.png" alt="Ayarlar" width="49%">

## 📦 Kurulum

**Nehir 2.0 yalnızca Linux x86_64 için yayımlanıyor.** Windows sürümünün geliştirilmesi sona erdi. Windows için son sürüm [1.2.0](https://github.com/MustafaKemal0146/nehir/releases/tag/v1.2.0).

### 1. Uygulamayı kur

[Sürüm sayfasından](https://github.com/MustafaKemal0146/nehir/releases/tag/v2.1.0) dağıtımına uygun dosyayı indir. Dosyayı indirdiğin dizinde ilgili komutu çalıştır.

| Linux | Komut |
|---|---|
| Ubuntu / Debian | `sudo apt install ./nehir_2.1.0_amd64.deb` |
| Fedora | `sudo dnf install ./nehir-2.1.0-1.x86_64.rpm` |
| openSUSE Tumbleweed | `sudo zypper install ./nehir-2.1.0-1.x86_64.rpm` |
| Arch Linux | `sudo pacman -U ./nehir-bin-2.1.0-1-x86_64.pkg.tar.zst` |
| Flatpak | `flatpak install --user --bundle ./nehir-2.1.0-x86_64.flatpak` |

İmzalı dosya listesini doğrulayarak kurmak için güvendiğin kaynak kopyasında `packaging/install.sh v2.1.0` çalıştır. Flatpak kullanıyorsan önce Nehir’i aç. Tepsi, ağ optimizasyonu ve tarayıcıdan otomatik başlatma bu pakette yok. [Test sonuçları ve paket farkları](docs/LINUX.md).

Nehir açılışta en fazla 24 saatte bir yeni sürüm arar. Ayarlar’dan istediğin zaman kontrol edebilirsin. **Güncelle** düğmesi imzayı doğrulayıp yeni sürümü kurar: DEB, RPM ve Arch paketlerinde sistem parolan istenir, `~/.local/opt` altındaki kullanıcı kurulumunda istenmez. Flatpak paketinde düğme yoktur.

HLS (.m3u8) algılandığında Nehir düğmesi eşleşen videonun üzerinde otomatik görünür. Eklentiyi de güncelleyip yeniden yükle. Dört tema da güncelleme notlarını Markdown biçiminde gösterir.

### 2. Tarayıcı eklentisini yükle

Yerel dağıtım paketleri eklentiyi `/usr/share/nehir/extension/` altına koyar.

**Chrome / Brave / Edge / Chromium:**
1. Adres çubuğuna `chrome://extensions` yaz, sağ üstten **Geliştirici modu**'nu aç.
2. **Paketlenmemiş öğe yükle**'ye bas ve şu klasörü seç:
   ```
   /usr/share/nehir/extension/chrome
   ```

**Firefox:** `about:debugging` → *Bu Firefox* → *Geçici eklenti yükle* → `/usr/share/nehir/extension/firefox/manifest.json`.
Firefox paketi hazır ancak Chromium tabanlı tarayıcılar kadar çok denenmedi.

> Mağaza (Chrome Web Store / Firefox AMO) yayını planlanıyor; o zamana kadar yukarıdaki yöntem gerekir. Eklenti klasörü sabit olduğu için uygulama güncellenince eklenti de güncellenir (tarayıcıda **yenile** düğmesine basman yeterli).

Flatpak için eklenti ZIP dosyasını sürüm sayfasından indirip kalıcı bir klasöre çıkar. Yukarıdaki adımlarda o klasörü kullan.

### 3. Video indirmek için `yt-dlp` kur

Nehir'i aç → **Ayarlar → Video → yt-dlp'yi kur**. Tek tıkla, kullanıcı dizinine (`~/.local/share/nehir/bin`) kurulur; YouTube için gereken `deno` da birlikte gelir. Ses ve görüntüyü birleştirmek için `ffmpeg` gerekir (`sudo apt install ffmpeg`).

## 🚀 Nasıl kullanılır

- **Normal indirme:** Tarayıcıda bir dosyaya tıkla. Eklenti yakalar, Nehir indirir. Uygulama kapalıysa eklenti onu kendisi başlatır.
- **Video / müzik:** Oynatıcının üstüne gelince çıkan mavi düğmeye bas → **Video** (çözünürlük seç) ya da **Müzik (MP3)**.
- **Sağ tık:** Bir bağlantıya sağ tıkla → *Nehir ile indir*. Sayfada boş bir yere sağ tıkla → *Sayfadaki videoyu indir / MP3 olarak indir*.
- **Elle ekle:** Uygulamada **Ekle** (veya `Ctrl+N`), adresi yapıştır. Bir bağlantıyı pencereye sürükleyip bırakmak da çalışır.
- **Eklenti penceresi:** Araç çubuğundaki Nehir simgesi sayfadaki medyayı ve indirmelerin ilerlemesini gösterir.
- **Dosya doğrulama:** Bir indirmeye tıklayınca açılan ayrıntılarda sonuç ve hesaplanan özet görünür; beklenen özeti yapıştırıp **Doğrula** diyebilirsin.
- **Bitince:** Üst çubuktaki güç düğmesinden *Bilgisayarı uyut / kapat / Nehir'den çık* seçilir; bir kez uygulanır.

## 🛜 Ağ optimizasyonu

**Ağ optimizasyonu** aracı bilgisayarının ağ ayarlarını inceler ve nelerin iyileştirilebileceğini gösterir:

- **TCP/IP:** tıkanıklık denetimi (BBR), paket kuyruğu (`fq`), TCP tampon üst sınırları, boşta kalan bağlantıda yavaş başlangıç, MTU yoklama. Her ayar için *şu anki* ve *önerilen* değer görünür; zaten uygunsa dokunulmaz.
- **Wi-Fi sürücüsü:** güç tasarrufu bazı sürücülerde (ör. `iwlwifi`) gecikme ve düşük hız yapar; tek tıkla kapatılabilir.
- **VPN uyarısı:** internet çıkışın bir VPN/tünelden geçiyorsa (WireGuard, Cloudflare WARP…) bunu söyler; çoğu zaman hızı en çok bu düşürür.

<p align="center"><img src="docs/screenshots/ag-tr.png" alt="Ağ optimizasyonu paneli" width="480"></p>

BBR gönderenin trafik denetimini değiştirir. Alıcı bilgisayarda açılması uzak sunucudan indirme hızını artırmaz.

**Güvenlik:** Hiçbir şey sen onaylamadan değişmez. Değişiklik için yönetici parolası istenir (`pkexec`, polkit). Yazılan her şey sabit ve belgelidir ([`packaging/nehir-nettune`](packaging/nehir-nettune)): `/etc/sysctl.d/99-nehir-tcp.conf` ve (Wi-Fi için) `/etc/NetworkManager/conf.d/99-nehir-wifi.conf`. Özgün değerler yedeklenir; **Geri al** hepsini döndürür, paketi kaldırmak da öyle.

## 🧠 Nasıl çalışır?

```
 Tarayıcı ── eklenti ──►  127.0.0.1:48213  ◄── Nehir (Rust)
 (indirmeyi yakalar,        yerel köprü          çok parçalı motor · kuyruk
  çerez + Referer ekler)    (yalnızca eklenti)   yt-dlp · ffmpeg · kalıcı kayıt
```

- **Motor** (`nehir-core`): HTTP `Range` ile parçalı indirme, ağ hatalarına karşı yeniden deneme ve geri çekilme (429/503), sunucu bağlantıları sınırlarsa HTTP/2'ye geçiş, Range desteği yoksa tek akışa düşme, `fallocate` ile yer ayırma, parça durumunu diske yazarak devam etme, bitince özet doğrulama.
- **Köprü:** Eklenti, `127.0.0.1` üzerinde küçük bir HTTP API'siyle uygulamaya indirme gönderir.
- **Native host** (`nehir-host`): Uygulama kapalıyken tarayıcının onu başlatabilmesi için. Üzerinden URL ya da çerez geçmez.
- **Ağ ayarları** (`nettune`): sistemi salt okunur inceler; yazma işini yalnızca kullanıcı onayıyla, küçük bir yetkili yardımcı yapar.
- **Arayüz:** Tauri 2, Vite ve dört JavaScript teması.

Ayrıntılar: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)

## 🔒 Güvenlik

- Köprü **yalnızca `127.0.0.1`**'de dinler.
- Yalnızca `chrome-extension://` / `moz-extension://` kökenli istekler (ya da eklentinin özel başlığını taşıyanlar) kabul edilir; **sıradan web siteleri uygulamayı yönlendiremez**. `Host` başlığı da doğrulanır (DNS rebinding'e karşı).
- Eklenti, indirmenin **kaydedileceği klasörü seçemez**; hedefi yalnızca uygulama belirler.
- Çerezler yalnızca ilgili indirme için kullanılır ve aynı sunucudan başka bir sunucuya yönlendirmede gönderilmez.
- Ayarlar ve indirme kayıtları yalnızca sahibinin erişebildiği dosyalara yazılır (0600).

Bir güvenlik sorunu bulursan lütfen herkese açık issue yerine [SECURITY.md](SECURITY.md)'deki yolu izle.

## 🛠️ Kaynaktan derleme

```bash
# Sistem bağımlılıkları (Debian / Ubuntu / Zorin)
sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev libxdo-dev build-essential pkg-config curl
# Rust (https://rustup.rs) ve Node.js 20+ de gerekli

git clone https://github.com/MustafaKemal0146/nehir && cd nehir

cargo test                              # motor, yönetici ve köprü testleri
(cd ui && npm ci && npm run build) # arayüz
node extension/build.mjs                # eklenti → extension/dist/{chrome,firefox}
cargo run -p nehir-app                  # uygulamayı çalıştır

# .deb paketi üret
cargo build --release -p nehir-app -p nehir-host
packaging/build-deb.sh                  # → dist/nehir_<sürüm>_amd64.deb
```

Arayüzü uygulamayı derlemeden denemek için `cd ui && npm run dev`: Tauri dışında örnek verilerle açılır.

## 🗺️ Yol haritası

- [ ] Flathub ve AppImage paketleri
- [ ] Chrome Web Store ve Firefox AMO yayını
- [x] Ağ optimizasyonu (TCP/IP + Wi-Fi)
- [x] İndirmeler bitince uyut / kapat
- [x] Dosya bütünlüğü doğrulama (SHA-256, SHA-512, SHA-1, MD5)
- [x] İlk açılış sihirbazı
- [x] Zamanlayıcı ("gece 02:00'de başla")
- [ ] Oynatma listesi ve kanal indirme
- [ ] Altyazı, kapak resmi ve MP3 etiketleri
- [ ] İndirme geçmişi ve arama
- [x] Sayfadaki tüm bağlantıları toplu indirme

Fikrin ya da isteğin mi var? [Issue aç](https://github.com/MustafaKemal0146/nehir/issues).

## ⚠️ Sorumluluk

Nehir bir indirme aracıdır. İndirdiğin içeriğin telif haklarına ve sitelerin kullanım koşullarına uymak **sana aittir**. DRM korumalı içerikler (Netflix, Disney+ vb.) desteklenmez ve desteklenmeyecektir.

## 🙏 Teşekkürler

- [**yt-dlp**](https://github.com/yt-dlp/yt-dlp): video çıkarma motoru
- [**Tauri**](https://tauri.app): masaüstü kabuğu

## 📄 Lisans

[MIT](LICENSE) © Mustafa Kemal Çıngıl
