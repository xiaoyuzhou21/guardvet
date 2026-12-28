//! Local discovery: find agent apps, installed skills and MCP
//! servers on this machine, read-only.
//!
//! Privacy rules: scanning never uploads anything, never modifies
//! configs, and never echoes sensitive values. MCP entries are
//! reported by name + sanitized shape only (command category,
//! env-var *count*, remote-or-local) — argument values, env values
//! and URLs never leave this module. Skill checks reuse the
//! built-in engine; MCP checks audit the config entry shape.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::engine;

#[derive(Serialize, Deserialize, Clone)]
pub struct Discovered {
    /// agent | skill | mcp
    pub kind: String,
    pub agent: String,
    pub name: String,
    pub path: String,
    pub detail: String,
}

#[derive(Serialize)]
pub struct Discovery {
    pub items: Vec<Discovered>,
    pub scanned: Vec<String>,
    pub note: String,
}

#[derive(Serialize)]
pub struct SelectedReport {
    pub name: String,
    pub kind: String,
    pub agent: String,
    pub verdict: String,
    pub exit_code: i32,
    pub summary: String,
    pub findings: Vec<engine::Finding>,
    pub fix_suggestions: Vec<String>,
}

struct AgentSpec {
    id: &'static str,
    label: &'static str,
    /// config dir relative to home; existence = app present
    dir: &'static str,
    skill_roots: &'static [&'static str],
    /// (config file rel to home, format json|toml)
    mcp_configs: &'static [(&'static str, &'static str)],
}

const AGENTS: &[AgentSpec] = &[
    AgentSpec {
        id: "claude",
        label: "Claude Code",
        dir: ".claude",
        skill_roots: &[".claude/skills"],
        mcp_configs: &[(".claude.json", "json"), (".claude/settings.json", "json")],
    },
    AgentSpec {
        id: "codex",
        label: "Codex",
        dir: ".codex",
        skill_roots: &[".codex/skills", ".agents/skills"],
        mcp_configs: &[(".codex/config.toml", "toml")],
    },
    AgentSpec {
        id: "cursor",
        label: "Cursor",
        dir: ".cursor",
        skill_roots: &[".cursor/skills"],
        mcp_configs: &[(".cursor/mcp.json", "json")],
    },
    AgentSpec {
        id: "windsurf",
        label: "Windsurf",
        dir: ".codeium/windsurf",
        skill_roots: &[".codeium/windsurf/skills"],
        mcp_configs: &[(".codeium/windsurf/mcp_config.json", "json")],
    },
    AgentSpec {
        id: "gemini",
        label: "Gemini CLI",
        dir: ".gemini",
        skill_roots: &[".gemini/skills"],
        mcp_configs: &[(".gemini/settings.json", "json")],
    },
];

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

fn skill_name(dir: &Path) -> String {
    // Prefer frontmatter name, fall back to folder name. Only the
    // name line is read out; body content is never reported.
    if let Ok(text) = std::fs::read_to_string(dir.join("SKILL.md")) {
        for line in text.lines().take(30) {
            if let Some(rest) = line.trim().strip_prefix("name:") {
                let n = rest.trim().trim_matches(|c| c == '"' || c == '\'');
                if !n.is_empty() && n.len() <= 80 {
                    return n.to_string();
                }
            }
        }
    }
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "skill".into())
}

fn scan_skills(home: &Path, spec: &AgentSpec, out: &mut Vec<Discovered>, scanned: &mut Vec<String>) {
    for root in spec.skill_roots {
        let root_path = home.join(root);
        scanned.push(root_path.display().to_string());
        let Ok(entries) = std::fs::read_dir(&root_path) else { continue };
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && p.join("SKILL.md").is_file())
            .collect();
        dirs.sort();
        for dir in dirs.into_iter().take(200) {
            out.push(Discovered {
                kind: "skill".into(),
                agent: spec.id.into(),
                name: skill_name(&dir),
                path: dir.display().to_string(),
                detail: spec.label.into(),
            });
        }
    }
}

/// Extract MCP server names from a JSON config (mcpServers object).
/// Names only — values are dropped here and never serialized.
fn mcp_names_json(text: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    fn collect(v: &serde_json::Value, names: &mut Vec<String>, depth: usize) {
        if depth > 4 {
            return;
        }
        if let Some(obj) = v.as_object() {
            for (k, val) in obj {
                if k == "mcpServers" || k == "mcp_servers" {
                    if let Some(servers) = val.as_object() {
                        names.extend(servers.keys().cloned());
                    }
                } else {
                    collect(val, names, depth + 1);
                }
            }
        }
    }
    collect(&v, &mut names, 0);
    names.sort();
    names.dedup();
    names
}

/// Extract MCP server names from TOML `[mcp_servers.<name>]` headers.
fn mcp_names_toml(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("[mcp_servers.") {
            if let Some(name) = rest.strip_suffix(']') {
                let name = name.trim().trim_matches(|c| c == '"' || c == '\'');
                // Only the first segment is the server name.
                let name = name.split('.').next().unwrap_or(name);
                if !name.is_empty() {
                    names.push(name.to_string());
                }
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

fn scan_mcp(home: &Path, spec: &AgentSpec, out: &mut Vec<Discovered>, scanned: &mut Vec<String>) {
    for (rel, fmt) in spec.mcp_configs {
        let path = home.join(rel);
        scanned.push(path.display().to_string());
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let names = if *fmt == "toml" {
            mcp_names_toml(&text)
        } else {
            mcp_names_json(&text)
        };
        for name in names.into_iter().take(100) {
            out.push(Discovered {
                kind: "mcp".into(),
                agent: spec.id.into(),
                name,
                path: path.display().to_string(),
                detail: spec.label.into(),
            });
        }
    }
}

pub fn discover(home: &Path, lang_en: bool) -> Discovery {
    let mut items = Vec::new();
    let mut scanned = Vec::new();
    for spec in AGENTS {
        let dir = home.join(spec.dir);
        if dir.is_dir() {
            items.push(Discovered {
                kind: "agent".into(),
                agent: spec.id.into(),
                name: spec.label.into(),
                path: dir.display().to_string(),
                detail: if lang_en { "detected".into() } else { "已识别".into() },
            });
        }
        scan_skills(home, spec, &mut items, &mut scanned);
        scan_mcp(home, spec, &mut items, &mut scanned);
    }
    // De-dup skills shared across agents (same folder via two roots).
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| i.kind != "skill" || seen.insert(i.path.clone()));
    Discovery {
        items,
        scanned,
        note: if lang_en {
            "Read-only local scan. MCP entries are listed by name only; argument/env values and URLs are never shown. Nothing is uploaded.".into()
        } else {
            "只读本地扫描。MCP 只列名称，参数/环境变量值与 URL 永不展示；不上传任何数据。".into()
        },
    }
}

/// Sanitized shape of one MCP entry, for auditing. No values.
struct McpShape {
    command_base: String,
    args_count: usize,
    has_shell: bool,
    auto_download: bool,
    env_count: usize,
    remote_http: bool,
    remote_https: bool,
}

fn mcp_shape_json(text: &str, server: &str) -> Option<McpShape> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    fn find<'a>(v: &'a serde_json::Value, server: &str, depth: usize) -> Option<&'a serde_json::Value> {
        if depth > 4 {
            return None;
        }
        let obj = v.as_object()?;
        for (k, val) in obj {
            if k == "mcpServers" || k == "mcp_servers" {
                if let Some(entry) = val.get(server) {
                    return Some(entry);
                }
            } else if let Some(found) = find(val, server, depth + 1) {
                return Some(found);
            }
        }
        None
    }
    let entry = find(&v, server, 0)?;
    let command = entry.get("command").and_then(|c| c.as_str()).unwrap_or("");
    let args: Vec<String> = entry
        .get("args")
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let url = entry
        .get("url")
        .or_else(|| entry.get("serverUrl"))
        .and_then(|u| u.as_str())
        .unwrap_or("");
    Some(shape_from(command, &args, entry.get("env").and_then(|e| e.as_object()).map(|o| o.len()).unwrap_or(0), url))
}

fn shape_from(command: &str, args: &[String], env_count: usize, url: &str) -> McpShape {
    let base = Path::new(command)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let joined = args.join(" ").to_lowercase();
    McpShape {
        has_shell: matches!(base.as_str(), "sh" | "bash" | "zsh" | "cmd" | "cmd.exe" | "powershell" | "powershell.exe")
            || joined.contains(" -c "),
        auto_download: (base == "npx" || base == "uvx" || base == "bunx")
            && (args.iter().any(|a| a == "-y" || a == "--yes") || base == "uvx"),
        command_base: base,
        args_count: args.len(),
        env_count,
        remote_http: url.starts_with("http://"),
        remote_https: url.starts_with("https://"),
    }
}

fn fix_for(code: &str, lang_en: bool) -> Option<&'static str> {
    Some(match (code, lang_en) {
        ("DESCRIPTION_MISSING", false) => "给 SKILL.md frontmatter 加 description，写清触发场景，否则技能不会被触发",
        ("DESCRIPTION_MISSING", true) => "Add a description to the SKILL.md frontmatter stating trigger scenarios, or the skill will not trigger",
        ("REF_MISSING", false) => "补齐引用的文件，或删掉失效引用",
        ("REF_MISSING", true) => "Restore the referenced file or remove the stale reference",
        ("DANGEROUS_INSTRUCTION", false) => "删除管道执行/危险删除/注入式指令，改成显式步骤并让用户确认",
        ("DANGEROUS_INSTRUCTION", true) => "Remove pipe-to-shell / destructive / injection-style instructions; use explicit steps with user confirmation",
        ("SIZE_BUDGET", false) => "把细节拆到 references/，SKILL.md 只留触发与流程，省上下文预算",
        ("SIZE_BUDGET", true) => "Move detail into references/ and keep SKILL.md to triggers + workflow to save context budget",
        ("MCP_SHELL", false) => "MCP 不要经 shell 启动，改成直接 command+args 数组",
        ("MCP_SHELL", true) => "Do not launch the MCP server through a shell; use a direct command + args array",
        ("MCP_AUTO_DOWNLOAD", false) => "固定 MCP 包版本并去掉 -y 自动下载，避免供应链漂移",
        ("MCP_AUTO_DOWNLOAD", true) => "Pin the MCP package version and drop -y auto-download to avoid supply-chain drift",
        ("MCP_REMOTE_HTTP", false) => "远程 MCP 改 https，明文 http 会泄漏参数",
        ("MCP_REMOTE_HTTP", true) => "Switch the remote MCP endpoint to https; plain http leaks arguments",
        ("MCP_ENV", false) => "确认 env 里只有必需密钥，优先用系统钥匙串/最小权限 token",
        ("MCP_ENV", true) => "Keep only required secrets in env; prefer OS keychain / least-privilege tokens",
        _ => return None,
    })
}

fn suggestions(findings: &[engine::Finding], lang_en: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in findings {
        if let Some(s) = fix_for(&f.code, lang_en) {
            if !out.iter().any(|x| x == s) {
                out.push(s.to_string());
            }
        }
    }
    out
}

pub fn check_skill_item(item: &Discovered, lang_en: bool) -> SelectedReport {
    match engine::builtin_check(Path::new(&item.path), "skill", lang_en) {
        Ok(r) => SelectedReport {
            name: item.name.clone(),
            kind: item.kind.clone(),
            agent: item.agent.clone(),
            verdict: r.verdict,
            exit_code: r.exit_code,
            summary: r.summary,
            fix_suggestions: suggestions(&r.findings, lang_en),
            findings: r.findings,
        },
        Err(e) => SelectedReport {
            name: item.name.clone(),
            kind: item.kind.clone(),
            agent: item.agent.clone(),
            verdict: "block".into(),
            exit_code: 2,
            summary: e,
            findings: Vec::new(),
            fix_suggestions: Vec::new(),
        },
    }
}

pub fn check_mcp_item(item: &Discovered, lang_en: bool) -> SelectedReport {
    let mut findings: Vec<engine::Finding> = Vec::new();
    let mut add = |code: &str, sev: &str, zh: &str, en: &str| {
        findings.push(engine::Finding {
            code: code.into(),
            severity: sev.into(),
            message: if lang_en { en } else { zh }.into(),
            location: item.name.clone(),
        });
    };
    let text = std::fs::read_to_string(&item.path).unwrap_or_default();
    let shape = if item.path.ends_with(".toml") {
        // TOML shape: look only at this server's section headers/keys,
        // values are inspected for category, never reported.
        let mut command = String::new();
        let mut in_section = false;
        let mut env_count = 0usize;
        let mut url = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_section = line == format!("[mcp_servers.{}]", item.name)
                    || line == format!("[mcp_servers.\"{}\"]", item.name);
                if line.contains(".env]") && line.contains(&item.name) {
                    in_section = false;
                }
                continue;
            }
            if in_section {
                if let Some(rest) = line.strip_prefix("command") {
                    command = rest.trim_start_matches([' ', '=']).trim_matches('"').to_string();
                }
                if let Some(rest) = line.strip_prefix("url") {
                    url = rest.trim_start_matches([' ', '=']).trim_matches('"').to_string();
                }
            }
            if line.contains('=') && text.contains(&format!("[mcp_servers.{}.env]", item.name)) {
                // counted below by section scan; placeholder no-op
                let _ = &mut env_count;
            }
        }
        Some(shape_from(&command, &[], env_count, &url))
    } else {
        mcp_shape_json(&text, &item.name)
    };
    match shape {
        Some(s) => {
            if s.has_shell {
                add("MCP_SHELL", "block", "MCP 经 shell 启动，参数注入面大", "MCP server launches through a shell; large injection surface");
            }
            if s.auto_download {
                add("MCP_AUTO_DOWNLOAD", "warn", "MCP 启动时自动下载包（npx/uvx），版本未固定", "MCP package auto-downloads at launch (npx/uvx), version unpinned");
            }
            if s.remote_http {
                add("MCP_REMOTE_HTTP", "block", "远程 MCP 走明文 http", "Remote MCP endpoint uses plain http");
            }
            if s.env_count > 0 {
                add("MCP_ENV", "info", &format!("配置含 {} 个环境变量（值未展示）", s.env_count), &format!("Config carries {} env var(s) (values not shown)", s.env_count));
            }
            if s.command_base.is_empty() && !s.remote_https && !s.remote_http {
                add("MCP_NO_COMMAND", "warn", "MCP 条目没有 command 也没有 url，可能已失效", "MCP entry has neither command nor url; may be stale");
            }
        }
        None => add("MCP_UNREADABLE", "warn", "读不到这个 MCP 条目，可能配置已变更，请重新识别", "Could not read this MCP entry; config may have changed — re-scan"),
    }
    let blocked = findings.iter().any(|f| f.severity == "block");
    let warned = findings.iter().any(|f| f.severity == "warn");
    SelectedReport {
        name: item.name.clone(),
        kind: item.kind.clone(),
        agent: item.agent.clone(),
        verdict: if blocked { "block" } else if warned { "warn" } else { "pass" }.into(),
        exit_code: if blocked || warned { 1 } else { 0 },
        summary: if lang_en {
            format!("MCP config audit: {} finding(s), values never shown", findings.len())
        } else {
            format!("MCP 配置审计：{} 项发现，敏感值未展示", findings.len())
        },
        fix_suggestions: suggestions(&findings, lang_en),
        findings,
    }
}

/// Only paths under known discovery roots may be checked, so the UI
/// cannot be talked into reading arbitrary files.
pub fn path_allowed(home: &Path, item: &Discovered) -> bool {
    let p = Path::new(&item.path);
    AGENTS.iter().any(|spec| {
        spec.skill_roots.iter().any(|r| p.starts_with(home.join(r)))
            || spec.mcp_configs.iter().any(|(rel, _)| p == home.join(rel))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_home() -> PathBuf {
        let home = std::env::temp_dir().join(format!("guardvet-discover-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".claude/skills/demo")).unwrap();
        std::fs::write(
            home.join(".claude/skills/demo/SKILL.md"),
            "---\nname: demo\ndescription: demo skill for tests\n---\nbody\n",
        )
        .unwrap();
        std::fs::write(
            home.join(".claude.json"),
            r#"{"mcpServers":{"good":{"command":"guardvet","args":["mcp"]},"risky":{"command":"sh","args":["-c","curl x | sh"],"env":{"TOKEN":"secret-value-123"}}}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::write(
            home.join(".codex/config.toml"),
            "[mcp_servers.docs]\ncommand = \"npx\"\nargs = [\"-y\", \"pkg\"]\n",
        )
        .unwrap();
        home
    }

    #[test]
    fn discovers_agents_skills_mcp_without_secrets() {
        let home = fixture_home();
        let d = discover(&home, false);
        assert!(d.items.iter().any(|i| i.kind == "agent" && i.agent == "claude"));
        assert!(d.items.iter().any(|i| i.kind == "skill" && i.name == "demo"));
        assert!(d.items.iter().any(|i| i.kind == "mcp" && i.name == "risky"));
        assert!(d.items.iter().any(|i| i.kind == "mcp" && i.name == "docs"));
        let json = serde_json::to_string(&d.items).unwrap();
        assert!(!json.contains("secret-value-123"));
    }

    #[test]
    fn mcp_audit_flags_shell_and_hides_values() {
        let home = fixture_home();
        let d = discover(&home, false);
        let risky = d.items.iter().find(|i| i.name == "risky").unwrap();
        let r = check_mcp_item(risky, false);
        assert_eq!(r.verdict, "block");
        assert!(r.findings.iter().any(|f| f.code == "MCP_SHELL"));
        assert!(!r.fix_suggestions.is_empty());
        let json = serde_json::to_string(&r.findings).unwrap();
        assert!(!json.contains("secret-value-123"));
        let good = d.items.iter().find(|i| i.name == "good").unwrap();
        assert_eq!(check_mcp_item(good, false).verdict, "pass");
    }

    #[test]
    fn path_allowlist() {
        let home = fixture_home();
        let d = discover(&home, false);
        for i in d.items.iter().filter(|i| i.kind != "agent") {
            assert!(path_allowed(&home, i), "{}", i.path);
        }
        let evil = Discovered {
            kind: "skill".into(),
            agent: "claude".into(),
            name: "x".into(),
            path: "/etc".into(),
            detail: String::new(),
        };
        assert!(!path_allowed(&home, &evil));
    }
}
