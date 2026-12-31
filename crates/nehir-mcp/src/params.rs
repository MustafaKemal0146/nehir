//! Strongly-typed MCP tool input/output schemas (compact JSON, zero base64 blobs).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
pub struct AssetResponse {
    pub ok: bool,
    #[serde(default)]
    pub cached: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upscaled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CollectPageMediaParams {
    #[schemars(description = "Public HTTP/HTTPS webpage URL to inspect.")]
    pub url: String,
    #[schemars(description = "Render JavaScript with headless Chromium for SPAs.")]
    pub render_js: Option<bool>,
    #[schemars(description = "Probe image headers and upgrade thumbnails to verified high-res URLs.")]
    pub verify_resolution: Option<bool>,
    #[schemars(description = "Minimum image width in pixels.")]
    pub min_width: Option<u32>,
    #[schemars(description = "Minimum image height in pixels.")]
    pub min_height: Option<u32>,
    #[schemars(description = "Allowed image formats (png, jpeg, webp, avif, svg, gif).")]
    pub formats: Option<Vec<String>>,
    #[schemars(description = "Max images to return (default 20, max 100).")]
    pub limit: Option<usize>,
    #[schemars(description = "Pagination offset for images (default 0).")]
    pub offset: Option<usize>,
    #[schemars(description = "Also capture a webpage screenshot to output_dir.")]
    pub include_screenshot: Option<bool>,
    #[schemars(description = "Screenshot theme: light or dark.")]
    pub theme: Option<String>,
    #[schemars(description = "Authorized directory for screenshot/manifest output.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Append screenshot metadata to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListPageImagesParams {
    #[schemars(description = "Public HTTP/HTTPS webpage URL.")]
    pub url: String,
    #[schemars(description = "Minimum natural width in pixels.")]
    pub min_width: Option<u32>,
    #[schemars(description = "Minimum natural height in pixels.")]
    pub min_height: Option<u32>,
    #[schemars(description = "Minimum aspect ratio (width/height).")]
    pub min_aspect: Option<f64>,
    #[schemars(description = "Maximum aspect ratio (width/height).")]
    pub max_aspect: Option<f64>,
    #[schemars(description = "Preset: landscape, widescreen, portrait, or square.")]
    pub aspect_preset: Option<String>,
    #[schemars(description = "Allowed formats: png, jpeg, webp, avif, svg, gif.")]
    pub formats: Option<Vec<String>>,
    #[schemars(description = "Deduplicate canonical URLs keeping highest natural resolution (default true).")]
    pub dedupe: Option<bool>,
    #[schemars(description = "Render JavaScript with headless Chromium (default false).")]
    pub render_js: Option<bool>,
    #[schemars(description = "Verify natural dimensions via HTTP Range header probe (default true).")]
    pub verify_resolution: Option<bool>,
    #[schemars(description = "Try upgrading thumbnails to verified higher-resolution originals (default true).")]
    pub upscale: Option<bool>,
    #[schemars(description = "Max results to return (default 20, max 100).")]
    pub limit: Option<usize>,
    #[schemars(description = "Pagination offset (default 0).")]
    pub offset: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListPageVideosParams {
    #[schemars(description = "Public HTTP/HTTPS webpage URL.")]
    pub url: String,
    #[schemars(description = "Render JavaScript with headless Chromium to catch dynamic players.")]
    pub render_js: Option<bool>,
    #[schemars(description = "Also probe the page URL with yt-dlp (default true).")]
    pub probe_ytdlp: Option<bool>,
    #[schemars(description = "Max video items to return (default 20).")]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchVideosParams {
    #[schemars(description = "Words to search for on YouTube.")]
    pub query: String,
    #[schemars(description = "How many results (default 8, max 25).")]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetMediaInfoParams {
    #[schemars(description = "Remote HTTP/HTTPS URL or local file path inside an authorized directory.")]
    pub source: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DownloadVideoParams {
    #[schemars(description = "Video page or direct media URL.")]
    pub url: String,
    #[schemars(description = "Quality: best, 2160, 1440, 1080, 720, or 480 (default best).")]
    pub quality: Option<String>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename stem.")]
    pub filename: Option<String>,
    #[schemars(description = "Wait until download finishes (default true).")]
    pub wait: Option<bool>,
    #[schemars(description = "Timeout in seconds when wait=true (default 300).")]
    pub timeout_sec: Option<u64>,
    #[schemars(description = "Skip cache and re-download even if cached (default false).")]
    pub force: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DownloadAudioParams {
    #[schemars(description = "Media page or direct audio URL.")]
    pub url: String,
    #[schemars(description = "Output audio format: mp3, wav, flac, or m4a (default mp3).")]
    pub format: Option<String>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename stem.")]
    pub filename: Option<String>,
    #[schemars(description = "Wait until download finishes (default true).")]
    pub wait: Option<bool>,
    #[schemars(description = "Timeout in seconds when wait=true (default 240).")]
    pub timeout_sec: Option<u64>,
    #[schemars(description = "Skip cache and re-download (default false).")]
    pub force: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DownloadVideoSegmentParams {
    #[schemars(description = "Remote video URL (yt-dlp supported or direct MP4/WebM).")]
    pub url: String,
    #[schemars(description = "Clip start time in seconds.")]
    pub start_sec: f64,
    #[schemars(description = "Clip end time in seconds (must exceed start_sec).")]
    pub end_sec: f64,
    #[schemars(description = "Optional max resolution height (e.g. '1080', '720').")]
    pub quality: Option<String>,
    #[schemars(description = "Force frame-accurate re-encode cut (default true).")]
    pub accurate: Option<bool>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename (e.g. clip.mp4).")]
    pub filename: Option<String>,
    #[schemars(description = "Allow overwriting existing file (default false).")]
    pub overwrite: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DownloadImageParams {
    #[schemars(description = "Single image URL to download.")]
    pub url: Option<String>,
    #[schemars(description = "Batch list of image URLs to download.")]
    pub urls: Option<Vec<String>>,
    #[schemars(description = "Try upgrading thumbnails to verified higher-resolution originals (default true).")]
    pub upscale: Option<bool>,
    #[schemars(description = "Optional output format conversion: png, jpeg, webp, or gif.")]
    pub convert_to: Option<String>,
    #[schemars(description = "Deduplicate near-identical images using perceptual dHash (default true).")]
    pub dedupe: Option<bool>,
    #[schemars(description = "Skip images narrower than this natural width.")]
    pub min_width: Option<u32>,
    #[schemars(description = "Skip images shorter than this natural height.")]
    pub min_height: Option<u32>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional filename (used only when downloading a single URL).")]
    pub filename: Option<String>,
    #[schemars(description = "Allow overwriting existing files (default false).")]
    pub overwrite: Option<bool>,
    #[schemars(description = "Skip cache (default false).")]
    pub force: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DownloadFileParams {
    #[schemars(description = "Direct HTTP/HTTPS file URL (uses Nehir's parallel range engine).")]
    pub url: String,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename.")]
    pub filename: Option<String>,
    #[schemars(description = "Optional expected checksum (e.g. sha256:...).")]
    pub checksum: Option<String>,
    #[schemars(description = "Wait until download finishes (default true).")]
    pub wait: Option<bool>,
    #[schemars(description = "Timeout in seconds when wait=true (default 300).")]
    pub timeout_sec: Option<u64>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScreenshotWebpageParams {
    #[schemars(description = "Public HTTP/HTTPS webpage URL.")]
    pub url: String,
    #[schemars(description = "Viewport preset: 1080p, 4k, mobile, or social (default 1080p).")]
    pub preset: Option<String>,
    #[schemars(description = "Custom viewport width in pixels.")]
    pub width: Option<u32>,
    #[schemars(description = "Custom viewport height in pixels.")]
    pub height: Option<u32>,
    #[schemars(description = "Device pixel ratio (1.0 - 3.0).")]
    pub dpr: Option<f64>,
    #[schemars(description = "Capture full scrollable page (default true).")]
    pub full_page: Option<bool>,
    #[schemars(description = "Color scheme emulation: light or dark (default light).")]
    pub theme: Option<String>,
    #[schemars(description = "Output format: png, jpeg, or webp (default png).")]
    pub format: Option<String>,
    #[schemars(description = "JPEG/WebP quality 30-100.")]
    pub quality: Option<i64>,
    #[schemars(description = "Optional CSS selector to wait for before capture.")]
    pub wait_for_selector: Option<String>,
    #[schemars(description = "Extra wait milliseconds after load (default 250).")]
    pub wait_ms: Option<u64>,
    #[schemars(description = "Hide common cookie banners/consent overlays (default true).")]
    pub clean: Option<bool>,
    #[schemars(description = "Additional CSS selectors to hide.")]
    pub hide_selectors: Option<Vec<String>>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename.")]
    pub filename: Option<String>,
    #[schemars(description = "Allow overwriting existing file (default false).")]
    pub overwrite: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScreenshotElementParams {
    #[schemars(description = "Public HTTP/HTTPS webpage URL.")]
    pub url: String,
    #[schemars(description = "CSS selector of target element (provide selector or text).")]
    pub selector: Option<String>,
    #[schemars(description = "Visible text phrase to locate and capture (provide selector or text).")]
    pub text: Option<String>,
    #[schemars(description = "When matching text: 'element' or 'section' (a heading with its own text, or the enclosing block; default 'section').")]
    pub context: Option<String>,
    #[schemars(description = "Padding in pixels around captured region (default 16).")]
    pub padding_px: Option<u32>,
    #[schemars(description = "Tallest region to capture in CSS pixels (default 1.5 x viewport height).")]
    pub max_height: Option<u32>,
    #[schemars(description = "Viewport preset: 1080p, 4k, mobile, or social.")]
    pub preset: Option<String>,
    #[schemars(description = "Custom viewport width in pixels.")]
    pub width: Option<u32>,
    #[schemars(description = "Custom viewport height in pixels.")]
    pub height: Option<u32>,
    #[schemars(description = "Device pixel ratio (1.0 - 3.0).")]
    pub dpr: Option<f64>,
    #[schemars(description = "Color scheme emulation: light or dark.")]
    pub theme: Option<String>,
    #[schemars(description = "Output format: png, jpeg, or webp (default png).")]
    pub format: Option<String>,
    #[schemars(description = "Extra wait milliseconds after load.")]
    pub wait_ms: Option<u64>,
    #[schemars(description = "Hide common cookie banners (default true).")]
    pub clean: Option<bool>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename.")]
    pub filename: Option<String>,
    #[schemars(description = "Allow overwriting existing file (default false).")]
    pub overwrite: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExtractStoryboardParams {
    #[schemars(description = "Remote video URL or authorized local video file path.")]
    pub source: String,
    #[schemars(description = "Grid layout: 3x3, 4x4, or 5x5 (default 4x4).")]
    pub grid: Option<String>,
    #[schemars(description = "Sampling mode: 'uniform' or 'scenes' (default uniform).")]
    pub mode: Option<String>,
    #[schemars(description = "Optional start time in seconds to zoom into a range.")]
    pub start_sec: Option<f64>,
    #[schemars(description = "Optional end time in seconds to zoom into a range.")]
    pub end_sec: Option<f64>,
    #[schemars(description = "Scene detection threshold 0.05-0.95 (default 0.30).")]
    pub scene_threshold: Option<f64>,
    #[schemars(description = "Tile width in pixels (160-640, default 320 for compact preview).")]
    pub tile_width: Option<u32>,
    #[schemars(description = "Output format: jpeg, webp, or png (default jpeg).")]
    pub format: Option<String>,
    #[schemars(description = "JPEG quality 40-95 (default 75).")]
    pub quality: Option<u8>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename.")]
    pub filename: Option<String>,
    #[schemars(description = "Allow overwriting existing file (default false).")]
    pub overwrite: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DetectScenesParams {
    #[schemars(description = "Remote video URL or authorized local video file path.")]
    pub source: String,
    #[schemars(description = "FFmpeg scene change threshold 0.05-0.95 (default 0.30).")]
    pub threshold: Option<f64>,
    #[schemars(description = "Minimum gap between detected scenes in seconds (default 1.0).")]
    pub min_gap_sec: Option<f64>,
    #[schemars(description = "Max scene points to return (default 20).")]
    pub max_scenes: Option<usize>,
    #[schemars(description = "Optional range start in seconds.")]
    pub start_sec: Option<f64>,
    #[schemars(description = "Optional range end in seconds.")]
    pub end_sec: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetSubtitlesParams {
    #[schemars(description = "Remote video URL supported by yt-dlp.")]
    pub url: String,
    #[schemars(description = "Subtitle languages comma-separated (default 'en,tr').")]
    pub lang: Option<String>,
    #[schemars(description = "Output format: json, srt, or text (default json).")]
    pub format: Option<String>,
    #[schemars(description = "Optional start time filter in seconds.")]
    pub start_sec: Option<f64>,
    #[schemars(description = "Optional end time filter in seconds.")]
    pub end_sec: Option<f64>,
    #[schemars(description = "Inline text/JSON character limit to protect context (default 10000).")]
    pub max_chars: Option<usize>,
    #[schemars(description = "Optional authorized directory to also save full subtitle file.")]
    pub save_to_dir: Option<String>,
    #[schemars(description = "Optional filename when save_to_dir is specified.")]
    pub filename: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExtractVideoFrameParams {
    #[schemars(description = "Authorized local video path or direct video URL.")]
    pub source: String,
    #[schemars(description = "Single timestamp in seconds.")]
    pub timestamp_sec: Option<f64>,
    #[schemars(description = "Multiple timestamps in seconds.")]
    pub timestamps: Option<Vec<f64>>,
    #[schemars(description = "Output format: png, jpeg, or webp (default png).")]
    pub format: Option<String>,
    #[schemars(description = "Optional max frame width in pixels.")]
    pub max_width: Option<u32>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename stem.")]
    pub filename: Option<String>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TrimVideoParams {
    #[schemars(description = "Authorized local video file path.")]
    pub input_path: String,
    #[schemars(description = "Start time in seconds.")]
    pub start_sec: f64,
    #[schemars(description = "End time in seconds (provide end_sec or duration_sec).")]
    pub end_sec: Option<f64>,
    #[schemars(description = "Clip duration in seconds.")]
    pub duration_sec: Option<f64>,
    #[schemars(description = "Frame-accurate re-encode cut (default true). False uses fast stream copy.")]
    pub accurate: Option<bool>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename.")]
    pub filename: Option<String>,
    #[schemars(description = "Allow overwriting existing file (default false).")]
    pub overwrite: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ConvertMediaParams {
    #[schemars(description = "Authorized local media file path.")]
    pub input_path: String,
    #[schemars(description = "Target file extension/format (e.g. mp4, webm, mp3, wav, png, webp).")]
    pub format: String,
    #[schemars(description = "Optional preset: edit_friendly, compact, or lossless.")]
    pub preset: Option<String>,
    #[schemars(description = "Optional output width in pixels.")]
    pub width: Option<u32>,
    #[schemars(description = "Optional output height in pixels.")]
    pub height: Option<u32>,
    #[schemars(description = "Optional constant frame rate (CFR).")]
    pub fps: Option<f64>,
    #[schemars(description = "Optional video codec (e.g. libx264).")]
    pub video_codec: Option<String>,
    #[schemars(description = "Optional audio codec (e.g. aac).")]
    pub audio_codec: Option<String>,
    #[schemars(description = "Optional audio bitrate (e.g. 192k).")]
    pub audio_bitrate: Option<String>,
    #[schemars(description = "Authorized output directory.")]
    pub output_dir: Option<String>,
    #[schemars(description = "Optional output filename.")]
    pub filename: Option<String>,
    #[schemars(description = "Allow overwriting existing file (default false).")]
    pub overwrite: Option<bool>,
    #[schemars(description = "Append provenance record to nehir-manifest.json.")]
    pub write_manifest: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TaskIdParams {
    #[schemars(description = "Download task UUID returned by an async download tool.")]
    pub task_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListDownloadsParams {
    #[schemars(description = "Max records to return (default 20, max 100).")]
    pub limit: Option<usize>,
    #[schemars(description = "Pagination offset (default 0).")]
    pub offset: Option<usize>,
    #[schemars(description = "Optional state filter (queued, downloading, completed, failed, cancelled).")]
    pub state: Option<String>,
    #[schemars(description = "Optional media type filter (video, audio, image, screenshot, storyboard, file).")]
    pub media_type: Option<String>,
}
