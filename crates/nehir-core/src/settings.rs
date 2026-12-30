use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 48213;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub download_dir: PathBuf,
    /// İndirmeleri kategoriye göre alt klasörlere koy (Videolar, Belgeler…).
    pub categorize: bool,
    /// Tek dosya için paralel bağlantı sayısı (1–32).
    pub max_connections: u32,
    /// Aynı anda çalışan indirme sayısı.
    pub max_concurrent: u32,
    /// Genel hız sınırı, KB/sn. 0 = sınırsız.
    pub speed_limit_kbps: u64,
    pub speed_enabled: bool,
    pub automatic_connections: bool,
    pub auto_update: bool,
    pub skipped_version: String,
    pub last_check: u64,
    pub timer: Option<Timer>,
    pub port: u16,
    /// Eklentinin yakalayacağı uzantılar. Boş liste = hepsi.
    pub capture_extensions: Vec<String>,
    /// "auto" | "tr" | "en"
    pub language: String,
    pub monitor_clipboard: bool,
    pub notifications: bool,
    pub ytdlp_path: String,
    /// "best" | "2160" | "1440" | "1080" | "720" | "480" | "audio"
    pub video_quality: String,
    /// Bitince tepsiye küçül / kapatınca arka planda çalışmaya devam et.
    pub close_to_tray: bool,
    pub autostart: bool,
    /// Yakalama listesi sürümü: eski ayar dosyalarına yeni varsayılanları (m3u8, mpd) bir kez ekler.
    /// Alan eksikse 0 sayılır (struct varsayılanı değil), böylece eski dosyalar taşınır.
    #[serde(default = "zero")]
    pub list_version: u32,
    /// "auto": HTTP/1.1 ile çok bağlantı, sunucu sınırlarsa HTTP/2'ye geç · "http1" · "http2".
    pub http_version: String,
    /// İlk açılış sihirbazı tamamlandı mı?
    pub onboarded: bool,
    /// MCP ajanlarının yazmasına izin verilen ek klasörler.
    pub mcp_allowed_dirs: Vec<PathBuf>,
    /// Özel Chromium/Chrome yürütülebilir dosya yolu (boş = otomatik bul).
    pub chromium_path: String,
    /// Opsiyonel yerel MCP Streamable HTTP portu.
    pub mcp_http_port: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            download_dir: crate::util::default_download_dir(),
            categorize: true,
            max_connections: 32,
            max_concurrent: 3,
            speed_limit_kbps: 0,
            speed_enabled: true,
            automatic_connections: true,
            auto_update: true,
            skipped_version: String::new(),
            last_check: 0,
            timer: None,
            port: DEFAULT_PORT,
            capture_extensions: default_capture_extensions(),
            language: "auto".into(),
            monitor_clipboard: true,
            notifications: true,
            ytdlp_path: String::new(),
            video_quality: "best".into(),
            close_to_tray: true,
            autostart: false,
            list_version: 2,
            http_version: "auto".into(),
            onboarded: false,
            mcp_allowed_dirs: Vec::new(),
            chromium_path: String::new(),
            mcp_http_port: 48214,
        }
    }
}

fn zero() -> u32 {
    0
}

pub fn default_capture_extensions() -> Vec<String> {
    "zip rar 7z tar gz xz bz2 zst tgz iso img deb rpm appimage exe msi apk dmg run jar bin \
     pdf doc docx xls xlsx ppt pptx epub odt ods \
     mp4 mkv avi mov webm m4v flv wmv mpg mpeg ts mp3 flac wav m4a ogg opus aac torrent m3u8 mpd"
        .split_whitespace()
        .map(String::from)
        .collect()
}

impl Settings {
    pub fn limit(&self) -> u64 {
        if self.speed_enabled {
            self.speed_limit_kbps.saturating_mul(1024)
        } else {
            0
        }
    }

    /// Arayüz dili: ayar "auto" ise bilgisayarın diline göre ("tr" ya da "en").
    pub fn resolved_language(&self) -> &'static str {
        match self.language.as_str() {
            "tr" => "tr",
            "en" => "en",
            _ => crate::util::system_language(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?, 0o600)
    }

    pub fn sanitized(mut self) -> Settings {
        if self.list_version < 2 {
            for e in ["m3u8", "mpd"] {
                self.capture_extensions.push(e.to_string());
            }
            self.list_version = 2;
        }
        if !matches!(self.http_version.as_str(), "http1" | "http2") {
            self.http_version = "auto".into();
        }
        if !matches!(self.language.as_str(), "tr" | "en") {
            self.language = "auto".into();
        }
        self.max_connections = self.max_connections.clamp(1, 32);
        self.max_concurrent = self.max_concurrent.clamp(1, 10);
        self.port = self.port.clamp(1024, 65535);
        for e in &mut self.capture_extensions {
            *e = e.trim().trim_start_matches('.').to_ascii_lowercase();
        }
        self.capture_extensions.retain(|e| !e.is_empty());
        self.capture_extensions.sort();
        self.capture_extensions.dedup();
        if self.download_dir.as_os_str().is_empty() {
            self.download_dir = crate::util::default_download_dir();
        }
        self.mcp_http_port = self.mcp_http_port.clamp(1024, 65535);
        self.mcp_allowed_dirs.retain(|p| !p.as_os_str().is_empty());
        self.mcp_allowed_dirs.sort();
        self.mcp_allowed_dirs.dedup();
        self.chromium_path = self.chromium_path.trim().to_string();
        self
    }
}

/// Yarı yazılmış dosya bırakmamak için geçici dosyaya yazıp yeniden adlandırır.
pub fn write_atomic(path: &Path, data: &[u8], mode: u32) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension(uuid::Uuid::new_v4().to_string());
    let mut f = std::fs::OpenOptions::new().create_new(true).write(true).mode(mode).open(&tmp)?;
    let result = (|| {
        f.write_all(data)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)?;
        if let Some(parent) = path.parent() {
            std::fs::File::open(parent)?.sync_all()?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

pub fn read_state<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    let data = match std::fs::read(path) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() => return Ok(T::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    serde_json::from_slice(&data).map_err(|e| {
        let backup = path.with_extension(format!("{}.{}.bak", env!("CARGO_PKG_VERSION"), uuid::Uuid::new_v4()));
        let result = write_atomic(&backup, &data, 0o600)
            .map(|_| backup.display().to_string())
            .unwrap_or_else(|err| err.to_string());
        format!("{}: {e}\n{result}", path.display())
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    pub days: Vec<u8>,
    pub start: String,
    pub stop: String,
    pub ids: Vec<uuid::Uuid>,
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl Paths {
    pub fn default_dirs() -> Paths {
        let data = dirs::data_dir();
        Paths {
            config_dir: dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("nehir"),
            data_dir: data.unwrap_or_else(|| PathBuf::from(".")).join("nehir"),
        }
    }
    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }
    pub fn downloads_file(&self) -> PathBuf {
        self.data_dir.join("downloads.json")
    }
    pub fn bin_dir(&self) -> PathBuf {
        self.data_dir.join("bin")
    }
    pub fn cookies_dir(&self) -> PathBuf {
        self.data_dir.join("cookies")
    }
    pub fn mcp_dir(&self) -> PathBuf {
        self.data_dir.join("mcp")
    }
    pub fn mcp_history_file(&self) -> PathBuf {
        self.mcp_dir().join("history.json")
    }
    pub fn mcp_cache_file(&self) -> PathBuf {
        self.mcp_dir().join("cache.json")
    }
    pub fn mcp_lock_file(&self) -> PathBuf {
        self.mcp_dir().join("store.lock")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_resolution() {
        let mut s = Settings::default();
        assert_eq!(s.language, "auto");
        s.language = "tr".into();
        assert_eq!(s.resolved_language(), "tr");
        s.language = "en".into();
        assert_eq!(s.resolved_language(), "en");
        s.language = "xx".into();
        assert_eq!(s.sanitized().language, "auto");
    }

    #[test]
    fn old_settings_files_get_stream_extensions_once() {
        let old: Settings = serde_json::from_str(r#"{"capture_extensions":["zip"]}"#).unwrap();
        assert_eq!(old.list_version, 0);
        let migrated = old.sanitized();
        assert!(migrated.capture_extensions.contains(&"m3u8".to_string()) && migrated.capture_extensions.contains(&"mpd".to_string()));
        assert_eq!(migrated.list_version, 2);
        // Kullanıcı sonradan çıkarırsa tekrar eklenmez.
        let mut again = migrated.clone();
        again.capture_extensions.retain(|e| e != "m3u8");
        assert!(!again.sanitized().capture_extensions.contains(&"m3u8".to_string()));
    }
}

impl Timer {
    pub fn action(&self, day: u8, time: &str) -> Option<bool> {
        if !self.days.contains(&day) {
            return None;
        }
        if self.stop == time {
            Some(false)
        } else if self.start == time {
            Some(true)
        } else {
            None
        }
    }
}

#[test]
fn schedule_respects_days_and_skips_missed_times() {
    let t = Timer {
        days: vec![1],
        start: "06:00".into(),
        stop: "09:30".into(),
        ids: vec![],
    };
    assert_eq!(t.action(1, "06:00"), Some(true));
    assert_eq!(t.action(1, "09:30"), Some(false));
    assert_eq!(t.action(1, "06:01"), None);
    assert_eq!(t.action(2, "06:00"), None);
}
