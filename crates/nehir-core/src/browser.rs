//! Headless Chromium CDP engine (`chromiumoxide`) with lazy startup and idle shutdown.
//!
//! - Uses system Chromium / Chrome / Brave / Edge (zero extra runtime or Playwright needed).
//! - Ephemeral isolated user-data-dir per launch (zero personal cookies or sessions).
//! - Browser-level SSRF guard via CDP `Fetch.enable` request interception.
//! - Auto-closes idle browser process after `idle_timeout` (default 60s) so idle RAM is 0 MB.

use crate::images::{DiscoveredImage, DiscoveredLink, DiscoveredVideo, PageExtract};
use crate::platform::{exe_name, is_executable};
use crate::security::{validate_public_url, validate_url_syntax};
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::emulation::{
    MediaFeature, SetDeviceMetricsOverrideParams, SetEmulatedMediaParams,
};
use chromiumoxide::cdp::browser_protocol::fetch::{
    EnableParams as FetchEnableParams, EventRequestPaused, FailRequestParams,
    ContinueRequestParams, RequestPattern, RequestStage,
};
use chromiumoxide::cdp::browser_protocol::network::ErrorReason;
use chromiumoxide::cdp::browser_protocol::page::{
    CaptureScreenshotFormat, CaptureScreenshotParams, Viewport,
};
use chromiumoxide::page::Page;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

pub fn locate_chromium(custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if is_executable(&p) {
            return Some(p);
        }
    }
    let candidates = [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "brave",
        "brave-browser",
        "microsoft-edge",
    ];
    if let Some(path_env) = std::env::var_os("PATH") {
        for name in candidates {
            let bin = exe_name(name);
            for dir in std::env::split_paths(&path_env) {
                let p = dir.join(&bin);
                if is_executable(&p) {
                    return Some(p);
                }
            }
        }
    }
    for abs in [
        "/usr/bin/chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/brave",
        "/snap/bin/chromium",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ] {
        let p = PathBuf::from(abs);
        if is_executable(&p) {
            return Some(p);
        }
    }
    None
}

struct RunningBrowser {
    browser: Browser,
    _profile_dir: tempfile::TempDir,
    last_used: Instant,
    allow_localhost: bool,
    handler_task: tokio::task::JoinHandle<()>,
}

impl RunningBrowser {
    async fn stop(mut self) {
        // A crashed browser never answers `close`; do not wait for it forever.
        let closed = tokio::time::timeout(Duration::from_secs(5), async {
            let _ = self.browser.close().await;
            let _ = self.browser.wait().await;
        })
        .await;
        if closed.is_err() {
            let _ = self.browser.kill().await;
        }
        self.handler_task.abort();
    }
}

/// Lazy, idle-evicting headless Chromium pool.
#[derive(Clone)]
pub struct BrowserPool {
    inner: Arc<Mutex<Option<RunningBrowser>>>,
    custom_path: Arc<Mutex<String>>,
    idle_timeout: Duration,
    active: Arc<AtomicUsize>,
}

/// An open tab. Closes itself when dropped, including when the tool call is cancelled.
struct Tab {
    page: Page,
    active: Arc<AtomicUsize>,
    closed: bool,
}

impl std::ops::Deref for Tab {
    type Target = Page;
    fn deref(&self) -> &Page {
        &self.page
    }
}

impl Tab {
    async fn close(mut self) {
        let _ = self.page.clone().close().await;
        self.closed = true;
    }
}

impl Drop for Tab {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
        if !self.closed {
            let page = self.page.clone();
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn(async move {
                    let _ = page.close().await;
                });
            }
        }
    }
}

impl Default for BrowserPool {
    fn default() -> Self {
        Self::new("", Duration::from_secs(60))
    }
}

impl BrowserPool {
    pub fn new(custom_path: impl Into<String>, idle_timeout: Duration) -> Self {
        let pool = Self {
            inner: Arc::new(Mutex::new(None)),
            custom_path: Arc::new(Mutex::new(custom_path.into())),
            idle_timeout,
            active: Arc::default(),
        };
        pool.spawn_reaper();
        pool
    }

    pub async fn set_custom_path(&self, path: String) {
        *self.custom_path.lock().await = path;
    }

    fn spawn_reaper(&self) {
        let inner = self.inner.clone();
        let active = self.active.clone();
        let timeout = self.idle_timeout;
        let check_every = (timeout / 4).clamp(Duration::from_secs(1), Duration::from_secs(15));
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(check_every).await;
                let mut guard = inner.lock().await;
                let expired = active.load(Ordering::SeqCst) == 0
                    && guard.as_ref().is_some_and(|rb| rb.last_used.elapsed() >= timeout);
                if expired {
                    if let Some(rb) = guard.take() {
                        rb.stop().await;
                        tracing::debug!("closed idle headless chromium");
                    }
                }
            }
        });
    }

    pub async fn shutdown(&self) {
        if let Some(rb) = self.inner.lock().await.take() {
            rb.stop().await;
        }
    }

    pub async fn is_running(&self) -> bool {
        self.inner.lock().await.is_some()
    }

    async fn open_page(&self, allow_localhost: bool) -> Result<Tab, String> {
        let custom = self.custom_path.lock().await.clone();
        let mut guard = self.inner.lock().await;

        let need_restart = match guard.as_ref() {
            Some(rb) => rb.allow_localhost != allow_localhost || rb.handler_task.is_finished(),
            None => true,
        };
        if need_restart {
            if let Some(old) = guard.take() {
                old.stop().await;
            }
            let exe = locate_chromium(&custom).ok_or("chromium/chrome binary not found")?;
            let profile = tempfile::Builder::new()
                .prefix("nehir-cdp-")
                .tempdir()
                .map_err(|e| e.to_string())?;
            // chromiumoxide adds the leading dashes itself.
            let cfg = BrowserConfig::builder()
                .chrome_executable(exe)
                .user_data_dir(profile.path())
                .new_headless_mode()
                .disable_default_args()
                .arg("disable-gpu")
                .arg("disable-dev-shm-usage")
                .arg("hide-scrollbars")
                .arg("mute-audio")
                .arg("no-first-run")
                .arg("no-default-browser-check")
                .arg("disable-extensions")
                .arg("disable-background-networking")
                .arg("disable-sync")
                .arg(("password-store", "basic"))
                .window_size(1920, 1080)
                .build()
                .map_err(|e| format!("chromium config failed: {e}"))?;

            let (browser, mut handler) = Browser::launch(cfg)
                .await
                .map_err(|e| format!("chromium launch failed: {e}"))?;
            let handler_task = tokio::spawn(async move {
                while let Some(ev) = handler.next().await {
                    if ev.is_err() {
                        break;
                    }
                }
            });
            *guard = Some(RunningBrowser {
                browser,
                _profile_dir: profile,
                last_used: Instant::now(),
                allow_localhost,
                handler_task,
            });
        }

        let rb = guard.as_mut().ok_or("chromium not running")?;
        rb.last_used = Instant::now();
        let page = rb
            .browser
            .new_page("about:blank")
            .await
            .map_err(|e| format!("new_page failed: {e}"))?;
        self.active.fetch_add(1, Ordering::SeqCst);
        let tab = Tab { page, active: self.active.clone(), closed: false };
        drop(guard);

        // Enable SSRF request interception on the page
        install_request_guard(&tab, allow_localhost).await?;
        Ok(tab)
    }

    async fn touch(&self) {
        if let Some(rb) = self.inner.lock().await.as_mut() {
            rb.last_used = Instant::now();
        }
    }
}

async fn install_request_guard(page: &Page, allow_localhost: bool) -> Result<(), String> {
    let mut paused = page
        .event_listener::<EventRequestPaused>()
        .await
        .map_err(|e| format!("cdp listener failed: {e}"))?;
    let page_clone = page.clone();
    // Resolve each host once per tab: names pointing at private addresses are blocked too.
    let checked: Arc<Mutex<HashMap<String, bool>>> = Arc::default();
    tokio::spawn(async move {
        while let Some(ev) = paused.next().await {
            let page = page_clone.clone();
            let checked = checked.clone();
            tokio::spawn(async move {
                let url = ev.request.url.as_str();
                let allowed = if url.starts_with("data:") || url.starts_with("blob:") || url == "about:blank" {
                    true
                } else if let Ok(parsed) = validate_url_syntax(url, allow_localhost) {
                    let host = parsed.host_str().unwrap_or("").to_string();
                    let known = checked.lock().await.get(&host).copied();
                    match known {
                        Some(ok) => ok,
                        None => {
                            let ok = validate_public_url(url, allow_localhost).await.is_ok();
                            checked.lock().await.insert(host, ok);
                            ok
                        }
                    }
                } else {
                    false
                };
                let req_id = ev.request_id.clone();
                if allowed {
                    let _ = page.execute(ContinueRequestParams::new(req_id)).await;
                } else {
                    let _ = page.execute(FailRequestParams::new(req_id, ErrorReason::BlockedByClient)).await;
                }
            });
        }
    });

    page.execute(
        FetchEnableParams::builder()
            .pattern(
                RequestPattern::builder()
                    .url_pattern("*")
                    .request_stage(RequestStage::Request)
                    .build(),
            )
            .build(),
    )
    .await
    .map_err(|e| format!("Fetch.enable failed: {e}"))?;
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScreenshotOpts {
    pub url: String,
    #[serde(default)]
    pub preset: Option<String>, // "1080p" | "4k" | "mobile" | "social"
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub dpr: Option<f64>,
    #[serde(default = "default_true")]
    pub full_page: bool,
    #[serde(default)]
    pub theme: Option<String>, // "light" | "dark"
    #[serde(default)]
    pub format: Option<String>, // "png" | "jpeg" | "webp"
    #[serde(default)]
    pub quality: Option<i64>,
    #[serde(default)]
    pub wait_for_selector: Option<String>,
    #[serde(default)]
    pub wait_ms: Option<u64>,
    #[serde(default)]
    pub clean: bool,
    #[serde(default)]
    pub hide_selectors: Vec<String>,
    #[serde(default)]
    pub allow_localhost: bool,
}

fn default_true() -> bool {
    true
}

impl ScreenshotOpts {
    pub fn resolved_viewport(&self) -> (u32, u32, f64, bool) {
        let (pw, ph, pd, mobile) = match self.preset.as_deref().map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("4k") => (3840, 2160, 1.0, false),
            Some("mobile") => (390, 844, 3.0, true),
            Some("social") => (1200, 630, 1.0, false),
            _ => (1920, 1080, 1.0, false),
        };
        (
            self.width.unwrap_or(pw).clamp(200, 7680),
            self.height.unwrap_or(ph).clamp(200, 4320),
            self.dpr.unwrap_or(pd).clamp(1.0, 3.0),
            mobile,
        )
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ElementScreenshotOpts {
    #[serde(flatten)]
    pub base: ScreenshotOpts,
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    /// "element" | "section"
    #[serde(default)]
    pub context: Option<String>,
    #[serde(default = "default_padding")]
    pub padding_px: u32,
    /// Tallest region to capture, in CSS pixels (default: 1.5 × viewport height).
    #[serde(default)]
    pub max_height: Option<u32>,
}

fn default_padding() -> u32 {
    16
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenshotResult {
    pub path: PathBuf,
    pub source_url: String,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub theme: String,
    pub full_page: bool,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_selector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The target was taller than `max_height` and only its top part was captured.
    pub clipped: bool,
}

const CLEAN_CSS: &str = r#"
:is([class*="cookie" i], [id*="cookie" i], [class*="consent" i], [id*="consent" i],
    [class*="gdpr" i], [id*="onetrust" i], #CybotCookiebotDialog, .cc-window,
    [aria-label*="cookie" i][role="dialog"]):not(html):not(body):not(main):not(#__next):not(#root) {
    display: none !important;
    visibility: hidden !important;
    opacity: 0 !important;
}
"#;

/// Scrolls through the page so lazy-loaded images and reveal animations are rendered.
const SCROLL_JS: &str = r#"new Promise(async (resolve) => {
    const sleep = (ms) => new Promise(r => setTimeout(r, ms));
    const step = Math.max(400, window.innerHeight * 0.8);
    for (let y = 0, i = 0; y < document.documentElement.scrollHeight && i < 60; y += step, i++) {
        window.scrollTo({ top: y, behavior: 'instant' });
        await sleep(80);
    }
    window.scrollTo({ top: 0, behavior: 'instant' });
    const pending = [...document.images].filter(i => !i.complete).map(i => new Promise(r => { i.onload = i.onerror = r; }));
    await Promise.race([Promise.all(pending), sleep(3000)]);
    await sleep(200);
    resolve(true);
})"#;

async fn prepare_page(page: &Page, opts: &ScreenshotOpts, scroll: bool) -> Result<(u32, u32, f64, String), String> {
    let (w, h, dpr, mobile) = opts.resolved_viewport();
    let theme = match opts.theme.as_deref().map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("dark") => "dark".to_string(),
        _ => "light".to_string(),
    };

    page.execute(
        SetDeviceMetricsOverrideParams::builder()
            .width(w as i64)
            .height(h as i64)
            .device_scale_factor(dpr)
            .mobile(mobile)
            .build()
            .map_err(|e| e.to_string())?,
    )
    .await
    .map_err(|e| format!("viewport override failed: {e}"))?;

    page.execute(
        SetEmulatedMediaParams::builder()
            .media("screen")
            .features(vec![MediaFeature::new("prefers-color-scheme", &theme)])
            .build(),
    )
    .await
    .map_err(|e| format!("theme emulation failed: {e}"))?;

    // Validate DNS before navigating
    validate_public_url(&opts.url, opts.allow_localhost)
        .await
        .map_err(|e| e.to_string())?;

    page.goto(&opts.url)
        .await
        .map_err(|e| format!("navigation failed: {e}"))?;

    // Wait for load + fonts ready + bounded settle
    let _ = tokio::time::timeout(Duration::from_secs(20), async {
        let _ = page.wait_for_navigation().await;
        let _ = page
            .evaluate(
                r#"new Promise((resolve) => {
                    const done = () => (document.fonts ? document.fonts.ready : Promise.resolve()).then(() => setTimeout(resolve, 150));
                    if (document.readyState === 'complete') done();
                    else window.addEventListener('load', done, { once: true });
                })"#,
            )
            .await;
    })
    .await;

    if let Some(sel) = opts.wait_for_selector.as_deref().filter(|s| !s.trim().is_empty()) {
        let _ = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let found = page
                    .find_element(sel)
                    .await
                    .is_ok();
                if found {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        })
        .await;
    }

    if opts.clean || !opts.hide_selectors.is_empty() {
        let mut css = String::new();
        if opts.clean {
            css.push_str(CLEAN_CSS);
        }
        for sel in &opts.hide_selectors {
            if !sel.trim().is_empty() && !sel.contains('}') && !sel.contains('<') {
                css.push_str(&format!("{sel} {{ display: none !important; }}\n"));
            }
        }
        let js = format!(
            r#"(() => {{
                const s = document.createElement('style');
                s.textContent = {};
                document.head && document.head.appendChild(s);
            }})()"#,
            serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".into())
        );
        let _ = page.evaluate(js).await;
    }

    if scroll {
        let _ = tokio::time::timeout(Duration::from_secs(15), page.evaluate(SCROLL_JS)).await;
    }

    let extra_wait = opts.wait_ms.unwrap_or(250).min(15_000);
    if extra_wait > 0 {
        tokio::time::sleep(Duration::from_millis(extra_wait)).await;
    }

    Ok((w, h, dpr, theme))
}

fn screenshot_format(raw: Option<&str>) -> (CaptureScreenshotFormat, &'static str) {
    match raw.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("jpg" | "jpeg") => (CaptureScreenshotFormat::Jpeg, "jpeg"),
        Some("webp") => (CaptureScreenshotFormat::Webp, "webp"),
        _ => (CaptureScreenshotFormat::Png, "png"),
    }
}

pub async fn screenshot_webpage(
    pool: &BrowserPool,
    opts: ScreenshotOpts,
    output_path: &Path,
) -> Result<ScreenshotResult, String> {
    let page = pool.open_page(opts.allow_localhost).await?;
    let res = async {
        let (_w, _h, _dpr, theme) = prepare_page(&page, &opts, opts.full_page).await?;
        let title = page.get_title().await.ok().flatten().filter(|t| !t.trim().is_empty());
        let (fmt, ext) = screenshot_format(opts.format.as_deref());
        let mut builder = CaptureScreenshotParams::builder()
            .format(fmt.clone())
            .capture_beyond_viewport(opts.full_page);
        if matches!(fmt, CaptureScreenshotFormat::Jpeg | CaptureScreenshotFormat::Webp) {
            builder = builder.quality(opts.quality.unwrap_or(88).clamp(30, 100));
        }
        let bytes = page
            .screenshot(builder.build())
            .await
            .map_err(|e| format!("screenshot failed: {e}"))?;
        let (iw, ih, _) = crate::images::inspect_image_bytes(&bytes, None, &format!("x.{ext}"));
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        if let Some(parent) = output_path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
        }
        crate::settings::write_atomic(output_path, &bytes, 0o644).map_err(|e| e.to_string())?;
        Ok::<_, String>(ScreenshotResult {
            path: output_path.to_path_buf(),
            source_url: opts.url.clone(),
            format: ext.into(),
            width: iw.unwrap_or(0),
            height: ih.unwrap_or(0),
            size_bytes: bytes.len() as u64,
            theme,
            full_page: opts.full_page,
            sha256,
            matched_selector: None,
            title,
            clipped: false,
        })
    }
    .await;
    page.close().await;
    pool.touch().await;
    res
}

/// Finds the region to capture. For headings, "section" means the heading plus the text that
/// belongs to it, never the whole `article`/`main` around it.
const TARGET_JS: &str = r#"(args) => {
    const HEADING = /^H[1-6]$/;
    const rectOf = (els) => {
        const rs = els.map(e => e.getBoundingClientRect()).filter(r => r.width > 0 && r.height > 0);
        if (!rs.length) return null;
        const x = Math.min(...rs.map(r => r.left)), y = Math.min(...rs.map(r => r.top));
        const w = Math.max(...rs.map(r => r.right)) - x, hh = Math.max(...rs.map(r => r.bottom)) - y;
        return { x: x + window.scrollX, y: y + window.scrollY, width: w, height: hh };
    };
    let found = null;
    if (args.selector) {
        found = document.querySelector(args.selector);
    } else {
        const folds = [s => s.toLowerCase(), s => s.toLocaleLowerCase('tr')];
        const norm = (s, f) => f(s.normalize('NFC').replace(/\s+/g, ' '));
        const visible = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; };
        // Headings first, then the smallest element whose text contains the phrase.
        const groups = ['h1,h2,h3,h4,h5,h6', 'p,li,figcaption,caption,th,td,blockquote,pre,summary,dt,dd', 'a,span,strong,em,b,button,div'];
        for (const f of folds) {
            const needle = norm(args.needle, f);
            for (const group of groups) {
                const hits = [...document.body.querySelectorAll(group)].filter(e => norm(e.textContent || '', f).includes(needle) && visible(e));
                found = hits.find(e => !hits.some(o => o !== e && e.contains(o))) || null;
                if (found) break;
            }
            if (found) break;
        }
    }
    if (!found) return { missing: true };
    let parts = [found];
    if (!args.selector && args.mode === 'section') {
        const heading = found.closest('h1,h2,h3,h4,h5,h6');
        const fits = (e) => e && e.getBoundingClientRect().height <= args.maxHeight;
        if (heading) {
            const level = Number(heading.tagName[1]);
            // Climb out of wrappers that hold only the heading (common in CMS markup).
            let anchor = heading;
            // Such wrappers may also carry a few words of their own (an "edit" link).
            const bare = heading.textContent.trim().length + 60;
            while (anchor.parentElement && !anchor.parentElement.matches('body, main, article') && anchor.parentElement.textContent.trim().length <= bare) anchor = anchor.parentElement;
            parts = [anchor];
            for (let n = anchor.nextElementSibling; n; n = n.nextElementSibling) {
                const next = n.matches('h1,h2,h3,h4,h5,h6') ? n : n.querySelector('h1,h2,h3,h4,h5,h6');
                if (next && Number(next.tagName[1]) <= level) break;
                const r = rectOf([...parts, n]);
                if (r && r.height > args.maxHeight) break;
                parts.push(n);
            }
        } else {
            const block = found.closest('figure, table, pre, blockquote, li, section, article');
            if (fits(block)) parts = [block];
            else if (found.parentElement !== document.body && fits(found.parentElement)) parts = [found.parentElement];
        }
    }
    // Reveal it inside scrolling containers, then put the page itself back at the top: sticky
    // bars would otherwise be painted over the target.
    parts[0].scrollIntoView({ block: 'start', behavior: 'instant' });
    window.scrollTo({ top: 0, behavior: 'instant' });
    const r = rectOf(parts);
    return r ? { ...r, tag: parts[0].tagName.toLowerCase() } : { x: 0, y: 0, width: 0, height: 0 };
}"#;

pub async fn screenshot_element(
    pool: &BrowserPool,
    opts: ElementScreenshotOpts,
    output_path: &Path,
) -> Result<ScreenshotResult, String> {
    if opts.selector.as_deref().unwrap_or("").trim().is_empty()
        && opts.text.as_deref().unwrap_or("").trim().is_empty()
    {
        return Err("either selector or text must be provided".into());
    }
    let page = pool.open_page(opts.base.allow_localhost).await?;
    let res = async {
        let (_w, h, _dpr, theme) = prepare_page(&page, &opts.base, true).await?;
        let pad = opts.padding_px.min(400) as f64;
        let ctx_mode = opts.context.as_deref().unwrap_or("section").to_ascii_lowercase();
        let max_h = opts.max_height.map(f64::from).unwrap_or(f64::from(h) * 1.5).clamp(100.0, 12_000.0);
        let args = serde_json::json!({
            "selector": opts.selector.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            "needle": opts.text.as_deref().unwrap_or("").trim(),
            "mode": ctx_mode,
            "maxHeight": max_h,
        });
        let rect_val: serde_json::Value = page
            .evaluate(format!("({TARGET_JS})({args})"))
            .await
            .map_err(|e| e.to_string())?
            .into_value()
            .map_err(|e| e.to_string())?;

        if rect_val["missing"] == true {
            return Err("target element or text not found on page".into());
        }
        let rx = rect_val.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let ry = rect_val.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let rw = rect_val.get("width").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let rh = rect_val.get("height").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if rw <= 0.0 || rh <= 0.0 {
            return Err("target element has zero size".into());
        }

        let clipped = rh > max_h;
        let clip = Viewport {
            x: (rx - pad).max(0.0),
            y: (ry - pad).max(0.0),
            width: rw + pad * 2.0,
            height: rh.min(max_h) + pad * 2.0,
            // The device scale factor is already applied by the viewport override.
            scale: 1.0,
        };
        let (fmt, ext) = screenshot_format(opts.base.format.as_deref());
        let mut builder = CaptureScreenshotParams::builder()
            .format(fmt.clone())
            .clip(clip)
            .capture_beyond_viewport(true);
        if matches!(fmt, CaptureScreenshotFormat::Jpeg | CaptureScreenshotFormat::Webp) {
            builder = builder.quality(opts.base.quality.unwrap_or(90).clamp(30, 100));
        }
        let bytes = page
            .screenshot(builder.build())
            .await
            .map_err(|e| format!("element screenshot failed: {e}"))?;
        let (iw, ih, _) = crate::images::inspect_image_bytes(&bytes, None, &format!("x.{ext}"));
        let sha256 = format!("{:x}", Sha256::digest(&bytes));
        if let Some(parent) = output_path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
        }
        crate::settings::write_atomic(output_path, &bytes, 0o644).map_err(|e| e.to_string())?;

        let matched = opts
            .selector
            .clone()
            .or_else(|| rect_val.get("tag").and_then(|v| v.as_str()).map(|t| format!("{t} (text match)")));

        Ok::<_, String>(ScreenshotResult {
            path: output_path.to_path_buf(),
            source_url: opts.base.url.clone(),
            format: ext.into(),
            width: iw.unwrap_or(0),
            height: ih.unwrap_or(0),
            size_bytes: bytes.len() as u64,
            theme,
            full_page: false,
            sha256,
            matched_selector: matched,
            title: None,
            clipped,
        })
    }
    .await;
    page.close().await;
    pool.touch().await;
    res
}

/// Renders a JS-heavy webpage in headless Chromium and extracts live DOM images (with
/// `naturalWidth`/`naturalHeight`), videos, links, and metadata.
pub async fn extract_rendered_page(
    pool: &BrowserPool,
    url: &str,
    allow_localhost: bool,
    wait_ms: Option<u64>,
) -> Result<PageExtract, String> {
    let page = pool.open_page(allow_localhost).await?;
    let res = async {
        let opts = ScreenshotOpts {
            url: url.to_string(),
            preset: Some("1080p".into()),
            width: None,
            height: None,
            dpr: None,
            full_page: false,
            theme: Some("light".into()),
            format: None,
            quality: None,
            wait_for_selector: None,
            wait_ms: Some(wait_ms.unwrap_or(600)),
            clean: false,
            hide_selectors: Vec::new(),
            allow_localhost,
        };
        let _ = prepare_page(&page, &opts, true).await?;
        let val: serde_json::Value = page
            .evaluate(
                r#"(() => {
                    const abs = (u) => { if (!u || !String(u).trim()) return ''; try { return new URL(u, location.href).href; } catch { return ''; } };
                    const isHttp = (u) => /^https?:\/\//i.test(u);
                    const imgs = [];
                    const addImg = (u, alt, w, h, src) => {
                        const a = abs(u);
                        if (!a || !isHttp(a)) return;
                        imgs.push({ url: a, alt: alt || null, width: w > 0 ? w : null, height: h > 0 ? h : null, source: src });
                    };
                    document.querySelectorAll('img').forEach(el => {
                        addImg(el.currentSrc || el.getAttribute('src'), el.alt, el.naturalWidth, el.naturalHeight, 'dom_img');
                        const ds = el.getAttribute('data-src') || el.getAttribute('data-original');
                        if (ds) addImg(ds, el.alt, el.naturalWidth, el.naturalHeight, 'dom_data_src');
                    });
                    document.querySelectorAll('*').forEach(el => {
                        const bg = getComputedStyle(el).backgroundImage;
                        if (!bg || bg === 'none' || !bg.includes('url(')) return;
                        const m = bg.match(/url\(['"]?([^'")\s]+)['"]?\)/i);
                        if (m) addImg(m[1], null, 0, 0, 'dom_css_bg');
                    });
                    const videos = [];
                    const seenV = new Set();
                    document.querySelectorAll('video, video source').forEach(el => {
                        const raw = el.currentSrc || el.getAttribute('src');
                        const a = abs(raw);
                        if (a && isHttp(a) && !seenV.has(a)) {
                            seenV.add(a);
                            videos.push({ url: a, kind: a.includes('.m3u8') ? 'hls' : a.includes('.mpd') ? 'dash' : 'video', title: el.title || null, mime_type: el.type || null });
                        }
                    });
                    const links = [];
                    document.querySelectorAll('a[href]').forEach(el => {
                        const a = abs(el.href);
                        if (a && isHttp(a) && links.length < 200) links.push({ url: a, text: (el.textContent || '').trim().slice(0, 120) || null });
                    });
                    const og = (p) => document.querySelector(`meta[property="${p}"], meta[name="${p}"]`)?.content || null;
                    return {
                        page_url: location.href,
                        title: og('og:title') || document.title || null,
                        description: og('og:description') || og('description') || null,
                        site_name: og('og:site_name') || null,
                        images: imgs,
                        videos,
                        links,
                    };
                })()"#,
            )
            .await
            .map_err(|e| e.to_string())?
            .into_value()
            .map_err(|e| e.to_string())?;

        let images = val
            .get("images")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|i| {
                        let u = i.get("url")?.as_str()?.to_string();
                        let fmt = crate::images::format_from_url(&u);
                        let w = i.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);
                        let h = i.get("height").and_then(|v| v.as_u64()).map(|v| v as u32);
                        Some(DiscoveredImage {
                            url: u,
                            original_url: None,
                            alt: i.get("alt").and_then(|v| v.as_str()).map(String::from),
                            format: fmt,
                            width: w,
                            height: h,
                            size_bytes: None,
                            source: i.get("source").and_then(|v| v.as_str()).unwrap_or("dom").into(),
                            verified: w.is_some() && h.is_some(),
                            upscaled: false,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let videos = val
            .get("videos")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        Some(DiscoveredVideo {
                            url: v.get("url")?.as_str()?.to_string(),
                            kind: v.get("kind").and_then(|x| x.as_str()).unwrap_or("video").into(),
                            title: v.get("title").and_then(|x| x.as_str()).map(String::from),
                            mime_type: v.get("mime_type").and_then(|x| x.as_str()).map(String::from),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let links = val
            .get("links")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|l| {
                        let u = l.get("url")?.as_str()?.to_string();
                        let ext = url::Url::parse(&u)
                            .ok()
                            .and_then(|p| p.path().rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()));
                        Some(DiscoveredLink {
                            url: u,
                            text: l.get("text").and_then(|x| x.as_str()).map(String::from),
                            ext,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok::<_, String>(PageExtract {
            page_url: val.get("page_url").and_then(|v| v.as_str()).unwrap_or(url).into(),
            title: val.get("title").and_then(|v| v.as_str()).map(String::from),
            description: val.get("description").and_then(|v| v.as_str()).map(String::from),
            site_name: val.get("site_name").and_then(|v| v.as_str()).map(String::from),
            images,
            videos,
            links,
        })
    }
    .await;
    page.close().await;
    pool.touch().await;
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn chromium_screenshot_element_and_idle_shutdown() {
        if locate_chromium("").is_none() {
            return;
        }
        use axum::{response::Html, routing::get, Router};
        let app = Router::new().route(
            "/",
            get(|| async {
                Html(
                    r#"<!doctype html><html><head><meta charset="utf-8"><style>
                    body { margin: 0; font-family: sans-serif; height: 2600px; background: #ffffff; color: #111111; }
                    @media (prefers-color-scheme: dark) { body { background: #10141d; color: #eef2f9; } }
                    #hero { width: 640px; height: 240px; margin: 40px; padding: 24px; background: #2563eb; color: #fff; }
                    .cookie-banner { position: fixed; bottom: 0; width: 100%; height: 80px; background: #ff0000; }
                    </style></head><body>
                    <div id="hero"><h1>Nehir MCP Test Heading</h1><p>Unique target phrase for capture.</p></div>
                    <div class="cookie-banner">Cookie Consent</div>
                    </body></html>"#,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let pool = BrowserPool::new("", Duration::from_secs(2));
        let tmp = tempfile::tempdir().unwrap();
        let url = format!("http://127.0.0.1:{}/", addr.port());

        // 1. SSRF check: allow_localhost=false must fail
        let blocked = screenshot_webpage(
            &pool,
            ScreenshotOpts {
                url: url.clone(),
                preset: Some("1080p".into()),
                width: None,
                height: None,
                dpr: None,
                full_page: false,
                theme: Some("light".into()),
                format: Some("png".into()),
                quality: None,
                wait_for_selector: None,
                wait_ms: Some(100),
                clean: false,
                hide_selectors: Vec::new(),
                allow_localhost: false,
            },
            &tmp.path().join("blocked.png"),
        )
        .await;
        assert!(blocked.is_err());

        // 2. Light vs dark + full page
        let light_p = tmp.path().join("light.png");
        let dark_p = tmp.path().join("dark.png");
        let r_light = screenshot_webpage(
            &pool,
            ScreenshotOpts {
                url: url.clone(),
                preset: Some("1080p".into()),
                width: None,
                height: None,
                dpr: None,
                full_page: true,
                theme: Some("light".into()),
                format: Some("png".into()),
                quality: None,
                wait_for_selector: None,
                wait_ms: Some(150),
                clean: true,
                hide_selectors: Vec::new(),
                allow_localhost: true,
            },
            &light_p,
        )
        .await
        .unwrap();
        assert_eq!(r_light.width, 1920);
        assert!(r_light.height >= 2600);

        let r_dark = screenshot_webpage(
            &pool,
            ScreenshotOpts {
                url: url.clone(),
                preset: Some("1080p".into()),
                width: None,
                height: None,
                dpr: None,
                full_page: false,
                theme: Some("dark".into()),
                format: Some("png".into()),
                quality: None,
                wait_for_selector: None,
                wait_ms: Some(150),
                clean: true,
                hide_selectors: Vec::new(),
                allow_localhost: true,
            },
            &dark_p,
        )
        .await
        .unwrap();
        assert_eq!(r_dark.width, 1920);
        assert_eq!(r_dark.height, 1080);

        let l_img = image::open(&light_p).unwrap().to_rgb8();
        let d_img = image::open(&dark_p).unwrap().to_rgb8();
        // Top-left corner reflects body background (white vs dark)
        assert!(l_img.get_pixel(5, 5)[0] > 200);
        assert!(d_img.get_pixel(5, 5)[0] < 60);

        // 3. Element screenshot by text match
        let el_p = tmp.path().join("el.png");
        let r_el = screenshot_element(
            &pool,
            ElementScreenshotOpts {
                base: ScreenshotOpts {
                    url: url.clone(),
                    preset: Some("1080p".into()),
                    width: None,
                    height: None,
                    dpr: None,
                    full_page: false,
                    theme: Some("dark".into()),
                    format: Some("png".into()),
                    quality: None,
                    wait_for_selector: None,
                    wait_ms: Some(100),
                    clean: true,
                    hide_selectors: Vec::new(),
                    allow_localhost: true,
                },
                selector: None,
                text: Some("Unique target phrase".into()),
                context: Some("section".into()),
                padding_px: 12,
                max_height: None,
            },
            &el_p,
        )
        .await
        .unwrap();
        assert!(r_el.width > 100 && r_el.height > 20);

        // 4. Idle shutdown closes browser
        assert!(pool.is_running().await);
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert!(!pool.is_running().await);

        srv.abort();
    }
}
