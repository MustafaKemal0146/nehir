//! Çok bağlantılı (HTTP Range) indirme motoru.
//!
//! Tasarım:
//! * Dosya parçalara bölünür; her parça `Segment { start, end, received }` ile izlenir.
//! * `segment_count` kadar işçi, ortak bir kuyruktan parça çeker. Kuyruk boşalınca boşta kalan
//!   işçi, en çok baytı kalan parçayı ikiye bölüp yarısını devralır (kuyruk sonu hızlanır).
//! * Sunucu 429/503 verirse işçi sayısı düşer, bekleme artar. Range yok sayılırsa tek akışa geçilir.
//! * Parça durumu her ilerleme bildiriminde dışarı verilir; çağıran bunu diske yazarak devam etmeyi sağlar.
//! * "Otomatik" protokolde HTTP/1.1 ile çok bağlantı açılır. Sunucu bağlantı sayısını sınırlarsa (429/503)
//!   bağlantı kapatmak yerine önce HTTP/2'ye geçilir: parçalar tek bağlantıda ayrı akışlar olarak sürer.
//! * Dosyanın yeri baştan ayrılır (fallocate): parçalanma azalır, yer yetmezse indirme başında anlaşılır.

use crate::model::Segment;
use futures_util::StreamExt;
use reqwest::{header, Client, StatusCode};
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const FLUSH_BYTES: usize = 256 * 1024;
pub const DEFAULT_MAX_ATTEMPTS: u32 = 12;
const STALL_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("Sunucu HTTP {0} döndürdü")]
    Http(u16),
    /// Bağlantı koptu / zaman aşımı: ağ geri gelince devam edilebilir.
    #[error("{0}")]
    Interrupted(String),
    #[error("Ağ hatası: {0}")]
    Request(#[from] reqwest::Error),
    #[error("Disk hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Msg(String),
}

#[derive(Debug, Clone, Default)]
pub struct ProbeInfo {
    pub total: Option<u64>,
    pub ranges: bool,
    pub file_name: Option<String>,
    pub content_type: Option<String>,
}

/// Bant genişliği sınırlayıcı (tüm indirmeler arasında paylaşılır). 0 = sınırsız.
#[derive(Debug)]
pub struct SpeedLimit {
    bytes_per_sec: AtomicU64,
    next: Mutex<Instant>,
}

impl SpeedLimit {
    pub fn new(bytes_per_sec: u64) -> Arc<Self> {
        Arc::new(Self {
            bytes_per_sec: AtomicU64::new(bytes_per_sec),
            next: Mutex::new(Instant::now()),
        })
    }
    pub fn set(&self, bytes_per_sec: u64) {
        if self.bytes_per_sec.swap(bytes_per_sec, Ordering::Relaxed) != bytes_per_sec {
            *self.next.lock().unwrap() = Instant::now();
        }
    }
    async fn acquire(&self, n: usize) {
        let limit = self.bytes_per_sec.load(Ordering::Relaxed);
        if limit == 0 {
            return;
        }
        let wait = {
            let mut next = self.next.lock().unwrap();
            let now = Instant::now();
            let start = (*next).max(now);
            *next = start + Duration::from_secs_f64(n as f64 / limit as f64);
            start.saturating_duration_since(now)
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }
}

impl EngineError {
    /// Ağ/sunucu kaynaklı, sonra tekrar denenirse düzelebilecek hata mı? (Disk hatası, 403/404 gibi kalıcı hatalar değil.)
    pub fn is_transient(&self) -> bool {
        match self {
            EngineError::Http(c) => matches!(*c, 408 | 425 | 429 | 500..=599),
            EngineError::Interrupted(_) => true,
            EngineError::Request(e) => !(e.is_builder() || e.is_redirect()),
            EngineError::Io(_) | EngineError::Msg(_) => false,
        }
    }
}

pub struct Config {
    pub url: String,
    /// Cookie, Referer, User-Agent vb. (Accept-Encoding ve Range motor tarafından eklenir).
    pub headers: Vec<(String, String)>,
    pub part_path: PathBuf,
    /// Aynı anda açık bağlantı üst sınırı.
    pub max_connections: u32,
    pub min_segment_size: u64,
    /// Başlangıç planı. Boşsa Range kullanılmadan tek akışla indirilir.
    pub segments: Vec<Segment>,
    pub total: Option<u64>,
    /// `true`: parça dosyası zaten var, devam et. `false`: yeni dosya oluştur ve boyutunu ayır.
    pub resume: bool,
    pub limiter: Arc<SpeedLimit>,
    /// Bir parça için art arda en çok kaç deneme yapılacağı (varsayılan 12).
    pub max_attempts: u32,
    /// Bekleme sürelerinin çarpanı (1.0 normal; testlerde küçültülür).
    pub backoff_scale: f64,
    /// Sunucu bağlantı sayısını sınırlarsa geçilecek istemci (HTTP/2; "otomatik" protokolde verilir).
    pub fallback_client: Option<Client>,
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub received: u64,
    pub segments: Vec<Segment>,
    /// Son yanıtın protokolü: 0 bilinmiyor, 1 HTTP/1.x, 2 HTTP/2, 3 HTTP/3.
    pub protocol: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    /// Duraklatma ya da iptal: son durum `on_progress` ile bildirildi.
    Stopped,
}

/// HTTP istemcisi. Önemli: **yalnızca HTTP/1.1**. HTTP/2 tüm `Range` isteklerini tek bir TCP bağlantısında
/// çoğullar; bu da çok bağlantılı indirmenin amacını (her bağlantı kendi TCP penceresiyle ve sunucunun
/// bağlantı başına sınırlamasından bağımsız hız alır) ortadan kaldırır.
pub fn build_client() -> Result<Client, reqwest::Error> {
    client_builder().build()
}

pub fn client_builder() -> reqwest::ClientBuilder {
    Client::builder()
        .http1_only()
        .connect_timeout(Duration::from_secs(20))
        .pool_max_idle_per_host(32)
        // Bağlantı yeniden kullanımı: parça biter bitmez aynı TCP bağlantısı yeni parça için kullanılır.
        .pool_idle_timeout(Duration::from_secs(60))
        .tcp_nodelay(true)
        .tcp_keepalive(Some(Duration::from_secs(30)))
        .redirect(reqwest::redirect::Policy::limited(10))
}

/// HTTP/2 konuşabilen istemci. Protokol TLS (ALPN) ile anlaşılır; sunucu desteklemiyorsa HTTP/1.1 kullanılır.
/// Bir sunucuya tek bağlantı açar ve parçaları onun içinde ayrı akışlar olarak ister: bağlantı sayısını
/// sınırlayan sunucularda işe yarar.
pub fn build_client_h2() -> Result<Client, reqwest::Error> {
    h2_builder().build()
}

pub fn h2_builder() -> reqwest::ClientBuilder {
    Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .pool_max_idle_per_host(8)
        .pool_idle_timeout(Duration::from_secs(60))
        .tcp_nodelay(true)
        .tcp_keepalive(Some(Duration::from_secs(30)))
        .http2_adaptive_window(true)
        .http2_keep_alive_interval(Some(Duration::from_secs(20)))
        .http2_keep_alive_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::limited(10))
}

fn protocol_code(v: reqwest::Version) -> u8 {
    match v {
        reqwest::Version::HTTP_2 => 2,
        reqwest::Version::HTTP_3 => 3,
        _ => 1,
    }
}

/// Diskte boş yer yetmediğinde verilen hata (arayüz bunu çevirir): `disk_full:<gereken>:<boş>`.
pub fn disk_full_error(needed: u64, free: u64) -> EngineError {
    EngineError::Msg(format!("disk_full:{needed}:{free}"))
}

/// Klasörün bulunduğu diskte kullanılabilir boş yer (bayt).
pub fn free_space(dir: &std::path::Path) -> Option<u64> {
    crate::platform::free_space(dir)
}

/// Dosyanın tüm yerini baştan ayırır. Dosya sistemi desteklemiyorsa boyutu ayarlamakla yetinir;
/// yer yetmezse anlaşılır bir hata döner.
fn preallocate(f: &File, total: u64) -> Result<(), EngineError> {
    use crate::platform::PreallocError;
    match crate::platform::preallocate(f, total) {
        Ok(()) => Ok(()),
        Err(PreallocError::NoSpace) => Err(disk_full_error(total, 0)),
        Err(PreallocError::Io(e)) => Err(e.into()),
    }
}

fn apply_headers(mut rb: reqwest::RequestBuilder, headers: &[(String, String)]) -> reqwest::RequestBuilder {
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("if-range") || k.eq_ignore_ascii_case("range") || k.eq_ignore_ascii_case("accept-encoding") {
            continue;
        }
        rb = rb.header(k.as_str(), v.as_str());
    }
    // Sıkıştırılmış yanıt Content-Length / Range hesabını bozar.
    rb.header(header::ACCEPT_ENCODING, "identity")
}

#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Identity {
    pub etag: Option<String>,
    pub modified: Option<String>,
}

fn changed() -> EngineError {
    EngineError::Msg("file_changed".into())
}

impl Identity {
    fn read(r: &reqwest::Response) -> Self {
        let get = |k| r.headers().get(k).and_then(|v| v.to_str().ok()).map(String::from);
        Self {
            etag: get(header::ETAG),
            modified: get(header::LAST_MODIFIED),
        }
    }
    fn strong(&self) -> Option<&str> {
        self.etag
            .as_deref()
            .filter(|v| v.starts_with('"') && v.ends_with('"') && v.len() >= 2)
    }
    fn check(&self, r: &reqwest::Response) -> Result<(), EngineError> {
        let other = Self::read(r);
        if self.etag.is_some() && self.etag != other.etag || self.modified.is_some() && self.modified != other.modified {
            return Err(changed());
        }
        Ok(())
    }
}

fn check_range(r: &reqwest::Response, start: u64, end: u64, total: u64) -> Result<(), EngineError> {
    let expected = format!("bytes {start}-{end}/{total}");
    if end >= total
        || end < start
        || !r
            .headers()
            .get(header::CONTENT_RANGE)
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(expected.as_bytes()))
        || r.content_length().is_some_and(|n| n != end - start + 1)
        || r.headers().get(header::CONTENT_ENCODING).is_some_and(|v| v != "identity")
    {
        return Err(changed());
    }
    Ok(())
}

async fn send(rb: reqwest::RequestBuilder, seconds: u64) -> Result<reqwest::Response, EngineError> {
    tokio::time::timeout(Duration::from_secs(seconds), rb.send())
        .await
        .map_err(|_| EngineError::Interrupted("timeout".into()))?
        .map_err(Into::into)
}

pub async fn begin(
    client: &Client,
    url: &str,
    headers: &[(String, String)],
) -> Result<(ProbeInfo, Identity, reqwest::Response), EngineError> {
    let request = || apply_headers(client.get(url), headers);
    let mut resp = send(request().header(header::RANGE, "bytes=0-"), 30).await?;
    if matches!(resp.status().as_u16(), 400 | 403 | 416) {
        resp = send(request(), 30).await?;
    }
    let mut info = describe(&resp)?;
    match resp.status().as_u16() {
        206 => {
            let total = info.total.filter(|&n| n > 0 && n <= i64::MAX as u64).ok_or_else(changed)?;
            check_range(&resp, 0, total - 1, total)?;
        }
        200 => info.ranges = false,
        c => return Err(EngineError::Http(c)),
    }
    Ok((info, Identity::read(&resp), resp))
}

/// `bytes=0-0` ile boyutu ve Range desteğini öğrenir.
pub async fn probe(client: &Client, url: &str, headers: &[(String, String)]) -> Result<ProbeInfo, EngineError> {
    let resp = send(apply_headers(client.get(url), headers).header(header::RANGE, "bytes=0-0"), 30).await?;
    describe(&resp)
}

fn describe(resp: &reqwest::Response) -> Result<ProbeInfo, EngineError> {
    let status = resp.status();
    if !status.is_success() {
        return Err(EngineError::Http(status.as_u16()));
    }
    let h = resp.headers();
    let ctype = h
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or("").trim().to_ascii_lowercase());
    let file_name = h
        .get(header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(crate::util::file_name_from_content_disposition);

    let (total, ranges) = if status == StatusCode::PARTIAL_CONTENT {
        let total = h
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|s| s.trim().parse::<u64>().ok());
        (total, total.is_some())
    } else {
        let total = h
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| *n > 0);
        let accepts = h
            .get(header::ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_ascii_lowercase().contains("bytes"))
            .unwrap_or(false);
        (total, accepts && total.is_some())
    };

    Ok(ProbeInfo {
        total,
        ranges,
        file_name,
        content_type: ctype,
    })
}

/// Toplam boyutu `count` parçaya böler (son parça artığı alır).
pub fn plan_segments(total: u64, max_connections: u32, min_segment_size: u64) -> Vec<Segment> {
    let by_size = (total / min_segment_size.max(1)).max(1);
    let count = (max_connections.max(1) as u64).min(by_size);
    let size = total / count;
    (0..count)
        .map(|i| {
            let start = i * size;
            let end = if i == count - 1 { total - 1 } else { start + size - 1 };
            Segment { start, end, received: 0 }
        })
        .collect()
}

#[derive(Default)]
pub struct Session {
    pub first: Option<reqwest::Response>,
    pub check_overlap: bool,
    pub identity: Identity,
    pub local: Option<Arc<SpeedLimit>>,
    pub auto: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    pub reduced: Option<Arc<dyn Fn(usize) + Send + Sync>>,
}

struct Shared {
    session: Session,
    total: u64,
    solo: CancellationToken,
    accepted: AtomicBool,
    reduced: AtomicBool,
    target: AtomicUsize,
    client: Client,
    fallback: Option<Client>,
    /// Sunucu sınırladığı için HTTP/2 istemcisine geçildi mi?
    switched: AtomicBool,
    protocol: AtomicU8,
    cfg_url: String,
    headers: Vec<(String, String)>,
    file: Arc<File>,
    limiter: Arc<SpeedLimit>,
    max_attempts: u32,
    backoff_scale: f64,
    min_split: u64,
    segs: Arc<Mutex<Vec<Segment>>>,
    queue: Mutex<VecDeque<usize>>,
    alive: AtomicUsize,
    fatal: Mutex<Option<EngineError>>,
    no_ranges: Mutex<bool>,
    abort: CancellationToken,
}

enum SegError {
    /// Sunucu sınırlaması: (durum kodu, istek yedek istemciyle mi yapıldı). İşçi sayısı düşer ya da HTTP/2'ye geçilir.
    Throttle(u16, bool),
    /// Geçici hata: aynı parçayı tekrar dene.
    Retry(EngineError),
    NoRanges,
    Fatal(EngineError),
    Stopped,
}

pub async fn run<F>(cfg: Config, client: Client, cancel: CancellationToken, on_progress: F) -> Result<Outcome, EngineError>
where
    F: Fn(Progress) + Send + Sync + 'static,
{
    transfer(cfg, client, cancel, on_progress, Session::default()).await
}

pub async fn transfer<F: Fn(Progress) + Send + Sync + 'static>(
    cfg: Config,
    client: Client,
    cancel: CancellationToken,
    on_progress: F,
    mut session: Session,
) -> Result<Outcome, EngineError> {
    if let Some(dir) = cfg.part_path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let file = if cfg.resume {
        OpenOptions::new().read(true).write(true).open(&cfg.part_path)?
    } else {
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cfg.part_path)?;
        if let (Some(total), false) = (cfg.total, cfg.segments.is_empty()) {
            preallocate(&f, total)?;
        }
        f
    };
    let file = Arc::new(file);
    let on_progress: Arc<dyn Fn(Progress) + Send + Sync> = Arc::new(on_progress);

    if cfg.segments.is_empty() {
        return run_single(&cfg, client, file, cancel, on_progress, session).await;
    }

    let total = cfg.total.ok_or_else(changed)?;
    let mut plan = cfg.segments.clone();
    plan.sort_by_key(|s| s.start);
    let mut pos = 0;
    for seg in &plan {
        if seg.start != pos || seg.end >= total || seg.start > seg.end || seg.received > seg.len() {
            return Err(changed());
        }
        pos = seg.end + 1;
    }
    if pos != total || file.metadata()?.len() != total {
        return Err(changed());
    }
    if cfg.resume && (session.check_overlap || session.identity.strong().is_none()) {
        for seg in plan.iter().filter(|s| s.received > 0) {
            let start = seg.cursor() - seg.received.min(65536);
            let end = seg.cursor() - 1;
            let mut rb = apply_headers(client.get(&cfg.url), &cfg.headers).header(header::RANGE, format!("bytes={start}-{end}"));
            if let Some(date) = session.identity.strong().or(session.identity.modified.as_deref()) {
                rb = rb.header(header::IF_RANGE, date);
            }
            let mut response = tokio::select! {r=send(rb,30)=>r?,_=cancel.cancelled()=>return Ok(Outcome::Stopped)};
            if !response.status().is_success() {
                return Err(EngineError::Http(response.status().as_u16()));
            }
            if response.status() != 206 {
                return Err(changed());
            }
            check_range(&response, start, end, total)?;
            session.identity.check(&response)?;
            let mut disk = vec![0; (end - start + 1) as usize];
            std::os::unix::fs::FileExt::read_exact_at(&*file, &mut disk, start)?;
            let mut rest = &disk[..];
            while !rest.is_empty() {
                let chunk = tokio::select! {
                    r=tokio::time::timeout(STALL_TIMEOUT,response.chunk())=>r.map_err(|_|EngineError::Interrupted("timeout".into()))??.ok_or_else(changed)?,
                    _=cancel.cancelled()=>return Ok(Outcome::Stopped),
                };
                rest = rest.strip_prefix(&chunk[..]).ok_or_else(changed)?;
            }
            if session.identity.etag.is_none() && session.identity.modified.is_none() {
                session.identity = Identity::read(&response)
            }
        }
    }
    let mut first = session.first.take();
    let max = cfg.max_connections.clamp(1, 32) as usize;
    let initial = if session.auto.is_some() { max.min(8) } else { max };
    let shared = Arc::new(Shared {
        total,
        session,
        solo: CancellationToken::new(),
        accepted: AtomicBool::new(false),
        target: AtomicUsize::new(initial),
        reduced: AtomicBool::new(false),
        client: client.clone(),
        fallback: cfg.fallback_client.clone(),
        switched: AtomicBool::new(false),
        protocol: AtomicU8::new(0),
        cfg_url: cfg.url.clone(),
        headers: cfg.headers.clone(),
        file: file.clone(),
        limiter: cfg.limiter.clone(),
        max_attempts: cfg.max_attempts.max(1),
        backoff_scale: cfg.backoff_scale,
        min_split: cfg.min_segment_size.max(64 * 1024),
        queue: Mutex::new(
            cfg.segments
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.is_done())
                .map(|(i, _)| i)
                .collect(),
        ),
        segs: Arc::new(Mutex::new(cfg.segments.clone())),
        alive: AtomicUsize::new(0),
        fatal: Mutex::new(None),
        no_ranges: Mutex::new(false),
        abort: cancel.child_token(),
    });

    let pending = shared.queue.lock().unwrap().len();
    let workers = initial.min(pending.max(1));
    shared.alive.store(workers, Ordering::SeqCst);

    let mut handles = Vec::new();
    if let Some(resp) = first.take() {
        let idx = shared.queue.lock().unwrap().pop_front().ok_or_else(changed)?;
        handles.push(tokio::spawn(worker(shared.clone(), Some((idx, resp)))));
    }
    for _ in handles.len()..workers {
        handles.push(tokio::spawn(worker(shared.clone(), None)));
    }

    // İlerleme bildirici
    let ticker = {
        let shared = shared.clone();
        let on_progress = on_progress.clone();
        let done = CancellationToken::new();
        let done2 = done.clone();
        let h = tokio::spawn(async move {
            let mut iv = tokio::time::interval(Duration::from_millis(250));
            loop {
                tokio::select! {
                    _ = iv.tick() => on_progress(snapshot(&shared)),
                    _ = done2.cancelled() => break,
                }
            }
        });
        (h, done)
    };

    if let Some(allowed) = &shared.session.auto {
        let mut previous = None;
        let mut misses = 0;
        let mut keep = workers;
        let wait = |ms| tokio::time::sleep(Duration::from_millis(ms));
        if workers >= 8 && max > workers && allowed() && total >= 16 * 1024 * 1024 {
            tokio::select! {_=wait(1200)=>{},_=shared.abort.cancelled()=>{}}
            while !shared.abort.is_cancelled()
                && !shared.reduced.load(Ordering::SeqCst)
                && shared.alive.load(Ordering::SeqCst) >= workers
            {
                let start = snapshot(&shared).received;
                tokio::select! {_=wait(1200)=>{},_=shared.abort.cancelled()=>break}
                let now = snapshot(&shared).received;
                let gain = now.saturating_sub(start);
                let count = shared.alive.load(Ordering::SeqCst);
                if gain == 0
                    || total - now < gain.saturating_mul(3)
                    || !allowed()
                    || count < workers
                    || shared.reduced.load(Ordering::SeqCst)
                {
                    break;
                }
                if previous.is_some_and(|old: u64| gain as f64 <= old as f64 * 1.1) {
                    misses += 1;
                    if misses == 2 {
                        break;
                    }
                    continue;
                }
                misses = 0;
                previous = Some(gain);
                keep = count;
                if count >= max {
                    break;
                }
                let target = (count * 2).min(max);
                shared.target.store(target, Ordering::SeqCst);
                for _ in count..target {
                    shared.alive.fetch_add(1, Ordering::SeqCst);
                    handles.push(tokio::spawn(worker(shared.clone(), None)));
                }
                tokio::select! {_=wait(600)=>{},_=shared.abort.cancelled()=>break}
            }
            shared.target.store(keep, Ordering::SeqCst);
        }
    }
    for h in handles {
        if let Err(e) = h.await {
            set_fatal(&shared, EngineError::Msg(e.to_string()))
        }
    }
    ticker.1.cancel();
    let _ = ticker.0.await;

    let final_snapshot = snapshot(&shared);
    on_progress(final_snapshot.clone());

    if let Some(e) = shared.fatal.lock().unwrap().take() {
        return Err(e);
    }
    if *shared.no_ranges.lock().unwrap() {
        if cfg.resume || final_snapshot.received > 0 {
            return Err(changed());
        }
        let session = Session::default();
        // Sunucu Range'i yok sayıyor: baştan tek akışla indir.
        drop(file);
        let file = Arc::new(
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&cfg.part_path)?,
        );
        return run_single(&cfg, client, file, cancel, on_progress, session).await;
    }
    if final_snapshot.segments.iter().all(|s| s.is_done()) {
        let f = file.clone();
        tokio::task::spawn_blocking(move || f.sync_data())
            .await
            .map_err(|e| EngineError::Msg(e.to_string()))??;
        return Ok(Outcome::Completed);
    }
    if cancel.is_cancelled() {
        return Ok(Outcome::Stopped);
    }
    Err(EngineError::Msg("İndirme tamamlanamadı".into()))
}

fn snapshot(shared: &Shared) -> Progress {
    let segments = shared.segs.lock().unwrap().clone();
    let received = segments.iter().map(|s| s.received.min(s.len())).sum();
    Progress {
        received,
        segments,
        protocol: shared.protocol.load(Ordering::Relaxed),
    }
}

fn retire(shared: &Shared, limit: usize) -> bool {
    let mut n = shared.alive.load(Ordering::SeqCst);
    while n > limit {
        match shared.alive.compare_exchange_weak(n, n - 1, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return true,
            Err(now) => n = now,
        }
    }
    false
}

async fn worker(shared: Arc<Shared>, mut first: Option<(usize, reqwest::Response)>) {
    let mut attempts: u32 = 0;
    loop {
        if shared.abort.is_cancelled() {
            break;
        }
        if retire(&shared, shared.target.load(Ordering::SeqCst)) {
            return;
        }
        let (idx, initial) = if let Some((i, r)) = first.take() {
            (i, Some(r))
        } else {
            let Some(i) = next_task(&shared) else { break };
            (i, None)
        };
        let result = run_segment(&shared, idx, initial).await;
        if matches!(
            &result,
            Err(SegError::Retry(_) | SegError::Throttle(_, _) | SegError::NoRanges | SegError::Fatal(EngineError::Http(_)))
        ) {
            shared.queue.lock().unwrap().push_front(idx);
            if !matches!(&result,Err(SegError::Throttle(429|503,false)) if shared.fallback.is_some()) && retire(&shared, 1) {
                shared.reduced.store(true, Ordering::SeqCst);
                if let Some(cb) = &shared.session.reduced {
                    cb(shared.alive.load(Ordering::SeqCst))
                }
                return;
            }
        }
        match result {
            Ok(()) => attempts = 0,
            Err(SegError::Stopped) => break,
            Err(SegError::NoRanges) => {
                *shared.no_ranges.lock().unwrap() = true;
                shared.abort.cancel();
                break;
            }
            Err(SegError::Fatal(EngineError::Http(403))) if shared.reduced.load(Ordering::SeqCst) && attempts < 3 => {
                attempts += 1;
                sleep_or_abort(&shared, Duration::from_millis(300 * attempts as u64)).await;
            }
            Err(SegError::Fatal(e)) => {
                set_fatal(&shared, e);
                break;
            }
            Err(SegError::Throttle(status, via_fallback)) => {
                attempts += 1;
                if attempts > shared.max_attempts {
                    set_fatal(&shared, EngineError::Http(status));
                    break;
                }
                // Sunucu çok bağlantıyı reddediyor: bağlantı kapatmak yerine önce HTTP/2'ye geç
                // (parçalar tek bağlantıda ayrı akışlar olarak sürer, hız korunur).
                if shared.fallback.is_some() && !via_fallback {
                    if !shared.switched.swap(true, Ordering::SeqCst) {
                        tracing::info!("sunucu bağlantı sayısını sınırlıyor (HTTP {status}); HTTP/2'ye geçiliyor");
                    }
                    sleep_or_abort(&shared, Duration::from_secs_f64(0.3 * shared.backoff_scale)).await;
                    continue;
                }
                sleep_or_abort(
                    &shared,
                    Duration::from_secs_f64((1.5 * attempts as f64).min(15.0) * shared.backoff_scale),
                )
                .await;
            }
            Err(SegError::Retry(e)) => {
                attempts += 1;
                if attempts > shared.max_attempts {
                    set_fatal(&shared, e);
                    break;
                }
                sleep_or_abort(&shared, Duration::from_secs_f64((attempts as f64).min(10.0) * shared.backoff_scale)).await;
            }
        }
    }
    // Son işçi bitince ölçüm penceresinin kalanını bekleme.
    if shared.alive.fetch_sub(1, Ordering::SeqCst) == 1 {
        shared.abort.cancel();
    }
}

fn set_fatal(shared: &Shared, e: EngineError) {
    let mut f = shared.fatal.lock().unwrap();
    if f.is_none() {
        *f = Some(e);
    }
    shared.abort.cancel();
}

async fn sleep_or_abort(shared: &Shared, d: Duration) {
    tokio::select! {
        _ = tokio::time::sleep(d) => {},
        _ = shared.abort.cancelled() => {},
    }
}

/// Kuyruktan parça al; kuyruk boşsa en büyük kalanı ikiye bölüp yarısını devral.
fn next_task(shared: &Shared) -> Option<usize> {
    if shared.solo.is_cancelled() {
        let mut q = shared.queue.lock().unwrap();
        if q.contains(&0) {
            q.clear();
            return Some(0);
        }
        return None;
    }
    if let Some(i) = shared.queue.lock().unwrap().pop_front() {
        return Some(i);
    }
    let mut segs = shared.segs.lock().unwrap();
    let (victim, remaining) = segs
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_done())
        .map(|(i, s)| (i, s.remaining()))
        .max_by_key(|(_, r)| *r)?;
    if remaining < shared.min_split * 2 {
        return None;
    }
    let v = segs[victim];
    let mid = v.cursor() + remaining / 2;
    segs[victim].end = mid - 1;
    segs.push(Segment {
        start: mid,
        end: v.end,
        received: 0,
    });
    Some(segs.len() - 1)
}

async fn run_segment(shared: &Shared, idx: usize, initial: Option<reqwest::Response>) -> Result<(), SegError> {
    let (cursor, end) = {
        let segs = shared.segs.lock().unwrap();
        let Some(&s) = segs.get(idx) else { return Err(SegError::Stopped) };
        if s.is_done() {
            return Ok(());
        }
        (s.cursor(), s.end)
    };
    let via_fallback = shared.switched.load(Ordering::SeqCst) && shared.fallback.is_some();
    let client = if via_fallback {
        shared.fallback.as_ref().unwrap()
    } else {
        &shared.client
    };
    let primary = initial.is_some();
    let resp = if let Some(r) = initial {
        r
    } else {
        let mut rb = apply_headers(client.get(&shared.cfg_url), &shared.headers).header(header::RANGE, format!("bytes={cursor}-{end}"));
        if let Some(v) = shared.session.identity.strong().or(shared.session.identity.modified.as_deref()) {
            rb = rb.header(header::IF_RANGE, v)
        }
        let timeout = if shared.alive.load(Ordering::SeqCst) > 1 { 10 } else { 30 };
        tokio::select! {
            r=send(rb,timeout)=>r.map_err(SegError::Retry)?,
            _=shared.abort.cancelled()=>return Err(SegError::Stopped),
            _=shared.solo.cancelled(), if idx!=0=>return Err(SegError::Stopped),
        }
    };
    shared.protocol.store(protocol_code(resp.version()), Ordering::Relaxed);
    match resp.status().as_u16() {
        206 => {
            check_range(&resp, cursor, if primary { shared.total - 1 } else { end }, shared.total).map_err(SegError::Fatal)?;
            shared.session.identity.check(&resp).map_err(SegError::Fatal)?;
            if !primary {
                let _guard = shared.segs.lock().unwrap();
                if shared.solo.is_cancelled() && idx != 0 {
                    return Err(SegError::Stopped);
                }
                shared.accepted.store(true, Ordering::SeqCst);
            }
        }
        200 => return Err(SegError::NoRanges),
        403 | 410 | 416 if shared.alive.load(Ordering::SeqCst) > 1 => {
            return Err(SegError::Fatal(EngineError::Http(resp.status().as_u16())))
        }
        408 | 425 | 429 | 500 | 502 | 503 | 504 => return Err(SegError::Throttle(resp.status().as_u16(), via_fallback)),
        c => return Err(SegError::Fatal(EngineError::Http(c))),
    }

    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::with_capacity(FLUSH_BYTES * 2);
    loop {
        let next = tokio::select! {
            n = tokio::time::timeout(STALL_TIMEOUT, stream.next()) => n,
            _ = shared.abort.cancelled() => {
                flush(shared, idx, &mut buf).await.map_err(SegError::Fatal)?;
                return Err(SegError::Stopped);
            }
        };
        match next {
            Err(_) => {
                flush(shared, idx, &mut buf).await.map_err(SegError::Fatal)?;
                return Err(SegError::Retry(EngineError::Interrupted("Bağlantı zaman aşımına uğradı".into())));
            }
            Ok(None) => break,
            Ok(Some(Err(e))) => {
                flush(shared, idx, &mut buf).await.map_err(SegError::Fatal)?;
                return Err(SegError::Retry(e.into()));
            }
            Ok(Some(Ok(chunk))) => {
                tokio::select! {
                    _=async {tokio::join!(shared.limiter.acquire(chunk.len()),async{if let Some(l)=&shared.session.local {l.acquire(chunk.len()).await;}});}=>{},
                    _=shared.abort.cancelled()=>return Err(SegError::Stopped)
                }
                if !primary && shared.alive.load(Ordering::SeqCst) > shared.target.load(Ordering::SeqCst) {
                    flush(shared, idx, &mut buf).await.map_err(SegError::Fatal)?;
                    shared.queue.lock().unwrap().push_back(idx);
                    return Ok(());
                }
                if primary && !shared.accepted.load(Ordering::SeqCst) {
                    let mut segs = shared.segs.lock().unwrap();
                    if segs.len() > 1
                        && segs[0].remaining() <= (buf.len() + chunk.len()) as u64
                        && !shared.accepted.load(Ordering::SeqCst)
                    {
                        shared.solo.cancel();
                        segs.truncate(1);
                        segs[0].end = shared.total - 1;
                    }
                }
                buf.extend_from_slice(&chunk);
                if buf.len() >= FLUSH_BYTES && flush(shared, idx, &mut buf).await.map_err(SegError::Fatal)? {
                    return Ok(()); // parça (bölünme sonrası kısalmış olabilir) tamamlandı
                }
            }
        }
    }
    flush(shared, idx, &mut buf).await.map_err(SegError::Fatal)?;
    let done = shared.segs.lock().unwrap()[idx].is_done();
    if done {
        Ok(())
    } else {
        Err(SegError::Retry(EngineError::Interrupted("Bağlantı erken kapandı".into())))
    }
}

/// Tamponu diske yazar. Parça tamamlandıysa `true` döner. Parça sonrasında bölünmüş olabilir,
/// bölme ve yazma aynı kilidi kullanır. İlerleme ancak yazma başarılı olunca görünür.
async fn flush(shared: &Shared, idx: usize, buf: &mut Vec<u8>) -> Result<bool, EngineError> {
    let segs = shared.segs.clone();
    let file = shared.file.clone();
    let data = std::mem::take(buf);
    tokio::task::spawn_blocking(move || {
        let mut segs = segs.lock().unwrap();
        let s = &mut segs[idx];
        let n = s.remaining().min(data.len() as u64);
        crate::platform::write_all_at(&file, &data[..n as usize], s.cursor())?;
        s.received += n;
        Ok(s.is_done())
    })
    .await
    .map_err(|e| EngineError::Msg(e.to_string()))?
}

async fn run_single(
    cfg: &Config,
    client: Client,
    file: Arc<File>,
    cancel: CancellationToken,
    on_progress: Arc<dyn Fn(Progress) + Send + Sync>,
    session: Session,
) -> Result<Outcome, EngineError> {
    let resp = if let Some(r) = session.first {
        r
    } else {
        tokio::select! {
            r = send(apply_headers(client.get(&cfg.url), &cfg.headers),30) => r?,
            _ = cancel.cancelled() => return Ok(Outcome::Stopped),
        }
    };
    if resp.status() != 200 {
        return Err(EngineError::Http(resp.status().as_u16()));
    }
    let protocol = protocol_code(resp.version());
    let total = resp.content_length().or(cfg.total).filter(|n| *n > 0);
    let mut stream = resp.bytes_stream();
    let mut received: u64 = 0;
    let mut buf: Vec<u8> = Vec::with_capacity(FLUSH_BYTES * 2);
    let mut last = Instant::now();

    macro_rules! write_buf {
        () => {{
            if !buf.is_empty() {
                let data = std::mem::take(&mut buf);
                let len = data.len() as u64;
                let f = file.clone();
                let off = received;
                tokio::task::spawn_blocking(move || crate::platform::write_all_at(&f, &data, off))
                    .await
                    .map_err(|e| EngineError::Msg(e.to_string()))??;
                received += len;
            }
        }};
    }
    let report = |received: u64| {
        on_progress(Progress {
            received,
            segments: Vec::new(),
            protocol,
        });
    };

    loop {
        let next = tokio::select! {
            n = tokio::time::timeout(STALL_TIMEOUT, stream.next()) => n,
            _ = cancel.cancelled() => {
                write_buf!();
                report(received);
                return Ok(Outcome::Stopped);
            }
        };
        match next {
            Err(_) => return Err(EngineError::Interrupted("Bağlantı zaman aşımına uğradı".into())),
            Ok(None) => break,
            Ok(Some(Err(e))) => return Err(e.into()),
            Ok(Some(Ok(chunk))) => {
                tokio::select! {
                    _=async {tokio::join!(cfg.limiter.acquire(chunk.len()),async{if let Some(l)=&session.local{l.acquire(chunk.len()).await;}});}=>{},
                    _=cancel.cancelled()=>{write_buf!();report(received);return Ok(Outcome::Stopped)}
                }
                buf.extend_from_slice(&chunk);
                if buf.len() >= FLUSH_BYTES {
                    write_buf!();
                }
                if last.elapsed() >= Duration::from_millis(250) {
                    last = Instant::now();
                    report(received);
                }
            }
        }
    }
    write_buf!();
    report(received);
    if let Some(t) = total {
        if received < t {
            return Err(EngineError::Interrupted(format!("Bağlantı erken kapandı ({received}/{t} bayt)")));
        }
    }
    let f = file.clone();
    tokio::task::spawn_blocking(move || f.sync_data())
        .await
        .map_err(|e| EngineError::Msg(e.to_string()))??;
    Ok(Outcome::Completed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_covers_whole_file() {
        for total in [1u64, 1000, 1_048_576, 10_000_019] {
            let segs = plan_segments(total, 8, 512 * 1024);
            assert_eq!(segs.first().unwrap().start, 0);
            assert_eq!(segs.last().unwrap().end, total - 1);
            for w in segs.windows(2) {
                assert_eq!(w[0].end + 1, w[1].start);
            }
            assert_eq!(segs.iter().map(|s| s.len()).sum::<u64>(), total);
        }
    }

    #[test]
    fn small_files_use_single_segment() {
        assert_eq!(plan_segments(100_000, 8, 512 * 1024).len(), 1);
        assert_eq!(plan_segments(100 * 1024 * 1024, 8, 512 * 1024).len(), 8);
    }
}
