//! vetkit desktop app — a thin, honest shell around the vetkit CLI.
//!
//! The GUI does three things:
//!   1. let the user drop (or pick) a file / skill directory,
//!   2. classify it by extension and run the bundled `vetkit` CLI
//!      sidecar as `vetkit check <archive|office|svg|csv> <file>
//!      --json --lang <zh|en>`, handing stdout/stderr/exit code to
//!      the frontend for display, and
//!   3. run `vetkit doctor --json` for the tool-installation panel.
//!
//! vetkit is an aggregator: it embeds none of the vet tools. If the
//! target tool is not installed, vetkit exits 127 and prints install
//! commands; the UI shows those verbatim and never pretends a check
//! happened. Skill directories / SKILL.md belong to pipefit, an
//! independent flagship that is deliberately NOT part of vetkit —
//! the UI says so and shows the pipefit command instead of running
//! anything. This process never opens the user's file itself, never
//! writes to it, and never talks to the network.

// Don't pop a console window next to the GUI on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use tauri::{DragDropEvent, Emitter, WindowEvent};
use tauri_plugin_dialog::DialogExt;

/// What one dispatch produced. `kind` is one of
/// archive/office/svg/csv (actually run), pipefit (honest redirect,
/// nothing run), or unknown (nothing run). `report` is the CLI's
/// JSON already parsed when it printed any; stdout/stderr are kept
/// verbatim so the UI can show raw output and install hints.
#[derive(Serialize)]
struct CheckResult {
    path: String,
    kind: String,
    /// Display form of the command that was (or would be) run.
    command: String,
    stdout: String,
    stderr: String,
    exit_code: Option<i32>,
    report: Option<serde_json::Value>,
    /// True when --json was rejected and we re-ran without it.
    json_fallback: bool,
}

#[derive(Serialize)]
struct DoctorResult {
    stdout: String,
    stderr: String,
    exit_code: Option<i32>,
    report: Option<serde_json::Value>,
}

fn sidecar_file_name() -> &'static str {
    if cfg!(windows) {
        "vetkit.exe"
    } else {
        "vetkit"
    }
}

/// Places the CLI binary might legitimately be, best first.
/// Same layout as the sendvet sample app:
/// 1. `VETKIT_BIN` env var (developer override, handy in `tauri dev`).
/// 2. Next to this executable — where Tauri's `externalBin` sidecar
///    lands in every bundle format. The GUI binary is named
///    `vetkit-app` precisely so this file can keep the CLI's own
///    name without colliding.
/// 3. `binaries/` next to the executable (some dev layouts).
/// 4. Development fallback: a CLI built at the repository root,
///    `<repo>/target/release/vetkit`, found by walking ancestors
///    of a dev binary under `app/src-tauri/target/<profile>/`.
fn sidecar_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();

    if let Ok(p) = std::env::var("VETKIT_BIN") {
        let p = p.trim();
        if !p.is_empty() {
            out.push(PathBuf::from(p));
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(sidecar_file_name()));
            out.push(dir.join("binaries").join(sidecar_file_name()));
        }
        for ancestor in exe.ancestors() {
            out.push(
                ancestor
                    .join("target")
                    .join("release")
                    .join(sidecar_file_name()),
            );
            out.push(
                ancestor
                    .join("target")
                    .join("debug")
                    .join(sidecar_file_name()),
            );
        }
    }

    out.push(Path::new("../../target/release").join(sidecar_file_name()));
    out.push(Path::new("../target/release").join(sidecar_file_name()));

    out
}

fn resolve_sidecar() -> Result<PathBuf, String> {
    let me = std::env::current_exe().ok();
    let candidates = sidecar_candidates();
    for cand in &candidates {
        if !cand.is_file() {
            continue;
        }
        // Never "find" ourselves if someone renamed the GUI binary.
        if let (Some(me), Ok(canon)) = (&me, cand.canonicalize()) {
            if let Ok(me_canon) = me.canonicalize() {
                if canon == me_canon {
                    continue;
                }
            }
        }
        return Ok(cand.clone());
    }
    let tried = candidates
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n  ");
    Err(format!(
        "找不到打包的 vetkit 检查程序（sidecar），没法体检。\n\
         如果你是自己从源码构建的，先在仓库根目录 cargo build --release，\
         再按 app/README.md 把 CLI 复制成 src-tauri/binaries/vetkit-<target-triple>。\n\
         找过这些位置：\n  {tried}"
    ))
}

/// Classify a dropped/picked path. Directories and SKILL.md go to
/// pipefit (independent, not run here); known extensions map to
/// `vetkit check <kind>`; anything else is honestly "unknown".
fn classify(path: &Path, is_dir: bool) -> &'static str {
    if is_dir {
        return "pipefit";
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name == "skill.md" {
        return "pipefit";
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        // .tar.gz / .tgz land here via the final extension.
        "zip" | "tar" | "gz" | "tgz" => "archive",
        "docx" | "xlsx" | "pptx" | "docm" | "xlsm" | "pptm" => "office",
        "svg" => "svg",
        "csv" | "tsv" => "csv",
        _ => "unknown",
    }
}

/// Quote a path for *display* in a suggested command. Display only —
/// actual execution always uses an argv array, never a shell.
fn display_path(path: &str) -> String {
    if path
        .chars()
        .any(|c| c.is_whitespace() || c == '"' || c == '\'')
    {
        format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        path.to_string()
    }
}

fn normalize_lang(lang: &str) -> &'static str {
    if lang == "en" {
        "en"
    } else {
        "zh"
    }
}

struct RunOutput {
    stdout: String,
    stderr: String,
    exit_code: Option<i32>,
}

fn run_sidecar(bin: &Path, args: &[&str]) -> Result<RunOutput, String> {
    // argv array, no shell anywhere near this: a file name full of
    // spaces, quotes or $(...) is just one argument.
    let output = Command::new(bin)
        .args(args)
        .output()
        .map_err(|e| format!("启动 vetkit 检查程序失败：{}（{e}）", bin.display()))?;
    Ok(RunOutput {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        exit_code: output.status.code(),
    })
}

fn parse_json(stdout: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(stdout.trim()).ok()
}

fn check_path_blocking(path: String, lang: String) -> Result<CheckResult, String> {
    let lang = normalize_lang(&lang);
    let meta = std::fs::metadata(&path)
        .map_err(|e| format!("读不到这个路径，可能它已经被移动或删除了：{path}\n（{e}）"))?;
    let kind = classify(Path::new(&path), meta.is_dir());

    // pipefit / unknown: run nothing, say so honestly. The frontend
    // localizes the explanation; we only supply the suggested
    // command (for a SKILL.md file, point pipefit at its folder).
    if kind == "pipefit" || kind == "unknown" {
        let command = if kind == "pipefit" {
            let target = if meta.is_dir() {
                path.clone()
            } else {
                Path::new(&path)
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .filter(|p| !p.is_empty())
                    .unwrap_or_else(|| ".".to_string())
            };
            format!("pipefit skill validate {}", display_path(&target))
        } else {
            String::new()
        };
        return Ok(CheckResult {
            path,
            kind: kind.to_string(),
            command,
            stdout: String::new(),
            stderr: String::new(),
            exit_code: None,
            report: None,
            json_fallback: false,
        });
    }

    let bin = resolve_sidecar()?;
    let command = format!(
        "vetkit check {kind} {} --json --lang {lang}",
        display_path(&path)
    );

    // Ask for JSON first (the vet family convention). If a tool
    // rejects --json as an unknown argument, re-run without it —
    // these checks are read-only, so a second run is harmless —
    // and flag the fallback so the UI can say what happened.
    let mut out = run_sidecar(&bin, &["check", kind, &path, "--json", "--lang", lang])?;
    let mut json_fallback = false;
    if out.exit_code == Some(2) && parse_json(&out.stdout).is_none() {
        let combined = format!("{}{}", out.stdout, out.stderr).to_lowercase();
        let looks_like_unknown_arg = combined.contains("--json")
            && (combined.contains("unknown")
                || combined.contains("unrecognized")
                || combined.contains("unexpected")
                || combined.contains("未知"));
        if looks_like_unknown_arg {
            out = run_sidecar(&bin, &["check", kind, &path, "--lang", lang])?;
            json_fallback = true;
        }
    }

    let report = parse_json(&out.stdout);
    Ok(CheckResult {
        path,
        kind: kind.to_string(),
        command,
        stdout: out.stdout,
        stderr: out.stderr,
        exit_code: out.exit_code,
        report,
        json_fallback,
    })
}

/// Dispatch one dropped/picked path. Async + spawn_blocking so a big
/// archive never freezes the window while it is being checked.
#[tauri::command]
async fn check_path(path: String, lang: String) -> Result<CheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || check_path_blocking(path, lang))
        .await
        .map_err(|e| format!("体检任务意外中断：{e}"))?
}

fn doctor_blocking(lang: String) -> Result<DoctorResult, String> {
    let lang = normalize_lang(&lang);
    let bin = resolve_sidecar()?;
    // Exit code 1 here simply means "some tools are missing" —
    // that is the panel's normal state, not an error.
    let out = run_sidecar(&bin, &["doctor", "--json", "--lang", lang])?;
    let report = parse_json(&out.stdout);
    Ok(DoctorResult {
        stdout: out.stdout,
        stderr: out.stderr,
        exit_code: out.exit_code,
        report,
    })
}

#[tauri::command]
async fn doctor(lang: String) -> Result<DoctorResult, String> {
    tauri::async_runtime::spawn_blocking(move || doctor_blocking(lang))
        .await
        .map_err(|e| format!("doctor 任务意外中断：{e}"))?
}

/// Native open-file dialog, filtered to the formats vetkit routes.
/// The filter is a convenience, not a security boundary — dropped
/// files bypass it and classification + the CLI still validate.
#[tauri::command]
async fn pick_file(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("选一个要体检的文件 / Pick a file to check")
            .add_filter(
                "vetkit 可分发的文件",
                &[
                    "zip", "tar", "gz", "tgz", "docx", "xlsx", "pptx", "docm", "xlsm", "pptm",
                    "svg", "csv", "tsv", "md",
                ],
            )
            .add_filter("所有文件 / All files", &["*"])
            .blocking_pick_file()
    })
    .await
    .map_err(|e| format!("打开选文件窗口失败：{e}"))?;

    match picked {
        Some(tauri_plugin_dialog::FilePath::Path(p)) => Ok(Some(p.to_string_lossy().into_owned())),
        Some(tauri_plugin_dialog::FilePath::Url(u)) => Err(format!(
            "选到的是一个链接而不是本地文件，vetkit 只检查本地文件：{u}"
        )),
        None => Ok(None),
    }
}

/// Native open-folder dialog (skill packs — routed to the pipefit
/// explanation, since pipefit is not part of vetkit).
#[tauri::command]
async fn pick_dir(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("选一个技能包目录 / Pick a skill folder")
            .blocking_pick_folder()
    })
    .await
    .map_err(|e| format!("打开选目录窗口失败：{e}"))?;

    match picked {
        Some(tauri_plugin_dialog::FilePath::Path(p)) => Ok(Some(p.to_string_lossy().into_owned())),
        Some(tauri_plugin_dialog::FilePath::Url(u)) => {
            Err(format!("选到的是一个链接而不是本地目录：{u}"))
        }
        None => Ok(None),
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            check_path, doctor, pick_file, pick_dir
        ])
        .on_window_event(|window, event| {
            // Forward OS drag-and-drop to the frontend as plain
            // events with real paths. (With dragDropEnabled, the
            // webview's own HTML5 drop events don't fire, so this
            // is the reliable path on all three platforms.)
            if let WindowEvent::DragDrop(drag) = event {
                match drag {
                    DragDropEvent::Enter { .. } | DragDropEvent::Over { .. } => {
                        let _ = window.emit("vetkit://drag-state", true);
                    }
                    DragDropEvent::Leave => {
                        let _ = window.emit("vetkit://drag-state", false);
                    }
                    DragDropEvent::Drop { paths, .. } => {
                        let _ = window.emit("vetkit://drag-state", false);
                        let paths: Vec<String> = paths
                            .iter()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                        if !paths.is_empty() {
                            let _ = window.emit("vetkit://path-dropped", paths);
                        }
                    }
                    _ => {}
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running vetkit app");
}
