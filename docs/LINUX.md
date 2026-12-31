# Linux · 2.1.0

## Kullanım

- Bir adres değiştiğinde satırdaki bağlantı simgesini kullan. Yeni adresi yapıştırabilir veya kaynak sayfayı açabilirsin. Kaynak sayfayı açınca beş dakika içinde aynı sayfadan aynı adla gelen ilk eklenti isteği bekleyen kayda yönelir. Tarayıcı yönlendiren sayfayı gizlerse elle yapıştır. Elle girilen adrese eski oturum başlıkları taşınmaz.
- İçerik uyuşmazsa Nehir yarım dosyayı korur. Oynat düğmesi ayrı bir kopyayı sıfırdan indirmeyi önerir. Aynı dosyanın farklı sunucularda farklı ETag alması da bu duruma yol açabilir.
- Ayarlar'da otomatik bağlantı seçimi için bir üst sınır belirle. Yeni profillerde bu sınır 32, ilk aşamada en çok 8 bağlantı açılır. Eski profillerde kaydedilmiş değer korunur.
- Sol menüden hız seç. Ayarlar'da son değeri koruyarak sınırı kapatabilirsin. Satırdaki dişli yalnızca o indirmeyi sınırlar. Her video için genel bütçenin eşzamanlı indirme sayısına bölünmüş payı ayrılır. Bu yüzden tek video tüm bütçeyi kullanmayabilir. Sınır değiştiğinde indirme aşamasındaki video işlemi yeniden başlatılır.
- Zamanlayıcıda seçilen günler hem başlama hem de durma için geçerlidir. Gece yarısını aşan bir program için durma gününü de seç. Uygulama açık olmalıdır. Uyku veya kapanış sırasında kaçan zamanlar telafi edilmez. Devam desteği bulunmayan dosyalar otomatik duraklatılmaz.
- Ekle penceresinde satır başına bir adres veya `https://example.org/dosya[01-20].zip` gibi bir kalıp kullan. Bir seferde en çok 500 adres eklenebilir. Eklenti penceresi açık sekmedeki ilk 500 farklı bağlantıyı gösterir.
- Site taraması HTTP ve HTTPS üzerinde genel IPv4 adreslerini destekler. Yönlendirmeleri takip etmez. En çok 30 sayfa, 60 istek, üç seviye, yanıt başına 1 MiB, toplam 8 MiB ve 90 saniye sınırı vardır. Başlangıçlar arasında en az yarım saniye bırakır. Tarayıcı oturumunu kullanmaz. Sonuçlardan seçilen adresler normal indirme kuyruğuna gider.

## Paket üretimi

Gereken araçlar Rust, Node.js, GTK 3, WebKitGTK 4.1, AppIndicator, dpkg-deb, rpmbuild, Python 3 ve OpenSSL 3. Yayın iş akışındaki Linux bağımlılıklarını kurduktan sonra depo kökünde çalıştır.

```sh
(cd ui && npm ci && npm run build)
node extension/build.mjs --zip
cargo build --release -p nehir-app -p nehir-host -p nehir-mcp
packaging/build-linux.sh
```

`dist/` altında Debian paketi, RPM ve sürüm ile mimariye bağlı PKGBUILD üretilir. Arch üzerinde RPM araçları yoksa `packaging/build-linux.sh --arch-only` kullanılabilir. Arch paketi için `cd dist` ile dizine geçip `makepkg -si` çalıştır. AUR'a gönderilecek .SRCINFO dosyasını `makepkg --printsrcinfo > .SRCINFO` ile üret. AUR'a gönderim otomatik yapılmaz.

İmzalı bir sürümü güvenilir depo kopyasından `packaging/install.sh v2.1.0` ile kur. Sürümün GitHub'da yayımlanmış olması gerekir. Ubuntu ve Debian için apt, Fedora ailesi için dnf, openSUSE için zypper, Arch için makepkg seçilir. Diğer dağıtımlar, NixOS ve musl sistemler Flatpak yoluna yönlendirilir. Bu sistemlerde Flatpak desteği ayrıca gerekir. Yalnızca x86_64 paketi üretilir. Seçimi indirme yapmadan görmek için komuta `--print-plan` ekle.

## Dağıtım denemeleri

2.0.0 öncesindeki 1.3.0 geliştirme derlemesinin x86_64 ikilisi Ubuntu 22.04 içinde derlendi. RPM Fedora 45 içinde üretildi. Yerel paketler ayrı Docker kapsayıcılarında, normal kullanıcı oturumu ve sanal X11 ekranıyla denendi. `tests/linux-package.sh` paket yöneticisiyle kurulum yapar, `ldd` çıktısını denetler, görünür Nehir penceresini ve yerel `/ping` yanıtını arar. Kaldırma sonrasında /usr ve /etc altında Nehir adı taşıyan dosyaları denetler. Kullanıcı ayarları, önbellekler ve boş dizinler bu kontrole dahil değildir.

| Dağıtım | Paket | Kuruldu | Açıldı | Not |
|---|---|---|---|---|
| Ubuntu 22.04 | deb | Evet | Evet | Eksik kitaplık yok, kaldırıldı |
| Ubuntu 24.04 | deb | Evet | Evet | Eksik kitaplık yok, kaldırıldı |
| Debian 12 | deb | Evet | Evet | Eksik kitaplık yok, kaldırıldı |
| Debian 13 | deb | Evet | Evet | Eksik kitaplık yok, kaldırıldı |
| Fedora 45 | rpm | Evet | Evet | Eksik kitaplık yok, kaldırıldı |
| openSUSE Tumbleweed | rpm | Evet | Evet | Eksik kitaplık yok, kaldırıldı |
| Arch Linux | PKGBUILD ile pkg.tar.zst | Evet | Evet | Eksik kitaplık yok, kaldırıldı |
| Arch Linux | Flatpak | Evet | Evet | Xvnc, ayrı kullanıcı dizini |
| Ubuntu 24.04 | Flatpak | Evet | Evet | Bubblewrap içinde Ubuntu dosya sistemi ve Xvfb |

Docker içindeki yerel paket testlerinde iç içe kullanıcı ad alanları kısıtlı olduğu için WebKit yalıtımı yalnızca test sürecinde kapatıldı. İki Flatpak denemesi aynı makinenin çekirdeğini ve GNOME 50 çalışma ortamını kullandı. Tepsi, Wayland, uyku ve gerçek tarayıcı oturumu bu denemelerde sınanmadı.

### Flatpak

GNOME Platform 50 ve Flatpak kurulu bir sistemde `packaging/build-flatpak.sh` ile paketi üret. Çalışma ortamı için Flathub kullanılır. Yerel paketi şu şekilde kurup açabilirsin.

```sh
flatpak install --user --bundle dist/nehir-2.1.0-x86_64.flatpak
flatpak run org.nehir.app
```

Dosya erişimi uygulamanın kendi alanı ve kullanıcının standart İndirilenler diziniyle sınırlıdır. Tarayıcı eklentisinin yerel bağlantısı için önce Nehir'i aç. Tarayıcıdan otomatik başlatma, oturum açılışında çalıştırma, ağ optimizasyonu, uyutma, kapatma, tepsi ve uygulama içinden paket kurulumu desteklenmez. Bazı ayarlar arayüzde görünebilir. Pencereyi kapatınca uygulama çıkar. Ana sistemde kurulu video araçları yalıtılmış ortamda kullanılamaz. Yeni sürüm için yeni Flatpak dosyasını kur.

## İmza ve yükseltme

Sürüm iş akışı, sürüm etiketi ve Cargo.toml eşleştiğinde paketleri GitHub Actions üzerinde oluşturur. İmzalama anahtarı tanımlı değilse dosyaları taslak sürüme ekler. Yayın için dosyaları doğrula, SHA-256 listesini yerelde Ed25519 ile imzala ve listeyle imzayı taslağa ekle. Otomatik imzalama isteğe bağlıdır. GitHub Actions ortamına PEM biçimindeki özel anahtarı `NEHIR_RELEASE_KEY` sırrı olarak sağla. Anahtarı depoya koyma. İmza, depodaki `packaging/release.pub` ile doğrulanmadan yayın adımı çalışmaz.

Uygulama otomatik denetimi açılışta en fazla günde bir yapar. Ayarlar'dan elle de çalıştırılabilir. İmzalı kurulum, dpkg, rpm ya da pacman tarafından yönetilen /usr/bin/nehir için ve ~/.local/opt altındaki kullanıcı kurulumu için etkindir. Kullanıcı kurulumunda `-local.tar.gz` arşivi doğrulanır ve dosyalar yetki istemeden değiştirilir; önceki program `nehir.old` olarak kalır. Aşağıdaki yardımcı yalnızca paket kurulumlarında kullanılır. Program paketi önce normal kullanıcıyla doğrular, çalışan indirmeleri sıraya döndürür ve kayıtların sürüm etiketli yedeklerini kendi dizinlerine yazar. pkexec ile başlatılan yardımcı standart girdiden özel geçici dizinine aldığı kopyayı yeniden doğrular. Paket adı, mimari ve sürüm kontrol edilir. Başarıda uygulama yeniden başlar. Kurulum hatasında mevcut süreç kuyruğu sürdürür. Paket yöneticisinin yaptığı sistem değişiklikleri için otomatik geri alma yoktur.

Chrome için mevcut kimlikle eşleşen ayrı anahtar gerekir. Anahtar varsa `NEHIR_CHROME_KEY` sırrı olarak tanımlanabilir veya paketlemeden önce `packaging/pack-chrome.sh /güvenli/dizin/chrome.pem` çalıştırılabilir. Anahtar yoksa paket, açılmış eklenti dizinlerini içerir. Firefox için dağıtımdan önce harici imza gerekir.

## Testler

```sh
cargo test --workspace
CONNS=8,0,0,8 cargo test -p nehir-core --test throughput -- --ignored --nocapture
node tests/ui.mjs
python3 tests/linux.py
```

Ölçümde 0 otomatik modu ifade eder. Yerel ağ döngüsü disk ve işlemci maliyetini gösterir. Gerçek hat kapasitesi veya uzak sunucunun sınırı hakkında sonuç vermez.
