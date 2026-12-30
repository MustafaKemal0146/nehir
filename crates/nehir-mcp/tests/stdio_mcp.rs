use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stdio_mcp_protocol_tools_cache_and_sandbox() {
    use axum::{response::Html, routing::get, Router};

    let mut png_buf = std::io::Cursor::new(Vec::new());
    let img = image::RgbaImage::from_pixel(160, 90, image::Rgba([20, 120, 220, 255]));
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut png_buf, image::ImageFormat::Png)
        .unwrap();
    let png_bytes = png_buf.into_inner();
    let png_clone = png_bytes.clone();

    let app = Router::new()
        .route(
            "/",
            get(|| async {
                Html(
                    r#"<!doctype html><html><head><title>Integration Test Page</title>
                    <meta name="description" content="Sample tech launch"></head>
                    <body><h1>Launch</h1><img src="/hero.png" alt="Hero"><video src="/demo.mp4"></video></body></html>"#,
                )
            }),
        )
        .route(
            "/hero.png",
            get(move || {
                let b = png_clone.clone();
                async move { ([(axum::http::header::CONTENT_TYPE, "image/png")], b) }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let srv = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let tmp = tempfile::tempdir().unwrap();
    let out_dir = tmp.path().join("project");
    let data_dir = tmp.path().join("data");
    let cfg_dir = tmp.path().join("cfg");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&cfg_dir).unwrap();

    let bin = env!("CARGO_BIN_EXE_nehir-mcp");
    let mut child = Command::new(bin)
        .args(["serve", "--allow-dir", out_dir.to_str().unwrap(), "--allow-localhost"])
        .env("XDG_DATA_HOME", &data_dir)
        .env("XDG_CONFIG_HOME", &cfg_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    let mut rpc = |msg: Value| -> Option<Value> {
        writeln!(stdin, "{}", serde_json::to_string(&msg).unwrap()).unwrap();
        stdin.flush().unwrap();
        if msg.get("id").is_some() {
            let mut line = String::new();
            stdout.read_line(&mut line).unwrap();
            Some(serde_json::from_str(&line).unwrap())
        } else {
            None
        }
    };

    let init = rpc(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "integration-agent", "version": "1.2.3" }
        }
    }))
    .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "nehir-mcp");

    rpc(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));

    let tools = rpc(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
    let tool_arr = tools["result"]["tools"].as_array().unwrap();
    assert_eq!(tool_arr.len(), 20);

    let prompts = rpc(json!({ "jsonrpc": "2.0", "id": 3, "method": "prompts/list" })).unwrap();
    assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 2);

    let url = format!("http://127.0.0.1:{port}/");
    let collected = rpc(json!({
        "jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": { "name": "collect_page_media", "arguments": { "url": url, "verify_resolution": true } }
    }))
    .unwrap();
    let c_body: Value = serde_json::from_str(collected["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(c_body["ok"], true);
    assert_eq!(c_body["title"], "Integration Test Page");
    assert_eq!(c_body["images"].as_array().unwrap().len(), 1);
    assert_eq!(c_body["videos"].as_array().unwrap().len(), 1);

    let img_url = format!("http://127.0.0.1:{port}/hero.png");
    let dl1 = rpc(json!({
        "jsonrpc": "2.0", "id": 5, "method": "tools/call",
        "params": {
            "name": "download_image",
            "arguments": { "url": img_url, "output_dir": out_dir, "write_manifest": true }
        }
    }))
    .unwrap();
    let d1: Value = serde_json::from_str(dl1["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(d1["ok"], true);
    assert_eq!(d1["cached"], false);
    assert_eq!(d1["width"], 160);
    assert_eq!(d1["height"], 90);
    assert!(out_dir.join("nehir-manifest.json").is_file());

    // Cache hit on repeat call
    let dl2 = rpc(json!({
        "jsonrpc": "2.0", "id": 6, "method": "tools/call",
        "params": { "name": "download_image", "arguments": { "url": img_url, "output_dir": out_dir } }
    }))
    .unwrap();
    let d2: Value = serde_json::from_str(dl2["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(d2["ok"], true);
    assert_eq!(d2["cached"], true);

    // Sandbox rejection outside allowed dirs
    let blocked = rpc(json!({
        "jsonrpc": "2.0", "id": 7, "method": "tools/call",
        "params": { "name": "download_image", "arguments": { "url": img_url, "output_dir": "/tmp" } }
    }))
    .unwrap();
    assert_eq!(blocked["result"]["isError"], true);

    // History records client identity
    let hist = rpc(json!({
        "jsonrpc": "2.0", "id": 8, "method": "tools/call",
        "params": { "name": "list_downloads", "arguments": { "limit": 10 } }
    }))
    .unwrap();
    let h: Value = serde_json::from_str(hist["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(h["items"][0]["agent_name"], "integration-agent");

    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
    srv.abort();
}
