//! Private state directory for one server process.
//!
//! Several agents run `nehir-mcp` at the same time. Sharing one `downloads.json` would lose
//! records and make each process restart the others' queue, and sharing `settings.json` would
//! overwrite the desktop app's settings. Each process therefore gets its own directory;
//! shared history and cache go through the locked `AgentStore`.

use fs2::FileExt;
use nehir_core::settings::{Paths, Settings};
use std::fs::File;
use std::path::{Path, PathBuf};

pub struct Session {
    dir: PathBuf,
    _lock: File,
}

impl Session {
    pub fn create(base: &Paths, settings: &Settings) -> std::io::Result<Self> {
        let root = base.mcp_dir().join("sessions");
        std::fs::create_dir_all(&root)?;
        sweep(&root);
        let name = format!("{}-{}", std::process::id(), uuid::Uuid::new_v4().simple());
        // Lock before the directory gets its visible name, so no sweeper can take it.
        let staging = root.join(format!(".{name}"));
        std::fs::create_dir(&staging)?;
        let lock = File::create(staging.join("lock"))?;
        lock.lock_exclusive()?;
        let dir = root.join(name);
        std::fs::rename(&staging, &dir)?;
        settings.save(&dir.join("settings.json"))?;
        // Managed yt-dlp/deno/ffmpeg stay shared.
        std::os::unix::fs::symlink(base.bin_dir(), dir.join("bin"))?;
        Ok(Self { dir, _lock: lock })
    }

    pub fn paths(&self) -> Paths {
        Paths {
            config_dir: self.dir.clone(),
            data_dir: self.dir.clone(),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Removes directories left behind by processes that were killed.
fn sweep(root: &Path) {
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if let Ok(lock) = File::open(entry.path().join("lock")) {
            if lock.try_lock_exclusive().is_ok() {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// Resolves on SIGINT, SIGTERM or SIGHUP, so children are cleaned up when an agent kills us.
pub async fn terminated() {
    use tokio::signal::unix::{signal, SignalKind};
    let (Ok(mut int), Ok(mut term), Ok(mut hup)) = (
        signal(SignalKind::interrupt()),
        signal(SignalKind::terminate()),
        signal(SignalKind::hangup()),
    ) else {
        return std::future::pending().await;
    };
    tokio::select! {
        _ = int.recv() => {}
        _ = term.recv() => {}
        _ = hup.recv() => {}
    }
}
