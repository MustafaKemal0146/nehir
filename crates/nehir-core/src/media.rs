//! FFmpeg / ffprobe / yt-dlp media processing engine:
//! - Local & remote media probing (`ffprobe`, `yt-dlp -J`)
//! - Remote segment downloading (`yt-dlp --download-sections` with trim fallback)
//! - Accurate or stream-copy video trimming
//! - Single/multi video frame extraction
//! - Scene change detection (`select='gt(scene,T)'`)
//! - Timestamped Storyboard contact-sheet generation (3x3, 4x4, 5x5 + time range zoom)
//! - Subtitle / transcript extraction (`json`, `srt`, `text` with rolling dedupe & context cap)
//! - Media format/codec/FPS conversion (`edit_friendly`, `compact`, `lossless`)

use crate::platform::{exe_name, is_executable, run_group};
use crate::settings::Paths;
use crate::video::{locate_deno, locate_ffmpeg, locate_ytdlp};
use image::{Rgba, RgbaImage};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::sync::OnceLock;
use tokio::process::Command;

pub fn locate_ffprobe(paths: &Paths) -> Option<PathBuf> {
    let own = paths.bin_dir().join(exe_name("ffprobe"));
    if is_executable(&own) {
        return Some(own);
    }
    let name = exe_name("ffprobe");
    let path_env = std::env::var_os("PATH")?;
    std::env::split_paths(&path_env).map(|d| d.join(&name)).find(|p| is_executable(p))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MediaMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub size_bytes: u64,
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
}

const FFPROBE_TIMEOUT: Duration = Duration::from_secs(60);
const FRAME_TIMEOUT: Duration = Duration::from_secs(60);
const ENCODE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// yt-dlp for agents: never load the user's config files, which may enable browser cookies.
fn ytdlp_command(paths: &Paths) -> Result<Command, String> {
    let mut cmd = Command::new(locate_ytdlp("", paths).ok_or("yt-dlp not found")?);
    cmd.args(["--ignore-config", "--no-playlist", "--no-warnings", "--no-colors"]);
    if let Some(d) = locate_deno(paths) {
        cmd.arg("--js-runtimes").arg(format!("deno:{}", d.display()));
    }
    Ok(cmd)
}

fn is_remote(input: &str) -> bool {
    input.starts_with("http://") || input.starts_with("https://")
}

/// Adds `-i input`, restricted so that a playlist cannot jump between network and local files.
fn ffmpeg_input(cmd: &mut Command, input: &str) {
    let allowed = if is_remote(input) { "http,https,tcp,tls,crypto,data" } else { "file,crypto,data" };
    cmd.args(["-protocol_whitelist", allowed, "-i", input]);
}

/// Runs FFmpeg into a temporary sibling and renames it over `output` only on success, so a failed
/// or cancelled run never leaves a partial file and never destroys an existing one.
async fn ffmpeg_to_file(mut cmd: Command, output: &Path, timeout: Duration, what: &str) -> Result<(), String> {
    let dir = output.parent().ok_or("invalid output path")?;
    tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    let ext = output.extension().and_then(|e| e.to_str()).unwrap_or("bin");
    let tmp = tempfile::Builder::new()
        .prefix(".nehir-")
        .suffix(&format!(".{ext}"))
        .tempfile_in(dir)
        .map_err(|e| e.to_string())?
        .into_temp_path();
    cmd.arg(&tmp);
    let out = run_group(cmd, timeout).await.map_err(|e| format!("ffmpeg {what} {e}"))?;
    let written = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    if !out.status.success() || written == 0 {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("ffmpeg {what} failed: {}", err.lines().last().unwrap_or("no output")));
    }
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).map_err(|e| e.to_string())?;
    tmp.persist(output).map_err(|e| e.to_string())
}

fn ffmpeg_command(ff: &Path) -> Command {
    let mut cmd = Command::new(ff);
    cmd.args(["-nostdin", "-hide_banner", "-y"]);
    cmd
}

fn finite(values: &[f64]) -> Result<(), String> {
    if values.iter().all(|v| v.is_finite() && *v >= 0.0) {
        Ok(())
    } else {
        Err("timestamps must be finite and non-negative".into())
    }
}

/// Direct media URLs are used as they are; page URLs are resolved through yt-dlp.
pub async fn resolve_media_input(paths: &Paths, input: &str) -> Result<String, String> {
    if !is_remote(input) {
        return Ok(input.to_string());
    }
    let path = url::Url::parse(input).map(|u| u.path().to_ascii_lowercase()).unwrap_or_default();
    let direct = [".mp4", ".webm", ".mkv", ".mov", ".m4v", ".m3u8", ".mpd", ".ts"].iter().any(|e| path.ends_with(e));
    if direct {
        Ok(input.to_string())
    } else {
        resolve_stream_url(paths, input, 1080).await
    }
}

fn parse_fps_str(raw: &str) -> Option<f64> {
    if let Some((n, d)) = raw.split_once('/') {
        let num = n.parse::<f64>().ok()?;
        let den = d.parse::<f64>().ok()?;
        if den > 0.0 && num > 0.0 {
            return Some(((num / den) * 100.0).round() / 100.0);
        }
        return None;
    }
    raw.parse::<f64>().ok().filter(|v| *v > 0.0)
}

pub async fn sha256_file(path: &Path) -> Option<String> {
    let p = path.to_path_buf();
    tokio::task::spawn_blocking(move || {
        use std::io::Read;
        let mut f = std::fs::File::open(p).ok()?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Some(format!("{:x}", h.finalize()))
    })
    .await
    .ok()
    .flatten()
}

/// Probes a local video, audio, or image file via `ffprobe` (or `imagesize` for images).
pub async fn probe_local_media(paths: &Paths, file_path: &Path) -> Result<MediaMetadata, String> {
    let size_bytes = tokio::fs::metadata(file_path).await.map_err(|e| e.to_string())?.len();
    let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let sha = sha256_file(file_path).await;

    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "avif" | "svg" | "gif") {
        let bytes = tokio::fs::read(file_path).await.map_err(|e| e.to_string())?;
        let (w, h, fmt) = crate::images::inspect_image_bytes(&bytes, None, &file_path.to_string_lossy());
        let final_fmt = fmt.unwrap_or_else(|| crate::images::normalize_format(&ext));
        return Ok(MediaMetadata {
            format: Some(final_fmt.clone()),
            mime_type: Some(crate::images::mime_for_format(&final_fmt).to_string()),
            size_bytes,
            width: w,
            height: h,
            sha256: sha,
            ..Default::default()
        });
    }

    let Some(ffprobe) = locate_ffprobe(paths) else {
        return Ok(MediaMetadata {
            format: (!ext.is_empty()).then_some(ext),
            size_bytes,
            sha256: sha,
            ..Default::default()
        });
    };

    let mut probe = Command::new(ffprobe);
    probe
        .args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams"])
        .args(["-protocol_whitelist", "file,crypto,data"])
        .arg(file_path);
    let out = run_group(probe, FFPROBE_TIMEOUT).await.map_err(|e| format!("ffprobe {e}"))?;

    if !out.status.success() {
        return Err("ffprobe exited with error".into());
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let mut meta = MediaMetadata {
        format: (!ext.is_empty()).then_some(ext),
        size_bytes,
        sha256: sha,
        ..Default::default()
    };
    if let Some(fmt) = val.get("format") {
        if let Some(dur) = fmt.get("duration").and_then(|v| v.as_str()).and_then(|s| s.parse::<f64>().ok()) {
            meta.duration_sec = Some((dur * 1000.0).round() / 1000.0);
        }
        if meta.format.is_none() {
            meta.format = fmt.get("format_name").and_then(|v| v.as_str()).map(|s| s.split(',').next().unwrap_or(s).to_string());
        }
    }
    if let Some(streams) = val.get("streams").and_then(|v| v.as_array()) {
        for s in streams {
            match s.get("codec_type").and_then(|v| v.as_str()) {
                Some("video") if meta.video_codec.is_none() => {
                    meta.video_codec = s.get("codec_name").and_then(|v| v.as_str()).map(String::from);
                    meta.width = s.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);
                    meta.height = s.get("height").and_then(|v| v.as_u64()).map(|v| v as u32);
                    meta.fps = s
                        .get("avg_frame_rate")
                        .and_then(|v| v.as_str())
                        .and_then(parse_fps_str)
                        .or_else(|| s.get("r_frame_rate").and_then(|v| v.as_str()).and_then(parse_fps_str));
                }
                Some("audio") if meta.audio_codec.is_none() => {
                    meta.audio_codec = s.get("codec_name").and_then(|v| v.as_str()).map(String::from);
                }
                _ => {}
            }
        }
    }
    meta.mime_type = meta.format.as_deref().map(|f| match f {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        _ => "application/octet-stream",
    }.to_string());
    Ok(meta)
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteMediaInfo {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ext: Option<String>,
    pub has_subtitles: bool,
    pub subtitle_langs: Vec<String>,
    pub formats: Vec<crate::video::FormatOption>,
}

/// Probes a remote URL using `yt-dlp -J` (strictly NO cookies).
pub async fn probe_remote_video(paths: &Paths, url: &str) -> Result<RemoteMediaInfo, String> {
    let mut cmd = ytdlp_command(paths)?;
    cmd.args(["-J", "--skip-download", "--", url]);
    let out = run_group(cmd, Duration::from_secs(35)).await.map_err(|e| format!("yt-dlp {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or("yt-dlp failed");
        return Err(msg.trim().to_string());
    }
    let info: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let list = crate::video::parse_formats(&info);
    // Manual subtitles first, then the languages this user is likely to want; YouTube offers
    // well over a hundred auto-translations, so an alphabetical cut would drop "tr" and "en".
    let mut sub_langs: Vec<String> = Vec::new();
    for key in ["subtitles", "automatic_captions"] {
        if let Some(obj) = info.get(key).and_then(|v| v.as_object()) {
            let mut keys: Vec<&String> = obj.keys().filter(|k| k.as_str() != "live_chat").collect();
            keys.sort_by_key(|k| (!["tr", "en", "en-orig", "tr-orig"].contains(&k.as_str()), k.to_string()));
            for k in keys {
                if !sub_langs.contains(k) {
                    sub_langs.push(k.clone());
                }
            }
        }
    }
    sub_langs.truncate(20);

    Ok(RemoteMediaInfo {
        url: url.to_string(),
        title: (!list.title.is_empty()).then_some(list.title),
        duration_sec: list.duration,
        uploader: info.get("uploader").and_then(|v| v.as_str()).map(String::from),
        width: info.get("width").and_then(|v| v.as_u64()).map(|v| v as u32),
        height: info.get("height").and_then(|v| v.as_u64()).map(|v| v as u32),
        fps: info.get("fps").and_then(|v| v.as_f64()),
        ext: info.get("ext").and_then(|v| v.as_str()).map(String::from),
        has_subtitles: !sub_langs.is_empty(),
        subtitle_langs: sub_langs,
        formats: list.options,
    })
}

/// Resolves a direct streaming URL via `yt-dlp -g` (height cap for lightweight preview seeking).
async fn resolve_stream_url(paths: &Paths, url: &str, max_height: u32) -> Result<String, String> {
    let mut cmd = ytdlp_command(paths)?;
    cmd.args(["-g", "-f", &format!("bv*[height<={max_height}]+ba/b[height<={max_height}]/b"), "--", url]);
    let out = run_group(cmd, Duration::from_secs(30)).await.map_err(|e| format!("yt-dlp {e}"))?;
    if !out.status.success() {
        return Err("could not resolve direct stream url".into());
    }
    let stream = String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|l| is_remote(l))
        .map(String::from)
        .ok_or("empty stream url")?;
    // The extractor's answer is page-controlled input too.
    crate::security::validate_public_url(&stream, is_loopback_url(url)).await.map_err(|e| e.to_string())?;
    Ok(stream)
}

/// A loopback source URL was already accepted by the caller's `allow_localhost` policy.
fn is_loopback_url(url: &str) -> bool {
    crate::security::validate_url_syntax(url, false).is_err()
        && crate::security::validate_url_syntax(url, true).is_ok()
}

/// Downloads a temporary copy of a video (capped height) into `work_dir`.
async fn download_temp_video(paths: &Paths, url: &str, work_dir: &Path, max_height: u32, timeout: Duration) -> Result<PathBuf, String> {
    let mut cmd = ytdlp_command(paths)?;
    cmd.args(["-f", &format!("bv*[height<={max_height}]+ba/b[height<={max_height}]/b")])
        .args(["-S", "res,vcodec:h264,acodec:m4a", "--merge-output-format", "mp4"])
        .args(["--print", "after_move:filepath", "-o"])
        .arg(work_dir.join("proxy.%(ext)s"));
    if let Some(ff) = locate_ffmpeg(paths) {
        cmd.arg("--ffmpeg-location").arg(ff);
    }
    cmd.args(["--", url]);
    let out = run_group(cmd, timeout).await.map_err(|e| format!("video download {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("video download failed: {}", err.lines().last().unwrap_or("error")));
    }
    for line in String::from_utf8_lossy(&out.stdout).lines().rev() {
        let p = PathBuf::from(line.trim());
        if p.is_file() {
            return Ok(p);
        }
    }
    Err("downloaded video not found".into())
}

#[derive(Debug, Clone, Serialize)]
pub struct VideoSearchResult {
    pub url: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view_count: Option<u64>,
}

/// Searches YouTube without downloading anything.
pub async fn search_videos(paths: &Paths, query: &str, limit: usize) -> Result<Vec<VideoSearchResult>, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("query must be 1-200 characters".into());
    }
    let mut cmd = ytdlp_command(paths)?;
    cmd.args(["-J", "--flat-playlist", "--"]).arg(format!("ytsearch{}:{query}", limit.clamp(1, 25)));
    let out = run_group(cmd, Duration::from_secs(45)).await.map_err(|e| format!("search {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("search failed: {}", err.lines().last().unwrap_or("error")));
    }
    let info: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("search output: {e}"))?;
    Ok(parse_search(&info))
}

fn parse_search(info: &serde_json::Value) -> Vec<VideoSearchResult> {
    let text = |v: &serde_json::Value| v.as_str().map(|s| s.chars().take(150).collect::<String>());
    info["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some(VideoSearchResult {
                url: e["url"].as_str().filter(|u| is_remote(u))?.to_string(),
                title: text(&e["title"])?,
                channel: text(&e["channel"]),
                duration_sec: e["duration"].as_f64(),
                view_count: e["view_count"].as_u64(),
            })
        })
        .collect()
}

pub fn format_timestamp_mmss(sec: f64) -> String {
    let total = sec.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Trims a local video file to `[start_sec, start_sec + duration]`.
pub async fn trim_video(
    paths: &Paths,
    input: &Path,
    output: &Path,
    start_sec: f64,
    end_sec: Option<f64>,
    duration_sec: Option<f64>,
    accurate: bool,
) -> Result<MediaMetadata, String> {
    let ff = locate_ffmpeg(paths).ok_or("ffmpeg not found")?;
    finite(&[start_sec, end_sec.unwrap_or(0.0), duration_sec.unwrap_or(0.0)])?;
    let dur = match (duration_sec, end_sec) {
        (Some(d), _) if d > 0.0 => Some(d),
        (_, Some(e)) if e > start_sec => Some(e - start_sec),
        (None, None) => None,
        _ => return Err("end_sec must be greater than start_sec (or duration_sec above zero)".into()),
    };
    if std::fs::canonicalize(output).ok().as_deref() == Some(input) {
        return Err("output must differ from input".into());
    }
    let mut cmd = ffmpeg_command(&ff);
    cmd.arg("-ss").arg(format!("{start_sec:.3}"));
    ffmpeg_input(&mut cmd, &input.to_string_lossy());
    if let Some(d) = dur {
        cmd.arg("-t").arg(format!("{d:.3}"));
    }
    if accurate {
        cmd.args([
            "-c:v", "libx264", "-crf", "18", "-preset", "veryfast",
            "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart",
        ]);
    } else {
        cmd.args(["-c", "copy", "-avoid_negative_ts", "make_zero"]);
    }
    ffmpeg_to_file(cmd, output, ENCODE_TIMEOUT, "trim").await?;
    let meta = probe_local_media(paths, output).await?;
    // A start point past the end yields a container with no frames; report it instead of succeeding.
    if meta.duration_sec.is_some_and(|d| d <= 0.0) || (meta.video_codec.is_none() && meta.audio_codec.is_none()) {
        let _ = tokio::fs::remove_file(output).await;
        return Err("the requested range contains no media".into());
    }
    Ok(meta)
}

/// Downloads a specific time range from a remote video via `yt-dlp --download-sections`.
/// Falls back to temp download + `trim_video` if the extractor rejects partial section download.
pub async fn download_video_segment(
    paths: &Paths,
    url: &str,
    output_path: &Path,
    start_sec: f64,
    end_sec: f64,
    quality: Option<&str>,
    accurate: bool,
) -> Result<MediaMetadata, String> {
    finite(&[start_sec, end_sec])?;
    if end_sec <= start_sec {
        return Err("end_sec must be greater than start_sec".into());
    }
    let ff = locate_ffmpeg(paths).ok_or("ffmpeg not found")?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let height: u32 = quality.and_then(|q| q.parse().ok()).unwrap_or(2160);

    let mut cmd = ytdlp_command(paths)?;
    cmd.args(["-f", &format!("bv*[height<={height}]+ba/b[height<={height}]/b")])
        // Prefer H.264/AAC so the clip plays in editors and Remotion without conversion.
        .args(["-S", "res,vcodec:h264,acodec:m4a", "--merge-output-format", "mp4"])
        .args(["--download-sections", &format!("*{start_sec:.3}-{end_sec:.3}")])
        .args(["--print", "after_move:filepath", "-o"])
        .arg(tmp.path().join("seg.%(ext)s"))
        .arg("--ffmpeg-location")
        .arg(&ff);
    if accurate {
        cmd.arg("--force-keyframes-at-cuts");
    }
    cmd.args(["--", url]);
    let res = run_group(cmd, Duration::from_secs(300)).await.map_err(|e| format!("segment download {e}"))?;
    let seg_file = res.status.success().then(|| {
        String::from_utf8_lossy(&res.stdout)
            .lines()
            .rev()
            .map(|l| PathBuf::from(l.trim()))
            .find(|p| p.is_file())
    });

    match seg_file.flatten() {
        Some(seg) => {
            // The section may arrive as WebM/MKV; repackage instead of renaming it to .mp4.
            let same = seg.extension() == output_path.extension();
            let mut cmd = ffmpeg_command(&ff);
            ffmpeg_input(&mut cmd, &seg.to_string_lossy());
            if same {
                cmd.args(["-c", "copy"]);
            }
            ffmpeg_to_file(cmd, output_path, ENCODE_TIMEOUT, "segment").await?;
            probe_local_media(paths, output_path).await
        }
        None => {
            // The extractor rejected partial download: fetch the whole video and cut locally.
            let full = download_temp_video(paths, url, tmp.path(), height, ENCODE_TIMEOUT).await?;
            trim_video(paths, &full, output_path, start_sec, Some(end_sec), None, accurate).await
        }
    }
}

/// Extracts one or more frames from a local or direct stream video at given timestamps.
pub async fn extract_video_frames(
    paths: &Paths,
    input: &str,
    output_dir: &Path,
    stem: &str,
    timestamps: &[f64],
    format: &str,
    max_width: Option<u32>,
) -> Result<Vec<(f64, PathBuf, MediaMetadata)>, String> {
    let ff = locate_ffmpeg(paths).ok_or("ffmpeg not found")?;
    let ext = match format.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        _ => "png",
    };
    finite(timestamps)?;
    if timestamps.len() > 50 {
        return Err("at most 50 frames per call".into());
    }
    tokio::fs::create_dir_all(output_dir).await.map_err(|e| e.to_string())?;
    // The stem comes from the caller: strip any path so it cannot leave `output_dir`.
    let stem = crate::util::sanitize_file_name(stem);
    let stem = match stem.rsplit_once('.') {
        Some((s, e)) if ["png", "jpg", "jpeg", "webp"].contains(&e.to_ascii_lowercase().as_str()) => s.to_string(),
        _ => stem,
    };
    let stem = if stem.is_empty() { "frame".to_string() } else { stem };
    let input = resolve_media_input(paths, input).await?;
    let mut results = Vec::new();
    for (idx, &ts) in timestamps.iter().enumerate() {
        let raw_name = if timestamps.len() == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{:02}-{}.{}", idx + 1, format_timestamp_mmss(ts).replace(':', "m"), ext)
        };
        let out_path = output_dir.join(crate::util::unique_file_name(output_dir, &raw_name));
        let mut cmd = ffmpeg_command(&ff);
        cmd.arg("-ss").arg(format!("{ts:.3}"));
        ffmpeg_input(&mut cmd, &input);
        cmd.args(["-frames:v", "1", "-update", "1"]);
        if let Some(mw) = max_width.filter(|&w| w > 0) {
            cmd.arg("-vf").arg(format!("scale='min({mw},iw)':-2"));
        }
        if ext == "jpg" {
            cmd.args(["-q:v", "3"]);
        } else if ext == "webp" {
            cmd.args(["-quality", "82"]);
        }
        ffmpeg_to_file(cmd, &out_path, FRAME_TIMEOUT, &format!("frame at {ts}s")).await?;
        let meta = probe_local_media(paths, &out_path).await?;
        results.push((ts, out_path, meta));
    }
    Ok(results)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenePoint {
    pub index: usize,
    pub timestamp_sec: f64,
    pub label: String,
}

fn pts_time_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"pts_time:([0-9]+(?:\.[0-9]+)?)").unwrap())
}

/// Detects visual scene cuts in a video using FFmpeg's `select='gt(scene,threshold)'` filter.
pub async fn detect_scenes(
    paths: &Paths,
    input: &str,
    threshold: f64,
    min_gap_sec: f64,
    max_scenes: usize,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
) -> Result<Vec<ScenePoint>, String> {
    let ff = locate_ffmpeg(paths).ok_or("ffmpeg not found")?;
    finite(&[threshold, min_gap_sec, start_sec.unwrap_or(0.0), end_sec.unwrap_or(0.0)])?;
    let th = threshold.clamp(0.05, 0.95);
    let input = resolve_media_input(paths, input).await?;
    let mut cmd = Command::new(ff);
    cmd.args(["-nostdin", "-hide_banner"]);
    if let Some(s) = start_sec.filter(|&v| v > 0.0) {
        cmd.arg("-ss").arg(format!("{s:.3}"));
    }
    if let Some(e) = end_sec {
        let s = start_sec.unwrap_or(0.0);
        if e <= s {
            return Err("end_sec must be greater than start_sec".into());
        }
        // Input option: limits decoding, not just the filtered output.
        cmd.arg("-t").arg(format!("{:.3}", e - s));
    }
    ffmpeg_input(&mut cmd, &input);
    cmd.args(["-vf", &format!("select='gt(scene,{th:.3})',showinfo"), "-an", "-f", "null", "-"]);

    let out = run_group(cmd, Duration::from_secs(180)).await.map_err(|e| format!("scene detection {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("scene detection failed: {}", err.lines().last().unwrap_or("error")));
    }

    let stderr = String::from_utf8_lossy(&out.stderr);
    let offset = start_sec.unwrap_or(0.0).max(0.0);
    let mut scenes: Vec<ScenePoint> = Vec::new();
    let mut last_ts = -min_gap_sec;
    for cap in pts_time_re().captures_iter(&stderr) {
        let Ok(rel_ts) = cap[1].parse::<f64>() else { continue };
        let abs_ts = ((rel_ts + offset) * 100.0).round() / 100.0;
        if abs_ts - last_ts < min_gap_sec {
            continue;
        }
        last_ts = abs_ts;
        scenes.push(ScenePoint {
            index: scenes.len() + 1,
            timestamp_sec: abs_ts,
            label: format_timestamp_mmss(abs_ts),
        });
        if scenes.len() >= max_scenes.max(1) {
            break;
        }
    }
    Ok(scenes)
}

#[derive(Debug, Clone)]
pub struct StoryboardOpts {
    pub cols: u32,
    pub rows: u32,
    pub tile_width: u32,
    pub mode: String, // "uniform" | "scenes"
    pub scene_threshold: f64,
    pub start_sec: Option<f64>,
    pub end_sec: Option<f64>,
    pub format: String, // "jpeg" | "webp" | "png"
    pub quality: u8,
}

impl Default for StoryboardOpts {
    fn default() -> Self {
        Self {
            cols: 4,
            rows: 4,
            tile_width: 320,
            mode: "uniform".into(),
            scene_threshold: 0.30,
            start_sec: None,
            end_sec: None,
            format: "jpeg".into(),
            quality: 75,
        }
    }
}

pub fn parse_grid(grid: Option<&str>) -> (u32, u32) {
    match grid.unwrap_or("4x4").to_ascii_lowercase().as_str() {
        "3x3" => (3, 3),
        "5x5" => (5, 5),
        "4x4" => (4, 4),
        other => {
            if let Some((c, r)) = other.split_once('x') {
                let cols = c.parse::<u32>().unwrap_or(4).clamp(1, 8);
                let rows = r.parse::<u32>().unwrap_or(4).clamp(1, 8);
                (cols, rows)
            } else {
                (4, 4)
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StoryboardResult {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub format: String,
    pub grid: String,
    pub mode: String,
    pub range_start_sec: f64,
    pub range_end_sec: f64,
    pub sha256: String,
    pub frames: Vec<ScenePoint>,
}

/// Built-in tiny 5×7 ASCII bitmap font for crisp zero-dependency timestamp badges.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        _ => [0; 7],
    }
}

fn draw_badge(canvas: &mut RgbaImage, x0: u32, y0: u32, text: &str) {
    let scale = 2u32;
    let char_w = 6 * scale;
    let pad_x = 6u32;
    let pad_y = 4u32;
    let bw = (text.len() as u32) * char_w + pad_x * 2;
    let bh = 7 * scale + pad_y * 2;
    for dy in 0..bh {
        for dx in 0..bw {
            let px = x0 + dx;
            let py = y0 + dy;
            if px < canvas.width() && py < canvas.height() {
                let p = canvas.get_pixel_mut(px, py);
                p[0] = (p[0] as u16 / 4) as u8;
                p[1] = (p[1] as u16 / 4) as u8;
                p[2] = (p[2] as u16 / 4) as u8;
                p[3] = 255;
            }
        }
    }
    let white = Rgba([255, 255, 255, 255]);
    for (ci, ch) in text.chars().enumerate() {
        let rows = glyph_5x7(ch);
        let cx = x0 + pad_x + (ci as u32) * char_w;
        for (ry, row_bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (row_bits >> (4 - rx)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y0 + pad_y + (ry as u32) * scale + sy;
                            if px < canvas.width() && py < canvas.height() {
                                canvas.put_pixel(px, py, white);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Generates a lightweight timestamped storyboard contact sheet (3x3, 4x4, 5x5) from a local video or URL.
pub async fn extract_storyboard(
    paths: &Paths,
    source: &str,
    output_path: &Path,
    opts: StoryboardOpts,
) -> Result<StoryboardResult, String> {
    let ff = locate_ffmpeg(paths).ok_or("ffmpeg not found")?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let is_remote = source.starts_with("http://") || source.starts_with("https://");

    let (input_for_ffmpeg, total_dur) = if is_remote {
        let info = probe_remote_video(paths, source).await.ok();
        let dur = info.and_then(|i| i.duration_sec);
        let stream = match dur {
            Some(_) => resolve_stream_url(paths, source, 480).await,
            None => Err("unknown duration".into()),
        };
        match (stream, dur) {
            (Ok(s), Some(d)) => (s, d),
            _ => {
                let proxy = download_temp_video(paths, source, tmp.path(), 480, Duration::from_secs(300)).await?;
                let meta = probe_local_media(paths, &proxy).await?;
                let d = meta.duration_sec.ok_or("could not determine video duration")?;
                (proxy.to_string_lossy().into_owned(), d)
            }
        }
    } else {
        let p = Path::new(source);
        let meta = probe_local_media(paths, p).await?;
        let d = meta.duration_sec.ok_or("could not determine video duration")?;
        (source.to_string(), d)
    };

    finite(&[opts.start_sec.unwrap_or(0.0), opts.end_sec.unwrap_or(0.0)])?;
    if total_dur <= 0.2 {
        return Err("video is too short for a storyboard".into());
    }
    let range_start = opts.start_sec.unwrap_or(0.0).clamp(0.0, total_dur - 0.1);
    let range_end = opts.end_sec.unwrap_or(total_dur).clamp(range_start + 0.1, total_dur);
    let count = (opts.cols * opts.rows).max(1) as usize;

    let timestamps: Vec<f64> = if opts.mode.eq_ignore_ascii_case("scenes") {
        let mut pts: Vec<f64> = detect_scenes(
            paths,
            &input_for_ffmpeg,
            opts.scene_threshold,
            ((range_end - range_start) / (count as f64 * 2.5)).max(0.4),
            count,
            Some(range_start),
            Some(range_end),
        )
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.timestamp_sec)
        .collect();
        if pts.len() < count {
            let span = range_end - range_start;
            for i in 0..count {
                let cand = range_start + span * ((i as f64 + 0.5) / count as f64);
                if pts.iter().all(|p| (*p - cand).abs() > 0.25) {
                    pts.push(cand);
                }
                if pts.len() >= count {
                    break;
                }
            }
        }
        pts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        pts.truncate(count);
        pts
    } else {
        let span = range_end - range_start;
        (0..count).map(|i| range_start + span * ((i as f64 + 0.5) / count as f64)).collect()
    };

    let tile_w = (opts.tile_width.clamp(160, 640) / 2) * 2;
    let tile_h = ((((tile_w as f64) * 9.0 / 16.0).round() as u32) / 2) * 2;
    let gap = 4u32;
    let canvas_w = opts.cols * tile_w + (opts.cols + 1) * gap;
    let canvas_h = opts.rows * tile_h + (opts.rows + 1) * gap;
    let mut canvas = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([18, 22, 30, 255]));
    let mut frames_meta = Vec::new();

    for (idx, &ts) in timestamps.iter().enumerate() {
        let frame_path = tmp.path().join(format!("f{idx:02}.jpg"));
        let mut cmd = ffmpeg_command(&ff);
        cmd.arg("-ss").arg(format!("{ts:.3}"));
        ffmpeg_input(&mut cmd, &input_for_ffmpeg);
        cmd.args(["-frames:v", "1", "-update", "1", "-vf"])
            .arg(format!("scale={tile_w}:{tile_h}:force_original_aspect_ratio=decrease,pad={tile_w}:{tile_h}:(ow-iw)/2:(oh-ih)/2:color=0x12161e"))
            .args(["-q:v", "5"]);
        if ffmpeg_to_file(cmd, &frame_path, FRAME_TIMEOUT, "storyboard frame").await.is_err() {
            continue;
        }
        if let Ok(tile) = image::open(&frame_path) {
            let rgba = tile.to_rgba8();
            let col = (idx as u32) % opts.cols;
            let row = (idx as u32) / opts.cols;
            let ox = gap + col * (tile_w + gap);
            let oy = gap + row * (tile_h + gap);
            image::imageops::overlay(&mut canvas, &rgba, ox as i64, oy as i64);
            let label = format_timestamp_mmss(ts);
            draw_badge(&mut canvas, ox + 6, oy + tile_h.saturating_sub(28), &label);
            frames_meta.push(ScenePoint {
                index: idx + 1,
                timestamp_sec: (ts * 100.0).round() / 100.0,
                label,
            });
        }
    }

    if frames_meta.is_empty() {
        return Err("failed to extract any storyboard frames".into());
    }

    let fmt = crate::images::normalize_format(&opts.format);
    let mut encoded = std::io::Cursor::new(Vec::new());
    let dyn_img = image::DynamicImage::ImageRgba8(canvas);
    let out_fmt = match fmt.as_str() {
        "png" => {
            dyn_img.write_to(&mut encoded, image::ImageFormat::Png).map_err(|e| e.to_string())?;
            "png"
        }
        "webp" => {
            dyn_img.write_to(&mut encoded, image::ImageFormat::WebP).map_err(|e| e.to_string())?;
            "webp"
        }
        _ => {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, opts.quality.clamp(40, 95));
            enc.encode_image(&dyn_img.to_rgb8()).map_err(|e| e.to_string())?;
            "jpeg"
        }
    };
    let bytes = encoded.into_inner();
    let sha256 = format!("{:x}", Sha256::digest(&bytes));
    if let Some(parent) = output_path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
    }
    crate::settings::write_atomic(output_path, &bytes, 0o644).map_err(|e| e.to_string())?;

    Ok(StoryboardResult {
        path: output_path.to_path_buf(),
        width: canvas_w,
        height: canvas_h,
        size_bytes: bytes.len() as u64,
        format: out_fmt.into(),
        grid: format!("{}x{}", opts.cols, opts.rows),
        mode: opts.mode,
        range_start_sec: (range_start * 100.0).round() / 100.0,
        range_end_sec: (range_end * 100.0).round() / 100.0,
        sha256,
        frames: frames_meta,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubtitleResult {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub format: String,
    pub cue_count: usize,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cues: Option<Vec<SubtitleCue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

fn parse_timecode(tc: &str) -> Option<f64> {
    let clean = tc.split_whitespace().next()?.replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.len() {
        3 => {
            let h = parts[0].parse::<f64>().ok()?;
            let m = parts[1].parse::<f64>().ok()?;
            let s = parts[2].parse::<f64>().ok()?;
            Some(h * 3600.0 + m * 60.0 + s)
        }
        2 => {
            let m = parts[0].parse::<f64>().ok()?;
            let s = parts[1].parse::<f64>().ok()?;
            Some(m * 60.0 + s)
        }
        _ => None,
    }
}

fn strip_tags(s: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let re = TAG.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());
    re.replace_all(s, "")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

/// Parses VTT or SRT content into normalized, deduplicated subtitle cues.
pub fn parse_subtitles(raw: &str) -> Vec<SubtitleCue> {
    let mut cues: Vec<SubtitleCue> = Vec::new();
    let mut lines = raw.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        let Some((left, right)) = trimmed.split_once("-->") else { continue };
        let (Some(start), Some(end)) = (parse_timecode(left), parse_timecode(right)) else { continue };
        let mut text_lines: Vec<String> = Vec::new();
        while let Some(&next) = lines.peek() {
            if next.trim().is_empty() {
                break;
            }
            let cleaned = strip_tags(lines.next().unwrap());
            // Rolling captions repeat the previous cue's last line before adding the new one.
            let repeated = cues.last().is_some_and(|p: &SubtitleCue| p.text == cleaned || p.text.ends_with(&format!(" {cleaned}")) && cleaned.len() > 8);
            if !cleaned.is_empty() && !(repeated && lines.peek().is_some_and(|l| !l.trim().is_empty())) {
                text_lines.push(cleaned);
            }
        }
        let text = text_lines.join(" ").trim().to_string();
        if text.is_empty() {
            continue;
        }
        // Collapse rolling YouTube auto-caption duplicates
        if let Some(prev) = cues.last_mut() {
            if prev.text == text {
                prev.end_sec = end.max(prev.end_sec);
                continue;
            }
            if text.starts_with(&prev.text) && (start - prev.start_sec).abs() < 4.0 && prev.text.len() > 8 {
                prev.text = text;
                prev.end_sec = end.max(prev.end_sec);
                continue;
            }
        }
        cues.push(SubtitleCue {
            start_sec: (start * 100.0).round() / 100.0,
            end_sec: (end * 100.0).round() / 100.0,
            text,
        });
    }
    cues
}

fn format_srt_time(sec: f64) -> String {
    let ms_total = (sec.max(0.0) * 1000.0).round() as u64;
    let h = ms_total / 3_600_000;
    let m = (ms_total % 3_600_000) / 60_000;
    let s = (ms_total % 60_000) / 1000;
    let ms = ms_total % 1000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

pub fn render_srt(cues: &[SubtitleCue]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, format_srt_time(c.start_sec), format_srt_time(c.end_sec), c.text));
    }
    out
}

/// Fetches subtitles/auto-captions via `yt-dlp` (NO cookies) and formats as `json`, `srt`, or `text`.
#[allow(clippy::too_many_arguments)]
pub async fn get_subtitles(
    paths: &Paths,
    url: &str,
    lang: Option<&str>,
    format: &str,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    output_path: Option<&Path>,
    max_chars: usize,
) -> Result<SubtitleResult, String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let lang_arg = lang.unwrap_or("en,tr");
    // One language at a time, in the caller's order: a failure on one (sites often rate-limit
    // auto-translations) must not lose the others.
    let mut found = None;
    let mut last_error = String::from("none");
    for code in lang_arg.split(',').map(str::trim).filter(|c| !c.is_empty()).take(4) {
        let mut cmd = ytdlp_command(paths)?;
        cmd.args(["--skip-download", "--write-sub", "--write-auto-sub", "--sub-lang", code])
            .args(["--sub-format", "vtt/srt/best", "-o"])
            .arg(tmp.path().join("sub.%(ext)s"))
            .args(["--", url]);
        let out = run_group(cmd, Duration::from_secs(60)).await.map_err(|e| format!("subtitle fetch {e}"))?;
        found = std::fs::read_dir(tmp.path())
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .find(|p| {
                matches!(
                    p.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
                    Some("vtt" | "srt")
                )
            });
        if found.is_some() {
            break;
        }
        if let Some(line) = String::from_utf8_lossy(&out.stderr).lines().last() {
            last_error = line.to_string();
        }
    }
    let Some(sub_file) = found.as_ref() else {
        return Err(format!("no subtitles available ({last_error})"));
    };

    let detected_lang = sub_file
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.split('.').nth(1))
        .map(String::from);

    let raw = tokio::fs::read_to_string(sub_file).await.map_err(|e| e.to_string())?;
    let mut cues = parse_subtitles(&raw);
    if let Some(s) = start_sec {
        cues.retain(|c| c.end_sec >= s);
    }
    if let Some(e) = end_sec {
        cues.retain(|c| c.start_sec <= e);
    }
    let cue_count = cues.len();
    let fmt = format.to_ascii_lowercase();
    let cap = max_chars.clamp(500, 100_000);

    let full_text = match fmt.as_str() {
        "srt" => render_srt(&cues),
        "text" | "txt" => cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" "),
        _ => serde_json::to_string(&cues).unwrap_or_else(|_| "[]".into()),
    };

    let saved_path = if let Some(out_p) = output_path {
        if let Some(parent) = out_p.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
        }
        crate::settings::write_atomic(out_p, full_text.as_bytes(), 0o644).map_err(|e| e.to_string())?;
        Some(out_p.to_path_buf())
    } else {
        None
    };

    let truncated = full_text.len() > cap;
    if matches!(fmt.as_str(), "srt" | "text" | "txt") {
        let mut content = full_text;
        if truncated {
            let mut end = cap;
            while !content.is_char_boundary(end) {
                end -= 1;
            }
            content.truncate(end);
        }
        Ok(SubtitleResult {
            url: url.to_string(),
            language: detected_lang,
            format: if fmt == "txt" { "text".into() } else { fmt },
            cue_count,
            truncated,
            path: saved_path,
            cues: None,
            content: Some(content),
        })
    } else {
        let mut total = 0usize;
        let mut limited = Vec::new();
        for c in cues {
            let est = c.text.len() + 36;
            if total + est > cap && !limited.is_empty() {
                break;
            }
            total += est;
            limited.push(c);
        }
        let trunc = limited.len() < cue_count;
        Ok(SubtitleResult {
            url: url.to_string(),
            language: detected_lang,
            format: "json".into(),
            cue_count,
            truncated: trunc,
            path: saved_path,
            cues: Some(limited),
            content: None,
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct ConvertOpts {
    pub preset: Option<String>, // "edit_friendly" | "compact" | "lossless"
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_bitrate: Option<String>,
}

/// Converts video, audio, or image media with FFmpeg presets or custom parameters.
pub async fn convert_media(
    paths: &Paths,
    input: &Path,
    output: &Path,
    opts: ConvertOpts,
) -> Result<MediaMetadata, String> {
    let out_ext = output.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let in_ext = input.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let is_image_out = matches!(out_ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif");
    let is_image_in = matches!(in_ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "avif" | "gif" | "svg");

    if is_image_in && is_image_out && opts.width.is_none() && opts.height.is_none() {
        let bytes = tokio::fs::read(input).await.map_err(|e| e.to_string())?;
        let saved = crate::images::save_image_file(
            paths,
            &bytes,
            None,
            &input.to_string_lossy(),
            output,
            Some(&out_ext),
            false,
        )
        .await?;
        return Ok(MediaMetadata {
            format: Some(saved.format),
            mime_type: Some(saved.mime_type),
            size_bytes: saved.size_bytes,
            width: saved.width,
            height: saved.height,
            sha256: Some(saved.sha256),
            ..Default::default()
        });
    }

    let ff = locate_ffmpeg(paths).ok_or("ffmpeg not found")?;
    if std::fs::canonicalize(output).ok().as_deref() == Some(input) {
        return Err("output must differ from input".into());
    }
    let mut cmd = ffmpeg_command(&ff);
    ffmpeg_input(&mut cmd, &input.to_string_lossy());

    let is_audio_only = matches!(out_ext.as_str(), "mp3" | "wav" | "flac" | "m4a" | "ogg" | "opus" | "aac");
    if is_audio_only {
        cmd.arg("-vn");
        if let Some(ac) = &opts.audio_codec {
            cmd.args(["-c:a", ac]);
        }
        if let Some(br) = &opts.audio_bitrate {
            cmd.args(["-b:a", br]);
        }
    } else {
        let mut filters = Vec::new();
        if let (Some(w), Some(h)) = (opts.width, opts.height) {
            filters.push(format!("scale={w}:{h}:force_original_aspect_ratio=decrease"));
        } else if let Some(w) = opts.width {
            filters.push(format!("scale={w}:-2"));
        } else if let Some(h) = opts.height {
            filters.push(format!("scale=-2:{h}"));
        }
        if let Some(fps) = opts.fps.filter(|&f| f > 0.0) {
            filters.push(format!("fps={fps}"));
            cmd.args(["-fps_mode", "cfr"]);
        }
        // H.264 with yuv420p needs even dimensions.
        if matches!(opts.preset.as_deref(), Some("edit_friendly" | "compact")) {
            filters.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".into());
        }
        if !filters.is_empty() {
            cmd.args(["-vf", &filters.join(",")]);
        }

        match opts.preset.as_deref() {
            Some("edit_friendly") => {
                cmd.args([
                    "-c:v", "libx264", "-crf", "18", "-preset", "veryfast",
                    "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart",
                ]);
            }
            Some("compact") => {
                cmd.args([
                    "-c:v", "libx264", "-crf", "26", "-preset", "medium",
                    "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart",
                ]);
            }
            Some("lossless") => {
                cmd.args(["-c:v", "libx264", "-crf", "0", "-preset", "veryfast", "-c:a", "flac"]);
            }
            _ => {
                if let Some(vc) = &opts.video_codec {
                    cmd.args(["-c:v", vc]);
                }
                if let Some(ac) = &opts.audio_codec {
                    cmd.args(["-c:a", ac]);
                }
                if let Some(br) = &opts.audio_bitrate {
                    cmd.args(["-b:a", br]);
                }
            }
        }
    }

    if is_image_out {
        cmd.args(["-frames:v", "1", "-update", "1"]);
    }
    ffmpeg_to_file(cmd, output, ENCODE_TIMEOUT, "convert").await?;
    probe_local_media(paths, output).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;

    #[test]
    fn parses_vtt_and_deduplicates_rolling_captions() {
        let vtt = r#"WEBVTT

00:00:01.000 --> 00:00:03.000
Hello world

00:00:02.000 --> 00:00:05.000
Hello world from Nehir

00:00:05.500 --> 00:00:08.000
<c>Second</c> line here
"#;
        let cues = parse_subtitles(vtt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "Hello world from Nehir");
        assert_eq!(cues[1].text, "Second line here");
        let srt = render_srt(&cues);
        assert!(srt.contains("00:00:01,000 --> 00:00:05,000"));
    }

    #[tokio::test]
    async fn ffmpeg_synthetic_pipeline_works() {
        let paths = Paths::default_dirs();
        if locate_ffmpeg(&paths).is_none() || locate_ffprobe(&paths).is_none() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src.mp4");
        // Create 6-second synthetic video with color change at 3s for scene detection
        let status = Command::new(locate_ffmpeg(&paths).unwrap())
            .args([
                "-y", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25:duration=3",
                "-f", "lavfi", "-i", "color=c=red:s=640x360:r=25:d=3",
                "-filter_complex", "[0:v][1:v]concat=n=2:v=1:a=0[v]",
                "-map", "[v]", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "ultrafast",
            ])
            .arg(&src)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .unwrap();
        assert!(status.success());

        let meta = probe_local_media(&paths, &src).await.unwrap();
        assert_eq!(meta.width, Some(640));
        assert_eq!(meta.height, Some(360));
        assert!(meta.duration_sec.unwrap_or(0.0) >= 5.5);

        let frames = extract_video_frames(&paths, &src.to_string_lossy(), tmp.path(), "frame", &[1.0, 4.0], "png", Some(320)).await.unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].2.width, Some(320));

        let scenes = detect_scenes(&paths, &src.to_string_lossy(), 0.25, 0.5, 10, None, None).await.unwrap();
        assert!(!scenes.is_empty());

        let sb_path = tmp.path().join("sb.jpg");
        let sb = extract_storyboard(
            &paths,
            &src.to_string_lossy(),
            &sb_path,
            StoryboardOpts { cols: 3, rows: 3, tile_width: 240, ..Default::default() },
        )
        .await
        .unwrap();
        assert!(sb_path.exists());
        assert_eq!(sb.frames.len(), 9);
        assert_eq!(sb.grid, "3x3");

        let trimmed = tmp.path().join("trim.mp4");
        let tmeta = trim_video(&paths, &src, &trimmed, 1.0, Some(3.0), None, true).await.unwrap();
        assert!((tmeta.duration_sec.unwrap_or(0.0) - 2.0).abs() < 0.35);

        let conv = tmp.path().join("conv.mp4");
        let cmeta = convert_media(
            &paths,
            &trimmed,
            &conv,
            ConvertOpts { preset: Some("edit_friendly".into()), width: Some(320), fps: Some(30.0), ..Default::default() },
        )
        .await
        .unwrap();
        assert_eq!(cmeta.width, Some(320));
    }
}

#[cfg(test)]
mod search_tests {
    #[test]
    fn search_output_is_compact_and_skips_unusable_entries() {
        let info = serde_json::json!({"entries": [
            {"url": "https://www.youtube.com/watch?v=a", "title": "Başlık", "channel": "K", "duration": 61.0, "view_count": 5},
            {"url": "file:///etc/passwd", "title": "x"},
            {"url": "https://www.youtube.com/watch?v=b"}
        ]});
        let found = super::parse_search(&info);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].title.as_str(), found[0].duration_sec), ("Başlık", Some(61.0)));
    }
}
