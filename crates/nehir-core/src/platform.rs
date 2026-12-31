//! İşletim sistemine bağlı işlerin tek yeri: konumlu yazma, disk yeri, süreç ağacı, dosya izinleri.

use std::fs::File;
use std::io;
use std::path::Path;

// ───────────────────────────── Konumlu dosya yazma ─────────────────────────────

/// `buf`'ın tamamını `offset` konumuna yazar. Dosya imlecine bağlı değildir; aynı `File` birden çok
/// iş parçacığından farklı konumlara yazılabilir.
pub fn write_all_at(f: &File, buf: &[u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(f, buf, offset)
}

// ───────────────────────────── Disk yeri ─────────────────────────────

/// Klasörün bulunduğu diskte kullanılabilir boş yer (bayt).
pub fn free_space(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    Some(st.f_bavail as u64 * st.f_frsize as u64)
}

/// Ön ayırma sonucu: yer yetmedi mi, başka bir hata mı?
#[derive(Debug)]
pub enum PreallocError {
    NoSpace,
    Io(io::Error),
}

/// Dosyanın tüm yerini baştan ayırır. Dosya sistemi desteklemiyorsa boyutu ayarlamakla yetinir.
pub fn preallocate(f: &File, total: u64) -> Result<(), PreallocError> {
    use std::os::fd::AsRawFd;
    if total == 0 {
        return Ok(());
    }
    let r = unsafe { libc::fallocate(f.as_raw_fd(), 0, 0, total as libc::off_t) };
    if r == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() == Some(libc::ENOSPC) {
        return Err(PreallocError::NoSpace);
    }
    f.set_len(total).map_err(PreallocError::Io)
}

// ───────────────────────────── Dosya izinleri ve çalıştırılabilirlik ─────────────────────────────

pub fn set_unix_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// Çalıştırılabilir bir dosya mı?
pub fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.is_file() && std::fs::metadata(p).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

pub fn exe_name(name: &str) -> String {
    name.to_string()
}

// ───────────────────────────── Süreç ağacı ─────────────────────────────

pub fn isolate_command(cmd: &mut tokio::process::Command) -> &mut tokio::process::Command {
    cmd.process_group(0)
}

/// Bir alt sürecin ve onun başlattığı tüm alt süreçlerin (yt-dlp → deno, ffmpeg) topluca öldürülmesi.
pub struct ProcessTree {
    pid: Option<u32>,
}

impl ProcessTree {
    /// `child` az önce başlatılmış olmalıdır.
    pub fn attach(child: &tokio::process::Child) -> ProcessTree {
        {
            ProcessTree { pid: child.id() }
        }
    }

    pub fn kill(&self) {
        if let Some(pid) = self.pid {
            unsafe {
                libc::kill(-(pid as i32), libc::SIGTERM);
            }
        }
    }
}

/// Runs a command in its own process group with a deadline. If the deadline passes, or the caller
/// drops the future (request cancelled), the whole group (yt-dlp → ffmpeg, deno) is killed.
pub async fn run_group(mut cmd: tokio::process::Command, timeout: std::time::Duration) -> Result<std::process::Output, String> {
    struct Guard(Option<u32>);
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(pid) = self.0 {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
        }
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env("PYTHONIOENCODING", "utf-8")
        .kill_on_drop(true);
    isolate_command(&mut cmd);
    let child = cmd.spawn().map_err(|e| format!("process start failed: {e}"))?;
    let mut guard = Guard(child.id());
    let out = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| format!("timed out after {}s", timeout.as_secs()))?
        .map_err(|e| e.to_string())?;
    guard.0 = None;
    Ok(out)
}

// ───────────────────────────── Kabuk işlemleri ─────────────────────────────

fn quiet(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::process::Stdio;
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd
}

pub fn open_path(path: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new("xdg-open");
    quiet(cmd.arg(path)).spawn().map(|_| ()).map_err(|e| format!("açılamadı: {e}"))
}

pub fn reveal_path(path: &Path) -> Result<(), String> {
    open_path(path.parent().unwrap_or(path))
}

/// Bilgisayarı uykuya alır.
pub fn suspend() -> bool {
    quiet(std::process::Command::new("systemctl").arg("suspend"))
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Bilgisayarı kapatır.
pub fn power_off() -> bool {
    quiet(std::process::Command::new("systemctl").arg("poweroff"))
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn locale_var(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positional_writes_do_not_depend_on_cursor() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f.bin");
        let f = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(true)
            .open(&p)
            .unwrap();
        preallocate(&f, 10).unwrap();
        write_all_at(&f, b"world", 5).unwrap();
        write_all_at(&f, b"hello", 0).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"helloworld");
    }

    #[test]
    fn free_space_is_reported() {
        let d = tempfile::tempdir().unwrap();
        assert!(free_space(d.path()).unwrap() > 0);
    }

    /// Üst süreç her saniye yeni bir alt süreç (ping / sleep) başlatıp dosyaya satır ekler. Ağaç
    /// öldürülünce hem üst süreç hem alt süreçler ölmeli; dosya artık büyümemeli.
    #[tokio::test]
    async fn killing_the_tree_stops_grandchildren_too() {
        let d = tempfile::tempdir().unwrap();
        let marker = d.path().join("marker.txt");
        let mut cmd = {
            let mut c = tokio::process::Command::new("sh");
            c.args([
                "-c",
                &format!("(while true; do echo x >> '{}'; sleep 1; done) & wait", marker.display()),
            ]);
            c
        };
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        isolate_command(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        let tree = ProcessTree::attach(&child);

        let size = || std::fs::metadata(&marker).map(|m| m.len()).unwrap_or(0);
        tokio::time::sleep(std::time::Duration::from_millis(3500)).await;
        assert!(size() > 0, "döngü çalışmıyor; test geçersiz");

        tree.kill();
        let status = tokio::time::timeout(std::time::Duration::from_secs(5), child.wait())
            .await
            .expect("üst süreç ölmedi")
            .unwrap();
        assert!(!status.success());
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await; // yazılmakta olan son satır bitsin
        let after_kill = size();
        tokio::time::sleep(std::time::Duration::from_millis(3000)).await;
        assert_eq!(size(), after_kill, "ağaç öldürüldü ama alt süreçler yazmaya devam ediyor");
    }

    #[test]
    fn exe_names() {
        assert_eq!(exe_name("yt-dlp"), "yt-dlp");
    }

    #[test]
    fn executable_detection() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(exe_name("tool"));
        assert!(!is_executable(&p));
        std::fs::write(&p, b"x").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(is_executable(&p));
    }
}
