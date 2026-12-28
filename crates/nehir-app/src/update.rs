use super::*;
use nehir_core::settings::write_atomic;
use std::io::Write;
use std::process::{Command, Stdio};

const HELPER: &str = "/usr/lib/nehir/nehir-update";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const KEY: &[u8] = include_bytes!("../../../packaging/release.pub");

fn version(s: &str) -> Res<[u32; 3]> {
    let parts: Vec<_> = s.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || p.len() > 8 || !p.bytes().all(|c| c.is_ascii_digit()))
    {
        return Err("version".into());
    }
    Ok([parts[0].parse().unwrap(), parts[1].parse().unwrap(), parts[2].parse().unwrap()])
}

fn package_type() -> &'static str {
    let Ok(exe) = std::env::current_exe() else { return "manual" };
    if exe != std::path::Path::new("/usr/bin/nehir") {
        return "manual";
    }
    for (tool, args, kind) in [
        ("/usr/bin/pacman", vec!["-Qo", "/usr/bin/nehir"], "arch"),
        ("/usr/bin/rpm", vec!["-qf", "/usr/bin/nehir"], "rpm"),
        ("/usr/bin/dpkg-query", vec!["-S", "/usr/bin/nehir"], "deb"),
    ] {
        if Command::new(tool)
            .args(args)
            .output()
            .is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"nehir:") || o.status.success() && kind != "deb")
        {
            return kind;
        }
    }
    "manual"
}

async fn fetch(url: &str, max: usize) -> Res<Vec<u8>> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .user_agent("Nehir")
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if data.len() + chunk.len() > max {
            return Err("size".into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

#[tauri::command]
pub fn open_release_url(url: String) -> Res<()> {
    let target = url::Url::parse(&url).map_err(|_| "url")?;
    if target.scheme() != "https" || !target.username().is_empty() || target.password().is_some() {
        return Err("url".into());
    }
    nehir_core::platform::open_path(std::path::Path::new(target.as_str()))
}

#[tauri::command]
pub async fn check_update(state: State<'_, AppState>, manual: bool) -> Res<serde_json::Value> {
    let m = &state.downloads;
    let s = m.settings();
    let now = nehir_core::util::now_secs();
    if !manual && (!s.auto_update || now.saturating_sub(s.last_check) < 86400) {
        return Ok(json!(null));
    }
    let raw = fetch("https://api.github.com/repos/MustafaKemal0146/nehir/releases/latest", 2_000_000).await?;
    let release: serde_json::Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let tag = release["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).ok_or("tag")?;
    let newer = version(tag)? > version(VERSION)?;
    // Only valid responses start the cooldown. Keep changes made during the request.
    let mut latest = m.settings();
    latest.last_check = nehir_core::util::now_secs();
    let latest = m.update_settings(latest);
    if !newer || (!manual && (!latest.auto_update || tag == latest.skipped_version)) {
        return Ok(json!(null));
    }
    Ok(json!({"tag":tag,"notes":release["body"],"kind":package_type()}))
}

fn verify(dir: &std::path::Path, signature: &[u8], manifest: &[u8], package: &[u8], name: &str) -> Res<()> {
    use sha2::{Digest, Sha256};
    for (path, bytes) in [("key", KEY), ("signature", signature), ("manifest", manifest)] {
        write_atomic(&dir.join(path), bytes, 0o600).map_err(|e| e.to_string())?;
    }
    let status = Command::new("/usr/bin/openssl")
        .current_dir(dir)
        .args([
            "pkeyutl",
            "-verify",
            "-pubin",
            "-inkey",
            "key",
            "-rawin",
            "-in",
            "manifest",
            "-sigfile",
            "signature",
        ])
        .status()
        .map_err(|e| e.to_string())?;
    let entry = format!("{:x}  {name}", Sha256::digest(package));
    if !status.success() || !std::str::from_utf8(manifest).is_ok_and(|s| s.lines().any(|line| line == entry)) {
        return Err("signature".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>, tag: String) -> Res<()> {
    if version(&tag)? <= version(VERSION)? || package_type() != "deb" {
        return Err("manual".into());
    }
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => return Err("arch".into()),
    };
    let base = format!("https://github.com/MustafaKemal0146/nehir/releases/download/v{tag}");
    let name = format!("nehir_{tag}_{arch}.deb");
    let sig = fetch(&format!("{base}/sha256sums.txt.sig"), 64).await?;
    let sums = fetch(&format!("{base}/sha256sums.txt"), 65536).await?;
    let package = fetch(&format!("{base}/{name}"), 128 << 20).await?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    verify(tmp.path(), &sig, &sums, &package, &name)?;
    let m = state.downloads.clone();
    let result = async {
        m.shutdown().await?;
        let paths = m.paths();
        for path in [paths.settings_file(), paths.downloads_file()] {
            let backup = path.with_extension(format!("{VERSION}.{}.bak", Uuid::new_v4()));
            let data = std::fs::read(path).map_err(|e| e.to_string())?;
            write_atomic(&backup, &data, 0o600).map_err(|e| e.to_string())?;
        }
        tokio::task::spawn_blocking(move || -> std::io::Result<bool> {
            let mut child = Command::new("/usr/bin/pkexec").args([HELPER, &tag]).stdin(Stdio::piped()).spawn()?;
            let mut pipe = child.stdin.take().unwrap();
            let wrote = (|| {
                pipe.write_all(&sig)?;
                pipe.write_all(&(sums.len() as u32).to_be_bytes())?;
                pipe.write_all(&sums)?;
                pipe.write_all(&package)
            })();
            drop(pipe);
            let status = child.wait()?;
            wrote?;
            Ok(status.success())
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
    }
    .await;
    if matches!(result, Ok(true)) {
        app.restart()
    }
    m.restart_queue();
    Err(result.err().unwrap_or("install".into()))
}

#[test]
fn versions() {
    assert!(version("1.10.0").unwrap() > version("1.9.9").unwrap());
    for v in ["1", "1.2.3/", "-1.2.3", "1..2", "1.2.3.4"] {
        assert!(version(v).is_err())
    }
}
