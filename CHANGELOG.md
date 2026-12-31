# Değişiklik günlüğü

Biçim [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/), sürümleme [SemVer](https://semver.org/lang/tr/).

## [2.1.0] — 2026-12-31

### Nehir + MCP

Yapay zekâ ajanları artık Nehir ile video arayıp indirebilir, kesit çıkarabilir ve web sayfalarının ekran görüntüsünü alabilir.

- Yeni `nehir-mcp` sunucusu (21 araç): arama, video/ses/görsel indirme, ekran görüntüsü, storyboard, altyazı, kesme, dönüştürme ve kaynak manifesti.
- Masaüstüne görsel toplama ve ajan indirmeleri pencereleri eklendi.
- İzinli klasörlerin dışına yazma ve iç ağ adreslerine erişim engellenir; kullanıcının indirici ayarları ve çerezleri ajan indirmelerinde okunmaz.
- Aynı anda çalışan ajanlar birbirinin kayıtlarını ve masaüstü ayarlarını ezmez.
- Element ekran görüntüsü artık yalnız istenen bölümü alır; yapışkan menüler görüntüyü kapatmaz.
- `--allow-dir` ile kurulan sunucu artık başlıyor.
- Önbellekten gelen dosya istenen klasöre konur.
- Eklenti, tahmin ettiği yüksek çözünürlüklü adres açılmazsa sayfadaki görseli indirir.
- Yerel kurulum paketi ve güncelleyici `nehir-mcp` dosyasını da kurar.

### Nehir + MCP (English)

AI agents can now search and download videos, cut clips and screenshot web pages with Nehir.

- New `nehir-mcp` server (21 tools): search, video/audio/image downloads, screenshots, storyboards, subtitles, trimming, conversion and source manifests.
- The desktop app gained image collector and agent downloads windows.
- Writes outside allowed folders and requests to internal network addresses are blocked; agent downloads never read your downloader config or cookies.
- Agents running side by side no longer overwrite each other or the desktop settings.
- Element screenshots capture just the requested section, without sticky bars over it.
- Servers installed with `--allow-dir` now start; cached files are placed in the requested folder.
- The extension falls back to the page's own image when its high-resolution guess fails.
- The local installer and updater also install `nehir-mcp`.

## [2.0.1] — 2026-12-28

### Video oynatıcısında otomatik indirme düğmesi

Chrome ve Firefox eklentileri bir HLS yayını algıladığında Nehir simgesi eşleşen videonun sağ üstünde kendiliğinden görünür. Düğmeyi görmek için fareyi oynatıcının üzerine getirmen gerekmez. Video kalitesini seçebilir ya da yalnızca sesi indirebilirsin. İndirme sen seçim yaptığında başlar.

- Hem `.m3u8` adresleri hem de HLS olarak bildirilen uzantısız yanıtlar tanınır.
- Gömülü oynatıcılarda simge ilgili çerçevede gösterilir. Oynatıcı açıkça belirlenemediğinde eklenti menüsünden algılanan akışları inceleyebilirsin.
- Düğmeyi çarpıyla kapatabilir veya eklenti ayarlarından devre dışı bırakabilirsin.

### Daha okunaklı güncelleme notları

Dört temada da güncelleme penceresi artık **Markdown** destekliyor. Başlıklar, listeler, tablolar, kod ve HTTPS bağlantıları biçimlendirilir. Nehir’in tema görselleri uygulamadan yüklenir. Harici görseller ve gömülü HTML çalıştırılmaz.

### Güncelle düğmesi
İmzalı güncelleme artık yalnızca Debian ve Ubuntu için değil; Arch, Fedora, openSUSE ve kullanıcı kurulumlarında da uygulamanın içinden yapılabilir.
### Kurulum

Eklentiyi de **2.0.1** sürümüne güncelle. Paketlenmemiş eklenti kullanıyorsan dosyaları yeniledikten sonra tarayıcının eklentiler sayfasında **Yeniden yükle** düğmesine bas.

Önceki sürümlerin güncelleme penceresinde bu notlar düz metin görünebilir. Yeni biçimlendirme 2.0.1 kurulduktan sonraki güncellemelerde görünür. Bu sürümden itibaren sonraki güncellemeler **Güncelle** düğmesiyle kurulabilir: DEB, RPM ve Arch paketlerinde sistem parolanız istenir, `~/.local/opt` altındaki kullanıcı kurulumunda istenmez. Flatpak paketinde düğme yoktur.

[Linux kurulum rehberi](https://github.com/MustafaKemal0146/nehir/blob/v2.0.1/README.md) · [English guide](https://github.com/MustafaKemal0146/nehir/blob/v2.0.1/README.en.md)

## [2.0.0] — 2026-12-28

Nehir 2.0, Linux için dört yeni görünüm, yenilenen tarayıcı eklentileri ve daha dayanıklı bir indirme motoruyla geliyor.

**Windows desteği sona erdi.** Bundan sonra geliştirme Linux’a odaklanacak. Windows için yeni paket veya güncelleme yayımlanmayacak. Son Windows sürümü [1.2.0](https://github.com/MustafaKemal0146/nehir/releases/tag/v1.2.0) olarak erişilebilir kalacak.

### Dört tema, tek indirme listesi

İlk açılışta Modern tema geliyor. Ayarlar → Genel → Uygulama teması bölümünden görünümü değiştirebilirsin. Temalar arasında animasyonlu geçiş yaparken indirmeler devam eder. Yeni logo uygulamada, tepside ve tarayıcı eklentilerinde de yerini aldı.

| Modern | Renkli |
|:---:|:---:|
| ![Modern](https://raw.githubusercontent.com/MustafaKemal0146/nehir/v2.0.0/docs/screenshots/tema-modern.png) | ![Renkli](https://raw.githubusercontent.com/MustafaKemal0146/nehir/v2.0.0/docs/screenshots/tema-renkli.png) |
| **Sade** | **98 modu** |
| ![Sade](https://raw.githubusercontent.com/MustafaKemal0146/nehir/v2.0.0/docs/screenshots/tema-sade.png) | ![98 modu](https://raw.githubusercontent.com/MustafaKemal0146/nehir/v2.0.0/docs/screenshots/tema-98.png) |

### İndirmelerde neler değişti?

- **Otomatik bağlantı sayısı** hız ölçümlerine göre ayarlanıyor. Sunucu ek bağlantıları reddederse Nehir daha az bağlantıyla devam etmeyi deniyor. Tek kullanımlık adreslerde ilk yanıt da kullanılıyor.
- **Süresi dolan bağlantıları** aynı kayıt üzerinden yenileyebilirsin. Devam etmeden önce dosyanın kimliği ve istenen aralık kontrol ediliyor. İçerik değişmişse yarım dosya korunuyor.
- **Hız sınırını** açıp kapatabilir, hazır değerlerden birini seçebilir veya tek bir indirmeye ayrı sınır koyabilirsin. Genel hız bütçesi video indirmelerini de kapsıyor.
- **Toplu indirme** için sayfadaki bağlantıları eklentiden seçebilir, numaralı adresleri önizleyebilir veya site taramasını kullanabilirsin. Zamanlayıcıda gün, başlangıç ve durma saati seçilebiliyor.
- **Kayıtların korunması** için okunamayan indirme listelerinin üzerine boş liste yazılması önlendi. Çıkışta çalışan indirmeler yeniden kuyruğa alınıyor.
- **Güncelleme denetimi** açıkken Nehir başlangıçta 24 saatte bir yeni sürüme bakıyor. Bağlantı hataları bekleme süresini başlatmıyor. Ayarlar’dan elle de kontrol edebilirsin.

### Hangi paketi indirmeliyim?

Bu sürüm Linux x86_64 içindir. Ubuntu ve Debian için **.deb**, Fedora ve openSUSE için **.rpm**, Arch Linux için **.pkg.tar.zst** veya **PKGBUILD**, Flatpak destekli diğer sistemler için **.flatpak** dosyasını seç.

Uygulama içinden imzalı güncelleme kurulumu yalnızca dpkg ile kurulan DEB paketinde destekleniyor. Diğer kurulumlarda uygun paketi elle güncelle. Flatpak’ta tepsi, tarayıcıdan otomatik başlatma, ağ optimizasyonu ve bilgisayarı uyutma veya kapatma yok.

Chrome ve Firefox eklentileri ayrı ZIP dosyaları olarak da sunuluyor. Paketlenmemiş eklenti kullanıyorsan yeni dosyaları yükledikten sonra tarayıcının eklentiler sayfasından Nehir’i yenile.

[Kurulum ve kullanım](https://github.com/MustafaKemal0146/nehir/blob/v2.0.0/README.md) · [English guide](https://github.com/MustafaKemal0146/nehir/blob/v2.0.0/README.en.md) · [Paketler ve imza doğrulaması](https://github.com/MustafaKemal0146/nehir/blob/v2.0.0/docs/LINUX.md)

## [1.2.0]: 2026-10-27

Bu sürümle Nehir **Windows 10/11'de de çalışıyor**: kurulum paketi (`Nehir_1.2.0_x64-setup.exe`) ve Linux `.deb` paketi birlikte yayınlanır.

### Eklendi
- **yt-dlp / deno / ffmpeg kurulumunda ilerleme:** düğmede `yt-dlp %45 · 1/3` gibi yüzde ve adım, düğme dolum çubuğu olur; üstüne gelince indirilen boyut görünür.
- **Windows bildirimleri düğmeli:** tamamlanınca *Aç* / *Klasörü göster*, başarısızlıkta *Tekrar dene*; bildirime tıklamak Nehir'i öne getirir. Bildirimler "Nehir" adıyla görünür.
- Kurulum sihirbazında ve tarayıcı bağlantısı penceresinde `chrome://extensions`, `edge://extensions`, `brave://extensions` adreslerini tek tıkla kopyalama.
- Sürüm yayını için GitHub Actions iş akışı (`release.yml`): `v*` etiketinde Linux `.deb` ile Windows kurulum paketini derleyip sürüme ekler.
- **Windows 10/11 desteği** (aynı kod tabanı, `cfg` ile). İşletim sistemine bağlı her şey `nehir-core/src/platform.rs` içinde toplandı (konumlu yazma, yer ayırma, boş alan, süreç ağacı, dosya açma, uyut/kapat, otomatik başlatma, dil).
- Windows'ta alt süreçlerin (yt-dlp → deno, ffmpeg) iptalde birlikte sonlandırılması için **Job Object**.
- Windows native messaging: manifestler ve her tarayıcı (Chrome, Edge, Brave, Chromium, Firefox) için `HKCU` kayıt defteri anahtarları; `nehir-native-host.exe` konsol penceresi açmadan ve ayrık başlatır.
- Windows'ta `yt-dlp.exe`, `deno.exe` ve `ffmpeg.exe` kurulumu (ses/görüntü birleştirme için ffmpeg gerekir).
- İndirilen dosyalara Windows'ta **Mark-of-the-Web** (`Zone.Identifier`): SmartScreen/Defender uyarısı tarayıcı indirmeleri gibi korunur.
- Windows dosya adı kuralları: yasak karakterler, ayrılmış adlar (`CON`, `NUL`, `COM1`…), sondaki nokta/boşluk.
- NSIS kurulum paketi (`packaging/windows/`), CI'de Windows işi.

### Değişti
- Windows'ta ağ optimizasyonu yoktur (`NetReport.supported`); arayüz düğmeyi gizler.
- Windows'ta veri klasörü LocalAppData'dır (Roaming değil).

### Düzeltildi
- Video indirmesi yt-dlp dosya yolunu bildirmeden bittiğinde indirme sessizce "Duraklatıldı" görünüyordu; artık dosya bulunur ya da gerçek hata gösterilir.
- İlk açılış sihirbazındaki logo yayın sürümünde yüklenmiyordu (`/src/logo.png` JS içinde Vite tarafından işlenmez).
- `extension/build.mjs`, Node 24'te Windows'ta yolda ASCII olmayan karakter varsa (`fs.cpSync` hatası) çöküyordu.

## [1.1.0]: 2026-10-15

### Eklendi
- **İlk açılış sihirbazı:** indirme klasörü, tarayıcı eklentisi (eklentiler sayfasını açar, klasör yolunu panoya kopyalar, eklenti bağlanınca canlı gösterir) ve `yt-dlp` kurulumu. Ayarlar'dan yeniden açılabilir.
- **İndirmeler bitince:** bilgisayarı uyut, kapat ya da Nehir'den çık. 60 saniyelik, iptal edilebilir geri sayım; bir kez uygulanır, kalıcı değildir.
- **Dosya bütünlüğü doğrulama:** MD5, SHA-1, SHA-256, SHA-512. Eklenti özeti indirmenin başladığı sayfadan (dosya adının yanındaki değer) ya da sayfadaki `SHA256SUMS` / `*.sha256` dosyasından bulur; indirme bitince otomatik doğrulanır. Ekleme penceresinden ve indirme ayrıntılarından elle de verilebilir.
- **Düğmeli bildirimler:** *Aç*, *Klasörü göster*, başarısızlıkta *Tekrar dene*; bildirime tıklamak Nehir'i öne getirir.
- **Disk ön ayırma** (`fallocate`) ve indirme başında boş yer denetimi; yer yetmezse anlaşılır hata.
- **HTTP/2 desteği:** "Otomatik" protokolde sunucu bağlantı sayısını sınırlarsa (429/503) bağlantı kapatmak yerine HTTP/2'ye geçilir. Ayarlardan "Yalnızca HTTP/1.1" ya da "HTTP/2" seçilebilir. Kullanılan protokol indirme ayrıntılarında görünür.

### Düzeltildi
- Uygulama/bilgisayar kapanırken yarıda kalan indirmeler açılışta duraklatılmış kalıyordu; artık kendiliğinden sürer (bilerek duraklatılanlar duraklatılmış kalır).
- Paket, arayüzü gömülü dosyalardan sunmak yerine `localhost:5173`'e bağlanmaya çalışabiliyordu ("Could not connect to localhost").
- Ekleme penceresinde "Video kalitesi" alanı video seçili değilken de görünüyordu.

## [1.0.0]: 2026-10-13

İlk kararlı sürüm.

### Eklendi
- **İndirme motoru:** HTTP `Range` ile 1–32 parçalı indirme, kuyruk sonunda otomatik parça bölme, duraklat/devam, kalıcı durum, hız sınırı, 429/503 yönetimi, Range desteği olmayan sunucularda tek akışa geçiş.
- **Ağ dayanıklılığı:** Bağlantı kopunca "Ağ bekleniyor" durumu; sunucuya yeniden ulaşılınca ya da bilgisayar uykudan uyanınca otomatik devam.
- **Tarayıcı eklentisi** (Chrome, Brave, Edge, Chromium, Vivaldi, Opera, Firefox): indirme yakalama, çerez ve `Referer` aktarımı, video/HLS/DASH algılama, sağ tık menüsü, eklenti penceresi.
- **Videonun üstünde indirme düğmesi:** Video / MP3 menüsü, çözünürlük listesi (tahmini boyutlarla), gönderim bildirimi, çarpıyla geçici kapatma.
- **Video indirme:** `yt-dlp` ile 1000'den fazla site; ses+görüntü birleştirme; YouTube için `deno`; yedek medya adresleri; sayfa başlığıyla adlandırma.
- **MP3 olarak indirme.**
- **Masaüstü uygulaması** (Tauri 2): kategori kenar çubuğu, parça haritası, sistem tepsisi, pano izleme, bildirimler, çerçevesiz koyu pencere, Türkçe ve İngilizce (bilgisayar diline göre).
- **Otomatik düzen:** türe göre klasörler, yarım ve ara dosyalar için gizli çalışma klasörü, okunur dosya adları.
- **Güvenli yerel köprü** ve native messaging host (uygulama kapalıyken başlatma).
- **Ağ optimizasyonu paneli:** TCP/IP ayarlarını (BBR, `fq`, tampon üst sınırları, boşta yavaş başlangıç, MTU yoklama), ağ arayüzlerini (Wi-Fi/Ethernet sürücüsü, bağlantı durumu) ve VPN'in internet çıkışında olup olmadığını inceler. Önerileni yönetici onayıyla (polkit) uygular, yedekler ve tek tıkla geri alır. Wi-Fi güç tasarrufunu kapatma seçeneği.
- HTTP istemcisi yalnızca HTTP/1.1 kullanır (HTTP/2 tüm parçaları tek TCP bağlantısında çoğullayıp çok bağlantılı indirmeyi boşa çıkarırdı); dosya başına en çok 32 bağlantı.
- `.deb` paketi (kaldırılırken Nehir'in yazdığı ağ ayarlarını geri alır).

[1.1.0]: https://github.com/MustafaKemal0146/nehir/releases/tag/v1.1.0
[1.0.0]: https://github.com/MustafaKemal0146/nehir/releases/tag/v1.0.0
