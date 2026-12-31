//! Regressions found in review, driven through the real binary over stdio.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Sandbox {
    tmp: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        for d in ["home", "data", "cfg", "Video Projeleri şğü İ"] {
            std::fs::create_dir_all(tmp.path().join(d)).unwrap();
        }
        Self { tmp }
    }
    fn path(&self, p: &str) -> PathBuf {
        self.tmp.path().join(p)
    }
    fn project(&self) -> PathBuf {
        self.path("Video Projeleri şğü İ")
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_nehir-mcp"));
        c.args(args)
            .env("HOME", self.path("home"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_CONFIG_HOME", self.path("cfg"));
        c
    }
    fn server(&self) -> Server {
        let project = self.project();
        let mut child = self
            .command(&["serve", "--allow-localhost", "--allow-dir", project.to_str().unwrap()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut s = Server { child, stdin: Some(stdin), stdout, next: 1 };
        s.request("initialize", json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}));
        s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        s
    }
}

struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Server {
    fn send(&mut self, msg: Value) {
        let w = self.stdin.as_mut().unwrap();
        writeln!(w, "{msg}").unwrap();
        w.flush().unwrap();
    }
    fn start(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }
    fn response(&mut self, id: u64) -> Value {
        loop {
            let mut line = String::new();
            assert!(self.stdout.read_line(&mut line).unwrap() > 0, "server closed stdout");
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == id {
                return v;
            }
        }
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.start(method, params);
        self.response(id)
    }
    /// Returns the tool's JSON body (or its error text).
    fn call(&mut self, name: &str, args: Value) -> Value {
        let r = self.request("tools/call", json!({"name": name, "arguments": args}));
        let text = r["result"]["content"][0]["text"].as_str().unwrap_or_default();
        serde_json::from_str(text).unwrap_or_else(|_| json!({"ok": false, "error": text}))
    }
    fn close(mut self) {
        drop(self.stdin.take());
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn png() -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    let img = image::RgbaImage::from_fn(64, 36, |x, y| image::Rgba([(x * 4) as u8, (y * 7) as u8, 90, 255]));
    image::DynamicImage::ImageRgba8(img).write_to(&mut buf, image::ImageFormat::Png).unwrap();
    buf.into_inner()
}

async fn web() -> u16 {
    use axum::{routing::get, Router};
    let body = png();
    let app = Router::new()
        .route("/hero.png", get(move || async move { ([(axum::http::header::CONTENT_TYPE, "image/png")], body) }))
        .route("/broken.png", get(|| async { axum::response::Html("<!doctype html><p>not found</p>") }))
        .route(
            "/slow.bin",
            get(|| async {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                "late"
            }),
        );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(l, app).await });
    port
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn print_config_with_allow_dir_starts_the_serve_subcommand() {
    let s = Sandbox::new();
    let out = s.command(&["print-config", "--allow-dir", "relative dir"]).current_dir(s.project()).output().unwrap();
    assert!(out.status.success());
    let cfg: Value = serde_json::from_slice(&out.stdout).unwrap();
    let args = cfg["mcpServers"]["nehir"]["args"].as_array().unwrap();
    assert_eq!(args[0], "serve");
    assert_eq!(args[1], "--allow-dir");
    assert_eq!(args[2], s.project().join("relative dir").to_str().unwrap());

    let none = s.command(&["print-config"]).output().unwrap();
    let cfg: Value = serde_json::from_slice(&none.stdout).unwrap();
    assert!(cfg["mcpServers"]["nehir"]["args"].as_array().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn cache_hit_lands_in_the_requested_folder() {
    let port = web().await;
    let s = Sandbox::new();
    let url = format!("http://127.0.0.1:{port}/hero.png");
    let (first, second) = (s.project().join("bölüm 1"), s.project().join("bölüm 2"));
    let mut srv = s.server();
    let a = srv.call("download_image", json!({"url": url, "output_dir": first}));
    assert_eq!(a["cached"], false, "{a}");
    let b = srv.call("download_image", json!({"url": url, "output_dir": second, "filename": "kapak görseli", "write_manifest": true}));
    assert_eq!(b["cached"], true, "{b}");
    let path = PathBuf::from(b["path"].as_str().unwrap());
    assert_eq!(path, second.join("kapak görseli.png"));
    assert!(path.is_file() && second.join("nehir-manifest.json").is_file());
    // Asking again must not pile up copies.
    let c = srv.call("download_image", json!({"url": url, "output_dir": second, "filename": "kapak görseli.png"}));
    assert_eq!(c["path"], b["path"]);
    // A modified source file is never served from the cache.
    std::fs::write(a["path"].as_str().unwrap(), b"edited").unwrap();
    let d = srv.call("download_image", json!({"url": url, "output_dir": s.project().join("3")}));
    assert_eq!(d["cached"], false, "{d}");

    let bad = srv.call("download_image", json!({"url": format!("http://127.0.0.1:{port}/broken.png"), "output_dir": first}));
    assert_eq!(bad["ok"], false);
    assert!(!first.join("broken.png").exists());
    srv.close();
}

#[tokio::test(flavor = "multi_thread")]
async fn parallel_servers_keep_history_and_gui_state() {
    let port = web().await;
    let s = Sandbox::new();
    // Desktop app state that the MCP server must not touch.
    std::fs::create_dir_all(s.path("cfg/nehir")).unwrap();
    std::fs::create_dir_all(s.path("data/nehir")).unwrap();
    let settings = br#"{"language":"tr","onboarded":true}"#;
    std::fs::write(s.path("cfg/nehir/settings.json"), settings).unwrap();
    std::fs::write(s.path("data/nehir/downloads.json"), "[]").unwrap();

    let mut one = s.server();
    let mut two = s.server();
    for (n, srv) in [&mut one, &mut two].into_iter().enumerate() {
        let r = srv.call(
            "download_file",
            json!({"url": format!("http://127.0.0.1:{port}/hero.png?n={n}"), "output_dir": s.project(), "filename": format!("dosya {n}.png"), "wait": false}),
        );
        assert_eq!(r["state"], "queued", "{r}");
        let id = r["task_id"].clone();
        let mut state = Value::Null;
        for _ in 0..100 {
            state = srv.call("get_download_status", json!({"task_id": id}));
            if state["state"] == "completed" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(state["state"], "completed", "{state}");
    }
    let history = one.call("list_downloads", json!({}));
    assert_eq!(history["count"], 2, "{history}");
    assert!(history["items"].as_array().unwrap().iter().all(|i| i["state"] == "completed"));
    one.close();
    two.close();

    assert_eq!(std::fs::read(s.path("cfg/nehir/settings.json")).unwrap(), settings);
    assert_eq!(std::fs::read(s.path("data/nehir/downloads.json")).unwrap(), b"[]");
    assert_eq!(std::fs::read_dir(s.path("data/nehir/mcp/sessions")).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_and_terminated_calls_are_cleaned_up() {
    let port = web().await;
    let s = Sandbox::new();
    let mut srv = s.server();
    let url = format!("http://127.0.0.1:{port}/slow.bin");
    let id = srv.start("tools/call", json!({"name": "download_file", "arguments": {"url": url, "output_dir": s.project()}}));
    std::thread::sleep(std::time::Duration::from_millis(600));
    srv.send(json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}}));
    std::thread::sleep(std::time::Duration::from_millis(900));
    let history = srv.call("list_downloads", json!({}));
    assert_eq!(history["items"][0]["state"], "cancelled", "{history}");

    // An agent that kills the server still leaves a truthful history and no session folder.
    let r = srv.call("download_file", json!({"url": format!("{url}?again"), "output_dir": s.project(), "wait": false}));
    assert_eq!(r["state"], "queued");
    Command::new("kill").arg(srv.child.id().to_string()).status().unwrap();
    assert!(srv.child.wait().unwrap().success());
    let history = read_json(&s.path("data/nehir/mcp/history.json"));
    assert!(history.to_string().contains("cancelled"));
    assert!(!history.to_string().contains("\"downloading\""), "{history}");
    assert_eq!(std::fs::read_dir(s.path("data/nehir/mcp/sessions")).unwrap().count(), 0);
}
