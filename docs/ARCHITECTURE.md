# Mimari

Nehir üç parçadan oluşur: **çekirdek** (indirme mantığının tamamı), **masaüstü kabuğu** (pencere, tepsi) ve **tarayıcı eklentisi**.

```
┌───────────────────────── Tarayıcı ─────────────────────────┐
│ eklenti (MV3)                                              │
│  • downloads API: indirmeyi yakalar, iptal eder, devreder  │
│  • webRequest: sayfadaki video/HLS/DASH adreslerini bulur  │
│  • içerik betiği: videonun üstündeki düğme                 │
└───────────────┬──────────────────────────┬─────────────────┘
        HTTP (127.0.0.1:48213)      Native messaging (yalnızca "uygulamayı başlat")
                │                          │
┌───────────────▼──────────────┐   ┌───────▼────────┐
│ nehir-app (Tauri 2)          │   │ nehir-host     │
│  pencere · tepsi · pano      │   │ uygulamayı     │
│  ┌────────────────────────┐  │   │ arka planda    │
│  │ nehir-core             │  │   │ başlatır       │
│  │  bridge · manager      │  │   └────────────────┘
│  │  engine · video · ...  │  │
│  └────────────────────────┘  │
└──────────────────────────────┘
```

## Çalışma alanı

| Klasör | Görev |
|---|---|
| `crates/nehir-core` | Motor, yönetici, köprü, yt-dlp sarmalayıcısı, ayarlar. Arayüzden bağımsız; testlerin çoğu burada. |
| `crates/nehir-app` | Tauri kabuğu: komutlar, sistem tepsisi, pano izleme, bildirim, tek örnek, çerçevesiz pencere. |
| `crates/nehir-host` | Native messaging host. Tarayıcı, uygulama kapalıyken bununla uygulamayı başlatır. |
| `crates/nehir-daemon` | Arayüzsüz sürüm (sunucu kullanımı ve testler). |
| `ui/`, `ui-modern/`, `ui-renkli/`, `ui-yeni/` | Sade, Modern (varsayılan), Renkli ve 98 modu tek Vite derlemesinde paketlenir. Ortak geçişi `ui/public/gecis.js` yönetir. Tauri dışında örnek veriler kullanılır. |
| `extension/` | MV3 tarayıcı eklentisi. `build.mjs` Chrome ve Firefox paketlerini üretir; sürümü `Cargo.toml`'dan alır. |
| `packaging/` | `.deb` üretimi ve masaüstü girdisi. |

## İndirme motoru (`engine.rs`)

1. İlk istek `Range: bytes=0-` ile veri taşır. Sunucu 200 döndürürse aynı yanıt tek akışta okunur.
2. **Plan:** Dosya, en çok `max_connections` parçaya (parça başına en az 512 KB) bölünür; dosya baştan ayrılır.
3. **İşçiler:** Her işçi ortak kuyruktan bir parça alır ve kendi `Range` isteğini açar. Veri 256 KB'lık tamponla `pwrite` ile yazılır.
4. **Parça bölme:** Kuyruk boşalınca boşta kalan işçi, en çok baytı kalan parçayı ikiye bölüp yarısını devralır. Bitişe doğru hız düşmez.
5. **Hata yönetimi:** 429/503 gelirse işçi sayısı azalır ve bekleme artar. Sunucu Range'i yok sayarsa (`200` dönerse) tek akışa geçilir. Ağ hataları sınırlı sayıda yeniden denenir.
6. **Devam:** Parça durumu (`start/end/received`) ilerleme bildirimleriyle dışarı verilir, yönetici bunu diske yazar.
Her 206 yanıtında aralık, toplam boyut, kaydedilmiş ETag ve tarih karşılaştırılır. Güçlü doğrulayıcı yoksa veya adres yenilendiyse yazılmış her parçanın son 64 KiB bölümü diskle karşılaştırılır. Bu örnekleme tüm dosyanın özeti kadar güçlü değildir.
Geçici (yeniden denenebilir) ve kalıcı hatalar ayrılır (`EngineError::is_transient`): bağlantı kopması, zaman aşımı, 408/425/429/5xx geçicidir; 403/404/410 ya da disk hatası kalıcıdır.

## Yönetici (`manager.rs`)

Durumlar: `queued → probing → downloading → (processing) → completed`, ayrıca `paused`, `waiting`, `failed`, `cancelled`.

- **Kuyruk:** Aynı anda en çok `max_concurrent` indirme çalışır.
- **Ağ bekleme:** Geçici bir hata indirmeyi `waiting`'e alır. Arka plandaki bir döngü, sunucuya TCP ile ulaşılabildiğinde (ve bilgisayar uykudan uyandığında) indirmeyi sürdürür. Ardışık bekleme sürelerinde üstel geri çekilme uygulanır; ilerleme olursa sayaç sıfırlanır.
- **Yedek adresler:** Bir video sayfası yt-dlp ile indirilemezse, eklentinin sayfada bulduğu medya adresleri sırayla denenir.
- **Kalıcılık:** Kayıtlar `downloads.json` içinde (0600) atomik olarak yazılır.
- **Adlandırma:** Dosya adı sırasıyla: açık ad → sayfa başlığı ipucu (algılanan medya) → `Content-Disposition` → URL. Çakışmada `ad (1).uzantı`.
- **Gizli çalışma klasörü:** Yarım dosyalar ve yt-dlp'nin ara dosyaları (`.f137.mp4`, `.f140.m4a`) indirme klasöründeki `.nehir-tmp/` içinde tutulur; bitince yalnızca son dosya görünür.

## Köprü (`bridge.rs`)

`127.0.0.1` üzerinde küçük bir HTTP API:

| Uç nokta | Görev |
|---|---|
| `GET /ping` | Uygulama durumu, yt-dlp var mı, yakalanacak uzantılar, uygulama dili |
| `GET /downloads` | İndirme listesi (rozet ve eklenti penceresi için) |
| `POST /download` | Yeni indirme: `url`, `filename`, `referer`, `userAgent`, `cookies`, `kind`, `quality`, `titleHint`, `fallbackUrls` |
| `POST /action` | `pause`, `resume`, `cancel`, `remove` |
| `POST /formats` | yt-dlp'den bir videonun çözünürlüklerini ve tahmini boyutlarını ister |

Erişim kuralları için [SECURITY.md](../SECURITY.md) ve README'deki *Güvenlik* bölümüne bakın.

## Video (`video.rs`)

yt-dlp süreci ayrı bir süreç grubunda çalıştırılır; çıkışı doğrudan izlenir (YouTube için başlatılan `deno` alt süreci boruları açık tutsa bile iş biter). Ara dosyalar çalışma klasörüne, bitmiş dosya indirme klasörüne yazılır (`-P temp:` / `-P home:`). Bitince ad temizlenir (`[video-id]` soneki ve tam genişlikli karakterler atılır).

## Ağ ayarları (`nettune.rs`, `packaging/nehir-nettune`)

- **İnceleme (salt okunur):** `/proc/sys/net/...` ve `/sys/class/net/...` okunur; her ayar için "şu an / önerilen / yeterli mi" hesaplanır. Arayüzler (Wi-Fi/Ethernet/VPN), sürücü adı, MTU ve varsayılan rotanın hangi arayüzden geçtiği (`/proc/net/route`) bulunur.
- **Uygulama:** Yalnızca kullanıcı onayıyla, `pkexec /usr/lib/nehir/nehir-nettune apply|revert tcp [wifi]` çağrılır. Yardımcı betik argümanı komut olarak çalıştırmaz; yalnızca `tcp` ve `wifi` kabul eder, sabit ayarları yazar ve özgün değerleri `/var/lib/nehir/nettune-backup.conf` dosyasına yedekler. polkit eylemi: `org.nehir.nettune`.
- **Test:** Yardımcı, sahte bir kök dizin ve sahte `sysctl` ile sınanır (`tests/nettune_helper.rs`); gerçek sistem ayarlarına dokunulmaz.
- **HTTP istemcisi:** varsayılan olarak HTTP/1.1. HTTP/2 tüm `Range` isteklerini tek TCP bağlantısında çoğullayacağı için çok bağlantılı indirmenin faydasını azaltır. Ancak sunucu bağlantı sayısını sınırlıyorsa (429/503) motor, işçi sayısını düşürmeden önce ikinci bir istemciyle HTTP/2'ye geçer (ALPN ile anlaşılır; sunucu desteklemiyorsa HTTP/1.1 kalır). Ayarlarda "Yalnızca HTTP/1.1" ve "HTTP/2" de seçilebilir.
- **Disk:** parça planı varsa dosya `fallocate` ile baştan ayrılır; ilk yanıttan sonra `statvfs` ile boş yer denetlenir (`disk_full:<gereken>:<boş>` hatası).
- **Doğrulama** (`checksum.rs`): MD5 / SHA-1 / SHA-256 / SHA-512; beklenen özet varsa dosya tamamlanınca `Processing` + `stage=verifying` aşamasında hesaplanır. Eklenti özeti sayfadan ya da `SHA256SUMS` bağlantısından bulur.

## Platform katmanı (`platform.rs`)

İşletim sistemine bağlı işlemler `nehir-core/src/platform.rs` içindedir.

| İş | Linux |
|---|---|
| Konumlu yazma (`write_all_at`) | `pwrite` |
| Yer ayırma ve boş alan | `fallocate`, `statvfs` |
| Süreç ağacı (`ProcessTree`) | süreç grubu, `kill(-pid)` |
| Dosya/klasör açma | `xdg-open` |
| Uyut / kapat | `systemctl` |
| Otomatik başlatma | `~/.config/autostart/*.desktop` |
| Native messaging | tarayıcı klasörlerine manifest |
| Gizli çalışma klasörü | baştaki nokta |
| Dosya adı kuralları | yol ayracı, kontrol karakteri |
| Sistem dili | `LC_*` / `LANG` |
| Ağ optimizasyonu | `nettune` |



## Veri konumları

| Ne | Linux |
|---|---|
| Ayarlar | `~/.config/nehir/settings.json` |
| İndirme kayıtları | `~/.local/share/nehir/downloads.json` |
| yt-dlp, deno, ffmpeg | `~/.local/share/nehir/bin/` |
| Ağ ayarı yedeği (uygulanırsa) | `/var/lib/nehir/nettune-backup.conf` |
| Native messaging manifestleri | tarayıcıların `NativeMessagingHosts/` klasörleri (uygulama açılışta yazar) ve `.deb` ile `/etc/...` |



## Testler

`cargo test` motoru yerel bir sunucuya karşı sınar: çok parçalı indirme, Range desteği olmayan sunucu, Range'i yalan söyleyen sunucu, 503 kısıtlaması, duraklat/devam, hız sınırı; yöneticiyi (kuyruk, kalıcılık, iptal, ağ bekleme ve otomatik sürdürme, adlandırma, gizli klasör) ve köprünün erişim kurallarını doğrular. Eklenti, gerçek Chromium'da uçtan uca denenir.
