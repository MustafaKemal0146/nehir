//! Concurrent multi-agent history, cache, and provenance manifest storage.
//!
//! Uses cross-platform OS file locks (`fs2`) over `mcp/store.lock` combined with atomic
//! writes (`0600`) so multiple simultaneous MCP agent processes never lose or corrupt
//! download history or cache entries.

use crate::settings::{write_atomic, Paths};
use crate::util::now_secs;
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentDownloadRecord {
    pub id: Uuid,
    pub agent_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_version: Option<String>,
    pub tool: String,
    pub source_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    pub media_type: String,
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
    #[serde(default)]
    pub cached: bool,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub created_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<u64>,
}

impl AgentDownloadRecord {
    pub fn new(agent_name: impl Into<String>, agent_version: Option<String>, tool: impl Into<String>, source_url: impl Into<String>, media_type: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            agent_name: agent_name.into(),
            agent_version,
            tool: tool.into(),
            source_url: source_url.into(),
            output_path: None,
            output_dir: None,
            file_name: None,
            media_type: media_type.into(),
            format: None,
            mime_type: None,
            size_bytes: 0,
            width: None,
            height: None,
            duration_sec: None,
            fps: None,
            video_codec: None,
            audio_codec: None,
            sha256: None,
            cached: false,
            state: "completed".into(),
            error: None,
            created_at: now_secs(),
            finished_at: Some(now_secs()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    pub key: String,
    pub source_url: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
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
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct AgentStore {
    paths: Paths,
}

const MAX_HISTORY_ITEMS: usize = 2000;
const MAX_CACHE_ITEMS: usize = 2000;

impl AgentStore {
    pub fn new(paths: Paths) -> Self {
        Self { paths }
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    fn open_lock(&self) -> std::io::Result<File> {
        let dir = self.paths.mcp_dir();
        std::fs::create_dir_all(&dir)?;
        OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(self.paths.mcp_lock_file())
    }

    fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> std::io::Result<T> {
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(val) => Ok(val),
                Err(e) => {
                    // Keep the unreadable file instead of silently overwriting it.
                    let keep = path.with_extension(format!("corrupt-{}.bak", now_secs()));
                    std::fs::write(&keep, &bytes)?;
                    tracing::warn!("{}: {e}; copy kept at {}", path.display(), keep.display());
                    Ok(T::default())
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
            Err(e) => Err(e),
        }
    }

    pub fn record_upsert(&self, record: AgentDownloadRecord) -> std::io::Result<()> {
        let lock = self.open_lock()?;
        lock.lock_exclusive()?;
        let res = (|| {
            let mut items: Vec<AgentDownloadRecord> = Self::read_json(&self.paths.mcp_history_file())?;
            if let Some(existing) = items.iter_mut().find(|r| r.id == record.id) {
                *existing = record;
            } else {
                items.insert(0, record);
            }
            if items.len() > MAX_HISTORY_ITEMS {
                items.truncate(MAX_HISTORY_ITEMS);
            }
            let data = serde_json::to_vec_pretty(&items)?;
            write_atomic(&self.paths.mcp_history_file(), &data, 0o600)
        })();
        let _ = lock.unlock();
        res
    }

    pub fn list_history(
        &self,
        limit: usize,
        offset: usize,
        state: Option<&str>,
        media_type: Option<&str>,
    ) -> std::io::Result<Vec<AgentDownloadRecord>> {
        let lock = self.open_lock()?;
        lock.lock_shared()?;
        let items: Vec<AgentDownloadRecord> = Self::read_json(&self.paths.mcp_history_file())?;
        let _ = lock.unlock();
        let out = items
            .into_iter()
            .filter(|r| state.map(|s| r.state.eq_ignore_ascii_case(s)).unwrap_or(true))
            .filter(|r| media_type.map(|m| r.media_type.eq_ignore_ascii_case(m)).unwrap_or(true))
            .skip(offset)
            .take(limit.clamp(1, MAX_HISTORY_ITEMS))
            .collect();
        Ok(out)
    }

    pub fn clear_history(&self) -> std::io::Result<()> {
        let lock = self.open_lock()?;
        lock.lock_exclusive()?;
        let res = write_atomic(&self.paths.mcp_history_file(), b"[]", 0o600);
        let _ = lock.unlock();
        res
    }

    pub fn contains_output_path(&self, path: &Path) -> bool {
        let Ok(target) = std::fs::canonicalize(path) else { return false };
        let Ok(items) = self.list_history(MAX_HISTORY_ITEMS, 0, None, None) else { return false };
        items.into_iter().any(|r| {
            r.output_path
                .as_ref()
                .and_then(|p| std::fs::canonicalize(p).ok())
                .map(|p| p == target)
                .unwrap_or(false)
        })
    }

    pub fn find(&self, id: Uuid) -> std::io::Result<Option<AgentDownloadRecord>> {
        Ok(self.list_history(MAX_HISTORY_ITEMS, 0, None, None)?.into_iter().find(|r| r.id == id))
    }

    pub fn cache_lookup(&self, key: &str) -> std::io::Result<Option<CacheEntry>> {
        let lock = self.open_lock()?;
        lock.lock_shared()?;
        let map: HashMap<String, CacheEntry> = Self::read_json(&self.paths.mcp_cache_file())?;
        let _ = lock.unlock();
        let Some(entry) = map.get(key).cloned() else {
            return Ok(None);
        };
        let meta = match std::fs::metadata(&entry.path) {
            Ok(m) if m.is_file() => m,
            _ => return Ok(None),
        };
        if entry.size_bytes > 0 && meta.len() != entry.size_bytes {
            return Ok(None);
        }
        Ok(Some(entry))
    }

    pub fn cache_put(&self, entry: CacheEntry) -> std::io::Result<()> {
        let lock = self.open_lock()?;
        lock.lock_exclusive()?;
        let res = (|| {
            let mut map: HashMap<String, CacheEntry> = Self::read_json(&self.paths.mcp_cache_file())?;
            map.insert(entry.key.clone(), entry);
            if map.len() > MAX_CACHE_ITEMS {
                let mut keys: Vec<(u64, String)> = map.iter().map(|(k, v)| (v.created_at, k.clone())).collect();
                keys.sort_by_key(|(t, _)| *t);
                let drop_n = map.len() - MAX_CACHE_ITEMS;
                for (_, k) in keys.into_iter().take(drop_n) {
                    map.remove(&k);
                }
            }
            let data = serde_json::to_vec_pretty(&map)?;
            write_atomic(&self.paths.mcp_cache_file(), &data, 0o600)
        })();
        let _ = lock.unlock();
        res
    }
}

/// Computes a stable SHA-256 cache key from tool name and normalized parameters.
pub fn cache_key(parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0u8]);
    }
    format!("{:x}", h.finalize())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub source_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site_name: Option<String>,
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relative_path: Option<String>,
    pub media_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub captured_at: u64,
    pub tool: String,
    pub agent_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestFile {
    pub version: u32,
    pub items: Vec<ManifestEntry>,
}

/// Appends or updates an entry in `<dir>/nehir-manifest.json`.
///
/// The directory itself is locked: no lock file is left in the user's project, and there is no
/// unlink/recreate race between processes. An unreadable manifest is reported, never replaced.
pub fn append_manifest(dir: &Path, entry: ManifestEntry) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let manifest_path = dir.join("nehir-manifest.json");
    let lock = File::open(dir)?;
    lock.lock_exclusive()?;
    let mut doc: ManifestFile = match std::fs::read(&manifest_path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| std::io::Error::other(format!("{}: {e}", manifest_path.display())))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ManifestFile::default(),
        Err(e) => return Err(e),
    };
    doc.version = 1;
    if let Some(existing) = doc.items.iter_mut().find(|i| i.path == entry.path) {
        *existing = entry;
    } else {
        doc.items.push(entry);
    }
    write_atomic(&manifest_path, &serde_json::to_vec_pretty(&doc)?, 0o644)?;
    Ok(manifest_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_history_writes_never_lose_records() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths {
            config_dir: tmp.path().join("cfg"),
            data_dir: tmp.path().join("data"),
        };
        let mut handles = Vec::new();
        for t in 0..8 {
            let store = AgentStore::new(paths.clone());
            handles.push(std::thread::spawn(move || {
                for i in 0..20 {
                    let mut r = AgentDownloadRecord::new(
                        format!("agent-{t}"),
                        Some("1.0".into()),
                        "download_image",
                        format!("https://example.com/{t}/{i}.png"),
                        "image",
                    );
                    r.size_bytes = 1234;
                    store.record_upsert(r).unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let store = AgentStore::new(paths);
        let all = store.list_history(500, 0, None, None).unwrap();
        assert_eq!(all.len(), 160);
    }

    #[test]
    fn cache_validates_file_existence_and_size() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths {
            config_dir: tmp.path().join("cfg"),
            data_dir: tmp.path().join("data"),
        };
        let store = AgentStore::new(paths);
        let file = tmp.path().join("img.png");
        std::fs::write(&file, b"hello").unwrap();
        let key = cache_key(&["download_image", "https://example.com/a.png"]);
        store
            .cache_put(CacheEntry {
                key: key.clone(),
                source_url: "https://example.com/a.png".into(),
                path: file.clone(),
                size_bytes: 5,
                sha256: None,
                format: Some("png".into()),
                mime_type: Some("image/png".into()),
                width: Some(10),
                height: Some(10),
                duration_sec: None,
                fps: None,
                video_codec: None,
                audio_codec: None,
                created_at: now_secs(),
            })
            .unwrap();
        assert!(store.cache_lookup(&key).unwrap().is_some());
        std::fs::write(&file, b"changed-size").unwrap();
        assert!(store.cache_lookup(&key).unwrap().is_none());
    }

    #[test]
    fn manifest_appends_and_updates() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("a.png");
        let e1 = ManifestEntry {
            source_url: "https://example.com/a.png".into(),
            page_title: Some("Title".into()),
            site_name: None,
            path: p.clone(),
            relative_path: Some("a.png".into()),
            media_type: "image".into(),
            format: Some("png".into()),
            width: Some(1920),
            height: Some(1080),
            duration_sec: None,
            size_bytes: 100,
            sha256: Some("abc".into()),
            captured_at: 1,
            tool: "download_image".into(),
            agent_name: "test".into(),
        };
        let mpath = append_manifest(tmp.path(), e1.clone()).unwrap();
        let mut e2 = e1;
        e2.size_bytes = 200;
        append_manifest(tmp.path(), e2).unwrap();
        let doc: ManifestFile = serde_json::from_slice(&std::fs::read(mpath).unwrap()).unwrap();
        assert_eq!(doc.items.len(), 1);
        assert_eq!(doc.items[0].size_bytes, 200);
    }
}
