# Nehir MCP Sunucu Rehberi

Nehir, masaüstü arayüzünü açmadan çalışan hafif bir **Model Context Protocol (MCP)** sunucusu (`nehir-mcp`) içerir. **Claude Code**, **OpenAI Codex CLI**, **Google Antigravity CLI (`agy`)** ve **Gemini CLI** gibi yapay zekâ ajanları bu sunucu üzerinden web sayfalarından görsel toplayabilir, temiz ekran görüntüleri alabilir, zaman damgalı storyboard ve altyazılarla videoları inceleyebilir, doğru kesitler çıkarabilir ve kaynak manifesti oluşturabilir.

## Mimari ve Güvenlik

- **Sıfır arayüz yükü**: `nehir-mcp` bağımsız bir Rust ikilisidir (`nehir mcp ...` doğrudan GTK/WebKit yüklemeden onu çalıştırır).
- **Tek çekirdek, izole durum**: Paralel HTTP indirme, kuyruk, yeniden deneme ve `yt-dlp` için `nehir-core` yeniden kullanılır. Ajan geçmişi ve önbellek `~/.local/share/nehir/mcp/` altında süreçler arası dosya kilidi (`fs2`) ve atomik yazma (`0600`) ile ayrı tutulur.
- **Sıkı klasör sınırı**: Ajanlar yalnızca `download_dir` ve kullanıcının açıkça onayladığı klasörlere (`Ayarlar → Yapay Zekâ / MCP`, `--allow-dir` veya `NEHIR_MCP_ALLOWED_DIRS`) yazabilir. MCP `roots/list` tek başına otomatik izin olarak **kabul edilmez**.
- **Çerez izolasyonu**: Tarayıcı çerezleri ve kişisel oturumlar (`~/.local/share/nehir/cookies/`) MCP sunucusuna tamamen kapalıdır.
- **SSRF koruması**: HTTP istekleri, yönlendirmeler ve headless Chromium CDP istekleri `file://`, loopback, özel IP aralıkları (`10/8`, `172.16/12`, `192.168/16`), metadata (`169.254.169.254`) ve özel IPv6 adreslerini varsayılan olarak engeller (`--allow-localhost` verilmedikçe).
- **Üzerine yazmama koruması**: `overwrite: true` verilmedikçe mevcut dosyalar ezilmez.
- **Az token tüketimi**: Araçlar base64 yerine dosya yolu ve kısa JSON metadata döndürür. Listeler sayfalanır (`limit`, `offset`), storyboard varsayılan olarak düşük boyutlu JPEG üretir.

## Hızlı Kurulum

```bash
nehir mcp install claude     # Claude Code (~/.claude.json)
nehir mcp install codex      # OpenAI Codex CLI (~/.codex/config.toml)
nehir mcp install agy        # Google Antigravity CLI (~/.gemini/config/mcp_config.json)
nehir mcp install gemini     # Gemini CLI (~/.gemini/settings.json)
nehir mcp install all        # Kurulu tüm ajanlara bağla

nehir mcp status             # Bağlantı durumunu göster
nehir mcp doctor             # yt-dlp, ffmpeg, ffprobe, deno, chromium ve izin kontrolü
nehir mcp uninstall claude   # Diğer sunuculara dokunmadan kaldır
```

Proje kapsamlı kurulum için `--scope project`, ek klasör yetkilendirmek için `--allow-dir /proje/yolu` ekleyin.

Ayrıca **Nehir → Ayarlar → Yapay Zekâ / MCP** bölümünden tek tıkla bağlantı kurabilir ve **Ajan İndirmeleri** ekranından tüm ajan işlemlerini izleyebilirsiniz.

## Örnek Yapılandırmalar

### Claude Code (`~/.claude.json` veya `.mcp.json`)
```json
{
  "mcpServers": {
    "nehir": {
      "command": "nehir-mcp",
      "args": ["--allow-dir", "/home/kullanici/projeler/video"]
    }
  }
}
```
CLI: `claude mcp add -s user nehir -- nehir-mcp`

### OpenAI Codex CLI (`~/.codex/config.toml`)
```toml
[mcp_servers.nehir]
command = "nehir-mcp"
args = ["--allow-dir", "/home/kullanici/projeler/video"]
```
CLI: `codex mcp add nehir -- nehir-mcp`

### Google Antigravity CLI (`~/.gemini/config/mcp_config.json`)
```json
{
  "mcpServers": {
    "nehir": {
      "command": "nehir-mcp",
      "args": []
    }
  }
}
```
CLI: `agy mcp add nehir nehir-mcp`

### Gemini CLI (`~/.gemini/settings.json`)
```json
{
  "mcpServers": {
    "nehir": {
      "command": "nehir-mcp",
      "args": []
    }
  }
}
```
CLI: `gemini mcp add -s user nehir nehir-mcp`

### Opsiyonel Yerel Streamable HTTP Modu
Varsayılan ve önerilen yöntem `stdio`'dur. Yerel HTTP istemcileri için:
```bash
nehir mcp serve --http 127.0.0.1:48214
```
Yalnızca loopback adresine bağlanır ve üretilen `Authorization: Bearer <token>` bilgisini `stderr`'e yazar.

## Araç Listesi (20)

| Kategori | Araç | Açıklama |
|---|---|---|
| Keşif | `collect_page_media` | Tek çağrıda başlık, açıklama, görseller, videolar, bağlantılar ve opsiyonel ekran görüntüsü |
| Keşif | `list_page_images` | Yüksek çözünürlük bulma, doğal piksel doğrulama, oran/format filtresi, sayfalama |
| Keşif | `list_page_videos` | Gömülü oynatıcılar, HLS/DASH akışları ve `yt-dlp` bilgisi |
| Keşif | `search_videos` | YouTube’da kelimeyle arama (adres, başlık, kanal, süre); bir şey indirmez |
| Keşif | `get_media_info` | Uzak URL veya yetkili yerel dosya analizi |
| İndirme | `download_video` | Nehir + `yt-dlp` ile video indirme (`wait=true|false`, önbellekli) |
| İndirme | `download_audio` | Ses çıkarma (`mp3`, `wav`, `flac`, `m4a`) |
| İndirme | `download_video_segment` | Tüm videoyu indirmeden `[start_sec, end_sec]` aralığını indirir |
| İndirme | `download_image` | Tekil/toplu indirme, doğal boyut doğrulama, algısal yinelenen ayıklama, dönüştürme |
| İndirme | `download_file` | Nehir'in 32 bağlantılı paralel HTTP motoru ile genel dosya indirme |
| Ekran Görüntüsü | `screenshot_webpage` | Tembel headless Chromium (`1080p`/`4k`/`mobile`/`social`, açık/koyu tema, `clean`) |
| Ekran Görüntüsü | `screenshot_element` | CSS seçici veya görünür metin bölgesi yakalama |
| Video Önizleme | `extract_storyboard` | `3x3`/`4x4`/`5x5` zaman damgalı önizleme ızgarası (`uniform`/`scenes`, aralık yakınlaştırma) |
| Video Önizleme | `detect_scenes` | FFmpeg görsel sahne değişimi zaman damgaları |
| Video Önizleme | `get_subtitles` | Tekrarları temizlenmiş `json`, `srt` veya düz metin altyazılar |
| İşleme | `extract_video_frame` | Tekil veya çoklu video karesi çıkarma |
| İşleme | `trim_video` | Hassas (re-encode) veya hızlı (`stream copy`) kesme |
| İşleme | `convert_media` | FFmpeg presetleri (`edit_friendly`, `compact`, `lossless`) ve görsel dönüşümü |
| Kuyruk | `get_download_status` | Asenkron görevlerin anlık ilerleme ve hız bilgisi |
| Kuyruk | `list_downloads` | Eş zamanlı MCP geçmişinden filtreli/sayfalı liste |
| Kuyruk | `cancel_download` | Görevi ve alt süreç grubunu iptal eder |

## Agent Skill

Ajanlara Nehir araçlarını düşük token ve keşif-öncelikli sırayla kullanmayı öğretmek için [`skills/nehir/SKILL.md`](../skills/nehir/SKILL.md) dosyasını kullanabilirsiniz.

## Kaynak Manifesti

Medya üreten araçlarda `write_manifest: true` parametresi verildiğinde kaynak URL, başlık, boyut, çözünürlük, süre, SHA-256 ve ajan adı `<output_dir>/nehir-manifest.json` dosyasına eklenir.
