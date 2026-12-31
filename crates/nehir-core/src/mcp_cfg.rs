//! MCP client configuration installer, uninstaller, status checker, and doctor diagnostics.
//!
//! Supports: Claude Code (`claude`), OpenAI Codex CLI (`codex`),
//! Google Antigravity CLI (`agy`), and Gemini CLI (`gemini`).
//! Preserves existing configuration entries and comments, creates `.bak` backups before
//! direct edits, and prefers each agent's official CLI when available.

use crate::platform::{exe_name, is_executable};
use crate::settings::{write_atomic, Paths, Settings};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const SERVER_NAME: &str = "nehir";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentTarget {
    Claude,
    Codex,
    Agy,
    Gemini,
}

impl AgentTarget {
    pub const ALL: [AgentTarget; 4] = [
        AgentTarget::Claude,
        AgentTarget::Codex,
        AgentTarget::Agy,
        AgentTarget::Gemini,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "claude" | "claude-code" => Some(Self::Claude),
            "codex" | "openai-codex" => Some(Self::Codex),
            "agy" | "antigravity" => Some(Self::Agy),
            "gemini" | "gemini-cli" => Some(Self::Gemini),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Agy => "agy",
            Self::Gemini => "gemini",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "OpenAI Codex CLI",
            Self::Agy => "Google Antigravity (agy)",
            Self::Gemini => "Gemini CLI",
        }
    }

    pub fn cli_name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Agy => "agy",
            Self::Gemini => "gemini",
        }
    }

    pub fn config_path(self, home: &Path, scope: Scope, project_dir: Option<&Path>) -> PathBuf {
        let proj = project_dir.unwrap_or(home);
        match (self, scope) {
            (Self::Claude, Scope::User) => home.join(".claude.json"),
            (Self::Claude, Scope::Project) => proj.join(".mcp.json"),
            (Self::Codex, Scope::User) => home.join(".codex").join("config.toml"),
            (Self::Codex, Scope::Project) => proj.join(".codex").join("config.toml"),
            (Self::Agy, Scope::User) => home.join(".gemini").join("config").join("mcp_config.json"),
            (Self::Agy, Scope::Project) => proj.join(".agents").join("mcp_config.json"),
            (Self::Gemini, Scope::User) => home.join(".gemini").join("settings.json"),
            (Self::Gemini, Scope::Project) => proj.join(".gemini").join("settings.json"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    User,
    Project,
}

impl Scope {
    pub fn parse(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("project") {
            Self::Project
        } else {
            Self::User
        }
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let bin = exe_name(name);
    let path_env = std::env::var_os("PATH")?;
    std::env::split_paths(&path_env).map(|d| d.join(&bin)).find(|p| is_executable(p))
}

pub fn locate_nehir_mcp_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        let file = exe.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if file == exe_name("nehir-mcp") {
            return exe;
        }
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(exe_name("nehir-mcp"));
            if is_executable(&sibling) {
                return sibling;
            }
        }
    }
    for abs in ["/usr/bin/nehir-mcp", "/usr/lib/nehir/nehir-mcp", "/usr/local/bin/nehir-mcp"] {
        let p = PathBuf::from(abs);
        if is_executable(&p) {
            return p;
        }
    }
    find_in_path("nehir-mcp").unwrap_or_else(|| PathBuf::from("nehir-mcp"))
}

fn backup_file(path: &Path) {
    if path.is_file() {
        let bak = path.with_extension(format!(
            "{}.bak",
            path.extension().and_then(|e| e.to_str()).unwrap_or("cfg")
        ));
        let _ = std::fs::copy(path, bak);
    }
}

fn is_configured_in_json(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return false };
    val.get("mcpServers")
        .and_then(|m| m.as_object())
        .map(|m| m.contains_key(SERVER_NAME))
        .unwrap_or(false)
}

fn is_configured_in_toml(path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(path) else { return false };
    let Ok(doc) = raw.parse::<toml_edit::DocumentMut>() else { return false };
    doc.get("mcp_servers")
        .and_then(|t| t.as_table())
        .map(|t| t.contains_key(SERVER_NAME))
        .unwrap_or(false)
}

fn upsert_json_config(path: &Path, command: &str, args: &[String]) -> Result<(), String> {
    let mut root: serde_json::Value = match std::fs::read(path) {
        Ok(bytes) => {
            if bytes.iter().all(|b| b.is_ascii_whitespace()) {
                serde_json::json!({})
            } else {
                serde_json::from_slice(&bytes).map_err(|e| format!("invalid JSON in {}: {e}", path.display()))?
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let obj = root
        .as_object_mut()
        .ok_or_else(|| format!("{} root must be a JSON object", path.display()))?;
    let servers = obj
        .entry("mcpServers".to_string())
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()
        .ok_or_else(|| format!("mcpServers in {} must be an object", path.display()))?;
    // Keep keys the user added to our entry (env, timeouts).
    let entry = servers.entry(SERVER_NAME.to_string()).or_insert_with(|| serde_json::json!({}));
    if !entry.is_object() {
        *entry = serde_json::json!({});
    }
    entry["command"] = command.into();
    entry["args"] = args.into();
    backup_file(path);
    let data = serde_json::to_vec_pretty(&root).map_err(|e| e.to_string())?;
    write_config(path, &data)
}

/// Writes through a symlinked config (dotfile managers) instead of replacing the link.
fn write_config(path: &Path, data: &[u8]) -> Result<(), String> {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    write_atomic(&real, data, 0o600).map_err(|e| format!("{}: {e}", real.display()))
}

fn remove_json_config(path: &Path) -> Result<bool, String> {
    if !path.is_file() {
        return Ok(false);
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(false);
    }
    let mut root: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("invalid JSON in {}: {e}", path.display()))?;
    let removed = root
        .get_mut("mcpServers")
        .and_then(|v| v.as_object_mut())
        .map(|m| m.remove(SERVER_NAME).is_some())
        .unwrap_or(false);
    if removed {
        backup_file(path);
        let data = serde_json::to_vec_pretty(&root).map_err(|e| e.to_string())?;
        write_config(path, &data)?;
    }
    Ok(removed)
}

fn upsert_toml_config(path: &Path, command: &str, args: &[String]) -> Result<(), String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut doc = raw
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| format!("invalid TOML in {}: {e}", path.display()))?;
    if !doc.contains_key("mcp_servers") {
        doc.insert("mcp_servers", toml_edit::Item::Table(toml_edit::Table::new()));
    }
    let servers = doc["mcp_servers"]
        .as_table_mut()
        .ok_or_else(|| format!("mcp_servers in {} must be a table", path.display()))?;
    let entry = servers
        .entry(SERVER_NAME)
        .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()))
        .as_table_mut()
        .ok_or_else(|| format!("mcp_servers.{SERVER_NAME} in {} must be a table", path.display()))?;
    entry.insert("command", toml_edit::value(command));
    let mut arr = toml_edit::Array::new();
    for a in args {
        arr.push(a.as_str());
    }
    entry.insert("args", toml_edit::value(arr));
    // Downloads and video work outlast Codex's short default tool timeout.
    if !entry.contains_key("tool_timeout_sec") {
        entry.insert("tool_timeout_sec", toml_edit::value(900));
    }

    backup_file(path);
    write_config(path, doc.to_string().as_bytes())
}

fn remove_toml_config(path: &Path) -> Result<bool, String> {
    if !path.is_file() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut doc = raw
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| format!("invalid TOML in {}: {e}", path.display()))?;
    let removed = doc
        .get_mut("mcp_servers")
        .and_then(|v| v.as_table_mut())
        .map(|t| t.remove(SERVER_NAME).is_some())
        .unwrap_or(false);
    if removed {
        backup_file(path);
        write_config(path, doc.to_string().as_bytes())?;
    }
    Ok(removed)
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallResult {
    pub agent: String,
    pub display_name: String,
    pub ok: bool,
    pub method: String,
    pub config_path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Installs Nehir MCP for an agent. Tries official CLI first (when `use_cli` is true and CLI exists),
/// then falls back to safe atomic config file editing with `.bak` backup.
pub fn install_agent(
    target: AgentTarget,
    home: &Path,
    scope: Scope,
    project_dir: Option<&Path>,
    command: &str,
    args: &[String],
    use_cli: bool,
) -> InstallResult {
    let cfg_path = target.config_path(home, scope, project_dir);
    // Codex is edited directly (its CLI has no scope or timeout options); `agy` has no scope flag.
    let cli_supports = match target {
        AgentTarget::Codex => false,
        AgentTarget::Agy => scope == Scope::User,
        AgentTarget::Claude | AgentTarget::Gemini => true,
    };
    if use_cli && cli_supports {
        if let Some(cli_path) = find_in_path(target.cli_name()) {
            let mut cmd = Command::new(&cli_path);
            match target {
                AgentTarget::Claude => {
                    let sc = if scope == Scope::Project { "project" } else { "user" };
                    cmd.args(["mcp", "add", "-s", sc, SERVER_NAME, "--", command]);
                    cmd.args(args);
                }
                AgentTarget::Codex => {
                    cmd.args(["mcp", "add", SERVER_NAME, "--", command]);
                    cmd.args(args);
                }
                AgentTarget::Agy => {
                    cmd.args(["mcp", "add", SERVER_NAME]);
                    if !args.is_empty() {
                        cmd.arg("--");
                    }
                    cmd.arg(command);
                    cmd.args(args);
                }
                AgentTarget::Gemini => {
                    let sc = if scope == Scope::Project { "project" } else { "user" };
                    cmd.args(["mcp", "add", "-s", sc, SERVER_NAME, command]);
                    cmd.args(args);
                }
            }
            if let Some(pd) = project_dir {
                cmd.current_dir(pd);
            }
            // Note: for claude/codex/agy, if server already exists some CLIs fail until removed.
            if let Ok(out) = cmd.output() {
                if out.status.success() {
                    return InstallResult {
                        agent: target.id().into(),
                        display_name: target.display_name().into(),
                        ok: true,
                        method: format!("{} mcp add", target.cli_name()),
                        config_path: cfg_path,
                        message: None,
                    };
                }
            }
        }
    }

    let file_res = match target {
        AgentTarget::Codex => upsert_toml_config(&cfg_path, command, args),
        _ => upsert_json_config(&cfg_path, command, args),
    };
    match file_res {
        Ok(()) => InstallResult {
            agent: target.id().into(),
            display_name: target.display_name().into(),
            ok: true,
            method: "config_file".into(),
            config_path: cfg_path,
            message: None,
        },
        Err(e) => InstallResult {
            agent: target.id().into(),
            display_name: target.display_name().into(),
            ok: false,
            method: "config_file".into(),
            config_path: cfg_path,
            message: Some(e),
        },
    }
}

pub fn uninstall_agent(
    target: AgentTarget,
    home: &Path,
    scope: Scope,
    project_dir: Option<&Path>,
    use_cli: bool,
) -> InstallResult {
    let cfg_path = target.config_path(home, scope, project_dir);
    // Only Claude and Gemini CLIs accept a scope; the file edit below covers the others exactly.
    if use_cli && matches!(target, AgentTarget::Claude | AgentTarget::Gemini) {
        if let Some(cli_path) = find_in_path(target.cli_name()) {
            let mut cmd = Command::new(&cli_path);
            match target {
                AgentTarget::Claude => {
                    let sc = if scope == Scope::Project { "project" } else { "user" };
                    cmd.args(["mcp", "remove", "-s", sc, SERVER_NAME]);
                }
                AgentTarget::Codex => {
                    cmd.args(["mcp", "remove", SERVER_NAME]);
                }
                AgentTarget::Agy => {
                    cmd.args(["mcp", "remove", SERVER_NAME]);
                }
                AgentTarget::Gemini => {
                    let sc = if scope == Scope::Project { "project" } else { "user" };
                    cmd.args(["mcp", "remove", "-s", sc, SERVER_NAME]);
                }
            }
            if let Some(pd) = project_dir {
                cmd.current_dir(pd);
            }
            let _ = cmd.output();
        }
    }

    let file_res = match target {
        AgentTarget::Codex => remove_toml_config(&cfg_path),
        _ => remove_json_config(&cfg_path),
    };
    match file_res {
        Ok(removed) => InstallResult {
            agent: target.id().into(),
            display_name: target.display_name().into(),
            ok: true,
            method: if removed { "removed".into() } else { "not_configured".into() },
            config_path: cfg_path,
            message: None,
        },
        Err(e) => InstallResult {
            agent: target.id().into(),
            display_name: target.display_name().into(),
            ok: false,
            method: "config_file".into(),
            config_path: cfg_path,
            message: Some(e),
        },
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentStatus {
    pub agent: String,
    pub display_name: String,
    pub cli_installed: bool,
    pub configured: bool,
    pub config_path: PathBuf,
}

pub fn status_report(home: &Path, scope: Scope, project_dir: Option<&Path>) -> Vec<AgentStatus> {
    AgentTarget::ALL
        .iter()
        .map(|&t| {
            let path = t.config_path(home, scope, project_dir);
            let configured = match t {
                AgentTarget::Codex => is_configured_in_toml(&path),
                _ => is_configured_in_json(&path),
            };
            AgentStatus {
                agent: t.id().into(),
                display_name: t.display_name().into(),
                cli_installed: find_in_path(t.cli_name()).is_some(),
                configured,
                config_path: path,
            }
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolCheck {
    pub name: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub nehir_mcp_path: PathBuf,
    pub tools: Vec<ToolCheck>,
    pub agents: Vec<AgentStatus>,
    pub allowed_dirs: Vec<PathBuf>,
}

fn tool_version(path: &Path, flag: &str) -> Option<String> {
    let out = Command::new(path).arg(flag).output().ok()?;
    let txt = if out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stderr).into_owned()
    } else {
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    txt.lines().next().map(|l| l.trim().chars().take(80).collect())
}

pub fn doctor(paths: &Paths, settings: &Settings, home: &Path) -> DoctorReport {
    let ytdlp = crate::video::locate_ytdlp(&settings.ytdlp_path, paths);
    let ffmpeg = crate::video::locate_ffmpeg(paths);
    let ffprobe = crate::media::locate_ffprobe(paths);
    let deno = crate::video::locate_deno(paths);
    let chromium = crate::browser::locate_chromium(&settings.chromium_path);

    let mk = |name: &str, p: Option<PathBuf>, flag: &str| ToolCheck {
        name: name.into(),
        ok: p.is_some(),
        version: p.as_deref().and_then(|x| tool_version(x, flag)),
        path: p,
    };

    let mut allowed = vec![settings.download_dir.clone()];
    allowed.extend(settings.mcp_allowed_dirs.iter().cloned());

    DoctorReport {
        nehir_mcp_path: locate_nehir_mcp_binary(),
        tools: vec![
            mk("yt-dlp", ytdlp, "--version"),
            mk("ffmpeg", ffmpeg, "-version"),
            mk("ffprobe", ffprobe, "-version"),
            mk("deno", deno, "--version"),
            mk("chromium", chromium, "--version"),
        ],
        agents: status_report(home, Scope::User, None),
        allowed_dirs: allowed,
    }
}

pub fn print_config(format: &str, command: &str, args: &[String]) -> String {
    if format.eq_ignore_ascii_case("toml") {
        let arr = args
            .iter()
            .map(|a| format!("{a:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("[mcp_servers.{SERVER_NAME}]\ncommand = {command:?}\nargs = [{arr}]\n")
    } else {
        serde_json::to_string_pretty(&serde_json::json!({
            "mcpServers": {
                SERVER_NAME: {
                    "command": command,
                    "args": args,
                }
            }
        }))
        .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_and_toml_install_preserve_existing_entries_and_comments() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();

        // Pre-populate Claude config with another MCP server and custom field
        let claude_path = AgentTarget::Claude.config_path(home, Scope::User, None);
        std::fs::write(
            &claude_path,
            r#"{"theme":"dark","mcpServers":{"other":{"command":"echo","args":["hi"]}}}"#,
        )
        .unwrap();

        let r = install_agent(AgentTarget::Claude, home, Scope::User, None, "/usr/bin/nehir-mcp", &[], false);
        assert!(r.ok);
        let parsed: serde_json::Value = serde_json::from_slice(&std::fs::read(&claude_path).unwrap()).unwrap();
        assert_eq!(parsed["theme"], "dark");
        assert!(parsed["mcpServers"]["other"].is_object());
        assert_eq!(parsed["mcpServers"]["nehir"]["command"], "/usr/bin/nehir-mcp");

        // Pre-populate Codex TOML with comment & existing server
        let codex_path = AgentTarget::Codex.config_path(home, Scope::User, None);
        std::fs::create_dir_all(codex_path.parent().unwrap()).unwrap();
        std::fs::write(
            &codex_path,
            "# User comment\nmodel = \"o3\"\n\n[mcp_servers.existing]\ncommand = \"node\"\n",
        )
        .unwrap();
        let rc = install_agent(AgentTarget::Codex, home, Scope::User, None, "/usr/bin/nehir-mcp", &["--allow-dir".into(), "/tmp".into()], false);
        assert!(rc.ok);
        let toml_txt = std::fs::read_to_string(&codex_path).unwrap();
        assert!(toml_txt.contains("# User comment"));
        assert!(toml_txt.contains("[mcp_servers.existing]"));
        assert!(toml_txt.contains("[mcp_servers.nehir]"));

        // Install Agy and Gemini
        assert!(install_agent(AgentTarget::Agy, home, Scope::User, None, "/usr/bin/nehir-mcp", &[], false).ok);
        assert!(install_agent(AgentTarget::Gemini, home, Scope::User, None, "/usr/bin/nehir-mcp", &[], false).ok);

        let st = status_report(home, Scope::User, None);
        assert!(st.iter().all(|s| s.configured));

        // Uninstall preserves other servers
        assert!(uninstall_agent(AgentTarget::Claude, home, Scope::User, None, false).ok);
        let parsed2: serde_json::Value = serde_json::from_slice(&std::fs::read(&claude_path).unwrap()).unwrap();
        assert!(parsed2["mcpServers"]["other"].is_object());
        assert!(parsed2["mcpServers"]["nehir"].is_null());

        assert!(uninstall_agent(AgentTarget::Codex, home, Scope::User, None, false).ok);
        let toml_txt2 = std::fs::read_to_string(&codex_path).unwrap();
        assert!(toml_txt2.contains("# User comment"));
        assert!(toml_txt2.contains("[mcp_servers.existing]"));
        assert!(!toml_txt2.contains("[mcp_servers.nehir]"));
    }
}
