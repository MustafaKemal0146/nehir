//! Security primitives for MCP and media collectors:
//! - Strict user-configured path sandbox (`allowed_roots`)
//! - Non-overwriting file path resolution (traversal & symlink escape safe)
//! - SSRF URL/IP validation & cookie-less redirect-guarded HTTP client

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Component, Path, PathBuf};
use thiserror::Error;
use url::Url;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SecurityError {
    #[error("path is outside allowed directories: {0}")]
    PathNotAllowed(String),
    #[error("invalid path: {0}")]
    InvalidPath(String),
    #[error("the page answered HTTP {0}; if it opens in a browser, retry with render_js=true")]
    Http(u16),
    #[error("file already exists (overwrite=false): {0}")]
    FileExists(String),
    #[error("invalid url: {0}")]
    InvalidUrl(String),
    #[error("blocked url scheme: {0}")]
    BlockedScheme(String),
    #[error("blocked private/internal address: {0}")]
    BlockedAddress(String),
    #[error("dns resolution failed: {0}")]
    DnsFailed(String),
}

/// Path sandbox constructed strictly from user-configured roots.
/// MCP `roots/list` is NEVER automatically trusted as an allowed root.
#[derive(Debug, Clone)]
pub struct PathPolicy {
    roots: Vec<PathBuf>,
}

impl PathPolicy {
    pub fn new(raw_roots: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut roots = Vec::new();
        for r in raw_roots {
            if r.as_os_str().is_empty() {
                continue;
            }
            let norm = canonicalize_best_effort(&r);
            if !roots.contains(&norm) {
                roots.push(norm);
            }
        }
        Self { roots }
    }

    pub fn from_settings(settings: &crate::settings::Settings, extra_roots: &[PathBuf]) -> Self {
        let mut all = Vec::with_capacity(1 + settings.mcp_allowed_dirs.len() + extra_roots.len());
        all.push(settings.download_dir.clone());
        all.extend(settings.mcp_allowed_dirs.iter().cloned());
        all.extend(extra_roots.iter().cloned());
        Self::new(all)
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn default_dir(&self) -> Result<PathBuf, SecurityError> {
        self.roots
            .first()
            .cloned()
            .ok_or_else(|| SecurityError::PathNotAllowed("no allowed directories configured".into()))
    }

    /// Resolves and verifies that a directory path is inside `allowed_roots`.
    /// Rejects `..` traversal components and symlink escapes outside `allowed_roots`.
    pub fn resolve_output_dir(&self, requested: Option<&Path>) -> Result<PathBuf, SecurityError> {
        let raw = match requested {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => return self.default_dir(),
        };
        if has_parent_traversal(&raw) {
            return Err(SecurityError::InvalidPath(format!("parent traversal rejected: {}", raw.display())));
        }
        let abs = if raw.is_absolute() {
            raw
        } else {
            self.default_dir()?.join(raw)
        };
        let resolved = canonicalize_best_effort(&abs);
        if !self.is_allowed(&resolved) {
            return Err(SecurityError::PathNotAllowed(resolved.display().to_string()));
        }
        Ok(resolved)
    }

    /// Resolves a read-only input path (for `trim_video`, `convert_media`, etc.) strictly within `allowed_roots`.
    pub fn resolve_input_file(&self, path: &Path) -> Result<PathBuf, SecurityError> {
        if has_parent_traversal(path) {
            return Err(SecurityError::InvalidPath(format!("parent traversal rejected: {}", path.display())));
        }
        let canon = std::fs::canonicalize(path)
            .map_err(|e| SecurityError::InvalidPath(format!("{}: {e}", path.display())))?;
        if !self.is_allowed(&canon) {
            return Err(SecurityError::PathNotAllowed(canon.display().to_string()));
        }
        if !canon.is_file() {
            return Err(SecurityError::InvalidPath(format!("not a file: {}", canon.display())));
        }
        Ok(canon)
    }

    /// Resolves an output file inside an already-verified directory.
    /// When `overwrite` is false and the target exists, selects a non-colliding unique name
    /// (`name (1).ext`) so existing files are never silently overwritten.
    pub fn resolve_output_file(
        &self,
        dir: &Path,
        file_name: &str,
        overwrite: bool,
    ) -> Result<PathBuf, SecurityError> {
        let verified_dir = self.resolve_output_dir(Some(dir))?;
        let cleaned = crate::util::sanitize_file_name(file_name);
        if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
            return Err(SecurityError::InvalidPath(format!("invalid file name: {file_name}")));
        }
        let chosen = if overwrite {
            cleaned
        } else {
            crate::util::unique_file_name(&verified_dir, &cleaned)
        };
        let target = verified_dir.join(&chosen);
        let resolved_parent = target
            .parent()
            .map(canonicalize_best_effort)
            .ok_or_else(|| SecurityError::InvalidPath(target.display().to_string()))?;
        if !self.is_allowed(&resolved_parent) || !resolved_parent.starts_with(&verified_dir) {
            return Err(SecurityError::PathNotAllowed(target.display().to_string()));
        }
        // Writers such as FFmpeg follow symlinks (even dangling ones), so never write through one.
        if target.is_symlink() {
            return Err(SecurityError::PathNotAllowed(format!("target is a symlink: {}", target.display())));
        }
        Ok(target)
    }

    /// Resolves a direct file path (e.g., `output_path` parameter). Ensures parent directory
    /// is inside `allowed_roots` and avoids silent overwrites unless `overwrite` is true.
    pub fn resolve_explicit_output_file(
        &self,
        path: &Path,
        overwrite: bool,
    ) -> Result<PathBuf, SecurityError> {
        if has_parent_traversal(path) {
            return Err(SecurityError::InvalidPath(format!("parent traversal rejected: {}", path.display())));
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| SecurityError::InvalidPath(path.display().to_string()))?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| SecurityError::InvalidPath(path.display().to_string()))?;
        self.resolve_output_file(parent, name, overwrite)
    }

    pub fn is_allowed(&self, candidate: &Path) -> bool {
        self.roots.iter().any(|root| candidate.starts_with(root))
    }
}

fn has_parent_traversal(p: &Path) -> bool {
    p.components().any(|c| matches!(c, Component::ParentDir))
}

/// Canonicalizes the deepest existing ancestor and appends remaining components.
/// Prevents symlink escapes even when creating new nested output folders.
pub fn canonicalize_best_effort(path: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(path) {
        return c;
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(path)
    };
    let mut existing = abs.as_path();
    let mut tail = Vec::new();
    while !existing.exists() {
        if let Some(name) = existing.file_name() {
            tail.push(name.to_os_string());
        } else {
            break;
        }
        match existing.parent() {
            Some(p) => existing = p,
            None => break,
        }
    }
    let mut base = std::fs::canonicalize(existing).unwrap_or_else(|_| existing.to_path_buf());
    for comp in tail.into_iter().rev() {
        base.push(comp);
    }
    base
}

/// Returns true if an IP address is disallowed for public SSRF-safe requests.
pub fn is_blocked_ip(ip: IpAddr, allow_localhost: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_ipv4(v4, allow_localhost),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_blocked_ipv4(mapped, allow_localhost);
            }
            if v6.is_loopback() {
                return !allow_localhost;
            }
            if v6.is_unspecified() || v6.is_multicast() {
                return true;
            }
            let seg0 = v6.segments()[0];
            // ULA fc00::/7
            if (seg0 & 0xfe00) == 0xfc00 {
                return true;
            }
            // Link-local fe80::/10
            if (seg0 & 0xffc0) == 0xfe80 {
                return true;
            }
            false
        }
    }
}

fn is_blocked_ipv4(v4: Ipv4Addr, allow_localhost: bool) -> bool {
    if v4.is_loopback() {
        return !allow_localhost;
    }
    let o = v4.octets();
    v4.is_private()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_unspecified()
        // 0.0.0.0/8 ("this host on this network")
        || o[0] == 0
        // CGNAT 100.64.0.0/10
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        // Documentation / benchmarking / reserved
        || (o[0] == 192 && o[1] == 0 && o[2] == 2)
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)
        || (o[0] == 203 && o[1] == 0 && o[2] == 113)
        || o[0] >= 240
}

fn is_blocked_hostname(host: &str, allow_localhost: bool) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".localhost") {
        return !allow_localhost;
    }
    if h == "metadata.google.internal" || h.ends_with(".internal") || h.ends_with(".local") {
        return true;
    }
    false
}

/// Validates URL syntax, scheme (`http`/`https`), hostname, and IP literal synchronously.
/// Used by both redirect policies and browser CDP request interception.
pub fn validate_url_syntax(raw: &str, allow_localhost: bool) -> Result<Url, SecurityError> {
    let url = Url::parse(raw).map_err(|e| SecurityError::InvalidUrl(e.to_string()))?;
    match url.scheme() {
        "http" | "https" => {}
        other => return Err(SecurityError::BlockedScheme(other.to_string())),
    }
    let Some(host) = url.host() else {
        return Err(SecurityError::InvalidUrl("missing host".into()));
    };
    match host {
        url::Host::Ipv4(v4) => {
            if is_blocked_ipv4(v4, allow_localhost) {
                return Err(SecurityError::BlockedAddress(v4.to_string()));
            }
        }
        url::Host::Ipv6(v6) => {
            if is_blocked_ip(IpAddr::V6(v6), allow_localhost) {
                return Err(SecurityError::BlockedAddress(v6.to_string()));
            }
        }
        url::Host::Domain(dom) => {
            if is_blocked_hostname(dom, allow_localhost) {
                return Err(SecurityError::BlockedAddress(dom.to_string()));
            }
        }
    }
    Ok(url)
}

/// Full async SSRF validation including DNS resolution of domain names.
pub async fn validate_public_url(raw: &str, allow_localhost: bool) -> Result<Url, SecurityError> {
    let url = validate_url_syntax(raw, allow_localhost)?;
    let port = url.port_or_known_default().unwrap_or(80);
    if let Some(url::Host::Domain(dom)) = url.host() {
        let lookup = tokio::net::lookup_host((dom, port))
            .await
            .map_err(|e| SecurityError::DnsFailed(format!("{dom}: {e}")))?;
        let mut saw_any = false;
        for addr in lookup {
            saw_any = true;
            if is_blocked_ip(addr.ip(), allow_localhost) {
                return Err(SecurityError::BlockedAddress(format!("{dom} -> {}", addr.ip())));
            }
        }
        if !saw_any {
            return Err(SecurityError::DnsFailed(format!("{dom}: no addresses")));
        }
    }
    Ok(url)
}

/// DNS resolver that drops private/internal addresses at connect time, so a hostname that passed
/// the pre-flight check cannot be re-pointed at an internal service (DNS rebinding).
pub struct GuardedResolver {
    allow_localhost: bool,
}

impl reqwest::dns::Resolve for GuardedResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let allow_localhost = self.allow_localhost;
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .filter(|a| !is_blocked_ip(a.ip(), allow_localhost))
                .collect();
            if addrs.is_empty() {
                return Err(Box::new(SecurityError::BlockedAddress(host)) as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// Applies the SSRF rules (every redirect hop and every resolved address) to an HTTP client.
pub fn guard_client(builder: reqwest::ClientBuilder, allow_localhost: bool) -> reqwest::ClientBuilder {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        match validate_url_syntax(attempt.url().as_str(), allow_localhost) {
            Ok(_) => attempt.follow(),
            Err(e) => attempt.error(e),
        }
    });
    builder
        .redirect(policy)
        .dns_resolver(std::sync::Arc::new(GuardedResolver { allow_localhost }))
}

/// Cookie-less client that never follows redirects: callers validate and follow each hop.
pub fn build_strict_no_redirect_client(allow_localhost: bool) -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(GuardedResolver { allow_localhost }))
        .user_agent(concat!("Nehir/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .expect("strict http client")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_policy_blocks_traversal_and_escape() {
        let tmp = tempfile::tempdir().unwrap();
        let allowed = tmp.path().join("project");
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(&allowed).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        let policy = PathPolicy::new([allowed.clone()]);
        assert!(policy.resolve_output_dir(Some(&allowed.join("assets"))).is_ok());
        assert!(policy.resolve_output_dir(Some(&outside)).is_err());
        assert!(policy.resolve_output_dir(Some(&allowed.join("../outside"))).is_err());

        // Symlink escape must be rejected.
        #[cfg(unix)]
        {
            let link = allowed.join("escape");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(policy.resolve_output_dir(Some(&link)).is_err());
            assert!(policy.resolve_output_file(&link, "x.png", false).is_err());
        }
    }

    #[test]
    fn non_overwrite_produces_unique_name() {
        let tmp = tempfile::tempdir().unwrap();
        let policy = PathPolicy::new([tmp.path().to_path_buf()]);
        let first = policy.resolve_output_file(tmp.path(), "hero.png", false).unwrap();
        std::fs::write(&first, b"1").unwrap();
        let second = policy.resolve_output_file(tmp.path(), "hero.png", false).unwrap();
        assert_ne!(first, second);
        assert!(second.file_name().unwrap().to_string_lossy().contains("hero (1).png"));
        let over = policy.resolve_output_file(tmp.path(), "hero.png", true).unwrap();
        assert_eq!(over, first);
    }

    #[test]
    fn ssrf_blocks_private_and_metadata_ips() {
        assert!(validate_url_syntax("file:///etc/passwd", false).is_err());
        assert!(validate_url_syntax("http://127.0.0.1:8080/", false).is_err());
        assert!(validate_url_syntax("http://127.0.0.1:8080/", true).is_ok());
        assert!(validate_url_syntax("http://localhost:3000/", false).is_err());
        assert!(validate_url_syntax("http://localhost:3000/", true).is_ok());
        assert!(validate_url_syntax("http://10.0.0.1/", true).is_err());
        assert!(validate_url_syntax("http://192.168.1.1/", true).is_err());
        assert!(validate_url_syntax("http://169.254.169.254/latest/meta-data/", true).is_err());
        assert!(validate_url_syntax("http://[::1]:8080/", false).is_err());
        assert!(validate_url_syntax("http://[::1]:8080/", true).is_ok());
        assert!(validate_url_syntax("http://[::ffff:127.0.0.1]/", false).is_err());
        assert!(validate_url_syntax("http://[::ffff:169.254.169.254]/", true).is_err());
        assert!(validate_url_syntax("https://example.com/image.png", false).is_ok());
    }
}
