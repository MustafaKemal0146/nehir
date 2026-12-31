// Nehir — masaüstü kabuğu (Tauri). Arayüz ui/ klasöründe; indirme mantığı nehir-core'da.
mod update;

use nehir_core::manager::{Event, Manager as Downloads};
use nehir_core::model::{Kind, NewDownload};
use nehir_core::settings::{Paths, Settings};
use nehir_core::{bridge, native, nettune, video};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

struct AppState {
    downloads: Downloads,
    bridge: Mutex<Option<CancellationToken>>,
    listening: Arc<AtomicBool>,
    after: Mutex<AfterAll>,
}

/// "İndirmeler bitince": uyku, kapatma ya da çıkış. Kalıcı değildir (uygulama yeniden açılınca kapalı başlar),
/// böylece unutulmuş bir "kapat" ayarı bilgisayarı beklenmedik anda kapatmaz.
#[derive(Default)]
struct AfterAll {
    action: String,
    /// Kurulduktan sonra en az bir indirme tamamlandı mı? (Boş listeyle kurulunca hemen tetiklenmesin.)
    completed_since: bool,
    /// Geri sayım sürüyorsa: `true` gönderilirse hemen yap, `false` ise vazgeç.
    countdown: Option<tokio::sync::oneshot::Sender<bool>>,
}

const AFTER_ACTIONS: &[&str] = &["none", "sleep", "shutdown", "quit"];
const AFTER_COUNTDOWN_SECS: u64 = 60;

type Res<T> = Result<T, String>;

// ---------- Komutlar ----------

#[tauri::command]
fn list_downloads(state: State<AppState>) -> Vec<nehir_core::model::Download> {
    state.downloads.list()
}

#[tauri::command]
fn add_downloads(state: State<AppState>, urls: Vec<String>, video: bool, quality: Option<String>, checksum: Option<String>) -> Res<()> {
    let checksum = match checksum.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => Some(nehir_core::checksum::normalize(c).ok_or("invalid_checksum")?),
        None => None,
    };
    let single = urls.len() == 1;
    let mut last_err = None;
    for url in urls {
        let req = NewDownload {
            url,
            kind: if video { Kind::Video } else { Kind::File },
            quality: quality.clone().filter(|_| video),
            // Özet tek bir dosyaya aittir; birden çok adreste kullanılmaz.
            checksum: checksum.clone().filter(|_| single),
            ..Default::default()
        };
        if let Err(e) = state.downloads.add(req) {
            last_err = Some(e);
        }
    }
    last_err.map_or(Ok(()), Err)
}

fn parse_id(id: &str) -> Res<Uuid> {
    Uuid::parse_str(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn pause(state: State<AppState>, id: String) -> Res<()> {
    state.downloads.pause(parse_id(&id)?);
    Ok(())
}
#[tauri::command]
fn resume(state: State<AppState>, id: String) -> Res<()> {
    state.downloads.resume(parse_id(&id)?);
    Ok(())
}
#[tauri::command]
fn cancel(state: State<AppState>, id: String) -> Res<()> {
    state.downloads.cancel(parse_id(&id)?);
    Ok(())
}
#[tauri::command]
fn remove(state: State<AppState>, id: String, delete_file: bool) -> Res<()> {
    state.downloads.remove(parse_id(&id)?, delete_file);
    Ok(())
}
#[tauri::command]
fn pause_all(state: State<AppState>) {
    state.downloads.pause_all();
}
#[tauri::command]
fn resume_all(state: State<AppState>) {
    state.downloads.resume_all();
}
#[tauri::command]
fn clear_finished(state: State<AppState>) {
    state.downloads.clear_finished();
}
#[tauri::command]
fn verify_checksum(state: State<AppState>, id: String, expected: Option<String>) -> Res<()> {
    state.downloads.verify(parse_id(&id)?, expected)
}

#[tauri::command]
fn get_after_all(state: State<AppState>) -> String {
    let a = state.after.lock().unwrap();
    if a.action.is_empty() {
        "none".into()
    } else {
        a.action.clone()
    }
}

#[tauri::command]
fn set_after_all(app: AppHandle, state: State<AppState>, action: String) -> Res<String> {
    if !AFTER_ACTIONS.contains(&action.as_str()) || (in_flatpak() && matches!(action.as_str(), "shutdown" | "sleep")) {
        return Err("geçersiz işlem".into());
    }
    {
        let mut a = state.after.lock().unwrap();
        if let Some(tx) = a.countdown.take() {
            let _ = tx.send(false);
        }
        a.action = action.clone();
        a.completed_since = false;
    }
    let _ = app.emit("after-all-changed", &action);
    Ok(action)
}

/// Geri sayımı yanıtlar: `now` ise hemen uygular, değilse vazgeçer (işlem "hiçbir şey"e döner).
#[tauri::command]
fn answer_after_all(app: AppHandle, state: State<AppState>, now: bool) {
    let tx = state.after.lock().unwrap().countdown.take();
    if let Some(tx) = tx {
        let _ = tx.send(now);
    }
    if !now {
        state.after.lock().unwrap().action = "none".into();
        let _ = app.emit("after-all-changed", "none");
    }
}

#[tauri::command]
fn open_extension_folder() -> Res<()> {
    open_path(&extension_dir().ok_or("eklenti klasörü bulunamadı")?)
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    state.downloads.settings()
}

#[tauri::command]
fn set_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Settings {
    let old = state.downloads.settings();
    let new = state.downloads.update_settings(settings);
    if new.port != old.port {
        start_bridge(&app);
    }
    if !in_flatpak() && new.autostart != old.autostart {
        set_autostart(new.autostart);
    }
    new
}

fn extension_dir() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("NEHIR_EXTENSION_DIR") {
        c.push(p.into());
    }
    c.push("/usr/share/nehir/extension/chrome".into());
    if let Ok(exe) = std::env::current_exe() {
        // geliştirme: target/{debug,release}/nehir → ../../extension/dist/chrome
        for up in exe.ancestors().skip(1).take(4) {
            c.push(up.join("extension/dist/chrome"));
        }
    }
    c.into_iter().find(|p| p.join("manifest.json").exists())
}

fn native_host_binary() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            c.push(dir.join(nehir_core::platform::exe_name("nehir-native-host")));
        }
    }
    {
        c.push("/usr/lib/nehir/nehir-native-host".into());
        c.push("/usr/bin/nehir-native-host".into());
    }
    c.into_iter().find(|p| p.exists())
}

/// Native messaging kaydını yapar ve kaydedilen tarayıcıların adlarını döndürür.
fn register_native_hosts() -> Res<Vec<String>> {
    if in_flatpak() { return Ok(Vec::new()); }
    let host = native_host_binary().ok_or("nehir-native-host bulunamadı")?;
    let ids = [native::CHROME_EXTENSION_ID.to_string()];
    let done = {
        let home = dirs::home_dir().ok_or("ev dizini bulunamadı")?;
        native::register_for_user(&home, &host, &ids)
    };
    Ok(done.into_iter().map(|r| r.browser.to_string()).collect())
}

#[tauri::command]
fn get_status(state: State<AppState>) -> serde_json::Value {
    let s = state.downloads.settings();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "ytdlp": state.downloads.ytdlp_path().is_some(),
        "port": s.port,
        "language": s.resolved_language(),
        "listening": state.listening.load(Ordering::SeqCst),
        "net_supported": !in_flatpak(),
        "extension_path": extension_dir().map(|p| p.to_string_lossy().into_owned()),
        "extensions_seen": state.downloads.extensions_seen(),
    })
}

fn open_path(path: &std::path::Path) -> Res<()> {
    nehir_core::platform::open_path(path)
}

#[tauri::command]
fn open_file(state: State<AppState>, id: String) -> Res<()> {
    let d = state.downloads.get(parse_id(&id)?).ok_or("kayıt bulunamadı")?;
    open_path(&d.final_path())
}

#[tauri::command]
fn open_folder(state: State<AppState>, id: String) -> Res<()> {
    let d = state.downloads.get(parse_id(&id)?).ok_or("kayıt bulunamadı")?;
    let file = d.final_path();
    if file.exists() {
        nehir_core::platform::reveal_path(&file)
    } else {
        open_path(&d.dir)
    }
}

#[tauri::command]
async fn install_ytdlp(app: AppHandle, state: State<'_, AppState>) -> Res<()> {
    let client = state.downloads.http_client();
    video::install_ytdlp(&client, state.downloads.paths(), |p| {
        let _ = app.emit("tool-install-progress", p);
    })
    .await
    .map(|_| ())
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |p| {
        let _ = tx.send(p.map(|p| p.to_string()));
    });
    rx.await.ok().flatten()
}

#[tauri::command]
fn register_native_host() -> Res<Vec<String>> {
    register_native_hosts()
}

#[tauri::command]
fn net_inspect() -> nettune::NetReport {
    nettune::inspect()
}

fn net_parts(tcp: bool, wifi: bool) -> Vec<&'static str> {
    let mut v = Vec::new();
    if tcp {
        v.push("tcp");
    }
    if wifi {
        v.push("wifi");
    }
    v
}

/// Ağ ayarlarını uygular (yönetici parolası penceresi açılır). Yalnızca kullanıcının tıklamasıyla çağrılır.
#[tauri::command]
async fn net_apply(tcp: bool, wifi: bool) -> Res<()> {
    let parts = net_parts(tcp, wifi);
    tauri::async_runtime::spawn_blocking(move || nettune::run_helper("apply", &parts))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn net_revert(tcp: bool, wifi: bool) -> Res<()> {
    let parts = net_parts(tcp, wifi);
    tauri::async_runtime::spawn_blocking(move || nettune::run_helper("revert", &parts))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn copy_text(app: AppHandle, text: String) -> Res<()> {
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_clipboard(app: AppHandle) -> String {
    app.clipboard().read_text().unwrap_or_default()
}

// ---------- Köprü ----------

fn start_bridge(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Some(old) = state.bridge.lock().unwrap().take() {
        old.cancel();
    }
    let token = CancellationToken::new();
    *state.bridge.lock().unwrap() = Some(token.clone());
    let manager = state.downloads.clone();
    let listening = state.listening.clone();
    let port = manager.settings().port;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Port değişiminde eski dinleyicinin kapanması için kısa bekleme ve birkaç deneme.
        let mut listener = None;
        for _ in 0..10 {
            match bridge::bind(port).await {
                Ok(l) => {
                    listener = Some(l);
                    break;
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(300)).await,
            }
        }
        let Some(listener) = listener else {
            tracing::warn!("127.0.0.1:{port} dinlenemiyor");
            listening.store(false, Ordering::SeqCst);
            let _ = app.emit("bridge-error", port);
            return;
        };
        listening.store(true, Ordering::SeqCst);
        tracing::info!("köprü 127.0.0.1:{port} üzerinde dinliyor");
        let _ = bridge::serve(listener, manager, token).await;
        listening.store(false, Ordering::SeqCst);
    });
}

// ---------- Yardımcılar ----------

/// Arayüz dili bilgisayarın diline göre (Türkçe ise Türkçe, değilse İngilizce); ayardan değiştirilebilir.
fn is_turkish(settings: &Settings) -> bool {
    settings.resolved_language() == "tr"
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn autostart_file() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("autostart/nehir.desktop"))
}

fn set_autostart(on: bool) {
    let Some(file) = autostart_file() else { return };
    if !on {
        let _ = std::fs::remove_file(file);
        return;
    }
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "nehir".into());
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Nehir\nExec=\"{exe}\" --background\nIcon=nehir\nX-GNOME-Autostart-enabled=true\nTerminal=false\n"
    );
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, entry);
}

fn looks_capturable(url: &str, settings: &Settings) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    if !matches!(u.scheme(), "http" | "https") {
        return false;
    }
    let host = u.host_str().unwrap_or("").to_lowercase();
    const VIDEO: &[&str] = &[
        "youtube.com",
        "youtu.be",
        "vimeo.com",
        "dailymotion.com",
        "twitch.tv",
        "tiktok.com",
        "bilibili.com",
    ];
    if VIDEO.iter().any(|v| host == *v || host.ends_with(&format!(".{v}"))) {
        return true;
    }
    let ext = u.path().rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    !ext.is_empty() && settings.capture_extensions.contains(&ext)
}

fn spawn_clipboard_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last = String::new();
        loop {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let state = app.state::<AppState>();
            let settings = state.downloads.settings();
            if !settings.monitor_clipboard {
                continue;
            }
            let Ok(text) = app.clipboard().read_text() else { continue };
            let text = text.trim().to_string();
            if text.is_empty() || text == last || text.contains('\n') || text.len() > 2048 {
                continue;
            }
            last = text.clone();
            if looks_capturable(&text, &settings) {
                let _ = app.emit("clipboard-url", text);
            }
        }
    });
}

fn spawn_event_forwarder(app: AppHandle) {
    let mut rx = app.state::<AppState>().downloads.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(Event::Updated(d)) => {
                    // Yalnızca durum değişimlerinde (ilerleme bildirimlerinde değil) "bitince" denetimi.
                    let check = !matches!(
                        d.state,
                        nehir_core::model::State::Downloading
                            | nehir_core::model::State::Probing
                            | nehir_core::model::State::Processing
                    );
                    let _ = app.emit("download-updated", d);
                    if check {
                        check_after_all(&app);
                    }
                }
                Ok(Event::Removed(id)) => {
                    let _ = app.emit("download-removed", id);
                }
                Ok(Event::Settings(s)) => {
                    let _ = app.emit("settings-changed", s);
                }
                Ok(Event::Completed(d)) => {
                    let settings = app.state::<AppState>().downloads.settings();
                    if settings.notifications {
                        notify(&app, &d, true, is_turkish(&settings));
                    }
                    app.state::<AppState>().after.lock().unwrap().completed_since = true;
                    let _ = app.emit("download-completed", d);
                    check_after_all(&app);
                }
                Ok(Event::Failed(d)) => {
                    let settings = app.state::<AppState>().downloads.settings();
                    if settings.notifications {
                        notify(&app, &d, false, is_turkish(&settings));
                    }
                    check_after_all(&app);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
}

// ---------- Bildirimler ----------

/// Yanıtı (düğme tıklaması) beklenen bildirim sayısı. Her biri bir iş parçacığı tutar; sınırı aşınca düğmesiz gösterilir.
static WAITING_NOTIFICATIONS: AtomicUsize = AtomicUsize::new(0);
const MAX_WAITING_NOTIFICATIONS: usize = 8;

/// Düğmeli masaüstü bildirimi: tamamlanınca "Aç" / "Klasörü göster", başarısız olunca "Tekrar dene".
/// Bildirimin kendisine tıklamak Nehir'i öne getirir.
fn notify(app: &AppHandle, d: &nehir_core::model::Download, completed: bool, tr: bool) {
    let title = match (completed, tr) {
        (true, true) => "İndirme tamamlandı",
        (true, false) => "Download completed",
        (false, true) => "İndirme başarısız",
        (false, false) => "Download failed",
    };
    let mut body = d.file_name.clone();
    if d.checksum_ok == Some(true) {
        body.push_str(if tr { "\n✓ Dosya doğrulandı" } else { "\n✓ File verified" });
    } else if d.checksum_ok == Some(false) {
        body.push_str(if tr {
            "\n⚠ Doğrulama başarısız: dosya bozuk olabilir"
        } else {
            "\n⚠ Verification failed: the file may be corrupt"
        });
    }
    let mut n = notify_rust::Notification::new();
    n.appname("Nehir").summary(title).body(&body).icon("nehir");
    let with_actions = WAITING_NOTIFICATIONS.load(Ordering::SeqCst) < MAX_WAITING_NOTIFICATIONS;
    if with_actions {
        n.action("default", if tr { "Nehir'i aç" } else { "Open Nehir" });
        if completed {
            n.action("open", if tr { "Aç" } else { "Open" });
            n.action("folder", if tr { "Klasörü göster" } else { "Show in folder" });
        } else {
            n.action("retry", if tr { "Tekrar dene" } else { "Retry" });
        }
    }
    {
        let handle = match n.show() {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!("bildirim gösterilemedi: {e}");
                return;
            }
        };
        if !with_actions {
            return;
        }
        let app = app.clone();
        let (id, path, dir) = (d.id, d.final_path(), d.dir.clone());
        WAITING_NOTIFICATIONS.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            handle.wait_for_action(|action| match action {
                "open" => {
                    let _ = open_path(&path);
                }
                "folder" => {
                    let _ = open_path(&dir);
                }
                "retry" => app.state::<AppState>().downloads.resume(id),
                "default" => {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || show_main(&a));
                }
                _ => {}
            });
            WAITING_NOTIFICATIONS.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

// ---------- İndirmeler bitince ----------

/// Kuyrukta iş kalmadıysa ve bir işlem kuruluysa geri sayımı başlatır.
fn check_after_all(app: &AppHandle) {
    use nehir_core::model::State as S;
    let state = app.state::<AppState>();
    let action = {
        let a = state.after.lock().unwrap();
        if a.action.is_empty() || a.action == "none" || !a.completed_since || a.countdown.is_some() {
            return;
        }
        a.action.clone()
    };
    let busy = state
        .downloads
        .list()
        .iter()
        .any(|d| matches!(d.state, S::Queued | S::Probing | S::Downloading | S::Processing | S::Waiting));
    if busy {
        return;
    }
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    state.after.lock().unwrap().countdown = Some(tx);
    let _ = app.emit("after-all-countdown", json!({ "action": action, "seconds": AFTER_COUNTDOWN_SECS }));
    let a = app.clone();
    let _ = app.run_on_main_thread(move || show_main(&a));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let go = tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(AFTER_COUNTDOWN_SECS)) => true,
            r = rx => r.unwrap_or(false),
        };
        let state = app.state::<AppState>();
        // Geri sayım sırasında yeni indirme eklendiyse şimdilik bekle (işlem kurulu kalır, sonra yeniden tetiklenir).
        let busy = state
            .downloads
            .list()
            .iter()
            .any(|d| matches!(d.state, S::Queued | S::Probing | S::Downloading | S::Processing | S::Waiting));
        {
            let mut a = state.after.lock().unwrap();
            a.countdown = None;
            if !go || busy {
                if busy {
                    let _ = app.emit("after-all-changed", a.action.clone());
                }
                return;
            }
            a.action = "none".into();
            a.completed_since = false;
        }
        let _ = app.emit("after-all-changed", "none");
        run_after_all(&app, &action);
    });
}

fn run_after_all(app: &AppHandle, action: &str) {
    tracing::info!("indirmeler bitti, işlem: {action}");
    let ok = match action {
        "sleep" => nehir_core::platform::suspend(),
        "shutdown" => nehir_core::platform::power_off(),
        "quit" => {
            app.exit(0);
            true
        }
        _ => true,
    };
    if !ok {
        let _ = app.emit("after-all-failed", action);
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let tr = is_turkish(&app.state::<AppState>().downloads.settings());
    let (t_show, t_add, t_pause, t_resume, t_quit) = if tr {
        ("Nehir'i göster", "İndirme ekle…", "Tümünü duraklat", "Tümünü sürdür", "Çık")
    } else {
        ("Show Nehir", "Add download…", "Pause all", "Resume all", "Quit")
    };
    let show = MenuItem::with_id(app, "show", t_show, true, None::<&str>)?;
    let add = MenuItem::with_id(app, "add", t_add, true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", t_pause, true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume", t_resume, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", t_quit, true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &add, &sep, &pause, &resume, &sep, &quit])?;

    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/128x128.png"))?;
    TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("Nehir")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "add" => {
                show_main(app);
                let _ = app.emit("open-add-dialog", ());
            }
            "pause" => app.state::<AppState>().downloads.pause_all(),
            "resume" => app.state::<AppState>().downloads.resume_all(),
            "quit" => quit_safely(app.clone()),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn quit_safely(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let m = app.state::<AppState>().downloads.clone();
        match m.shutdown().await {
            Ok(()) => app.exit(0),
            Err(e) => {
                m.restart_queue();
                app.dialog().message(e).show(|_| {});
            }
        }
    });
}

fn cli(m: &Downloads, args: impl Iterator<Item = String>) {
    for url in args.skip(1).filter(|v| v.starts_with("https://") || v.starts_with("http://")) {
        if let Err(e) = m.add(NewDownload { url, ..Default::default() }) {
            tracing::warn!("{e}")
        }
    }
}

#[tauri::command]
fn renew(state: State<AppState>, id: String, url: Option<String>) -> Res<()> {
    let id = parse_id(&id)?;
    if let Some(url) = url {
        state.downloads.renew(id, NewDownload { url, ..Default::default() })
    } else {
        state.downloads.arm_renewal(id)
    }
}
#[tauri::command]
fn set_limit(state: State<AppState>, id: String, kbps: u64) -> Res<()> {
    state.downloads.set_limit(parse_id(&id)?, kbps);
    Ok(())
}

fn maybe_exec_mcp() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("mcp")) {
        return;
    }
    let bin = nehir_core::mcp_cfg::locate_nehir_mcp_binary();
    let rest: Vec<std::ffi::OsString> = args.collect();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(&bin).args(&rest).exec();
        eprintln!("nehir-mcp çalıştırılamadı ({}): {err}", bin.display());
        std::process::exit(127);
    }
    #[cfg(not(unix))]
    {
        match std::process::Command::new(&bin).args(&rest).status() {
            Ok(st) => std::process::exit(st.code().unwrap_or(1)),
            Err(err) => {
                eprintln!("nehir-mcp çalıştırılamadı ({}): {err}", bin.display());
                std::process::exit(127);
            }
        }
    }
}

fn main() {
    maybe_exec_mcp();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let background = std::env::args().any(|a| a == "--background");

    tauri::Builder::default()
        .manage(Scan::default())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            show_main(app);
            cli(&app.state::<AppState>().downloads, args.into_iter())
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(move |app| {
            let downloads = match tauri::async_runtime::block_on(async { Downloads::try_new(Paths::default_dirs()) }) {
                Ok(m) => m,
                Err(e) => {
                    let msg = if nehir_core::util::system_language() == "tr" {
                        "Kayıt okunamadı. Özgün dosya korunuyor."
                    } else {
                        "Could not load saved data. Original file preserved."
                    };
                    app.dialog().message(format!("{msg}\\n{e}")).blocking_show();
                    return Err(e.into());
                }
            };
            cli(&downloads, std::env::args());
            app.manage(AppState {
                downloads,
                bridge: Mutex::new(None),
                listening: Arc::new(AtomicBool::new(false)),
                after: Mutex::new(AfterAll::default()),
            });
            let handle = app.handle().clone();

            // Kurulu tarayıcılara native messaging kaydı (uygulama kapalıyken eklentinin onu başlatabilmesi için).
            match register_native_hosts() {
                Ok(done) => tracing::info!("native host kaydedildi: {}", done.join(", ")),
                Err(e) => tracing::info!("native host kaydedilmedi: {e}"),
            }

            start_bridge(&handle);
            spawn_event_forwarder(handle.clone());
            spawn_clipboard_watcher(handle.clone());
            if !in_flatpak() {
                if let Err(e) = build_tray(&handle) {
                    tracing::warn!("sistem tepsisi kurulamadı: {e}");
                }
            }
            if let Some(w) = app.get_webview_window("main") {
                if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png")) {
                    let _ = w.set_icon(icon);
                }
                if !background || in_flatpak() {
                    let _ = w.show();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.app_handle().state::<AppState>();
                if !in_flatpak() && state.downloads.settings().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    api.prevent_close();
                    quit_safely(window.app_handle().clone());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            scan_site,
            stop_scan,
            update::check_update,
            update::open_release_url,
            update::install_update,
            renew,
            set_limit,
            list_downloads,
            add_downloads,
            pause,
            resume,
            cancel,
            remove,
            pause_all,
            resume_all,
            clear_finished,
            get_settings,
            set_settings,
            get_status,
            open_file,
            open_folder,
            install_ytdlp,
            pick_folder,
            register_native_host,
            copy_text,
            read_clipboard,
            net_inspect,
            net_apply,
            net_revert,
            verify_checksum,
            get_after_all,
            set_after_all,
            answer_after_all,
            open_extension_folder,
            list_agent_downloads,
            clear_agent_downloads,
            open_agent_file,
            open_agent_folder,
            mcp_status,
            mcp_install,
            mcp_uninstall,
            mcp_print_config,
            scan_page_images,
        ])
        .run(tauri::generate_context!())
        .expect("Nehir başlatılamadı");
}

#[derive(Default)]
struct Scan(Mutex<Option<CancellationToken>>);

#[tauri::command]
fn stop_scan(state: State<Scan>) {
    if let Some(token) = state.0.lock().unwrap().as_ref() {
        token.cancel()
    }
}

#[tauri::command]
async fn scan_site(state: State<'_, Scan>, url: String, depth: u8, types: String, local: bool) -> Res<Vec<String>> {
    let token = CancellationToken::new();
    {
        let mut slot = state.0.lock().unwrap();
        if slot.is_some() {
            return Err("busy".into());
        }
        *slot = Some(token.clone());
    }
    let mut cmd = tokio::process::Command::new("/usr/bin/python3");
    cmd.kill_on_drop(true).args([
        "-I",
        "-c",
        include_str!("scan.py"),
        &url,
        &depth.to_string(),
        &types,
        &local.to_string(),
    ]);
    let result = tokio::select! {
        _=token.cancelled()=>Err("cancelled".into()),
        out=tokio::time::timeout(Duration::from_secs(90),cmd.output())=>{
            match out{
                Ok(Ok(out)) if out.status.success()=>serde_json::from_slice(&out.stdout).map_err(|e|e.to_string()),
                _=>Err("scan_failed".into())
            }
        }
    };
    *state.0.lock().unwrap() = None;
    result
}

#[tauri::command]
fn list_agent_downloads(limit: Option<usize>, offset: Option<usize>) -> Res<Vec<nehir_core::agent_store::AgentDownloadRecord>> {
    let store = nehir_core::agent_store::AgentStore::new(Paths::default_dirs());
    store.list_history(limit.unwrap_or(100), offset.unwrap_or(0), None, None).map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_agent_downloads() -> Res<()> {
    let store = nehir_core::agent_store::AgentStore::new(Paths::default_dirs());
    store.clear_history().map_err(|e| e.to_string())
}

#[tauri::command]
fn open_agent_file(path: String) -> Res<()> {
    let p = PathBuf::from(path);
    let store = nehir_core::agent_store::AgentStore::new(Paths::default_dirs());
    if !store.contains_output_path(&p) {
        return Err("dosya ajan geçmişinde bulunamadı".into());
    }
    open_path(&p)
}

#[tauri::command]
fn open_agent_folder(path: String) -> Res<()> {
    let p = PathBuf::from(path);
    let store = nehir_core::agent_store::AgentStore::new(Paths::default_dirs());
    if !store.contains_output_path(&p) {
        return Err("dosya ajan geçmişinde bulunamadı".into());
    }
    if p.exists() {
        nehir_core::platform::reveal_path(&p)
    } else {
        open_path(p.parent().unwrap_or(&p))
    }
}

// Async: these spawn other programs (versions, agent CLIs) and must not freeze the window.
#[tauri::command]
async fn mcp_status(state: State<'_, AppState>) -> Res<nehir_core::mcp_cfg::DoctorReport> {
    let settings = state.downloads.settings();
    tauri::async_runtime::spawn_blocking(move || {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        nehir_core::mcp_cfg::doctor(&Paths::default_dirs(), &settings, &home)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn mcp_install(target: String) -> Res<nehir_core::mcp_cfg::InstallResult> {
    let t = nehir_core::mcp_cfg::AgentTarget::parse(&target).ok_or("geçersiz ajan")?;
    let home = dirs::home_dir().ok_or("ev dizini bulunamadı")?;
    let cmd = nehir_core::mcp_cfg::locate_nehir_mcp_binary().to_string_lossy().into_owned();
    let r = nehir_core::mcp_cfg::install_agent(t, &home, nehir_core::mcp_cfg::Scope::User, None, &cmd, &[], true);
    if r.ok { Ok(r) } else { Err(r.message.unwrap_or_else(|| "kurulum başarısız".into())) }
}

#[tauri::command]
async fn mcp_uninstall(target: String) -> Res<nehir_core::mcp_cfg::InstallResult> {
    let t = nehir_core::mcp_cfg::AgentTarget::parse(&target).ok_or("geçersiz ajan")?;
    let home = dirs::home_dir().ok_or("ev dizini bulunamadı")?;
    let r = nehir_core::mcp_cfg::uninstall_agent(t, &home, nehir_core::mcp_cfg::Scope::User, None, true);
    if r.ok { Ok(r) } else { Err(r.message.unwrap_or_else(|| "kaldırma başarısız".into())) }
}

#[tauri::command]
fn mcp_print_config(format: String) -> String {
    let cmd = nehir_core::mcp_cfg::locate_nehir_mcp_binary().to_string_lossy().into_owned();
    nehir_core::mcp_cfg::print_config(&format, &cmd, &[])
}

#[tauri::command]
async fn scan_page_images(
    url: String,
    min_width: Option<u32>,
    min_height: Option<u32>,
    formats: Vec<String>,
) -> Res<Vec<nehir_core::images::DiscoveredImage>> {
    nehir_core::security::validate_public_url(&url, false).await.map_err(|e| e.to_string())?;
    let client = nehir_core::security::build_strict_no_redirect_client(false);
    let (final_url, html) = nehir_core::images::fetch_page_html(&client, &url, false).await.map_err(|e| e.to_string())?;
    let extract = nehir_core::images::extract_images_from_html(&final_url, &html);
    // Images past the probe limit have unknown sizes and are not listed.
    let mut probed = extract.images;
    let mut seen = std::collections::HashSet::new();
    probed.retain(|img| seen.insert(nehir_core::images::canonical_image_key(&img.url)));
    probed.truncate(40);
    let probed = nehir_core::images::resolve_best_images(&client, probed, false, true, 40).await;
    let filter = nehir_core::images::ImageFilter {
        min_width,
        min_height,
        formats,
        dedupe: true,
        ..Default::default()
    };
    Ok(nehir_core::images::filter_and_dedupe(probed, &filter))
}

#[tokio::test]
async fn cli_accepts_http_only() {
    let tmp = tempfile::tempdir().unwrap();
    let m = Downloads::new(Paths {
        config_dir: tmp.path().into(),
        data_dir: tmp.path().into(),
    });
    cli(
        &m,
        ["nehir", "--background", "file:///bad", "https://127.0.0.1:1/test"]
            .into_iter()
            .map(String::from),
    );
    assert_eq!(m.list().len(), 1);
    m.shutdown().await.unwrap();
}
