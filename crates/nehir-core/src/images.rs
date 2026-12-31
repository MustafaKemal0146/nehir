//! Image discovery, high-resolution URL upscaling, natural dimension verification,
//! aspect/resolution filtering, deduplication (URL + perceptual dHash), and conversion.

use crate::security::{validate_public_url, validate_url_syntax, SecurityError};
use crate::settings::Paths;
use crate::util;
use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use url::Url;

pub const SUPPORTED_FORMATS: &[&str] = &["png", "jpeg", "webp", "avif", "svg", "gif"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImageFilter {
    #[serde(default)]
    pub min_width: Option<u32>,
    #[serde(default)]
    pub min_height: Option<u32>,
    #[serde(default)]
    pub min_aspect: Option<f64>,
    #[serde(default)]
    pub max_aspect: Option<f64>,
    /// "landscape" | "portrait" | "square" | "widescreen"
    #[serde(default)]
    pub aspect_preset: Option<String>,
    #[serde(default)]
    pub formats: Vec<String>,
    #[serde(default = "default_true")]
    pub dedupe: bool,
}

fn default_true() -> bool {
    true
}

impl ImageFilter {
    pub fn effective_aspect_bounds(&self) -> (Option<f64>, Option<f64>) {
        let mut min_a = self.min_aspect;
        let mut max_a = self.max_aspect;
        if let Some(preset) = self.aspect_preset.as_deref() {
            match preset.to_ascii_lowercase().as_str() {
                "landscape" => {
                    min_a = Some(min_a.unwrap_or(1.15));
                }
                "widescreen" => {
                    min_a = Some(min_a.unwrap_or(1.55));
                }
                "portrait" => {
                    max_a = Some(max_a.unwrap_or(0.88));
                }
                "square" => {
                    min_a = Some(min_a.unwrap_or(0.85));
                    max_a = Some(max_a.unwrap_or(1.18));
                }
                _ => {}
            }
        }
        (min_a, max_a)
    }

    pub fn matches(&self, img: &DiscoveredImage) -> bool {
        if !self.formats.is_empty() {
            let fmt = normalize_format(img.format.as_deref().unwrap_or(""));
            let wanted: Vec<String> = self.formats.iter().map(|f| normalize_format(f)).collect();
            if fmt.is_empty() || !wanted.contains(&fmt) {
                return false;
            }
        }
        if let Some(min_w) = self.min_width {
            match img.width {
                Some(w) if w >= min_w => {}
                Some(_) => return false,
                None => return false,
            }
        }
        if let Some(min_h) = self.min_height {
            match img.height {
                Some(h) if h >= min_h => {}
                Some(_) => return false,
                None => return false,
            }
        }
        let (min_a, max_a) = self.effective_aspect_bounds();
        if min_a.is_some() || max_a.is_some() {
            let (Some(w), Some(h)) = (img.width, img.height) else { return false };
            if h == 0 {
                return false;
            }
            let ratio = w as f64 / h as f64;
            if let Some(lo) = min_a {
                if ratio < lo {
                    return false;
                }
            }
            if let Some(hi) = max_a {
                if ratio > hi {
                    return false;
                }
            }
        }
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredImage {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    pub source: String,
    pub verified: bool,
    pub upscaled: bool,
}

impl DiscoveredImage {
    pub fn pixel_area(&self) -> u64 {
        match (self.width, self.height) {
            (Some(w), Some(h)) => (w as u64).saturating_mul(h as u64),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredVideo {
    pub url: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredLink {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ext: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PageExtract {
    pub page_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site_name: Option<String>,
    pub images: Vec<DiscoveredImage>,
    pub videos: Vec<DiscoveredVideo>,
    pub links: Vec<DiscoveredLink>,
}

pub fn normalize_format(raw: &str) -> String {
    let low = raw.trim().trim_start_matches('.').to_ascii_lowercase();
    match low.as_str() {
        "jpg" | "jpeg" | "pjpeg" | "image/jpeg" => "jpeg".into(),
        "png" | "image/png" => "png".into(),
        "webp" | "image/webp" => "webp".into(),
        "avif" | "image/avif" => "avif".into(),
        "svg" | "svgz" | "image/svg+xml" => "svg".into(),
        "gif" | "image/gif" => "gif".into(),
        other => other.to_string(),
    }
}

pub fn format_from_url(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw).ok()?;
    let seg = parsed.path_segments()?.next_back()?;
    let ext = seg.rsplit_once('.')?.1.to_ascii_lowercase();
    let norm = normalize_format(&ext);
    SUPPORTED_FORMATS.contains(&norm.as_str()).then_some(norm)
}

pub fn mime_for_format(fmt: &str) -> &'static str {
    match normalize_format(fmt).as_str() {
        "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
}

fn is_downloadable_ext(ext: &str) -> bool {
    matches!(
        ext,
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "pdf" | "doc" | "docx"
            | "xls" | "xlsx" | "ppt" | "pptx" | "csv" | "json" | "mp4" | "webm" | "mkv"
            | "mov" | "mp3" | "wav" | "flac" | "m4a" | "deb" | "rpm" | "appimage" | "iso"
    )
}

fn resolve_http_url(base: &Url, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") || trimmed.starts_with("blob:") || trimmed.starts_with("javascript:") {
        return None;
    }
    let joined = base.join(trimmed).ok()?;
    matches!(joined.scheme(), "http" | "https").then(|| joined.to_string())
}

/// Parses an HTML `srcset` attribute and returns the URL with the largest width (`w`) or density (`x`).
pub fn pick_best_srcset(base: &Url, srcset: &str) -> Option<String> {
    let mut best: Option<(f64, String)> = None;
    for part in srcset.split(',') {
        let mut tokens = part.split_whitespace();
        let Some(raw_url) = tokens.next() else { continue };
        let Some(url) = resolve_http_url(base, raw_url) else { continue };
        let weight = match tokens.next() {
            Some(desc) if desc.ends_with('w') || desc.ends_with('W') => {
                desc[..desc.len() - 1].parse::<f64>().unwrap_or(0.0)
            }
            Some(desc) if desc.ends_with('x') || desc.ends_with('X') => {
                desc[..desc.len() - 1].parse::<f64>().unwrap_or(1.0) * 1000.0
            }
            _ => 1.0,
        };
        if best.as_ref().map(|(w, _)| weight > *w).unwrap_or(true) {
            best = Some((weight, url));
        }
    }
    best.map(|(_, u)| u)
}

fn css_url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)url\(\s*['"]?([^'")\s]+)['"]?\s*\)"#).unwrap())
}

fn wp_thumb_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"-(\d{2,5})x(\d{2,5})(\.[a-zA-Z0-9]{3,5})$").unwrap())
}

fn wiki_thumb_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(/.*?)/thumb/(.+)/\d+px-[^/]+$").unwrap())
}

fn collect_jsonld_images(val: &serde_json::Value, base: &Url, out: &mut Vec<String>) {
    match val {
        serde_json::Value::String(s) => {
            if let Some(u) = resolve_http_url(base, s) {
                out.push(u);
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_jsonld_images(item, base, out);
            }
        }
        serde_json::Value::Object(map) => {
            if let Some(img) = map.get("image") {
                collect_jsonld_images(img, base, out);
            }
            if let Some(u) = map.get("contentUrl").and_then(|v| v.as_str()) {
                if let Some(r) = resolve_http_url(base, u) {
                    out.push(r);
                }
            }
            if let Some(url_val) = map.get("url").and_then(|v| v.as_str()) {
                let is_image_type = map
                    .get("@type")
                    .and_then(|v| v.as_str())
                    .map(|t| t.eq_ignore_ascii_case("ImageObject"))
                    .unwrap_or(false);
                if is_image_type || format_from_url(url_val).is_some() {
                    if let Some(r) = resolve_http_url(base, url_val) {
                        out.push(r);
                    }
                }
            }
            if let Some(graph) = map.get("@graph") {
                collect_jsonld_images(graph, base, out);
            }
        }
        _ => {}
    }
}

/// Extracts metadata, images, videos, and downloadable links from static HTML.
pub fn extract_images_from_html(page_url: &str, html: &str) -> PageExtract {
    let Ok(base) = Url::parse(page_url) else {
        return PageExtract {
            page_url: page_url.to_string(),
            ..Default::default()
        };
    };
    let doc = Html::parse_document(html);
    let sel = |q: &str| Selector::parse(q).unwrap();

    let title = doc
        .select(&sel(r#"meta[property="og:title"]"#))
        .next()
        .and_then(|e| e.value().attr("content"))
        .or_else(|| doc.select(&sel("title")).next().map(|_| ""))
        .map(|s| {
            if s.is_empty() {
                doc.select(&sel("title")).next().map(|e| e.text().collect::<String>()).unwrap_or_default()
            } else {
                s.to_string()
            }
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let description = doc
        .select(&sel(r#"meta[property="og:description"], meta[name="description"]"#))
        .next()
        .and_then(|e| e.value().attr("content"))
        .map(|s| s.trim().chars().take(400).collect::<String>())
        .filter(|s| !s.is_empty());

    let site_name = doc
        .select(&sel(r#"meta[property="og:site_name"]"#))
        .next()
        .and_then(|e| e.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut images: Vec<DiscoveredImage> = Vec::new();
    let mut push_img = |url: String, alt: Option<String>, source: &str, width: Option<u32>, height: Option<u32>, fmt_hint: Option<String>| {
        let fmt = fmt_hint
            .filter(|f| SUPPORTED_FORMATS.contains(&f.as_str()))
            .or_else(|| format_from_url(&url));
        images.push(DiscoveredImage {
            url,
            original_url: None,
            alt: alt.map(|a| a.trim().chars().take(120).collect::<String>()).filter(|a| !a.is_empty()),
            format: fmt,
            width,
            height,
            size_bytes: None,
            source: source.to_string(),
            verified: false,
            upscaled: false,
        });
    };

    // Meta OG / Twitter images
    for q in [
        r#"meta[property="og:image"]"#,
        r#"meta[property="og:image:secure_url"]"#,
        r#"meta[name="twitter:image"]"#,
        r#"meta[name="twitter:image:src"]"#,
    ] {
        for el in doc.select(&sel(q)) {
            if let Some(c) = el.value().attr("content").and_then(|s| resolve_http_url(&base, s)) {
                push_img(c, None, "meta", None, None, None);
            }
        }
    }

    // <picture><source srcset>
    for el in doc.select(&sel("picture source[srcset]")) {
        if let Some(ss) = el.value().attr("srcset").and_then(|s| pick_best_srcset(&base, s)) {
            let fmt = el.value().attr("type").map(normalize_format);
            push_img(ss, None, "picture", None, None, fmt);
        }
    }

    // <img> tags
    for el in doc.select(&sel("img")) {
        let v = el.value();
        let alt = v.attr("alt").map(String::from);
        let w = v.attr("width").and_then(|s| s.parse::<u32>().ok()).filter(|&n| n > 0);
        let h = v.attr("height").and_then(|s| s.parse::<u32>().ok()).filter(|&n| n > 0);
        if let Some(ss) = v.attr("srcset").or_else(|| v.attr("data-srcset")).and_then(|s| pick_best_srcset(&base, s)) {
            push_img(ss, alt.clone(), "srcset", w, h, None);
        }
        for attr in ["data-original", "data-lazy-src", "data-src", "data-hi-res-src", "src"] {
            if let Some(u) = v.attr(attr).and_then(|s| resolve_http_url(&base, s)) {
                push_img(u, alt.clone(), attr, w, h, None);
            }
        }
    }

    // JSON-LD structured data
    for el in doc.select(&sel(r#"script[type="application/ld+json"]"#)) {
        let text: String = el.text().collect();
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(text.trim()) {
            let mut found = Vec::new();
            collect_jsonld_images(&val, &base, &mut found);
            for u in found {
                push_img(u, None, "jsonld", None, None, None);
            }
        }
    }

    // Inline CSS background-image
    for el in doc.select(&sel("[style]")) {
        if let Some(style) = el.value().attr("style") {
            if style.to_ascii_lowercase().contains("background") {
                for cap in css_url_re().captures_iter(style) {
                    if let Some(u) = resolve_http_url(&base, &cap[1]) {
                        push_img(u, None, "css_bg", None, None, None);
                    }
                }
            }
        }
    }

    // Videos & iframes
    let mut videos: Vec<DiscoveredVideo> = Vec::new();
    let mut seen_videos = HashSet::new();
    for el in doc.select(&sel("video, video source")) {
        let v = el.value();
        let src = v.attr("src").and_then(|s| resolve_http_url(&base, s));
        if let Some(u) = src {
            if seen_videos.insert(u.clone()) {
                let kind = if u.contains(".m3u8") {
                    "hls"
                } else if u.contains(".mpd") {
                    "dash"
                } else {
                    "video"
                };
                videos.push(DiscoveredVideo {
                    url: u,
                    kind: kind.into(),
                    title: v.attr("title").map(String::from),
                    mime_type: v.attr("type").map(String::from),
                });
            }
        }
    }
    for el in doc.select(&sel("iframe[src]")) {
        if let Some(u) = el.value().attr("src").and_then(|s| resolve_http_url(&base, s)) {
            let low = u.to_ascii_lowercase();
            let is_video_embed = low.contains("youtube.com/embed/")
                || low.contains("youtube-nocookie.com/embed/")
                || low.contains("player.vimeo.com/")
                || low.contains("dailymotion.com/embed/")
                || low.contains("bilibili.com/blackboard")
                || low.contains("wistia.net/");
            if is_video_embed && seen_videos.insert(u.clone()) {
                videos.push(DiscoveredVideo {
                    url: u,
                    kind: "embed".into(),
                    title: el.value().attr("title").map(String::from),
                    mime_type: None,
                });
            }
        }
    }
    for el in doc.select(&sel(r#"meta[property="og:video"], meta[property="og:video:url"], meta[property="og:video:secure_url"]"#)) {
        if let Some(u) = el.value().attr("content").and_then(|s| resolve_http_url(&base, s)) {
            if seen_videos.insert(u.clone()) {
                videos.push(DiscoveredVideo {
                    url: u,
                    kind: "meta_video".into(),
                    title: title.clone(),
                    mime_type: None,
                });
            }
        }
    }

    // Links (direct images + downloadable files)
    let mut links: Vec<DiscoveredLink> = Vec::new();
    let mut seen_links = HashSet::new();
    for el in doc.select(&sel("a[href]")) {
        let Some(u) = el.value().attr("href").and_then(|s| resolve_http_url(&base, s)) else { continue };
        let text: String = el.text().collect();
        let text = text.trim().to_string();
        if let Some(fmt) = format_from_url(&u) {
            push_img(u.clone(), (!text.is_empty()).then_some(text.clone()), "anchor", None, None, Some(fmt));
        }
        let ext = Url::parse(&u)
            .ok()
            .and_then(|p| p.path().rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()));
        if let Some(ref e) = ext {
            if is_downloadable_ext(e) && seen_links.insert(u.clone()) {
                links.push(DiscoveredLink {
                    url: u,
                    text: (!text.is_empty()).then_some(text.chars().take(120).collect()),
                    ext: Some(e.clone()),
                });
            }
        }
    }

    PageExtract {
        page_url: page_url.to_string(),
        title,
        description,
        site_name,
        images,
        videos,
        links,
    }
}

/// Generates likely higher-resolution / original URL candidates for common CMS & CDN resize patterns.
pub fn candidate_high_res_urls(raw: &str) -> Vec<String> {
    let Ok(url) = Url::parse(raw) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    let mut add = |u: String| {
        if u != raw && !out.contains(&u) {
            out.push(u);
        }
    };

    let path = url.path().to_string();
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();

    // 1. Next.js image optimizer: /_next/image?url=<encoded>&w=640&q=75
    if path == "/_next/image" {
        for (k, v) in url.query_pairs() {
            if k == "url" {
                let decoded = v.into_owned();
                if decoded.starts_with("http://") || decoded.starts_with("https://") {
                    add(decoded);
                } else if decoded.starts_with('/') {
                    if let Ok(joined) = url.join(&decoded) {
                        add(joined.to_string());
                    }
                }
            }
        }
    }

    // 2. Twitter/X CDN: pbs.twimg.com/...?...name=small → name=orig
    if host == "pbs.twimg.com" {
        let mut u = url.clone();
        let pairs: Vec<(String, String)> = u
            .query_pairs()
            .filter(|(k, _)| k != "name")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        u.query_pairs_mut().clear().extend_pairs(pairs).append_pair("name", "orig");
        add(u.to_string());
    }

    // 3. Wikimedia thumbnail: /wikipedia/commons/thumb/a/ab/Foo.png/800px-Foo.png
    if let Some(cap) = wiki_thumb_re().captures(&path) {
        let mut u = url.clone();
        u.set_path(&format!("{}/{}", &cap[1], &cap[2]));
        u.set_query(None);
        add(u.to_string());
    }

    // 4. WordPress thumbnail suffix: image-300x200.jpg → image.jpg
    if wp_thumb_re().is_match(&path) {
        let orig_path = wp_thumb_re().replace(&path, "$3").into_owned();
        let mut u = url.clone();
        u.set_path(&orig_path);
        add(u.to_string());
    }

    // 5. Generic CDN resize query params (w, width, h, height, resize, fit, q, quality, dpr, auto)
    if url.query().is_some() {
        const RESIZE_KEYS: &[&str] = &["w", "width", "h", "height", "resize", "fit", "size", "s", "dpr"];
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(k, _)| !RESIZE_KEYS.contains(&k.to_ascii_lowercase().as_str()))
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        if kept.len() < url.query_pairs().count() {
            let mut u = url.clone();
            if kept.is_empty() {
                u.set_query(None);
            } else {
                u.query_pairs_mut().clear().extend_pairs(kept);
            }
            add(u.to_string());
        }
    }

    out
}

/// Canonical URL key for collapsing duplicate image references.
pub fn canonical_image_key(raw: &str) -> String {
    let Ok(mut u) = Url::parse(raw) else { return raw.to_string() };
    u.set_fragment(None);
    // Strip tracking params while preserving meaningful image identity
    const DROP: &[&str] = &["utm_source", "utm_medium", "utm_campaign", "utm_term", "utm_content", "ref"];
    let pairs: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| !DROP.contains(&k.to_ascii_lowercase().as_str()))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if pairs.is_empty() {
        u.set_query(None);
    } else {
        u.query_pairs_mut().clear().extend_pairs(pairs);
    }
    u.to_string()
}

/// Parses SVG dimensions from `viewBox` or explicit `width`/`height` attributes.
pub fn parse_svg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let text = std::str::from_utf8(&bytes[..bytes.len().min(4096)]).ok()?;
    if !text.contains("<svg") {
        return None;
    }
    static VB: OnceLock<Regex> = OnceLock::new();
    let vb = VB.get_or_init(|| Regex::new(r#"(?i)viewBox\s*=\s*["']\s*[-\d.]+\s+[-\d.]+\s+([\d.]+)\s+([\d.]+)"#).unwrap());
    if let Some(c) = vb.captures(text) {
        let w = c[1].parse::<f64>().ok()?.round() as u32;
        let h = c[2].parse::<f64>().ok()?.round() as u32;
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    static W: OnceLock<Regex> = OnceLock::new();
    static H: OnceLock<Regex> = OnceLock::new();
    let wr = W.get_or_init(|| Regex::new(r#"(?i)<svg[^>]*\bwidth\s*=\s*["']([\d.]+)"#).unwrap());
    let hr = H.get_or_init(|| Regex::new(r#"(?i)<svg[^>]*\bheight\s*=\s*["']([\d.]+)"#).unwrap());
    let w = wr.captures(text)?.get(1)?.as_str().parse::<f64>().ok()?.round() as u32;
    let h = hr.captures(text)?.get(1)?.as_str().parse::<f64>().ok()?.round() as u32;
    (w > 0 && h > 0).then_some((w, h))
}

/// Detects natural image dimensions and format from raw bytes without decoding the entire bitmap.
pub fn inspect_image_bytes(bytes: &[u8], content_type: Option<&str>, url: &str) -> (Option<u32>, Option<u32>, Option<String>) {
    if let Ok(size) = imagesize::blob_size(bytes) {
        let fmt = imagesize::image_type(bytes)
            .ok()
            .map(|t| format!("{t:?}").to_ascii_lowercase())
            .map(|s| normalize_format(&s))
            .or_else(|| content_type.map(normalize_format))
            .or_else(|| format_from_url(url));
        return (Some(size.width as u32), Some(size.height as u32), fmt);
    }
    let ct_norm = content_type.map(|c| normalize_format(c.split(';').next().unwrap_or(c)));
    if ct_norm.as_deref() == Some("svg") || format_from_url(url).as_deref() == Some("svg") || bytes.starts_with(b"<svg") {
        let dims = parse_svg_dimensions(bytes);
        return (dims.map(|d| d.0), dims.map(|d| d.1), Some("svg".into()));
    }
    (None, None, ct_norm.filter(|f| SUPPORTED_FORMATS.contains(&f.as_str())).or_else(|| format_from_url(url)))
}

#[derive(Debug, Clone)]
pub struct ImageProbe {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub format: Option<String>,
    pub size_bytes: Option<u64>,
}

/// Fetches up to the first 64 KiB of an image URL (SSRF-safe, cookie-less) to verify natural dimensions.
pub async fn probe_image_remote(
    client: &reqwest::Client,
    raw_url: &str,
    allow_localhost: bool,
) -> Result<ImageProbe, SecurityError> {
    let mut current = raw_url.to_string();
    let mut hops = 0;
    let resp = loop {
        let url = validate_public_url(&current, allow_localhost).await?;
        let r = client
            .get(url.clone())
            .header(reqwest::header::RANGE, "bytes=0-65535")
            .timeout(std::time::Duration::from_secs(12))
            .send()
            .await
            .map_err(|e| SecurityError::InvalidUrl(e.to_string()))?;
        if r.status().is_redirection() && hops < 5 {
            if let Some(loc) = r.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
                let next = url.join(loc).map_err(|e| SecurityError::InvalidUrl(e.to_string()))?;
                validate_url_syntax(next.as_str(), allow_localhost)?;
                current = next.to_string();
                hops += 1;
                continue;
            }
        }
        break r;
    };

    if !resp.status().is_success() {
        return Err(SecurityError::Http(resp.status().as_u16()));
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_ascii_lowercase());
    let total_size = resp
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|cr| cr.rsplit_once('/').and_then(|(_, tot)| tot.parse::<u64>().ok()))
        .or_else(|| resp.content_length());

    // Read at most 64 KiB for header inspection
    let mut buf = Vec::with_capacity(16 * 1024);
    let mut r = resp;
    while buf.len() < 65_536 {
        match r.chunk().await {
            Ok(Some(chunk)) => {
                let take = (65_536 - buf.len()).min(chunk.len());
                buf.extend_from_slice(&chunk[..take]);
                if take < chunk.len() {
                    break;
                }
            }
            _ => break,
        }
    }

    let (w, h, fmt) = inspect_image_bytes(&buf, ct.as_deref(), raw_url);
    if fmt.is_none() && w.is_none() {
        return Err(SecurityError::InvalidUrl("not a recognized image".into()));
    }
    Ok(ImageProbe {
        width: w,
        height: h,
        format: fmt,
        size_bytes: total_size,
    })
}

/// Resolves the best verified natural-resolution URL for an image candidate.
/// Only accepts an upscaled URL if its verified natural pixel area is strictly larger.
pub async fn resolve_best_image(
    client: &reqwest::Client,
    mut img: DiscoveredImage,
    allow_localhost: bool,
    try_upscale: bool,
) -> DiscoveredImage {
    let base_probe = probe_image_remote(client, &img.url, allow_localhost).await.ok();
    if let Some(p) = base_probe {
        img.width = p.width.or(img.width);
        img.height = p.height.or(img.height);
        img.format = p.format.or(img.format);
        img.size_bytes = p.size_bytes;
        img.verified = p.width.is_some() && p.height.is_some();
    }
    if !try_upscale {
        return img;
    }
    let current_area = img.pixel_area();
    for cand in candidate_high_res_urls(&img.url) {
        if let Ok(p) = probe_image_remote(client, &cand, allow_localhost).await {
            let cand_area = match (p.width, p.height) {
                (Some(w), Some(h)) => (w as u64).saturating_mul(h as u64),
                _ => 0,
            };
            // Strictly verify natural pixel area — never trust Content-Length alone.
            if cand_area > current_area && cand_area > 0 {
                img.original_url = Some(img.url.clone());
                img.url = cand;
                img.width = p.width;
                img.height = p.height;
                img.format = p.format.or(img.format);
                img.size_bytes = p.size_bytes;
                img.verified = true;
                img.upscaled = true;
                break;
            }
        }
    }
    img
}

/// Fetches a page HTML safely (SSRF-checked, no cookies, max 4 MiB).
pub async fn fetch_page_html(
    client: &reqwest::Client,
    raw_url: &str,
    allow_localhost: bool,
) -> Result<(String, String), SecurityError> {
    let mut current = raw_url.to_string();
    let mut hops = 0;
    let (resp, final_url) = loop {
        let url = validate_public_url(&current, allow_localhost).await?;
        let r = client
            .get(url.clone())
            .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8")
            .timeout(std::time::Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| SecurityError::InvalidUrl(e.to_string()))?;
        if r.status().is_redirection() && hops < 8 {
            if let Some(loc) = r.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
                let next = url.join(loc).map_err(|e| SecurityError::InvalidUrl(e.to_string()))?;
                validate_url_syntax(next.as_str(), allow_localhost)?;
                current = next.to_string();
                hops += 1;
                continue;
            }
        }
        break (r, url);
    };
    if !resp.status().is_success() {
        return Err(SecurityError::Http(resp.status().as_u16()));
    }
    let mut buf = Vec::new();
    let mut r = resp;
    const MAX_HTML: usize = 4 * 1024 * 1024;
    while buf.len() < MAX_HTML {
        match r.chunk().await {
            Ok(Some(chunk)) => {
                let take = (MAX_HTML - buf.len()).min(chunk.len());
                buf.extend_from_slice(&chunk[..take]);
                if take < chunk.len() {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => return Err(SecurityError::InvalidUrl(e.to_string())),
        }
    }
    Ok((final_url.to_string(), String::from_utf8_lossy(&buf).into_owned()))
}

/// Deduplicates images by canonical URL (keeping highest verified natural pixel area)
/// and applies `ImageFilter`.
pub fn filter_and_dedupe(images: Vec<DiscoveredImage>, filter: &ImageFilter) -> Vec<DiscoveredImage> {
    let mut list = if filter.dedupe {
        let mut by_key: HashMap<String, DiscoveredImage> = HashMap::new();
        for img in images {
            let key = canonical_image_key(&img.url);
            match by_key.get(&key) {
                Some(existing) if existing.pixel_area() >= img.pixel_area() && existing.verified >= img.verified => {
                    if existing.alt.is_none() && img.alt.is_some() {
                        let mut merged = existing.clone();
                        merged.alt = img.alt;
                        by_key.insert(key, merged);
                    }
                }
                _ => {
                    by_key.insert(key, img);
                }
            }
        }
        by_key.into_values().collect()
    } else {
        images
    };
    list.retain(|img| filter.matches(img));
    list.sort_by(|a, b| b.pixel_area().cmp(&a.pixel_area()).then_with(|| a.url.cmp(&b.url)));
    list
}

/// Computes an 8×8 perceptual difference hash (dHash) for near-duplicate detection.
pub fn is_near_duplicate(a: (u64, f64), b: (u64, f64)) -> bool {
    // A flat image hashes to 0 and says nothing about its content.
    a.0 != 0 && hamming_distance(a.0, b.0) <= 2 && (a.1 - b.1).abs() < 0.02
}

pub fn perceptual_dhash(bytes: &[u8]) -> Option<u64> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.grayscale().resize_exact(9, 8, image::imageops::FilterType::Triangle).to_luma8();
    let mut hash = 0u64;
    let mut bit = 0u32;
    for y in 0..8 {
        for x in 0..8 {
            let left = small.get_pixel(x, y)[0];
            let right = small.get_pixel(x + 1, y)[0];
            if left > right {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    Some(hash)
}

pub fn hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadedImage {
    pub path: PathBuf,
    pub source_url: String,
    pub format: String,
    pub mime_type: String,
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    pub sha256: String,
    pub upscaled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dhash: Option<u64>,
}

/// Probes up to `max_probe` distinct images, eight at a time, keeping page order.
pub async fn resolve_best_images(
    client: &reqwest::Client,
    images: Vec<DiscoveredImage>,
    allow_localhost: bool,
    upscale: bool,
    max_probe: usize,
) -> Vec<DiscoveredImage> {
    use futures_util::StreamExt;
    let mut seen = std::collections::HashSet::new();
    let mut unique: Vec<DiscoveredImage> =
        images.into_iter().filter(|img| seen.insert(canonical_image_key(&img.url))).collect();
    let rest = unique.split_off(max_probe.min(unique.len()));
    let mut out: Vec<DiscoveredImage> = futures_util::stream::iter(unique)
        .map(|img| resolve_best_image(client, img, allow_localhost, upscale))
        .buffered(8)
        .collect()
        .await;
    out.extend(rest);
    out
}

/// Downloads a single image (with SSRF check, optional high-res upgrade, and optional format conversion).
pub async fn download_image_bytes(
    client: &reqwest::Client,
    raw_url: &str,
    allow_localhost: bool,
    max_bytes: usize,
) -> Result<(Vec<u8>, Option<String>, String), String> {
    let mut current = raw_url.to_string();
    let mut hops = 0;
    let (resp, final_url) = loop {
        let url = validate_public_url(&current, allow_localhost).await.map_err(|e| e.to_string())?;
        let r = client
            .get(url.clone())
            .timeout(std::time::Duration::from_secs(45))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if r.status().is_redirection() && hops < 8 {
            if let Some(loc) = r.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
                let next = url.join(loc).map_err(|e| e.to_string())?;
                validate_url_syntax(next.as_str(), allow_localhost).map_err(|e| e.to_string())?;
                current = next.to_string();
                hops += 1;
                continue;
            }
        }
        break (r, url);
    };
    if !resp.status().is_success() {
        return Err(format!("http {}", resp.status().as_u16()));
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_ascii_lowercase());
    let mut data = Vec::new();
    let mut r = resp;
    while let Some(chunk) = r.chunk().await.map_err(|e| e.to_string())? {
        if data.len() + chunk.len() > max_bytes {
            return Err("image exceeds max allowed size".into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok((data, ct, final_url.to_string()))
}

/// Saves downloaded image bytes to `target_path`, optionally converting to `png`/`jpeg`/`webp`.
pub async fn save_image_file(
    paths: &Paths,
    bytes: &[u8],
    content_type: Option<&str>,
    source_url: &str,
    target_path: &Path,
    convert_to: Option<&str>,
    upscaled: bool,
) -> Result<DownloadedImage, String> {
    let (w, h, detected_fmt) = inspect_image_bytes(bytes, content_type, source_url);
    // A 200 HTML error page must not be saved under an image name.
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).trim_start().to_ascii_lowercase();
    if head.starts_with("<!doctype html") || head.starts_with("<html") {
        return Err("not an image: server returned an HTML page".into());
    }
    let src_fmt = detected_fmt
        .filter(|f| SUPPORTED_FORMATS.contains(&f.as_str()) || matches!(f.as_str(), "bmp" | "ico" | "tiff"))
        .ok_or("not a recognized image")?;
    let target_fmt = convert_to
        .map(normalize_format)
        .filter(|f| !f.is_empty() && *f != src_fmt);

    if let Some(parent) = target_path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
    }

    let (final_bytes, final_fmt, final_w, final_h) = if let Some(dest_fmt) = target_fmt {
        if matches!(dest_fmt.as_str(), "png" | "jpeg" | "webp" | "gif") {
            let decoded = image::load_from_memory(bytes);
            match decoded {
                Ok(img) => {
                    let iw = img.width();
                    let ih = img.height();
                    let mut out = std::io::Cursor::new(Vec::new());
                    let fmt_enum = match dest_fmt.as_str() {
                        "jpeg" => image::ImageFormat::Jpeg,
                        "webp" => image::ImageFormat::WebP,
                        "gif" => image::ImageFormat::Gif,
                        _ => image::ImageFormat::Png,
                    };
                    img.write_to(&mut out, fmt_enum).map_err(|e| format!("image encode failed: {e}"))?;
                    (out.into_inner(), dest_fmt, Some(iw), Some(ih))
                }
                Err(_) if src_fmt == "avif" || src_fmt == "svg" => {
                    // Fallback via ffmpeg for formats like AVIF when not compiled into `image`
                    let ff = crate::video::locate_ffmpeg(paths)
                        .ok_or_else(|| format!("cannot decode {src_fmt} without ffmpeg"))?;
                    let tmp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
                    let in_file = tmp_dir.path().join(format!("in.{src_fmt}"));
                    let out_file = tmp_dir.path().join(format!("out.{dest_fmt}"));
                    tokio::fs::write(&in_file, bytes).await.map_err(|e| e.to_string())?;
                    let status = tokio::process::Command::new(ff)
                        .args(["-y", "-i"])
                        .arg(&in_file)
                        .arg(&out_file)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::piped())
                        .status()
                        .await
                        .map_err(|e| e.to_string())?;
                    if !status.success() {
                        return Err(format!("ffmpeg conversion from {src_fmt} to {dest_fmt} failed"));
                    }
                    let converted = tokio::fs::read(&out_file).await.map_err(|e| e.to_string())?;
                    let (cw, ch, _) = inspect_image_bytes(&converted, None, &format!("x.{dest_fmt}"));
                    (converted, dest_fmt, cw, ch)
                }
                Err(e) => return Err(format!("image decode failed: {e}")),
            }
        } else {
            return Err(format!("unsupported convert_to format: {dest_fmt}"));
        }
    } else {
        (bytes.to_vec(), src_fmt, w, h)
    };

    let sha256 = format!("{:x}", Sha256::digest(&final_bytes));
    let dhash = perceptual_dhash(&final_bytes);
    let size_bytes = final_bytes.len() as u64;
    crate::settings::write_atomic(target_path, &final_bytes, 0o644).map_err(|e| e.to_string())?;
    let mime = mime_for_format(&final_fmt).to_string();

    Ok(DownloadedImage {
        path: target_path.to_path_buf(),
        source_url: source_url.to_string(),
        format: final_fmt,
        mime_type: mime,
        size_bytes,
        width: final_w,
        height: final_h,
        sha256,
        upscaled,
        dhash,
    })
}

/// Suggests a clean sanitized filename for an image URL and target format.
pub fn suggested_image_filename(url: &str, format: Option<&str>) -> String {
    let raw = util::file_name_from_url(url).unwrap_or_else(|| format!("image-{}", uuid::Uuid::new_v4().simple()));
    let cleaned = util::sanitize_file_name(&raw);
    let ext = format.map(normalize_format).filter(|f| SUPPORTED_FORMATS.contains(&f.as_str()));
    match (cleaned.rsplit_once('.'), ext) {
        (Some((stem, cur)), Some(want)) if normalize_format(cur) != want => format!("{stem}.{want}"),
        (Some(_), _) => cleaned,
        (None, Some(want)) => format!("{cleaned}.{want}"),
        (None, None) => format!("{cleaned}.png"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_html_images_srcset_meta_jsonld_and_videos() {
        let html = r#"
        <html>
          <head>
            <title>Alibaba Model Launch</title>
            <meta name="description" content="Next-gen vision model.">
            <meta property="og:site_name" content="Alibaba Cloud">
            <meta property="og:image" content="/assets/og-hero.png">
            <script type="application/ld+json">
              {"@context":"https://schema.org","@type":"Article","image":"https://cdn.example.com/ld-shot.webp"}
            </script>
          </head>
          <body>
            <picture>
              <source srcset="/small.avif 400w, /large.avif 1600w" type="image/avif">
              <img src="/fallback.jpg" srcset="/m.jpg 600w, /xl.jpg 2400w" alt="Hero demo" width="2400" height="1350">
            </picture>
            <div style="background-image: url('/bg-banner.png')"></div>
            <video src="https://cdn.example.com/demo.mp4" title="Promo"></video>
            <iframe src="https://www.youtube.com/embed/abc123" title="Launch Video"></iframe>
            <a href="/files/paper.pdf">Download Paper</a>
          </body>
        </html>"#;

        let ext = extract_images_from_html("https://example.com/blog/launch", html);
        assert_eq!(ext.title.as_deref(), Some("Alibaba Model Launch"));
        assert_eq!(ext.description.as_deref(), Some("Next-gen vision model."));
        assert_eq!(ext.site_name.as_deref(), Some("Alibaba Cloud"));

        let urls: Vec<&str> = ext.images.iter().map(|i| i.url.as_str()).collect();
        assert!(urls.contains(&"https://example.com/assets/og-hero.png"));
        assert!(urls.contains(&"https://cdn.example.com/ld-shot.webp"));
        assert!(urls.contains(&"https://example.com/large.avif"));
        assert!(urls.contains(&"https://example.com/xl.jpg"));
        assert!(urls.contains(&"https://example.com/bg-banner.png"));

        assert_eq!(ext.videos.len(), 2);
        assert_eq!(ext.links.len(), 1);
        assert_eq!(ext.links[0].ext.as_deref(), Some("pdf"));
    }

    #[test]
    fn high_res_upscaler_patterns() {
        let wp = candidate_high_res_urls("https://site.com/wp-content/uploads/hero-300x200.jpg");
        assert!(wp.contains(&"https://site.com/wp-content/uploads/hero.jpg".to_string()));

        let next = candidate_high_res_urls("https://site.com/_next/image?url=%2Fmedia%2Fpic.png&w=640&q=75");
        assert!(next.contains(&"https://site.com/media/pic.png".to_string()));

        let tw = candidate_high_res_urls("https://pbs.twimg.com/media/ABC.jpg?format=jpg&name=small");
        assert!(tw.iter().any(|u| u.contains("name=orig")));

        let wiki = candidate_high_res_urls("https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Test.png/800px-Test.png");
        assert!(wiki.contains(&"https://upload.wikimedia.org/wikipedia/commons/a/ab/Test.png".to_string()));
    }

    #[test]
    fn filter_and_dedupe_checks_natural_resolution_and_aspect() {
        let imgs = vec![
            DiscoveredImage {
                url: "https://example.com/hero.png".into(),
                original_url: None,
                alt: None,
                format: Some("png".into()),
                width: Some(1920),
                height: Some(1080),
                size_bytes: Some(100),
                source: "img".into(),
                verified: true,
                upscaled: false,
            },
            DiscoveredImage {
                url: "https://example.com/hero.png?utm_source=x".into(),
                original_url: None,
                alt: None,
                format: Some("png".into()),
                width: Some(640),
                height: Some(360),
                size_bytes: Some(999_999), // larger file size MUST NOT beat higher natural res
                source: "img".into(),
                verified: true,
                upscaled: false,
            },
            DiscoveredImage {
                url: "https://example.com/portrait.png".into(),
                original_url: None,
                alt: None,
                format: Some("png".into()),
                width: Some(800),
                height: Some(1600),
                size_bytes: Some(500),
                source: "img".into(),
                verified: true,
                upscaled: false,
            },
        ];
        let filter = ImageFilter {
            min_width: Some(1000),
            aspect_preset: Some("landscape".into()),
            dedupe: true,
            ..Default::default()
        };
        let out = filter_and_dedupe(imgs, &filter);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].width, Some(1920));
    }

    #[test]
    fn inspects_png_and_svg_dimensions() {
        let mut buf = std::io::Cursor::new(Vec::new());
        let img = image::RgbaImage::new(64, 32);
        image::DynamicImage::ImageRgba8(img).write_to(&mut buf, image::ImageFormat::Png).unwrap();
        let bytes = buf.into_inner();
        let (w, h, fmt) = inspect_image_bytes(&bytes, Some("image/png"), "https://x.com/a.png");
        assert_eq!((w, h, fmt.as_deref()), (Some(64), Some(32), Some("png")));
        assert!(perceptual_dhash(&bytes).is_some());

        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 600"></svg>"#;
        let (sw, sh, sfmt) = inspect_image_bytes(svg, None, "https://x.com/icon.svg");
        assert_eq!((sw, sh, sfmt.as_deref()), (Some(800), Some(600), Some("svg")));
    }
}
