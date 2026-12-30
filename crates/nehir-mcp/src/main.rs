//! Nehir MCP Server & CLI installer.
//!
//! IMPORTANT: All logs are routed exclusively to `stderr` so `stdout` stays clean JSON-RPC.

mod params;
mod server;

use clap::{Parser, Subcommand};
use nehir_core::agent_store::AgentStore;
use nehir_core::browser::BrowserPool;
use nehir_core::manager::Manager;
use nehir_core::mcp_cfg::{self, AgentTarget, Scope};
use nehir_core::security::PathPolicy;
use nehir_core::settings::{Paths, Settings};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};
use rmcp::ServiceExt;
use server::NehirMcp;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "nehir-mcp", version, about = "Nehir MCP Server — media collector, image downloader, screenshot & FFmpeg toolkit")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Start the MCP server (stdio by default, or Streamable HTTP with --http).
    Serve {
        /// Additional authorized directory for reads/writes (repeatable).
        #[arg(long = "allow-dir")]
        allow_dirs: Vec<PathBuf>,
        /// Explicitly allow localhost/loopback URLs (disabled by default for SSRF safety).
        #[arg(long)]
        allow_localhost: bool,
        /// Optional loopback Streamable HTTP bind address (e.g. 127.0.0.1:48214).
        #[arg(long)]
        http: Option<String>,
        /// Bearer token required for --http mode (auto-generated if omitted).
        #[arg(long)]
        token: Option<String>,
        /// Override client agent name logged in history.
        #[arg(long)]
        agent: Option<String>,
        /// Seconds before closing idle headless Chromium (default 60).
        #[arg(long, default_value_t = 60)]
        idle_browser_secs: u64,
    },
    /// Register Nehir MCP with an AI agent (claude, codex, agy, gemini, or all).
    Install {
        target: String,
        #[arg(long, default_value = "user")]
        scope: String,
        #[arg(long = "allow-dir")]
        allow_dirs: Vec<PathBuf>,
    },
    /// Remove Nehir MCP from an AI agent (claude, codex, agy, gemini, or all).
    Uninstall {
        target: String,
        #[arg(long, default_value = "user")]
        scope: String,
    },
    /// Show connection status for supported agents.
    Status {
        #[arg(long)]
        json: bool,
        #[arg(long, default_value = "user")]
        scope: String,
    },
    /// Diagnose dependencies (yt-dlp, ffmpeg, ffprobe, deno, chromium) and allowed dirs.
    Doctor {
        #[arg(long)]
        json: bool,
    },
    /// Print generic MCP configuration snippet (json or toml).
    PrintConfig {
        #[arg(default_value = "json")]
        format: String,
        #[arg(long = "allow-dir")]
        allow_dirs: Vec<PathBuf>,
    },
}

fn load_settings_and_paths() -> (Paths, Settings) {
    let base = Paths::default_dirs();
    let settings: Settings = nehir_core::settings::read_state::<Settings>(&base.settings_file())
        .unwrap_or_default()
        .sanitized();
    (base, settings)
}

fn resolve_targets(raw: &str) -> Result<Vec<AgentTarget>, String> {
    if raw.eq_ignore_ascii_case("all") {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let st = mcp_cfg::status_report(&home, Scope::User, None);
        let installed: Vec<AgentTarget> = st
            .into_iter()
            .filter(|s| s.cli_installed)
            .filter_map(|s| AgentTarget::parse(&s.agent))
            .collect();
        if installed.is_empty() {
            Ok(AgentTarget::ALL.to_vec())
        } else {
            Ok(installed)
        }
    } else {
        AgentTarget::parse(raw)
            .map(|t| vec![t])
            .ok_or_else(|| format!("unknown agent '{raw}' (expected: claude, codex, agy, gemini, or all)"))
    }
}

fn collect_env_allow_dirs() -> Vec<PathBuf> {
    std::env::var_os("NEHIR_MCP_ALLOWED_DIRS")
        .map(|v| std::env::split_paths(&v).filter(|p| !p.as_os_str().is_empty()).collect())
        .unwrap_or_default()
}

fn build_mcp_server(
    base_paths: Paths,
    settings: Settings,
    allow_dirs: Vec<PathBuf>,
    allow_localhost: bool,
    agent: Option<String>,
    idle_browser_secs: u64,
) -> Result<NehirMcp, String> {
    let mut all_dirs = allow_dirs;
    all_dirs.extend(collect_env_allow_dirs());
    let policy = PathPolicy::from_settings(&settings, &all_dirs);

    // Keep MCP manager state strictly isolated from GUI downloads.json and browser cookies.
    let mcp_paths = Paths {
        config_dir: base_paths.config_dir.clone(),
        data_dir: base_paths.mcp_dir(),
    };
    let manager = Manager::try_new(mcp_paths)?;
    let store = AgentStore::new(base_paths.clone());
    let browser = BrowserPool::new(settings.chromium_path.clone(), Duration::from_secs(idle_browser_secs.max(5)));

    Ok(NehirMcp::new(manager, store, base_paths, policy, browser, allow_localhost, agent))
}

async fn run_http_server(
    addr_str: &str,
    token: String,
    base_paths: Paths,
    settings: Settings,
    allow_dirs: Vec<PathBuf>,
    allow_localhost: bool,
    agent: Option<String>,
    idle_browser_secs: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let addr: SocketAddr = addr_str.parse()?;
    if !addr.ip().is_loopback() {
        return Err("refusing to bind MCP HTTP server to non-loopback address".into());
    }
    let server = build_mcp_server(base_paths, settings, allow_dirs, allow_localhost, agent, idle_browser_secs)?;
    let server_for_shutdown = server.clone();
    let expected_auth = format!("Bearer {token}");

    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default(),
    );

    let expected_auth = Arc::new(expected_auth);
    let auth_layer = axum::middleware::from_fn(move |req: axum::extract::Request, next: axum::middleware::Next| {
        let exp = expected_auth.clone();
        async move {
            let auth = req
                .headers()
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if auth != exp.as_str() {
                return axum::response::Response::builder()
                    .status(axum::http::StatusCode::UNAUTHORIZED)
                    .body(axum::body::Body::from("unauthorized"))
                    .unwrap();
            }
            next.run(req).await
        }
    });

    let app = axum::Router::new()
        .nest_service("/mcp", service)
        .layer(auth_layer);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    eprintln!("Nehir MCP Streamable HTTP listening on http://{addr}/mcp");
    eprintln!("Authorization: Bearer {token}");

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            server_for_shutdown.browser.shutdown().await;
            let _ = server_for_shutdown.manager.shutdown().await;
        })
        .await?;
    Ok(())
}

#[tokio::main]
async fn main() {
    // Route logs strictly to stderr so MCP stdio JSON-RPC on stdout is never corrupted.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()))
        .init();

    let cli = Cli::parse();
    let (base_paths, settings) = load_settings_and_paths();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let cwd = std::env::current_dir().ok();
    let mcp_bin = mcp_cfg::locate_nehir_mcp_binary().to_string_lossy().into_owned();

    let cmd = cli.cmd.unwrap_or(Cmd::Serve {
        allow_dirs: Vec::new(),
        allow_localhost: false,
        http: None,
        token: None,
        agent: None,
        idle_browser_secs: 60,
    });

    match cmd {
        Cmd::Serve { allow_dirs, allow_localhost, http, token, agent, idle_browser_secs } => {
            if let Some(addr) = http {
                let tok = token.unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
                if let Err(e) = run_http_server(&addr, tok, base_paths, settings, allow_dirs, allow_localhost, agent, idle_browser_secs).await {
                    eprintln!("nehir-mcp HTTP error: {e}");
                    std::process::exit(1);
                }
            } else {
                let server = match build_mcp_server(base_paths, settings, allow_dirs, allow_localhost, agent, idle_browser_secs) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("nehir-mcp init error: {e}");
                        std::process::exit(1);
                    }
                };
                let shutdown_browser = server.browser.clone();
                let shutdown_mgr = server.manager.clone();
                match server.serve(rmcp::transport::stdio()).await {
                    Ok(running) => {
                        let _ = running.waiting().await;
                    }
                    Err(e) => {
                        eprintln!("nehir-mcp stdio error: {e}");
                        std::process::exit(1);
                    }
                }
                shutdown_browser.shutdown().await;
                let _ = shutdown_mgr.shutdown().await;
            }
        }
        Cmd::Install { target, scope, allow_dirs } => {
            let targets = match resolve_targets(&target) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            let sc = Scope::parse(&scope);
            let mut args = Vec::new();
            for d in allow_dirs {
                args.push("--allow-dir".to_string());
                args.push(d.to_string_lossy().into_owned());
            }
            let mut failed = false;
            for t in targets {
                let r = mcp_cfg::install_agent(t, &home, sc, cwd.as_deref(), &mcp_bin, &args, true);
                if r.ok {
                    println!("✓ {} ({}) → {}", r.display_name, r.method, r.config_path.display());
                } else {
                    failed = true;
                    eprintln!("✗ {} → {}", r.display_name, r.message.unwrap_or_default());
                }
            }
            if failed {
                std::process::exit(1);
            }
        }
        Cmd::Uninstall { target, scope } => {
            let targets = match resolve_targets(&target) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            let sc = Scope::parse(&scope);
            for t in targets {
                let r = mcp_cfg::uninstall_agent(t, &home, sc, cwd.as_deref(), true);
                if r.ok {
                    println!("✓ {} ({})", r.display_name, r.method);
                } else {
                    eprintln!("✗ {} → {}", r.display_name, r.message.unwrap_or_default());
                }
            }
        }
        Cmd::Status { json, scope } => {
            let report = mcp_cfg::status_report(&home, Scope::parse(&scope), cwd.as_deref());
            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
            } else {
                for s in report {
                    let cli = if s.cli_installed { "CLI ✓" } else { "CLI —" };
                    let cfg = if s.configured { "MCP ✓" } else { "MCP —" };
                    println!("{:<28} {}  {}  ({})", s.display_name, cli, cfg, s.config_path.display());
                }
            }
        }
        Cmd::Doctor { json } => {
            let report = mcp_cfg::doctor(&base_paths, &settings, &home);
            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
            } else {
                println!("nehir-mcp: {}", report.nehir_mcp_path.display());
                println!("\nTools:");
                for t in &report.tools {
                    println!(
                        "  {} {:<10} {}",
                        if t.ok { "✓" } else { "✗" },
                        t.name,
                        t.version.as_deref().unwrap_or("missing")
                    );
                }
                println!("\nAgents:");
                for a in &report.agents {
                    println!(
                        "  {} {:<26} CLI: {}",
                        if a.configured { "✓" } else { "—" },
                        a.display_name,
                        if a.cli_installed { "installed" } else { "missing" }
                    );
                }
                println!("\nAllowed directories:");
                for d in &report.allowed_dirs {
                    println!("  • {}", d.display());
                }
            }
        }
        Cmd::PrintConfig { format, allow_dirs } => {
            let mut args = Vec::new();
            for d in allow_dirs {
                args.push("--allow-dir".to_string());
                args.push(d.to_string_lossy().into_owned());
            }
            print!("{}", mcp_cfg::print_config(&format, &mcp_bin, &args));
        }
    }
}
