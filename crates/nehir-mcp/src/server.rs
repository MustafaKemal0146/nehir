//! Nehir MCP `ServerHandler` implementation exposing 20 compact-JSON media tools & 2 prompts.

use crate::params::*;
use nehir_core::agent_store::{append_manifest, cache_key, AgentDownloadRecord, AgentStore, CacheEntry, ManifestEntry};
use nehir_core::browser::{
    extract_rendered_page, screenshot_element as browser_screenshot_element,
    screenshot_webpage as browser_screenshot_webpage, BrowserPool, ElementScreenshotOpts, ScreenshotOpts,
};
use nehir_core::images::{
    download_image_bytes, extract_images_from_html, fetch_page_html, filter_and_dedupe, hamming_distance,
    resolve_best_image, save_image_file, suggested_image_filename, DiscoveredImage, ImageFilter,
};
use nehir_core::manager::Manager;
use nehir_core::media::{
    convert_media as core_convert_media, detect_scenes as core_detect_scenes,
    download_video_segment as core_download_video_segment, extract_storyboard as core_extract_storyboard,
    extract_video_frames as core_extract_video_frames, get_subtitles as core_get_subtitles,
    parse_grid, probe_local_media, probe_remote_video, trim_video as core_trim_video, ConvertOpts,
    MediaMetadata, StoryboardOpts,
};
use nehir_core::model::{Kind, NewDownload, State};
use nehir_core::security::{build_strict_no_redirect_client, validate_public_url, PathPolicy};
use nehir_core::settings::Paths;
use nehir_core::util::{now_secs, sanitize_file_name};
use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::*,
    service::RequestContext,
    tool, tool_handler, tool_router, ErrorData as McpError, RoleServer, ServerHandler,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use uuid::Uuid;

#[derive(Clone)]
pub struct NehirMcp {
    pub manager: Manager,
    pub store: AgentStore,
    pub paths: Paths,
    pub policy: PathPolicy,
    pub browser: BrowserPool,
    pub http: reqwest::Client,
    pub allow_localhost: bool,
    pub client_id: Arc<RwLock<(String, Option<String>)>>,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

fn json_text<T: serde::Serialize>(val: &T) -> CallToolResult {
    let s = serde_json::to_string(val).unwrap_or_else(|e| json!({"ok": false, "error": e.to_string()}).to_string());
    CallToolResult::success(vec![ContentBlock::text(s)])
}

fn err_text(msg: impl Into<String>) -> CallToolResult {
    let s = json!({"ok": false, "error": msg.into()}).to_string();
    CallToolResult::error(vec![ContentBlock::text(s)])
}

fn is_remote_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

#[tool_router]
impl NehirMcp {
    pub fn new(
        manager: Manager,
        store: AgentStore,
        paths: Paths,
        policy: PathPolicy,
        browser: BrowserPool,
        allow_localhost: bool,
        default_agent: Option<String>,
    ) -> Self {
        let initial_name = default_agent.unwrap_or_else(|| "mcp-client".into());
        Self {
            manager,
            store,
            paths,
            policy,
            browser,
            http: build_strict_no_redirect_client(),
            allow_localhost,
            client_id: Arc::new(RwLock::new((initial_name, None))),
            tool_router: Self::tool_router(),
        }
    }

    async fn agent_identity(&self) -> (String, Option<String>) {
        self.client_id.read().await.clone()
    }

    async fn log_asset(
        &self,
        tool: &str,
        source_url: &str,
        media_type: &str,
        out_path: &Path,
        meta: &MediaMetadata,
        cached: bool,
        write_manifest: bool,
        page_title: Option<String>,
    ) -> Option<PathBuf> {
        let (agent_name, agent_version) = self.agent_identity().await;
        let mut rec = AgentDownloadRecord::new(&agent_name, agent_version, tool, source_url, media_type);
        rec.output_path = Some(out_path.to_path_buf());
        rec.output_dir = out_path.parent().map(Path::to_path_buf);
        rec.file_name = out_path.file_name().map(|n| n.to_string_lossy().into_owned());
        rec.format = meta.format.clone();
        rec.mime_type = meta.mime_type.clone();
        rec.size_bytes = meta.size_bytes;
        rec.width = meta.width;
        rec.height = meta.height;
        rec.duration_sec = meta.duration_sec;
        rec.fps = meta.fps;
        rec.video_codec = meta.video_codec.clone();
        rec.audio_codec = meta.audio_codec.clone();
        rec.sha256 = meta.sha256.clone();
        rec.cached = cached;
        let _ = self.store.record_upsert(rec);

        if write_manifest {
            if let Some(dir) = out_path.parent() {
                let rel = out_path.file_name().map(|n| n.to_string_lossy().into_owned());
                return append_manifest(
                    dir,
                    ManifestEntry {
                        source_url: source_url.to_string(),
                        page_title,
                        site_name: None,
                        path: out_path.to_path_buf(),
                        relative_path: rel,
                        media_type: media_type.to_string(),
                        format: meta.format.clone(),
                        width: meta.width,
                        height: meta.height,
                        duration_sec: meta.duration_sec,
                        size_bytes: meta.size_bytes,
                        sha256: meta.sha256.clone(),
                        captured_at: now_secs(),
                        tool: tool.to_string(),
                        agent_name,
                    },
                )
                .ok();
            }
        }
        None
    }

    async fn log_error(&self, tool: &str, source_url: &str, media_type: &str, err: &str) {
        let (agent_name, agent_version) = self.agent_identity().await;
        let mut rec = AgentDownloadRecord::new(agent_name, agent_version, tool, source_url, media_type);
        rec.state = "failed".into();
        rec.error = Some(err.to_string());
        let _ = self.store.record_upsert(rec);
    }

    async fn cache_put_meta(&self, key: String, source_url: &str, path: &Path, meta: &MediaMetadata) {
        let _ = self.store.cache_put(CacheEntry {
            key,
            source_url: source_url.to_string(),
            path: path.to_path_buf(),
            size_bytes: meta.size_bytes,
            sha256: meta.sha256.clone(),
            format: meta.format.clone(),
            mime_type: meta.mime_type.clone(),
            width: meta.width,
            height: meta.height,
            duration_sec: meta.duration_sec,
            fps: meta.fps,
            video_codec: meta.video_codec.clone(),
            audio_codec: meta.audio_codec.clone(),
            created_at: now_secs(),
        });
    }

    async fn extract_page(&self, url: &str, render_js: bool) -> Result<nehir_core::images::PageExtract, String> {
        validate_public_url(url, self.allow_localhost).await.map_err(|e| e.to_string())?;
        if render_js {
            extract_rendered_page(&self.browser, url, self.allow_localhost, Some(600)).await
        } else {
            let (final_url, html) = fetch_page_html(&self.http, url, self.allow_localhost).await.map_err(|e| e.to_string())?;
            Ok(extract_images_from_html(&final_url, &html))
        }
    }

    async fn resolve_images_batch(
        &self,
        images: Vec<DiscoveredImage>,
        verify: bool,
        upscale: bool,
        max_probe: usize,
    ) -> Vec<DiscoveredImage> {
        if !verify && !upscale {
            return images;
        }
        let mut out = Vec::with_capacity(images.len());
        let mut seen = std::collections::HashSet::new();
        for img in images {
            let k = nehir_core::images::canonical_image_key(&img.url);
            if !seen.insert(k) {
                continue;
            }
            if out.len() >= max_probe {
                out.push(img);
                continue;
            }
            let resolved = resolve_best_image(&self.http, img, self.allow_localhost, upscale).await;
            out.push(resolved);
        }
        out
    }

    async fn wait_for_download(&self, id: Uuid, timeout_sec: u64) -> Result<nehir_core::model::Download, String> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_sec.clamp(5, 1800));
        loop {
            let Some(d) = self.manager.get(id) else {
                return Err("download record disappeared".into());
            };
            match d.state {
                State::Completed => return Ok(d),
                State::Failed => return Err(d.error.unwrap_or_else(|| "download failed".into())),
                State::Cancelled => return Err("download cancelled".into()),
                _ => {
                    if tokio::time::Instant::now() >= deadline {
                        return Err("timed_out".into());
                    }
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
            }
        }
    }

    fn meta_to_response(
        &self,
        task_id: Option<String>,
        cached: bool,
        path: PathBuf,
        source_url: String,
        media_type: &str,
        meta: MediaMetadata,
        manifest_path: Option<PathBuf>,
    ) -> AssetResponse {
        AssetResponse {
            ok: true,
            cached,
            task_id,
            state: Some("completed".into()),
            path: Some(path),
            source_url: Some(source_url),
            media_type: Some(media_type.into()),
            format: meta.format,
            mime_type: meta.mime_type,
            size_bytes: Some(meta.size_bytes),
            width: meta.width,
            height: meta.height,
            duration_sec: meta.duration_sec,
            fps: meta.fps,
            video_codec: meta.video_codec,
            audio_codec: meta.audio_codec,
            sha256: meta.sha256,
            upscaled: None,
            manifest_path,
            error: None,
        }
    }

    // ─────────────────── 1. collect_page_media ───────────────────
    #[tool(description = "Discover page metadata, high-res images, videos, downloadable links, and optional screenshot in a single compact call.")]
    async fn collect_page_media(&self, Parameters(p): Parameters<CollectPageMediaParams>) -> CallToolResult {
        let render_js = p.render_js.unwrap_or(false);
        let verify = p.verify_resolution.unwrap_or(true);
        let limit = p.limit.unwrap_or(20).clamp(1, 100);
        let offset = p.offset.unwrap_or(0);

        let extract = match self.extract_page(&p.url, render_js).await {
            Ok(e) => e,
            Err(e) => return err_text(e),
        };
        let probed = self.resolve_images_batch(extract.images, verify, verify, (offset + limit).min(40)).await;
        let filter = ImageFilter {
            min_width: p.min_width,
            min_height: p.min_height,
            formats: p.formats.unwrap_or_default(),
            dedupe: true,
            ..Default::default()
        };
        let filtered = filter_and_dedupe(probed, &filter);
        let total_images = filtered.len();
        let page_images: Vec<_> = filtered.into_iter().skip(offset).take(limit).collect();

        let mut screenshot_info: Option<Value> = None;
        if p.include_screenshot.unwrap_or(false) {
            let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
                Ok(d) => d,
                Err(e) => return err_text(e.to_string()),
            };
            let target = match self.policy.resolve_output_file(&dir, "page-screenshot.png", false) {
                Ok(f) => f,
                Err(e) => return err_text(e.to_string()),
            };
            match browser_screenshot_webpage(
                &self.browser,
                ScreenshotOpts {
                    url: p.url.clone(),
                    preset: Some("1080p".into()),
                    width: None,
                    height: None,
                    dpr: None,
                    full_page: true,
                    theme: p.theme.clone(),
                    format: Some("png".into()),
                    quality: None,
                    wait_for_selector: None,
                    wait_ms: Some(250),
                    clean: true,
                    hide_selectors: Vec::new(),
                    allow_localhost: self.allow_localhost,
                },
                &target,
            )
            .await
            {
                Ok(sr) => {
                    let meta = MediaMetadata {
                        format: Some(sr.format.clone()),
                        mime_type: Some("image/png".into()),
                        size_bytes: sr.size_bytes,
                        width: Some(sr.width),
                        height: Some(sr.height),
                        sha256: Some(sr.sha256.clone()),
                        ..Default::default()
                    };
                    let mp = self
                        .log_asset("collect_page_media", &p.url, "screenshot", &sr.path, &meta, false, p.write_manifest.unwrap_or(false), extract.title.clone())
                        .await;
                    screenshot_info = Some(json!({
                        "path": sr.path, "width": sr.width, "height": sr.height,
                        "size_bytes": sr.size_bytes, "theme": sr.theme, "manifest_path": mp
                    }));
                }
                Err(e) => screenshot_info = Some(json!({"ok": false, "error": e})),
            }
        }

        let videos: Vec<_> = extract.videos.into_iter().take(20).collect();
        let links: Vec<_> = extract.links.into_iter().take(20).collect();
        json_text(&json!({
            "ok": true,
            "page_url": extract.page_url,
            "title": extract.title,
            "description": extract.description,
            "site_name": extract.site_name,
            "total_images": total_images,
            "offset": offset,
            "limit": limit,
            "images": page_images,
            "videos": videos,
            "links": links,
            "screenshot": screenshot_info,
        }))
    }

    // ─────────────────── 2. list_page_images ───────────────────
    #[tool(description = "List and filter webpage images with verified natural resolution, upscaled originals, deduplication, and pagination.")]
    async fn list_page_images(&self, Parameters(p): Parameters<ListPageImagesParams>) -> CallToolResult {
        let render_js = p.render_js.unwrap_or(false);
        let verify = p.verify_resolution.unwrap_or(true);
        let upscale = p.upscale.unwrap_or(true);
        let limit = p.limit.unwrap_or(20).clamp(1, 100);
        let offset = p.offset.unwrap_or(0);

        let extract = match self.extract_page(&p.url, render_js).await {
            Ok(e) => e,
            Err(e) => return err_text(e),
        };
        let probed = self.resolve_images_batch(extract.images, verify, upscale, (offset + limit + 10).min(60)).await;
        let filter = ImageFilter {
            min_width: p.min_width,
            min_height: p.min_height,
            min_aspect: p.min_aspect,
            max_aspect: p.max_aspect,
            aspect_preset: p.aspect_preset,
            formats: p.formats.unwrap_or_default(),
            dedupe: p.dedupe.unwrap_or(true),
        };
        let filtered = filter_and_dedupe(probed, &filter);
        let total = filtered.len();
        let items: Vec<_> = filtered.into_iter().skip(offset).take(limit).collect();

        json_text(&json!({
            "ok": true,
            "page_url": extract.page_url,
            "total": total,
            "offset": offset,
            "limit": limit,
            "items": items,
        }))
    }

    // ─────────────────── 3. list_page_videos ───────────────────
    #[tool(description = "List embedded videos, direct video/HLS/DASH streams, and yt-dlp support for a webpage.")]
    async fn list_page_videos(&self, Parameters(p): Parameters<ListPageVideosParams>) -> CallToolResult {
        let extract = match self.extract_page(&p.url, p.render_js.unwrap_or(false)).await {
            Ok(e) => e,
            Err(e) => return err_text(e),
        };
        let ytdlp_info = if p.probe_ytdlp.unwrap_or(true) {
            probe_remote_video(&self.paths, &p.url).await.ok()
        } else {
            None
        };
        let limit = p.limit.unwrap_or(20).clamp(1, 100);
        let items: Vec<_> = extract.videos.into_iter().take(limit).collect();
        json_text(&json!({
            "ok": true,
            "page_url": extract.page_url,
            "title": extract.title,
            "videos": items,
            "ytdlp": ytdlp_info,
        }))
    }

    // ─────────────────── 4. get_media_info ───────────────────
    #[tool(description = "Inspect metadata (resolution, duration, fps, codecs, formats, subtitles) for a URL or authorized local file.")]
    async fn get_media_info(&self, Parameters(p): Parameters<GetMediaInfoParams>) -> CallToolResult {
        if is_remote_url(&p.source) {
            if let Err(e) = validate_public_url(&p.source, self.allow_localhost).await {
                return err_text(e.to_string());
            }
            if let Ok(info) = probe_remote_video(&self.paths, &p.source).await {
                return json_text(&json!({"ok": true, "kind": "remote_video", "info": info}));
            }
            match nehir_core::images::probe_image_remote(&self.http, &p.source, self.allow_localhost).await {
                Ok(img) => json_text(&json!({
                    "ok": true, "kind": "remote_image",
                    "url": p.source, "width": img.width, "height": img.height,
                    "format": img.format, "size_bytes": img.size_bytes
                })),
                Err(e) => err_text(e.to_string()),
            }
        } else {
            let local = match self.policy.resolve_input_file(Path::new(&p.source)) {
                Ok(f) => f,
                Err(e) => return err_text(e.to_string()),
            };
            match probe_local_media(&self.paths, &local).await {
                Ok(meta) => json_text(&json!({"ok": true, "kind": "local_file", "path": local, "info": meta})),
                Err(e) => err_text(e),
            }
        }
    }

    // ─────────────────── 5. download_video ───────────────────
    #[tool(description = "Download a video via Nehir's engine + yt-dlp (no browser cookies). Supports wait=true/false and cache reuse.")]
    async fn download_video(&self, Parameters(p): Parameters<DownloadVideoParams>) -> CallToolResult {
        if let Err(e) = validate_public_url(&p.url, self.allow_localhost).await {
            return err_text(e.to_string());
        }
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let quality = p.quality.unwrap_or_else(|| "best".into());
        let ck = cache_key(&["download_video", &p.url, &quality]);
        if !p.force.unwrap_or(false) {
            if let Ok(Some(hit)) = self.store.cache_lookup(&ck) {
                let meta = MediaMetadata {
                    format: hit.format,
                    mime_type: hit.mime_type,
                    size_bytes: hit.size_bytes,
                    width: hit.width,
                    height: hit.height,
                    duration_sec: hit.duration_sec,
                    fps: hit.fps,
                    video_codec: hit.video_codec,
                    audio_codec: hit.audio_codec,
                    sha256: hit.sha256,
                    title: None,
                };
                let mp = self.log_asset("download_video", &p.url, "video", &hit.path, &meta, true, p.write_manifest.unwrap_or(false), None).await;
                return json_text(&self.meta_to_response(None, true, hit.path, p.url, "video", meta, mp));
            }
        }
        let req = NewDownload {
            url: p.url.clone(),
            kind: Kind::Video,
            quality: Some(quality),
            save_dir: Some(dir),
            filename: p.filename.map(|f| sanitize_file_name(&f)),
            ..Default::default()
        };
        let dl = match self.manager.add(req) {
            Ok(d) => d,
            Err(e) => return err_text(e),
        };
        if !p.wait.unwrap_or(true) {
            return json_text(&AssetResponse {
                ok: true,
                cached: false,
                task_id: Some(dl.id.to_string()),
                state: Some(format!("{:?}", dl.state).to_ascii_lowercase()),
                path: None,
                source_url: Some(p.url),
                media_type: Some("video".into()),
                format: None, mime_type: None, size_bytes: None, width: None, height: None,
                duration_sec: None, fps: None, video_codec: None, audio_codec: None,
                sha256: None, upscaled: None, manifest_path: None, error: None,
            });
        }
        match self.wait_for_download(dl.id, p.timeout_sec.unwrap_or(300)).await {
            Ok(done) => {
                let fp = done.final_path();
                let meta = probe_local_media(&self.paths, &fp).await.unwrap_or_default();
                self.cache_put_meta(ck, &p.url, &fp, &meta).await;
                let mp = self.log_asset("download_video", &p.url, "video", &fp, &meta, false, p.write_manifest.unwrap_or(false), done.title_hint).await;
                json_text(&self.meta_to_response(Some(done.id.to_string()), false, fp, p.url, "video", meta, mp))
            }
            Err(e) => {
                self.log_error("download_video", &p.url, "video", &e).await;
                json_text(&json!({"ok": false, "task_id": dl.id, "error": e}))
            }
        }
    }

    // ─────────────────── 6. download_audio ───────────────────
    #[tool(description = "Extract/download audio track (mp3, wav, flac, m4a) using Nehir + yt-dlp/FFmpeg.")]
    async fn download_audio(&self, Parameters(p): Parameters<DownloadAudioParams>) -> CallToolResult {
        if let Err(e) = validate_public_url(&p.url, self.allow_localhost).await {
            return err_text(e.to_string());
        }
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let target_fmt = p.format.as_deref().unwrap_or("mp3").to_ascii_lowercase();
        let ck = cache_key(&["download_audio", &p.url, &target_fmt]);
        if !p.force.unwrap_or(false) {
            if let Ok(Some(hit)) = self.store.cache_lookup(&ck) {
                let meta = MediaMetadata {
                    format: hit.format, mime_type: hit.mime_type, size_bytes: hit.size_bytes,
                    duration_sec: hit.duration_sec, audio_codec: hit.audio_codec, sha256: hit.sha256,
                    ..Default::default()
                };
                let mp = self.log_asset("download_audio", &p.url, "audio", &hit.path, &meta, true, p.write_manifest.unwrap_or(false), None).await;
                return json_text(&self.meta_to_response(None, true, hit.path, p.url, "audio", meta, mp));
            }
        }
        let req = NewDownload {
            url: p.url.clone(),
            kind: Kind::Video,
            quality: Some("audio".into()),
            save_dir: Some(dir.clone()),
            filename: p.filename.clone().map(|f| sanitize_file_name(&f)),
            ..Default::default()
        };
        let dl = match self.manager.add(req) {
            Ok(d) => d,
            Err(e) => return err_text(e),
        };
        if !p.wait.unwrap_or(true) {
            return json_text(&json!({"ok": true, "task_id": dl.id, "state": "queued", "media_type": "audio"}));
        }
        match self.wait_for_download(dl.id, p.timeout_sec.unwrap_or(240)).await {
            Ok(done) => {
                let mut fp = done.final_path();
                if matches!(target_fmt.as_str(), "wav" | "flac" | "m4a") {
                    let stem = fp.file_stem().and_then(|s| s.to_str()).unwrap_or("audio");
                    let conv_name = format!("{stem}.{target_fmt}");
                    if let Ok(dest) = self.policy.resolve_output_file(&dir, &conv_name, false) {
                        if core_convert_media(&self.paths, &fp, &dest, ConvertOpts::default()).await.is_ok() {
                            let _ = tokio::fs::remove_file(&fp).await;
                            fp = dest;
                        }
                    }
                }
                let meta = probe_local_media(&self.paths, &fp).await.unwrap_or_default();
                self.cache_put_meta(ck, &p.url, &fp, &meta).await;
                let mp = self.log_asset("download_audio", &p.url, "audio", &fp, &meta, false, p.write_manifest.unwrap_or(false), done.title_hint).await;
                json_text(&self.meta_to_response(Some(done.id.to_string()), false, fp, p.url, "audio", meta, mp))
            }
            Err(e) => {
                self.log_error("download_audio", &p.url, "audio", &e).await;
                json_text(&json!({"ok": false, "task_id": dl.id, "error": e}))
            }
        }
    }

    // ─────────────────── 7. download_video_segment ───────────────────
    #[tool(description = "Download only a [start_sec, end_sec] clip from a remote video using yt-dlp --download-sections (with trim fallback).")]
    async fn download_video_segment(&self, Parameters(p): Parameters<DownloadVideoSegmentParams>) -> CallToolResult {
        if let Err(e) = validate_public_url(&p.url, self.allow_localhost).await {
            return err_text(e.to_string());
        }
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let fname = p
            .filename
            .unwrap_or_else(|| format!("segment-{:.0}s-{:.0}s.mp4", p.start_sec.max(0.0), p.end_sec));
        let target = match self.policy.resolve_output_file(&dir, &fname, p.overwrite.unwrap_or(false)) {
            Ok(f) => f,
            Err(e) => return err_text(e.to_string()),
        };
        match core_download_video_segment(
            &self.paths,
            &p.url,
            &target,
            p.start_sec,
            p.end_sec,
            p.quality.as_deref(),
            p.accurate.unwrap_or(true),
        )
        .await
        {
            Ok(meta) => {
                let mp = self.log_asset("download_video_segment", &p.url, "video", &target, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                json_text(&self.meta_to_response(None, false, target, p.url, "video", meta, mp))
            }
            Err(e) => {
                self.log_error("download_video_segment", &p.url, "video", &e).await;
                err_text(e)
            }
        }
    }

    // ─────────────────── 8. download_image ───────────────────
    #[tool(description = "Download one or a batch of images with high-res upscaling, natural dimension check, perceptual dedup, and optional conversion.")]
    async fn download_image(&self, Parameters(p): Parameters<DownloadImageParams>) -> CallToolResult {
        let mut urls: Vec<String> = p.urls.unwrap_or_default();
        if let Some(u) = p.url {
            if !u.trim().is_empty() {
                urls.insert(0, u);
            }
        }
        if urls.is_empty() {
            return err_text("provide url or urls");
        }
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let single = urls.len() == 1;
        let upscale = p.upscale.unwrap_or(true);
        let dedupe = p.dedupe.unwrap_or(true);
        let force = p.force.unwrap_or(false);
        let overwrite = p.overwrite.unwrap_or(false);
        let mut seen_hashes: Vec<u64> = Vec::new();
        let mut results: Vec<AssetResponse> = Vec::new();
        let mut skipped: Vec<Value> = Vec::new();

        for raw_url in urls {
            if let Err(e) = validate_public_url(&raw_url, self.allow_localhost).await {
                skipped.push(json!({"url": raw_url, "reason": e.to_string()}));
                continue;
            }
            let ck = cache_key(&[
                "download_image",
                &raw_url,
                p.convert_to.as_deref().unwrap_or(""),
                if upscale { "up" } else { "raw" },
            ]);
            if !force {
                if let Ok(Some(hit)) = self.store.cache_lookup(&ck) {
                    let meta = MediaMetadata {
                        format: hit.format, mime_type: hit.mime_type, size_bytes: hit.size_bytes,
                        width: hit.width, height: hit.height, sha256: hit.sha256, ..Default::default()
                    };
                    let mp = self.log_asset("download_image", &raw_url, "image", &hit.path, &meta, true, p.write_manifest.unwrap_or(false), None).await;
                    results.push(self.meta_to_response(None, true, hit.path, raw_url, "image", meta, mp));
                    continue;
                }
            }

            let mut fetch_url = raw_url.clone();
            let mut upscaled = false;
            if upscale {
                let disc = DiscoveredImage {
                    url: raw_url.clone(),
                    original_url: None,
                    alt: None,
                    format: None,
                    width: None,
                    height: None,
                    size_bytes: None,
                    source: "direct".into(),
                    verified: false,
                    upscaled: false,
                };
                let best = resolve_best_image(&self.http, disc, self.allow_localhost, true).await;
                fetch_url = best.url;
                upscaled = best.upscaled;
            }

            let (bytes, ct, final_url) = match download_image_bytes(&self.http, &fetch_url, self.allow_localhost, 50 * 1024 * 1024).await {
                Ok(x) => x,
                Err(e) => {
                    skipped.push(json!({"url": raw_url, "reason": e}));
                    continue;
                }
            };
            let (w, h, fmt) = nehir_core::images::inspect_image_bytes(&bytes, ct.as_deref(), &final_url);
            if let Some(mw) = p.min_width {
                if w.unwrap_or(0) < mw {
                    skipped.push(json!({"url": raw_url, "reason": format!("width {} < {}", w.unwrap_or(0), mw)}));
                    continue;
                }
            }
            if let Some(mh) = p.min_height {
                if h.unwrap_or(0) < mh {
                    skipped.push(json!({"url": raw_url, "reason": format!("height {} < {}", h.unwrap_or(0), mh)}));
                    continue;
                }
            }
            if dedupe {
                if let Some(dh) = nehir_core::images::perceptual_dhash(&bytes) {
                    if seen_hashes.iter().any(|&prev| hamming_distance(prev, dh) <= 4) {
                        skipped.push(json!({"url": raw_url, "reason": "perceptual_duplicate"}));
                        continue;
                    }
                    seen_hashes.push(dh);
                }
            }
            let out_fmt = p.convert_to.as_deref().or(fmt.as_deref());
            let name = if single {
                p.filename.clone().unwrap_or_else(|| suggested_image_filename(&final_url, out_fmt))
            } else {
                suggested_image_filename(&final_url, out_fmt)
            };
            let target = match self.policy.resolve_output_file(&dir, &name, overwrite) {
                Ok(t) => t,
                Err(e) => {
                    skipped.push(json!({"url": raw_url, "reason": e.to_string()}));
                    continue;
                }
            };
            match save_image_file(&self.paths, &bytes, ct.as_deref(), &final_url, &target, p.convert_to.as_deref(), upscaled).await {
                Ok(saved) => {
                    let meta = MediaMetadata {
                        format: Some(saved.format.clone()),
                        mime_type: Some(saved.mime_type.clone()),
                        size_bytes: saved.size_bytes,
                        width: saved.width,
                        height: saved.height,
                        sha256: Some(saved.sha256.clone()),
                        ..Default::default()
                    };
                    self.cache_put_meta(ck, &raw_url, &saved.path, &meta).await;
                    let mp = self.log_asset("download_image", &raw_url, "image", &saved.path, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                    let mut resp = self.meta_to_response(None, false, saved.path, final_url, "image", meta, mp);
                    resp.upscaled = Some(upscaled);
                    results.push(resp);
                }
                Err(e) => {
                    self.log_error("download_image", &raw_url, "image", &e).await;
                    skipped.push(json!({"url": raw_url, "reason": e}));
                }
            }
        }

        if single {
            if let Some(one) = results.into_iter().next() {
                json_text(&one)
            } else {
                json_text(&json!({"ok": false, "skipped": skipped}))
            }
        } else {
            json_text(&json!({"ok": !results.is_empty(), "downloaded": results.len(), "items": results, "skipped": skipped}))
        }
    }

    // ─────────────────── 9. download_file ───────────────────
    #[tool(description = "Download any file using Nehir's 32-connection parallel HTTP engine with resume and optional checksum verification.")]
    async fn download_file(&self, Parameters(p): Parameters<DownloadFileParams>) -> CallToolResult {
        if let Err(e) = validate_public_url(&p.url, self.allow_localhost).await {
            return err_text(e.to_string());
        }
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let req = NewDownload {
            url: p.url.clone(),
            kind: Kind::File,
            save_dir: Some(dir),
            filename: p.filename.map(|f| sanitize_file_name(&f)),
            checksum: p.checksum,
            ..Default::default()
        };
        let dl = match self.manager.add(req) {
            Ok(d) => d,
            Err(e) => return err_text(e),
        };
        if !p.wait.unwrap_or(true) {
            return json_text(&json!({"ok": true, "task_id": dl.id, "state": "queued"}));
        }
        match self.wait_for_download(dl.id, p.timeout_sec.unwrap_or(300)).await {
            Ok(done) => {
                let fp = done.final_path();
                let meta = probe_local_media(&self.paths, &fp).await.unwrap_or_default();
                let mp = self.log_asset("download_file", &p.url, "file", &fp, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                json_text(&self.meta_to_response(Some(done.id.to_string()), false, fp, p.url, "file", meta, mp))
            }
            Err(e) => {
                self.log_error("download_file", &p.url, "file", &e).await;
                json_text(&json!({"ok": false, "task_id": dl.id, "error": e}))
            }
        }
    }

    // ─────────────────── 10. screenshot_webpage ───────────────────
    #[tool(description = "Capture a full-page or viewport screenshot with headless Chromium (1080p, 4K, light/dark theme, clean cookie-banner hiding).")]
    async fn screenshot_webpage(&self, Parameters(p): Parameters<ScreenshotWebpageParams>) -> CallToolResult {
        if let Err(e) = validate_public_url(&p.url, self.allow_localhost).await {
            return err_text(e.to_string());
        }
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let ext = match p.format.as_deref().unwrap_or("png").to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => "jpg",
            "webp" => "webp",
            _ => "png",
        };
        let name = p.filename.unwrap_or_else(|| format!("screenshot-{}.{}", now_secs(), ext));
        let target = match self.policy.resolve_output_file(&dir, &name, p.overwrite.unwrap_or(false)) {
            Ok(f) => f,
            Err(e) => return err_text(e.to_string()),
        };
        let opts = ScreenshotOpts {
            url: p.url.clone(),
            preset: p.preset,
            width: p.width,
            height: p.height,
            dpr: p.dpr,
            full_page: p.full_page.unwrap_or(true),
            theme: p.theme,
            format: p.format,
            quality: p.quality,
            wait_for_selector: p.wait_for_selector,
            wait_ms: p.wait_ms,
            clean: p.clean.unwrap_or(true),
            hide_selectors: p.hide_selectors.unwrap_or_default(),
            allow_localhost: self.allow_localhost,
        };
        match browser_screenshot_webpage(&self.browser, opts, &target).await {
            Ok(sr) => {
                let meta = MediaMetadata {
                    format: Some(sr.format.clone()),
                    mime_type: Some(nehir_core::images::mime_for_format(&sr.format).to_string()),
                    size_bytes: sr.size_bytes,
                    width: Some(sr.width),
                    height: Some(sr.height),
                    sha256: Some(sr.sha256.clone()),
                    ..Default::default()
                };
                let mp = self.log_asset("screenshot_webpage", &p.url, "screenshot", &sr.path, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                json_text(&json!({
                    "ok": true, "path": sr.path, "source_url": sr.source_url,
                    "format": sr.format, "width": sr.width, "height": sr.height,
                    "size_bytes": sr.size_bytes, "theme": sr.theme, "full_page": sr.full_page,
                    "sha256": sr.sha256, "manifest_path": mp
                }))
            }
            Err(e) => {
                self.log_error("screenshot_webpage", &p.url, "screenshot", &e).await;
                err_text(e)
            }
        }
    }

    // ─────────────────── 11. screenshot_element ───────────────────
    #[tool(description = "Capture a specific HTML element (CSS selector) or the region containing visible text.")]
    async fn screenshot_element(&self, Parameters(p): Parameters<ScreenshotElementParams>) -> CallToolResult {
        if let Err(e) = validate_public_url(&p.url, self.allow_localhost).await {
            return err_text(e.to_string());
        }
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let ext = match p.format.as_deref().unwrap_or("png").to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => "jpg",
            "webp" => "webp",
            _ => "png",
        };
        let name = p.filename.unwrap_or_else(|| format!("element-{}.{}", now_secs(), ext));
        let target = match self.policy.resolve_output_file(&dir, &name, p.overwrite.unwrap_or(false)) {
            Ok(f) => f,
            Err(e) => return err_text(e.to_string()),
        };
        let opts = ElementScreenshotOpts {
            base: ScreenshotOpts {
                url: p.url.clone(),
                preset: p.preset,
                width: p.width,
                height: p.height,
                dpr: p.dpr,
                full_page: false,
                theme: p.theme,
                format: p.format,
                quality: None,
                wait_for_selector: p.selector.clone(),
                wait_ms: p.wait_ms,
                clean: p.clean.unwrap_or(true),
                hide_selectors: Vec::new(),
                allow_localhost: self.allow_localhost,
            },
            selector: p.selector,
            text: p.text,
            context: p.context,
            padding_px: p.padding_px.unwrap_or(16),
        };
        match browser_screenshot_element(&self.browser, opts, &target).await {
            Ok(sr) => {
                let meta = MediaMetadata {
                    format: Some(sr.format.clone()),
                    mime_type: Some(nehir_core::images::mime_for_format(&sr.format).to_string()),
                    size_bytes: sr.size_bytes,
                    width: Some(sr.width),
                    height: Some(sr.height),
                    sha256: Some(sr.sha256.clone()),
                    ..Default::default()
                };
                let mp = self.log_asset("screenshot_element", &p.url, "screenshot", &sr.path, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                json_text(&json!({
                    "ok": true, "path": sr.path, "source_url": sr.source_url,
                    "format": sr.format, "width": sr.width, "height": sr.height,
                    "size_bytes": sr.size_bytes, "theme": sr.theme,
                    "matched_selector": sr.matched_selector, "sha256": sr.sha256, "manifest_path": mp
                }))
            }
            Err(e) => {
                self.log_error("screenshot_element", &p.url, "screenshot", &e).await;
                err_text(e)
            }
        }
    }

    // ─────────────────── 12. extract_storyboard ───────────────────
    #[tool(description = "Generate a lightweight timestamped storyboard grid (3x3, 4x4, 5x5) from a video URL or local file to pick highlights without watching the whole video.")]
    async fn extract_storyboard(&self, Parameters(p): Parameters<ExtractStoryboardParams>) -> CallToolResult {
        let src = if is_remote_url(&p.source) {
            if let Err(e) = validate_public_url(&p.source, self.allow_localhost).await {
                return err_text(e.to_string());
            }
            p.source.clone()
        } else {
            match self.policy.resolve_input_file(Path::new(&p.source)) {
                Ok(f) => f.to_string_lossy().into_owned(),
                Err(e) => return err_text(e.to_string()),
            }
        };
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let fmt = p.format.as_deref().unwrap_or("jpeg").to_ascii_lowercase();
        let ext = match fmt.as_str() {
            "png" => "png",
            "webp" => "webp",
            _ => "jpg",
        };
        let (cols, rows) = parse_grid(p.grid.as_deref());
        let name = p.filename.unwrap_or_else(|| format!("storyboard-{cols}x{rows}-{}.{}", now_secs(), ext));
        let target = match self.policy.resolve_output_file(&dir, &name, p.overwrite.unwrap_or(false)) {
            Ok(f) => f,
            Err(e) => return err_text(e.to_string()),
        };
        let opts = StoryboardOpts {
            cols,
            rows,
            tile_width: p.tile_width.unwrap_or(320),
            mode: p.mode.unwrap_or_else(|| "uniform".into()),
            scene_threshold: p.scene_threshold.unwrap_or(0.30),
            start_sec: p.start_sec,
            end_sec: p.end_sec,
            format: fmt,
            quality: p.quality.unwrap_or(75),
        };
        match core_extract_storyboard(&self.paths, &src, &target, opts).await {
            Ok(sb) => {
                let meta = MediaMetadata {
                    format: Some(sb.format.clone()),
                    mime_type: Some(nehir_core::images::mime_for_format(&sb.format).to_string()),
                    size_bytes: sb.size_bytes,
                    width: Some(sb.width),
                    height: Some(sb.height),
                    sha256: Some(sb.sha256.clone()),
                    ..Default::default()
                };
                let mp = self.log_asset("extract_storyboard", &p.source, "storyboard", &sb.path, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                json_text(&json!({
                    "ok": true, "path": sb.path, "width": sb.width, "height": sb.height,
                    "size_bytes": sb.size_bytes, "format": sb.format, "grid": sb.grid,
                    "mode": sb.mode, "range_start_sec": sb.range_start_sec, "range_end_sec": sb.range_end_sec,
                    "sha256": sb.sha256, "frames": sb.frames, "manifest_path": mp
                }))
            }
            Err(e) => {
                self.log_error("extract_storyboard", &p.source, "storyboard", &e).await;
                err_text(e)
            }
        }
    }

    // ─────────────────── 13. detect_scenes ───────────────────
    #[tool(description = "Detect visual scene cut timestamps in a local video or direct URL via FFmpeg.")]
    async fn detect_scenes(&self, Parameters(p): Parameters<DetectScenesParams>) -> CallToolResult {
        let src = if is_remote_url(&p.source) {
            if let Err(e) = validate_public_url(&p.source, self.allow_localhost).await {
                return err_text(e.to_string());
            }
            p.source.clone()
        } else {
            match self.policy.resolve_input_file(Path::new(&p.source)) {
                Ok(f) => f.to_string_lossy().into_owned(),
                Err(e) => return err_text(e.to_string()),
            }
        };
        match core_detect_scenes(
            &self.paths,
            &src,
            p.threshold.unwrap_or(0.30),
            p.min_gap_sec.unwrap_or(1.0),
            p.max_scenes.unwrap_or(20),
            p.start_sec,
            p.end_sec,
        )
        .await
        {
            Ok(scenes) => json_text(&json!({"ok": true, "count": scenes.len(), "scenes": scenes})),
            Err(e) => err_text(e),
        }
    }

    // ─────────────────── 14. get_subtitles ───────────────────
    #[tool(description = "Fetch video subtitles/auto-captions in json, srt, or plain text with rolling-caption deduplication and context cap.")]
    async fn get_subtitles(&self, Parameters(p): Parameters<GetSubtitlesParams>) -> CallToolResult {
        if let Err(e) = validate_public_url(&p.url, self.allow_localhost).await {
            return err_text(e.to_string());
        }
        let fmt = p.format.as_deref().unwrap_or("json");
        let out_path = if let Some(ref d) = p.save_to_dir {
            let dir = match self.policy.resolve_output_dir(Some(Path::new(d))) {
                Ok(x) => x,
                Err(e) => return err_text(e.to_string()),
            };
            let ext = match fmt.to_ascii_lowercase().as_str() {
                "srt" => "srt",
                "text" | "txt" => "txt",
                _ => "json",
            };
            let name = p.filename.unwrap_or_else(|| format!("subtitles-{}.{}", now_secs(), ext));
            match self.policy.resolve_output_file(&dir, &name, false) {
                Ok(f) => Some(f),
                Err(e) => return err_text(e.to_string()),
            }
        } else {
            None
        };
        match core_get_subtitles(
            &self.paths,
            &p.url,
            p.lang.as_deref(),
            fmt,
            p.start_sec,
            p.end_sec,
            out_path.as_deref(),
            p.max_chars.unwrap_or(10_000),
        )
        .await
        {
            Ok(res) => json_text(&json!({
                "ok": true, "url": res.url, "language": res.language,
                "format": res.format, "cue_count": res.cue_count,
                "truncated": res.truncated, "path": res.path,
                "cues": res.cues, "content": res.content,
            })),
            Err(e) => err_text(e),
        }
    }

    // ─────────────────── 15. extract_video_frame ───────────────────
    #[tool(description = "Extract one or more still frames from a local video or direct video URL.")]
    async fn extract_video_frame(&self, Parameters(p): Parameters<ExtractVideoFrameParams>) -> CallToolResult {
        let src = if is_remote_url(&p.source) {
            if let Err(e) = validate_public_url(&p.source, self.allow_localhost).await {
                return err_text(e.to_string());
            }
            p.source.clone()
        } else {
            match self.policy.resolve_input_file(Path::new(&p.source)) {
                Ok(f) => f.to_string_lossy().into_owned(),
                Err(e) => return err_text(e.to_string()),
            }
        };
        let mut ts = p.timestamps.unwrap_or_default();
        if let Some(t) = p.timestamp_sec {
            ts.insert(0, t);
        }
        if ts.is_empty() {
            ts.push(1.0);
        }
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new)) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let stem = p.filename.unwrap_or_else(|| format!("frame-{}", now_secs()));
        match core_extract_video_frames(&self.paths, &src, &dir, &stem, &ts, p.format.as_deref().unwrap_or("png"), p.max_width).await {
            Ok(frames) => {
                let mut items = Vec::new();
                for (t, fp, meta) in frames {
                    let mp = self.log_asset("extract_video_frame", &p.source, "image", &fp, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                    items.push(json!({
                        "timestamp_sec": t, "path": fp, "width": meta.width,
                        "height": meta.height, "size_bytes": meta.size_bytes,
                        "format": meta.format, "sha256": meta.sha256, "manifest_path": mp
                    }));
                }
                json_text(&json!({"ok": true, "frames": items}))
            }
            Err(e) => err_text(e),
        }
    }

    // ─────────────────── 16. trim_video ───────────────────
    #[tool(description = "Trim a local video file (accurate re-encode or fast stream copy).")]
    async fn trim_video(&self, Parameters(p): Parameters<TrimVideoParams>) -> CallToolResult {
        let input = match self.policy.resolve_input_file(Path::new(&p.input_path)) {
            Ok(f) => f,
            Err(e) => return err_text(e.to_string()),
        };
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new).or_else(|| input.parent())) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("clip");
        let name = p.filename.unwrap_or_else(|| format!("{stem}-trim.mp4"));
        let target = match self.policy.resolve_output_file(&dir, &name, p.overwrite.unwrap_or(false)) {
            Ok(f) => f,
            Err(e) => return err_text(e.to_string()),
        };
        match core_trim_video(&self.paths, &input, &target, p.start_sec, p.end_sec, p.duration_sec, p.accurate.unwrap_or(true)).await {
            Ok(meta) => {
                let src_str = input.to_string_lossy().into_owned();
                let mp = self.log_asset("trim_video", &src_str, "video", &target, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                json_text(&self.meta_to_response(None, false, target, src_str, "video", meta, mp))
            }
            Err(e) => err_text(e),
        }
    }

    // ─────────────────── 17. convert_media ───────────────────
    #[tool(description = "Convert video, audio, or image media with FFmpeg presets (edit_friendly, compact, lossless) and CFR/resize options.")]
    async fn convert_media(&self, Parameters(p): Parameters<ConvertMediaParams>) -> CallToolResult {
        let input = match self.policy.resolve_input_file(Path::new(&p.input_path)) {
            Ok(f) => f,
            Err(e) => return err_text(e.to_string()),
        };
        let dir = match self.policy.resolve_output_dir(p.output_dir.as_deref().map(Path::new).or_else(|| input.parent())) {
            Ok(d) => d,
            Err(e) => return err_text(e.to_string()),
        };
        let ext = p.format.trim_start_matches('.').to_ascii_lowercase();
        let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("converted");
        let name = p.filename.unwrap_or_else(|| format!("{stem}-conv.{ext}"));
        let target = match self.policy.resolve_output_file(&dir, &name, p.overwrite.unwrap_or(false)) {
            Ok(f) => f,
            Err(e) => return err_text(e.to_string()),
        };
        let opts = ConvertOpts {
            preset: p.preset,
            width: p.width,
            height: p.height,
            fps: p.fps,
            video_codec: p.video_codec,
            audio_codec: p.audio_codec,
            audio_bitrate: p.audio_bitrate,
        };
        match core_convert_media(&self.paths, &input, &target, opts).await {
            Ok(meta) => {
                let src_str = input.to_string_lossy().into_owned();
                let mtype = if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
                    "image"
                } else if matches!(ext.as_str(), "mp3" | "wav" | "flac" | "m4a" | "ogg" | "opus") {
                    "audio"
                } else {
                    "video"
                };
                let mp = self.log_asset("convert_media", &src_str, mtype, &target, &meta, false, p.write_manifest.unwrap_or(false), None).await;
                json_text(&self.meta_to_response(None, false, target, src_str, mtype, meta, mp))
            }
            Err(e) => err_text(e),
        }
    }

    // ─────────────────── 18. get_download_status ───────────────────
    #[tool(description = "Get progress, speed, state, and output path for an active or recent download task.")]
    async fn get_download_status(&self, Parameters(p): Parameters<TaskIdParams>) -> CallToolResult {
        let Ok(id) = Uuid::parse_str(&p.task_id) else {
            return err_text("invalid task_id UUID");
        };
        let Some(d) = self.manager.get(id) else {
            return err_text("task not found");
        };
        json_text(&json!({
            "ok": true,
            "task_id": d.id,
            "state": d.state,
            "progress": d.progress(),
            "received_bytes": d.received_bytes,
            "total_bytes": d.total_bytes,
            "speed_bps": d.speed,
            "file_name": d.file_name,
            "path": (d.state == State::Completed).then(|| d.final_path()),
            "stage": d.stage,
            "error": d.error,
        }))
    }

    // ─────────────────── 19. list_downloads ───────────────────
    #[tool(description = "List recent agent downloads from the concurrent MCP history store with filtering and pagination.")]
    async fn list_downloads(&self, Parameters(p): Parameters<ListDownloadsParams>) -> CallToolResult {
        let limit = p.limit.unwrap_or(20).clamp(1, 100);
        let offset = p.offset.unwrap_or(0);
        match self.store.list_history(limit, offset, p.state.as_deref(), p.media_type.as_deref()) {
            Ok(items) => json_text(&json!({"ok": true, "count": items.len(), "offset": offset, "items": items})),
            Err(e) => err_text(e.to_string()),
        }
    }

    // ─────────────────── 20. cancel_download ───────────────────
    #[tool(description = "Cancel an active download task and terminate its process group.")]
    async fn cancel_download(&self, Parameters(p): Parameters<TaskIdParams>) -> CallToolResult {
        let Ok(id) = Uuid::parse_str(&p.task_id) else {
            return err_text("invalid task_id UUID");
        };
        self.manager.cancel(id);
        json_text(&json!({"ok": true, "task_id": id, "state": "cancelling"}))
    }
}

#[tool_handler]
impl ServerHandler for NehirMcp {
    fn get_info(&self) -> ServerConfig {
        let mut cfg = ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .build(),
        );
        cfg.protocol_version = ProtocolVersion::V_2025_03_26;
        cfg.instructions = Some(
            "Nehir MCP media collector: discover page media before downloading, use storyboards/subtitles before clipping video, save only inside authorized directories, and pass write_manifest=true for attribution.".into(),
        );
        cfg
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, McpError> {
        {
            let mut cid = self.client_id.write().await;
            if !request.client_info.name.trim().is_empty() {
                cid.0 = request.client_info.name.clone();
            }
            if !request.client_info.version.trim().is_empty() {
                cid.1 = Some(request.client_info.version.clone());
            }
        }
        context.peer.set_peer_info(request.clone());
        let mut res = self.negotiate_initialize(&request)?;
        res.server_info = Implementation::new("nehir-mcp", env!("CARGO_PKG_VERSION"));
        Ok(res)
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, McpError> {
        Ok(ListPromptsResult {
            prompts: vec![
                Prompt::new(
                    "collect-research-media",
                    Some("Discover page metadata, high-res images, videos, and optional screenshot cleanly with manifest attribution."),
                    Some(vec![PromptArgument::new("url")
                        .with_description("Target announcement or article URL")
                        .with_required(true)]),
                ),
                Prompt::new(
                    "clip-video-highlight",
                    Some("Inspect video metadata, subtitles, and timestamped storyboard before cutting a precise highlight clip."),
                    Some(vec![
                        PromptArgument::new("url")
                            .with_description("Target video URL")
                            .with_required(true),
                        PromptArgument::new("duration_sec")
                            .with_description("Desired clip length in seconds (e.g. 5)")
                            .with_required(false),
                    ]),
                ),
            ],
            ..Default::default()
        })
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, McpError> {
        let arg = |k: &str| {
            request
                .arguments
                .as_ref()
                .and_then(|m| m.get(k))
                .and_then(|v| v.as_str())
                .unwrap_or("")
        };
        let text = match request.name.as_str() {
            "collect-research-media" => format!(
                "Inspect {} with collect_page_media(verify_resolution=true). Filter high-res landscape images using list_page_images, download only needed assets with download_image(write_manifest=true), and capture a clean screenshot via screenshot_webpage(clean=true, write_manifest=true).",
                arg("url")
            ),
            "clip-video-highlight" => format!(
                "Inspect {} with get_media_info and get_subtitles(format='json'). Generate a compact storyboard via extract_storyboard(grid='4x4', mode='scenes'). Choose the strongest {}s interval and cut it accurately using download_video_segment(accurate=true, write_manifest=true).",
                arg("url"),
                if arg("duration_sec").is_empty() { "5" } else { arg("duration_sec") }
            ),
            other => return Err(McpError::invalid_params(format!("unknown prompt: {other}"), None)),
        };
        Ok(GetPromptResponse::Complete(GetPromptResult::new(vec![
            PromptMessage::new_text(Role::User, text),
        ])))
    }
}
