//! Download lifecycle for MCP tools: every task is watched until it ends (whether or not the
//! caller waits), then moved into the requested directory, cached, recorded and attributed.

use crate::params::AssetResponse;
use crate::server::{err_text, json_text, NehirMcp};
use nehir_core::agent_store::{cache_key, AgentDownloadRecord, CacheEntry};
use nehir_core::media::{convert_media, probe_local_media, sha256_file, ConvertOpts, MediaMetadata};
use nehir_core::model::{NewDownload, State};
use rmcp::model::CallToolResult;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::oneshot;
use uuid::Uuid;

pub struct Job {
    pub tool: &'static str,
    pub media_type: &'static str,
    pub url: String,
    pub dir: PathBuf,
    pub filename: Option<String>,
    pub cache_key: Option<String>,
    pub write_manifest: bool,
    /// Convert the downloaded audio to this format.
    pub audio_format: Option<String>,
}

type Finished = Result<(PathBuf, MediaMetadata, Option<PathBuf>, Option<String>), String>;

/// Cancels the download if the tool call that is waiting for it gets cancelled.
struct CancelOnDrop<'a> {
    server: &'a NehirMcp,
    id: Uuid,
    armed: bool,
}

impl Drop for CancelOnDrop<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.server.manager.cancel(self.id);
        }
    }
}

impl NehirMcp {
    /// Places `src` in `dir` under `name` (keeping `src`'s extension if `name` has none).
    /// An identical file already there is reused instead of creating `name (1)`.
    pub(crate) async fn materialize(&self, src: &Path, dir: &Path, name: Option<&str>, move_src: bool) -> Result<PathBuf, String> {
        let src_name = src.file_name().and_then(|n| n.to_str()).ok_or("invalid source file name")?;
        let mut name = name.map(str::to_string).unwrap_or_else(|| src_name.to_string());
        if let Some(ext) = src.extension().and_then(|e| e.to_str()) {
            let has_ext = Path::new(&name).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext));
            if !has_ext {
                name = format!("{name}.{ext}");
            }
        }
        let name = nehir_core::util::sanitize_file_name(&name);
        let same = dir.join(&name);
        if same == src {
            return Ok(same);
        }
        if same.is_file() && !same.is_symlink() && sha256_file(&same).await == sha256_file(src).await {
            if move_src {
                let _ = tokio::fs::remove_file(src).await;
            }
            return Ok(same);
        }
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
        let target = self.policy.resolve_output_file(dir, &name, false).map_err(|e| e.to_string())?;
        if move_src && tokio::fs::rename(src, &target).await.is_ok() {
            return Ok(target);
        }
        let tmp = tempfile::Builder::new().prefix(".nehir-").tempfile_in(dir).map_err(|e| e.to_string())?.into_temp_path();
        tokio::fs::copy(src, &tmp).await.map_err(|e| e.to_string())?;
        tmp.persist_noclobber(&target).map_err(|e| e.to_string())?;
        if move_src {
            let _ = tokio::fs::remove_file(src).await;
        }
        Ok(target)
    }

    /// Returns the cached asset only if it is byte-for-byte what was downloaded, copied into `dir`.
    pub(crate) async fn cached_asset(&self, key: &str, dir: &Path, name: Option<&str>) -> Option<(PathBuf, MediaMetadata)> {
        let hit = self.store.cache_lookup(key).ok().flatten()?;
        if hit.sha256.is_none() || sha256_file(&hit.path).await != hit.sha256 {
            return None;
        }
        let path = self.materialize(&hit.path, dir, name, false).await.ok()?;
        let meta = MediaMetadata {
            title: None,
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
        };
        Some((path, meta))
    }

    pub(crate) fn cache_put_meta(&self, key: String, source_url: &str, path: &Path, meta: &MediaMetadata) {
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
            created_at: nehir_core::util::now_secs(),
        });
    }

    pub(crate) fn key(tool: &str, url: &str, variant: &str) -> String {
        cache_key(&[tool, url, variant])
    }

    pub(crate) async fn run_download(&self, req: NewDownload, job: Job, wait: bool, timeout_sec: u64) -> CallToolResult {
        let dl = match self.manager.add(req) {
            Ok(d) => d,
            Err(e) => return err_text(e),
        };
        let id = dl.id;
        // The manager merges identical requests; only the first watcher may move the file.
        let owner = self.tracked.lock().unwrap().insert(id);
        let (agent_name, agent_version) = self.agent_identity().await;
        let mut record = AgentDownloadRecord::new(agent_name, agent_version, job.tool, &job.url, job.media_type);
        if owner {
            record.id = id;
        }
        record.output_dir = Some(job.dir.clone());
        record.state = "downloading".into();
        record.finished_at = None;
        let _ = self.store.record_upsert(record.clone());

        let (tx, rx) = oneshot::channel::<Finished>();
        let (url, media_type) = (job.url.clone(), job.media_type);
        let server = self.clone();
        let watcher = tokio::spawn(async move {
            let result = server.finish_download(id, owner, &job, &mut record).await;
            if let Err(e) = &result {
                record.state = if e == "download cancelled" { "cancelled" } else { "failed" }.into();
                record.error = Some(e.clone());
            }
            record.finished_at = Some(nehir_core::util::now_secs());
            let _ = server.store.record_upsert(record);
            if owner {
                server.tracked.lock().unwrap().remove(&id);
            }
            let _ = tx.send(result);
        });
        self.watchers.lock().unwrap().push(watcher);

        let pending = |state: &str, note: &str| {
            json_text(&json!({"ok": true, "task_id": id, "state": state, "media_type": media_type, "note": note}))
        };
        if !wait {
            return pending("queued", "poll get_download_status with task_id");
        }
        let mut guard = CancelOnDrop { server: self, id, armed: owner };
        let outcome = tokio::time::timeout(Duration::from_secs(timeout_sec.clamp(5, 1800)), rx).await;
        guard.armed = false;
        match outcome {
            Err(_) => pending("downloading", "still running after timeout_sec; poll get_download_status"),
            Ok(Err(_)) => err_text("download watcher stopped"),
            Ok(Ok(Err(e))) => err_text(format!("{e} (task_id {id})")),
            Ok(Ok(Ok((path, meta, manifest, warning)))) => {
                let mut resp: AssetResponse = self.meta_to_response(Some(id.to_string()), false, path, url, media_type, meta, manifest);
                resp.warning = warning;
                json_text(&resp)
            }
        }
    }

    async fn finish_download(&self, id: Uuid, owner: bool, job: &Job, record: &mut AgentDownloadRecord) -> Finished {
        let done = loop {
            let Some(d) = self.manager.get(id) else {
                return Err("download record disappeared".into());
            };
            match d.state {
                State::Completed => break d,
                State::Failed => return Err(d.error.unwrap_or_else(|| "download failed".into())),
                State::Cancelled => return Err("download cancelled".into()),
                _ => tokio::time::sleep(Duration::from_millis(200)).await,
            }
        };
        let mut path = done.final_path();
        let mut warning = None;
        if let Some(format) = &job.audio_format {
            if path.extension().and_then(|e| e.to_str()) != Some(format.as_str()) {
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("audio");
                let dir = path.parent().unwrap_or(&job.dir).to_path_buf();
                let dest = self
                    .policy
                    .resolve_output_file(&dir, &format!("{stem}.{format}"), false)
                    .map_err(|e| e.to_string())?;
                match convert_media(&self.paths, &path, &dest, ConvertOpts::default()).await {
                    Ok(_) => {
                        if owner {
                            let _ = tokio::fs::remove_file(&path).await;
                        }
                        path = dest;
                    }
                    Err(e) => warning = Some(format!("kept the original audio; {format} conversion failed: {e}")),
                }
            }
        }
        let path = self.materialize(&path, &job.dir, job.filename.as_deref(), owner).await?;
        let meta = probe_local_media(&self.paths, &path).await.unwrap_or_default();
        if let Some(key) = &job.cache_key {
            if warning.is_none() {
                self.cache_put_meta(key.clone(), &job.url, &path, &meta);
            }
        }
        Self::fill_record(record, &path, &meta);
        record.state = "completed".into();
        let manifest = if job.write_manifest {
            match self.append_to_manifest(job.tool, &record.agent_name, &job.url, job.media_type, &path, &meta, done.title_hint) {
                Ok(m) => Some(m),
                Err(e) => {
                    warning = Some(format!("manifest not written: {e}"));
                    None
                }
            }
        } else {
            None
        };
        Ok((path, meta, manifest, warning))
    }

    /// Cancels what is still running and waits for the history records to be written.
    pub async fn stop_downloads(&self) {
        let ids: Vec<Uuid> = self.tracked.lock().unwrap().iter().copied().collect();
        for id in ids {
            self.manager.cancel(id);
        }
        let watchers = std::mem::take(&mut *self.watchers.lock().unwrap());
        for w in watchers {
            let _ = tokio::time::timeout(Duration::from_secs(5), w).await;
        }
    }
}
