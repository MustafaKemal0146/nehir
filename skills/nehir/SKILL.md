---
name: nehir
description: Token-efficient media collection, high-resolution image discovery, clean webpage screenshots, video storyboards, subtitle extraction, and FFmpeg clipping via the Nehir MCP server.
---

# Nehir Media Collection Skill

Use Nehir MCP whenever you need to gather, inspect, preview, screenshot, clip, or attribute media from the web. Nehir protects your context window by saving assets directly to disk and returning compact JSON metadata (never large base64 payloads).

## Core Principles

1. **Discover Before Downloading** — Always inspect a page with `collect_page_media` or `list_page_images` first, filter by natural resolution/aspect/format, and download only the assets you actually need.
2. **Never Download Full Videos Just to Find a Clip** — Use `get_media_info`, `get_subtitles`, and `extract_storyboard` (`3x3` / `4x4` / `5x5`) first. Inspect the timestamped storyboard image or subtitle cues to choose exact `[start_sec, end_sec]`, then call `download_video_segment`.
   No URL yet? Call `search_videos` and prefer the vendor's own channel over re-uploads.
   `search_videos` covers YouTube only; for X and other sites find the post URL first, then pass it to the download tools. X refuses headless page screenshots: capture `https://platform.twitter.com/embed/Tweet.html?id=<status id>` (width 600) instead. Always open a screenshot before using it: a robot check or a still-loading page also reports success.
3. **Always Verify Natural Resolution** — `list_page_images` probes headers to verify real pixel dimensions (`width × height`) and upgrades thumbnails (WordPress, Next.js `/_next/image`, Wikimedia, CDN resize params) when a strictly larger original exists.
4. **Stay Inside Authorized Directories** — Write outputs only inside user-configured allowed directories (`nehir mcp doctor` lists them). Existing files are never overwritten unless `overwrite: true` is explicitly passed.
5. **Preserve Attribution** — Pass `write_manifest: true` on media tools to append source URL, page title, dimensions, duration, SHA-256, timestamp, and agent name into `nehir-manifest.json` inside the output directory.

## Recommended Workflows

### 1. Research & Collect Page Media
```
collect_page_media(url, include_screenshot=false, min_width=800, limit=20)
```
Returns compact page title, description, filtered high-res images, detected videos/embeds, and downloadable links. Follow up with:
- `list_page_images(url, min_width=1200, aspect_preset="landscape", formats=["png","jpeg","webp"], limit=20, offset=0)`
- `download_image(urls=[...], output_dir=..., convert_to="png", write_manifest=true)` (use `convert_to="png"` when downstream editors dislike AVIF/WebP)

### 2. Clean Webpage & Region Screenshots
- Full announcement page (1080p or 4K, dark/light theme, cookie banners hidden):
  ```
  screenshot_webpage(url, preset="1080p", theme="dark", full_page=true, clean=true, output_dir=..., write_manifest=true)
  ```
- Specific section or text block (avoids manual cropping):
  ```
  screenshot_element(url, text="benchmark results", context="section", padding_px=20, theme="light", output_dir=...)
  ```
  Or use a CSS selector:
  ```
  screenshot_element(url, selector="article figure.hero", output_dir=...)
  ```

### 3. Find & Clip the Best Video Moment
1. Check metadata & subtitle availability:
   ```
   get_media_info(url)
   ```
2. Read speech/caption cues (keep `max_chars` modest; filter by range if long):
   ```
   get_subtitles(url, lang="en,tr", format="json", max_chars=8000)
   ```
3. Generate a lightweight timestamped preview grid:
   ```
   extract_storyboard(source=url, grid="4x4", mode="scenes", output_dir=...)
   ```
   Zoom into an interesting interval with `start_sec` / `end_sec`:
   ```
   extract_storyboard(source=url, grid="3x3", start_sec=40, end_sec=90, output_dir=...)
   ```
4. Download only the chosen clip (accurate frame cut):
   ```
   download_video_segment(url, start_sec=52, end_sec=57, quality="1080", accurate=true, output_dir=..., write_manifest=true)
   ```
   Or trim an already-downloaded local file:
   ```
   trim_video(input_path=..., start_sec=52, end_sec=57, accurate=true, output_dir=...)
   ```

### 4. Normalize Assets for Video Editors / Web Apps
- Convert VFR/AV1/VP9 videos to constant-FPS H.264/AAC MP4:
  ```
  convert_media(input_path=..., output_name="clip-ready.mp4", preset="edit_friendly", fps=30)
  ```
- Extract a still thumbnail/keyframe from a video:
  ```
  extract_video_frame(source=..., timestamps=[54.5], format="png")
  ```

### 5. Long Downloads (Async Mode)
Pass `wait: false` to `download_video`, `download_audio`, or `download_file` for very large files, then poll `get_download_status(task_id)` or cancel with `cancel_download(task_id)`.

## Troubleshooting
- Run `nehir mcp doctor` to verify `yt-dlp`, `ffmpeg`, `ffprobe`, `deno`, `chromium`, and allowed directories.
- Nehir MCP never reads browser cookies or private sessions; authentication-gated or DRM-protected URLs are intentionally unsupported.
- Private/loopback IPs are blocked by default for SSRF protection unless the user explicitly launches `nehir-mcp` with `--allow-localhost`.
