//! Regressions for the agent (MCP) helpers. Tests that need FFmpeg or Chromium skip without them.

use nehir_core::agent_store::{append_manifest, AgentStore, ManifestEntry};
use nehir_core::browser::{locate_chromium, screenshot_element, BrowserPool, ElementScreenshotOpts, ScreenshotOpts};
use nehir_core::images::download_image_bytes;
use nehir_core::media::{convert_media, extract_video_frames, probe_local_media, trim_video, ConvertOpts};
use nehir_core::video::locate_ffmpeg;
use nehir_core::security::{build_strict_no_redirect_client, PathPolicy};
use nehir_core::settings::Paths;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn paths(root: &Path) -> Paths {
    Paths { config_dir: root.join("cfg"), data_dir: root.join("data") }
}

fn sample_video(dir: &Path, ff: &Path) -> PathBuf {
    let out = dir.join("tanıtım videosu ğ.mp4");
    let ok = std::process::Command::new(ff)
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=10", "-t", "3", "-pix_fmt", "yuv420p"])
        .arg(&out)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    out
}

#[tokio::test]
async fn frame_names_cannot_leave_the_output_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = paths(tmp.path());
    let Some(ff) = locate_ffmpeg(&paths) else { return };
    let video = sample_video(tmp.path(), &ff);
    let out = tmp.path().join("kareler ş");
    for stem in ["../../escape", "/etc/passwd", ".."] {
        let frames = extract_video_frames(&paths, video.to_str().unwrap(), &out, stem, &[1.0], "png", None).await.unwrap();
        assert_eq!(frames[0].1.parent().unwrap(), out, "{stem}");
    }
}

#[tokio::test]
async fn failed_encodes_keep_the_existing_file() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = paths(tmp.path());
    let Some(ff) = locate_ffmpeg(&paths) else { return };
    let video = sample_video(tmp.path(), &ff);
    let target = tmp.path().join("kesit.mp4");
    std::fs::write(&target, b"precious").unwrap();

    let junk = tmp.path().join("junk.mp4");
    std::fs::write(&junk, b"not a video").unwrap();
    assert!(convert_media(&paths, &junk, &target, ConvertOpts::default()).await.is_err());
    assert!(trim_video(&paths, &video, &target, 60.0, Some(61.0), None, true).await.is_err_and(|e| !e.is_empty()) || !target.exists());
    assert!(trim_video(&paths, &video, &video, 0.0, Some(1.0), None, true).await.is_err());
    assert!(probe_local_media(&paths, &video).await.unwrap().duration_sec.unwrap() > 2.0);

    let cut = tmp.path().join("iyi kesit.mp4");
    let meta = trim_video(&paths, &video, &cut, 1.0, Some(2.0), None, true).await.unwrap();
    assert!((meta.duration_sec.unwrap() - 1.0).abs() < 0.3);
    // Nothing temporary is left behind.
    assert!(!std::fs::read_dir(tmp.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".nehir-")));
}

#[tokio::test]
async fn a_timeout_kills_the_whole_process_group() {
    let tmp = tempfile::tempdir().unwrap();
    let marker = tmp.path().join("alive");
    let mut cmd = tokio::process::Command::new("sh");
    cmd.arg("-c").arg(format!("(sleep 1; touch '{}') & wait", marker.display()));
    assert!(nehir_core::platform::run_group(cmd, Duration::from_millis(200)).await.is_err());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!marker.exists(), "grandchild survived the timeout");
}

#[test]
fn symlinks_are_not_written_through() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("proje");
    std::fs::create_dir(&root).unwrap();
    // Dangling link pointing outside the allowed root.
    std::os::unix::fs::symlink(tmp.path().join("outside.png"), root.join("x.png")).unwrap();
    let policy = PathPolicy::new(vec![root.clone()]);
    assert!(policy.resolve_output_file(&root, "x.png", true).is_err());
}

#[test]
fn unreadable_history_and_manifest_are_preserved() {
    let tmp = tempfile::tempdir().unwrap();
    let store = AgentStore::new(paths(tmp.path()));
    let history = paths(tmp.path()).mcp_history_file();
    std::fs::create_dir_all(history.parent().unwrap()).unwrap();
    std::fs::write(&history, b"{half").unwrap();
    let rec = nehir_core::agent_store::AgentDownloadRecord::new("a", None, "t", "u", "file");
    store.record_upsert(rec).unwrap();
    let kept = std::fs::read_dir(history.parent().unwrap())
        .unwrap()
        .any(|e| e.unwrap().file_name().to_string_lossy().contains("corrupt-"));
    assert!(kept);

    let manifest = tmp.path().join("nehir-manifest.json");
    std::fs::write(&manifest, b"user's own notes").unwrap();
    let entry: ManifestEntry = serde_json::from_value(serde_json::json!({
        "source_url": "u", "page_title": null, "site_name": null, "path": "/x", "relative_path": null,
        "media_type": "image", "format": null, "width": null, "height": null, "duration_sec": null,
        "size_bytes": 1, "sha256": null, "captured_at": 0, "tool": "t", "agent_name": "a"
    }))
    .unwrap();
    assert!(append_manifest(tmp.path(), entry).is_err());
    assert_eq!(std::fs::read(&manifest).unwrap(), b"user's own notes");
    assert!(!tmp.path().join("nehir-manifest.lock").exists());
}

async fn serve(html: &'static str) -> String {
    let app = axum::Router::new().route("/", axum::routing::get(move || async move { axum::response::Html(html) }));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await });
    format!("http://{addr}/")
}

#[tokio::test]
async fn private_hosts_are_blocked_at_connect_time() {
    let url = serve("<!doctype html><p>internal</p>").await.replace("127.0.0.1", "localhost");
    let client = build_strict_no_redirect_client(false);
    assert!(client.get(&url).send().await.is_err());
    assert!(download_image_bytes(&build_strict_no_redirect_client(true), &url, true, 1 << 20).await.is_ok());
}

const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><body style="margin:0;font:20px sans-serif">
<main><article style="width:900px">
<div style="position:sticky;top:0;height:60px;background:#f00"></div>
<h1>Büyük Duyuru</h1><div style="height:12000px">uzun gövde</div>
<div class="wrap"><h2>Yeni <em>Işık</em> Modeli</h2></div><p style="height:200px">Ayrıntılar burada.</p>
<p>Çok    boşluklu
     cümle</p><h2>Sonraki Bölüm</h2>
<div><h3>Tanım</h3><span>[değiştir]</span></div><p style="height:150px">Tanım metni.</p><p style="height:3000px">başka</p>
</article></main>"#;

#[tokio::test(flavor = "multi_thread")]
async fn element_screenshots_are_tightly_bounded() {
    if locate_chromium("").is_none() {
        return;
    }
    let url = serve(PAGE).await;
    let tmp = tempfile::tempdir().unwrap();
    let pool = BrowserPool::new("", Duration::from_secs(30));
    let shot = |text: Option<&str>, selector: Option<&str>, dpr: f64| {
        let opts = ElementScreenshotOpts {
            base: serde_json::from_value::<ScreenshotOpts>(serde_json::json!({
                "url": url, "allow_localhost": true, "full_page": false, "dpr": dpr, "width": 1280, "height": 800
            }))
            .unwrap(),
            selector: selector.map(Into::into),
            text: text.map(Into::into),
            context: Some("section".into()),
            padding_px: 10,
            max_height: None,
        };
        let (pool, out) = (pool.clone(), tmp.path().join("öğe.png"));
        async move { screenshot_element(&pool, opts, &out).await.unwrap() }
    };
    // A headline gets its own text only, not the whole article (was 1952x24874).
    let big = shot(Some("Büyük Duyuru"), None, 1.0).await;
    assert!(big.height <= 1220 && big.width <= 940, "{}x{}", big.width, big.height);
    // Text split across child elements, inside a wrapper, stops before the next heading.
    let section = shot(Some("yeni ışık modeli"), None, 1.0).await;
    assert!((200..450).contains(&section.height), "{}x{}", section.width, section.height);
    // Pixel size scales with dpr, not dpr squared.
    let hi = shot(Some("yeni ışık modeli"), None, 2.0).await;
    assert!(hi.width.abs_diff(section.width * 2) <= 4, "{} vs {}", hi.width, section.width);
    // An oversized selector target is capped and says so.
    let capped = shot(None, Some("article"), 1.0).await;
    assert!(capped.clipped && capped.height <= 1220, "{}", capped.height);
    let spaced = shot(Some("çok boşluklu cümle"), None, 1.0).await;
    assert!(spaced.height < 450, "{}", spaced.height);
    let missing = ElementScreenshotOpts {
        base: serde_json::from_value(serde_json::json!({"url": url, "allow_localhost": true})).unwrap(),
        selector: None,
        text: Some("olmayan metin".into()),
        context: None,
        padding_px: 0,
        max_height: None,
    };
    let err = screenshot_element(&pool, missing, &tmp.path().join("y.png")).await.unwrap_err();
    assert!(err.contains("eşleş") || err.contains("match") || err.contains("found"), "{err}");
    // A sticky bar must not be painted over a target further down the page.
    let below = shot(Some("yeni ışık modeli"), None, 1.0).await;
    let img = image::open(&below.path).unwrap().to_rgb8();
    assert!(img.pixels().all(|p| !(p[0] > 200 && p[1] < 60 && p[2] < 60)), "sticky bar in capture");
    let wiki = shot(Some("tanım"), None, 1.0).await;
    assert!(wiki.height > 180, "heading without its text: {}", wiki.height);
    pool.shutdown().await;
}
