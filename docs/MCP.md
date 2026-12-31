# Nehir MCP Server Guide

Nehir includes a lightweight, GUI-free **Model Context Protocol (MCP)** server (`nehir-mcp`) built on the shared `nehir-core` download engine. AI agents such as **Claude Code**, **OpenAI Codex CLI**, **Google Antigravity CLI (`agy`)**, and **Gemini CLI** can discover webpage media, download high-resolution images, capture clean screenshots, inspect videos with timestamped storyboards and subtitles, cut accurate clips, and track attribution manifests without launching the desktop UI.

## Architecture & Security

- **Zero GUI overhead**: `nehir-mcp` is a standalone Rust binary (`nehir mcp ...` execs it directly without loading GTK/WebKit).
- **Shared engine, isolated state**: Uses `nehir-core` for parallel HTTP downloads, queues, retries, and `yt-dlp`. Agent history and cache live separately under `~/.local/share/nehir/mcp/` with cross-process OS file locks (`fs2`) and atomic writes (`0600`).
- **Strict directory sandbox**: Agents can only read/write inside `download_dir` plus folders explicitly approved by the user (`mcp_allowed_dirs` in Settings, `--allow-dir`, or `NEHIR_MCP_ALLOWED_DIRS`). MCP `roots/list` is **never** trusted automatically.
- **No cookie leakage**: Browser cookies and personal sessions (`~/.local/share/nehir/cookies/`) are completely inaccessible to MCP.
- **SSRF protection**: HTTP requests, redirects, and headless Chromium CDP requests block `file://`, loopback, RFC1918 private, link-local/metadata (`169.254.169.254`), and private IPv6 ranges unless `--allow-localhost` is explicitly passed.
- **Non-overwrite safety**: Existing files are never silently overwritten unless `overwrite: true` is passed.
- **Token-efficient responses**: Tools return compact JSON paths and metadata only (never large base64 blobs). List tools paginate (`limit`, `offset`). Storyboards default to compact JPEG previews.

## Quick Setup

```bash
nehir mcp install claude     # Claude Code (~/.claude.json)
nehir mcp install codex      # OpenAI Codex CLI (~/.codex/config.toml)
nehir mcp install agy        # Google Antigravity CLI (~/.gemini/config/mcp_config.json)
nehir mcp install gemini     # Gemini CLI (~/.gemini/settings.json)
nehir mcp install all        # Register with all detected agents

nehir mcp status             # Check connection status
nehir mcp doctor             # Check yt-dlp, ffmpeg, ffprobe, deno, chromium & allowed dirs
nehir mcp uninstall claude   # Remove cleanly without touching other servers
```

Add `--scope project` to write project-local configs (`.mcp.json`, `.codex/config.toml`, `.gemini/settings.json`) and `--allow-dir /path/to/project` to authorize a project directory.

You can also connect/disconnect agents with one click under **Nehir → Settings → AI / MCP** and inspect all agent downloads inside **Agent Downloads**.

## Example Configurations

### Claude Code (`~/.claude.json` or `.mcp.json`)
```json
{
  "mcpServers": {
    "nehir": {
      "command": "nehir-mcp",
      "args": ["--allow-dir", "/home/user/projects/video"]
    }
  }
}
```
CLI: `claude mcp add -s user nehir -- nehir-mcp`

### OpenAI Codex CLI (`~/.codex/config.toml`)
```toml
[mcp_servers.nehir]
command = "nehir-mcp"
args = ["--allow-dir", "/home/user/projects/video"]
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

### Optional Local Streamable HTTP Mode
Stdio is the default and recommended transport. For local HTTP clients:
```bash
nehir mcp serve --http 127.0.0.1:48214
```
The server binds strictly to loopback and prints a generated `Authorization: Bearer <token>` header to `stderr`.

## MCP Tools (20)

| Category | Tool | Purpose |
|---|---|---|
| Discovery | `collect_page_media` | Title, description, filtered images, videos, links, optional screenshot |
| Discovery | `list_page_images` | High-res upscaling, natural pixel verification, aspect/format filter, pagination |
| Discovery | `list_page_videos` | Embedded players, direct/HLS/DASH streams, `yt-dlp` metadata |
| Discovery | `search_videos` | Search YouTube by words (URL, title, channel, duration); downloads nothing |
| Discovery | `get_media_info` | Probe remote video/image URL or authorized local file |
| Download | `download_video` | Full video via Nehir + `yt-dlp` (`wait=true|false`, cache reuse) |
| Download | `download_audio` | Audio extraction (`mp3`, `wav`, `flac`, `m4a`) |
| Download | `download_video_segment` | Fast `[start_sec, end_sec]` clip download with trim fallback |
| Download | `download_image` | Single or batch download, upscaling, perceptual dHash dedupe, format conversion |
| Download | `download_file` | General files via Nehir's 32-connection parallel HTTP engine |
| Screenshot | `screenshot_webpage` | Lazy headless Chromium (`1080p`/`4k`/`mobile`/`social`, light/dark, `clean`) |
| Screenshot | `screenshot_element` | CSS selector or visible text-region capture with padding |
| Video Preview | `extract_storyboard` | `3x3`/`4x4`/`5x5` timestamped preview grid (`uniform`/`scenes`, range zoom) |
| Video Preview | `detect_scenes` | FFmpeg visual scene-cut timestamps |
| Video Preview | `get_subtitles` | Deduplicated `json`, `srt`, or `text` subtitles with context cap |
| Processing | `extract_video_frame` | Single or multiple still frames |
| Processing | `trim_video` | Accurate re-encode or fast stream-copy cut |
| Processing | `convert_media` | FFmpeg presets (`edit_friendly`, `compact`, `lossless`) & image conversion |
| Queue | `get_download_status` | Live state/progress/speed for async tasks |
| Queue | `list_downloads` | Concurrent MCP history store with filtering/pagination |
| Queue | `cancel_download` | Cancel active download and terminate its process group |

## Agent Skill

Copy or reference [`skills/nehir/SKILL.md`](../skills/nehir/SKILL.md) in your agent workspace to teach agents the discovery-first, low-token Nehir workflow.

## Attribution Manifest

Pass `write_manifest: true` on media-producing tools to append provenance entries (`source_url`, `path`, `format`, `width`, `height`, `duration_sec`, `size_bytes`, `sha256`, `captured_at`, `tool`, `agent_name`) to `<output_dir>/nehir-manifest.json`.
