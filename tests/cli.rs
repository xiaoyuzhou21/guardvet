//! 集成测试：帮助/版本/doctor/缺失提示/转发透传/MCP 协议。
//! 转发测试用临时目录里的假工具脚本，不依赖真工具是否安装。

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn guardvet() -> Command {
    Command::new(env!("CARGO_BIN_EXE_guardvet"))
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = guardvet().args(args).output().expect("run guardvet");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// 一个空 HOME + 空 PATH 的环境：保证所有工具都“未安装”。
fn run_isolated(args: &[&str]) -> (i32, String, String) {
    let home = temp_dir("home");
    let out = guardvet()
        .args(args)
        .env("PATH", "/nonexistent-guardvet-test")
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .output()
        .expect("run guardvet isolated");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "guardvet-test-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn help_zh_default_and_en() {
    let (code, out, _) = run(&["--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("统一入口"), "zh help: {}", out);
    assert!(out.contains("check archive"));
    let (code, out, _) = run(&["--lang", "en", "--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("one entry point"), "en help: {}", out);
}

#[test]
fn version() {
    let (code, out, _) = run(&["--version"]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with(&format!("guardvet {}", env!("CARGO_PKG_VERSION"))),
        "{}",
        out
    );
}

#[test]
fn unknown_subcommand_exits_2() {
    let (code, _, err) = run(&["pipefit"]);
    assert_eq!(code, 2);
    assert!(err.contains("未知子命令"), "{}", err);
}

#[test]
fn missing_tool_gives_install_hint_127() {
    let (code, _, err) = run_isolated(&["check", "svg", "a.svg"]);
    assert_eq!(code, 127);
    assert!(err.contains("未找到工具 `svgvet`"), "{}", err);
    assert!(err.contains("cargo install svgvet"), "{}", err);
    assert!(err.contains("install.sh"), "{}", err);
}

#[test]
fn doctor_json_reports_missing() {
    let (code, out, _) = run_isolated(&["doctor", "--json"]);
    assert_eq!(code, 1, "doctor with missing tools exits 1: {}", out);
    assert!(out.contains("\"name\":\"unpackvet\""), "{}", out);
    assert!(out.contains("\"found\":false"), "{}", out);
    assert!(out.contains("cargo install unpackvet"), "{}", out);
    assert!(out.contains("\"name\":\"coursevet\""), "{}", out);
    assert!(out.contains("\"kind\":\"web\""), "{}", out);
}

#[test]
fn image_guide_is_honest_web_only() {
    let (code, out, _) = run(&["image", "meta"]);
    assert_eq!(code, 0);
    assert!(out.contains("metamop"), "{}", out);
    assert!(out.contains("没有 CLI"), "{}", out);
    let (code, _, _) = run(&["image", "nope"]);
    assert_eq!(code, 2);
}

#[cfg(unix)]
#[test]
fn forwards_args_and_exit_code() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin");
    let fake = dir.join("svgvet");
    std::fs::write(&fake, "#!/bin/sh\necho \"fake-svgvet:$*\"\nexit 3\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home2");
    let out = guardvet()
        .args(["check", "svg", "a.svg", "--json"])
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3), "exit code pass-through");
    let stdout = String::from_utf8_lossy(&out.stdout);
    // svgvet>=0.1.1 已支持 --lang：中文默认转发 --lang zh
    assert!(
        stdout.contains("fake-svgvet:check a.svg --json --lang zh"),
        "{}",
        stdout
    );
}

#[cfg(unix)]
#[test]
fn forwards_lang_to_lang_capable_tool() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin2");
    let fake = dir.join("unpackvet");
    std::fs::write(&fake, "#!/bin/sh\necho \"fake-unpackvet:$*\"\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home3");
    let out = guardvet()
        .args(["check", "archive", "a.zip"])
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    // 中文默认：转发 --lang zh
    assert!(
        stdout.contains("fake-unpackvet:check a.zip --lang zh"),
        "{}",
        stdout
    );
}

#[test]
fn mcp_initialize_list_and_call_doctor() {
    let home = temp_dir("mcphome");
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", "/nonexistent-guardvet-test")
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2024-11-05"}}}}"#
        )
        .unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
        )
        .unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list"}}"#).unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"doctor","arguments":{{}}}}}}"#
        )
        .unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"check_svg","arguments":{{"file":"a.svg"}}}}}}"#
        )
        .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 4, "one reply per request: {}", stdout);
    assert!(lines[0].contains("\"name\":\"guardvet\""), "{}", lines[0]);
    assert!(lines[1].contains("\"check_archive\""), "{}", lines[1]);
    assert!(lines[1].contains("\"make_poster\""), "{}", lines[1]);
    // doctor：工具全缺失 → isError true 且带安装命令
    assert!(lines[2].contains("\"isError\":true"), "{}", lines[2]);
    assert!(lines[2].contains("cargo install"), "{}", lines[2]);
    // check_svg：svgvet 未装 → 错误里给安装提示，不假装检查过
    assert!(lines[3].contains("\"isError\":true"), "{}", lines[3]);
    assert!(lines[3].contains("svgvet"), "{}", lines[3]);
}

/// 2026-12-28 注册表同步：svgvet/mojivet/ingestvet/routeposter 补齐
/// --lang 后，guardvet 必须把语言转发给这四个工具（此前漏转发，
/// 英文 locale 下 `--lang zh` 对它们无效）。
#[cfg(unix)]
#[test]
fn forwards_lang_to_newly_bilingual_tools() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-lang");
    for bin in ["svgvet", "mojivet", "ingestvet", "routeposter"] {
        let fake = dir.join(bin);
        std::fs::write(&fake, format!("#!/bin/sh\necho \"fake-{}:$*\"\n", bin)).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let home = temp_dir("home-lang");
    let cases: &[(&[&str], &str)] = &[
        (
            &["--lang", "en", "check", "svg", "a.svg"],
            "fake-svgvet:check a.svg --lang en",
        ),
        (
            &["--lang", "en", "check", "csv", "a.csv"],
            "fake-mojivet:check a.csv --lang en",
        ),
        (
            &["--lang", "en", "ingest", "verify", "bundle"],
            "fake-ingestvet:verify bundle --lang en",
        ),
        (
            &["--lang", "en", "make", "poster", "track.gpx"],
            "fake-routeposter:track.gpx --lang en",
        ),
    ];
    for (args, want) in cases {
        let out = guardvet()
            .args(*args)
            .env("PATH", &dir)
            .env("HOME", &home)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{:?}", args);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains(want), "want {} got {}", want, stdout);
    }
}

/// MCP args 里自带 --lang 时不重复补（ingestvet/routeposter 对重复
/// --lang 直接报错）。
#[cfg(unix)]
#[test]
fn mcp_does_not_duplicate_lang() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-mcp-lang");
    let fake = dir.join("ingestvet");
    std::fs::write(&fake, "#!/bin/sh\necho \"fake-ingestvet:$*\"\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-mcp-lang");
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", &dir)
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"ingest","arguments":{{"args":["verify","bundle","--lang","en"]}}}}}}"#
        )
        .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("fake-ingestvet:verify bundle --lang en"),
        "{}",
        stdout
    );
    assert_eq!(stdout.matches("--lang").count(), 1, "{}", stdout);
}

/// PATH 上挂死的同名坏二进制不能把 doctor 一起挂死：
/// 探版本 2 秒超时后杀掉，工具仍报 found、版本为 null。
#[cfg(unix)]
#[test]
fn doctor_survives_hung_tool() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-hung");
    let fake = dir.join("svgvet");
    std::fs::write(&fake, "#!/bin/sh\nexec /bin/sleep 30\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-hung");
    let start = std::time::Instant::now();
    let out = guardvet()
        .args(["doctor", "--json"])
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        start.elapsed() < std::time::Duration::from_secs(10),
        "doctor hung on a hung tool: {:?}",
        start.elapsed()
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"name\":\"svgvet\",\"kind\":\"cli\",\"found\":true"),
        "{}",
        stdout
    );
    assert!(stdout.contains("\"version\":null"), "{}", stdout);
}

/// MCP 工具输出超长且含中文时按字符边界截断，不能 panic 崩服务器。
#[cfg(unix)]
#[test]
fn mcp_truncates_long_chinese_output_without_panic() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-big");
    let fake = dir.join("svgvet");
    // 输出约 300KB 中文（每字 3 字节，200000 切点必落字符中间概率高）
    std::fs::write(
        &fake,
        "#!/bin/sh\ni=0; while [ $i -lt 100001 ]; do printf '检'; i=$((i+1)); done; echo\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-big");
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", &dir)
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"check_svg","arguments":{{"file":"a.svg"}}}}}}"#
        )
        .unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"ping"}}"#).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "mcp server crashed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("输出过长"), "truncation note missing");
    assert!(
        stdout.contains("\"id\":2"),
        "server did not answer ping after truncation"
    );
}

/// doctor 探版本必须排空管道：工具 --version 输出超过管道容量
/// （约 64KB）时不能堵死被误判挂死，版本首行要如实报出。
#[cfg(unix)]
#[test]
fn doctor_probes_version_past_pipe_capacity() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-loudver");
    let fake = dir.join("svgvet");
    std::fs::write(
        &fake,
        "#!/bin/sh\necho 'svgvet 9.9.9'\ni=0; while [ $i -lt 5000 ]; do printf 'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'; i=$((i+1)); done; echo\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-loudver");
    let start = std::time::Instant::now();
    let out = guardvet()
        .args(["doctor", "--json"])
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        start.elapsed() < std::time::Duration::from_secs(10),
        "doctor stalled on loud --version: {:?}",
        start.elapsed()
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"version\":\"svgvet 9.9.9\""),
        "version line lost: {}",
        stdout
    );
}

/// doctor 探版本首行即报：工具打印版本行后挂住（或孙进程占着管道），
/// 不能等满超时把已探到的版本误报成 null，也不能被拖住。
#[cfg(unix)]
#[test]
fn doctor_reports_version_line_before_tool_hangs() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-verhang");
    let fake = dir.join("svgvet");
    std::fs::write(
        &fake,
        "#!/bin/sh\necho 'svgvet 9.9.9'\nexec /bin/sleep 30\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-verhang");
    let start = std::time::Instant::now();
    let out = guardvet()
        .args(["doctor", "--json"])
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        start.elapsed() < std::time::Duration::from_secs(10),
        "doctor waited on hung-after-version tool: {:?}",
        start.elapsed()
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"version\":\"svgvet 9.9.9\""),
        "version line lost: {}",
        stdout
    );
}

/// MCP 捕获必须有界排空：工具往 stdout+stderr 各喷几 MB 时，
/// 服务器不能无界收集撑爆内存，也不能因管道堵死挂住；
/// 截断要明示、退出码要透传、后续请求照答。
#[cfg(unix)]
#[test]
fn mcp_capture_is_bounded_and_drains_both_streams() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-spew");
    let fake = dir.join("svgvet");
    std::fs::write(
        &fake,
        "#!/bin/sh\ni=0; while [ $i -lt 60000 ]; do printf 'oooooooooooooooooooooooooooooooooooooooooooooooooooooooooooooooo'; printf 'eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee' >&2; i=$((i+1)); done; exit 5\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-spew");
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", &dir)
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"check_svg","arguments":{{"file":"a.svg"}}}}}}"#
        )
        .unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"ping"}}"#).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "mcp server crashed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().unwrap_or("");
    assert!(first.contains("输出过长"), "truncation note missing");
    assert!(first.contains("[exit 5]"), "exit code not passed through");
    assert!(
        first.contains("\"isError\":true"),
        "{}",
        &first[..200.min(first.len())]
    );
    // 保留量有界：单条回复远小于工具实际喷出的约 7.7MB
    assert!(
        first.len() < 500_000,
        "reply not bounded: {} bytes",
        first.len()
    );
    assert!(
        stdout.contains("\"id\":2"),
        "server did not answer ping after spew"
    );
}

/// MCP 健壮性：未知协议版本不原样回显（协商回支持版）；参数类型
/// 错误明确报错且不执行工具；深嵌套 JSON 不崩服务器、后续请求照答。
#[test]
fn mcp_negotiates_protocol_and_rejects_bad_args() {
    let home = temp_dir("mcphome2");
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", "/nonexistent-guardvet-test")
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2999-01-01"}}}}"#
        )
        .unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"check_svg","arguments":{{"file":123,"args":[456]}}}}}}"#
        )
        .unwrap();
        let deep = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\",\"params\":{}{}}}",
            "[".repeat(5000),
            "]".repeat(5000)
        );
        writeln!(stdin, "{}", deep).unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":4,"method":"ping"}}"#).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "mcp server crashed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 4, "one reply per request: {}", stdout);
    assert!(
        !lines[0].contains("2999-01-01") && lines[0].contains("2025-11-25"),
        "protocol must be negotiated, not echoed: {}",
        lines[0]
    );
    assert!(lines[1].contains("\"isError\":true"), "{}", lines[1]);
    assert!(lines[1].contains("参数类型错误"), "{}", lines[1]);
    assert!(
        lines[2].contains("-32700"),
        "deep JSON parse error: {}",
        lines[2]
    );
    assert!(
        lines[3].contains("\"id\":4"),
        "server alive after deep JSON"
    );
}

/// install 绝不静默冲掉读不了的原配置：非 UTF-8 的 .claude.json
/// 此前被当成空文件覆盖、还宣称「其余配置原样保留」。
/// 现在拒绝覆盖、退出 1、原文件逐字节不变、Skill 也不落盘。
#[test]
fn install_refuses_unreadable_existing_config() {
    let home = temp_dir("install-badcfg");
    let cfg = home.join(".claude.json");
    let original: &[u8] = b"\xff\xfe{\"theme\":\"dark\"}";
    std::fs::write(&cfg, original).unwrap();
    let out = guardvet()
        .args(["install", "claude", "--yes"])
        .env("GUARDVET_HOME", &home)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "must refuse: {:?}", out.status);
    assert_eq!(
        std::fs::read(&cfg).unwrap(),
        original,
        "original config must be byte-identical"
    );
    assert!(
        !home.join(".claude/skills/guardvet/SKILL.md").exists(),
        "skill must not be written when config is unreadable"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("拒绝覆盖"), "{}", stderr);
}

/// MCP 未知参数键不静默忽略（拼错 file 不能拿残缺参数跑工具）；
/// 超大请求行有界排空回 parse error，服务器不撑爆、不退出。
#[test]
fn mcp_rejects_unknown_args_and_oversized_line() {
    let home = temp_dir("mcphome3");
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", "/nonexistent-guardvet-test")
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"check_svg","arguments":{{"flies":"a.svg"}}}}}}"#
        )
        .unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"doctor","arguments":{{"file":"a.svg"}}}}}}"#
        )
        .unwrap();
        // 约 4.5MB 的单行请求（超过 4MiB 上限）
        let big = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\",\"params\":{{\"pad\":\"{}\"}}}}",
            "x".repeat(4_500_000)
        );
        writeln!(stdin, "{}", big).unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":4,"method":"ping"}}"#).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "mcp server crashed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 4, "one reply per request: {}", stdout);
    assert!(
        lines[0].contains("\"isError\":true") && lines[0].contains("未知或重复"),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].contains("\"isError\":true") && lines[1].contains("未知或重复"),
        "file on a non-file tool must be rejected: {}",
        lines[1]
    );
    assert!(lines[2].contains("-32700"), "oversized: {}", lines[2]);
    assert!(
        lines[3].contains("\"id\":4"),
        "server alive after oversized line"
    );
}

/// MCP 的 doctor/image_guide 与 CLI 同规矩：未知参数报错不静默忽略，
/// image meta 只回 meta 一段，doctor --json 回与 CLI 相同的 JSON 结构。
/// 此前 MCP 两者都吞掉 args：image_guide ["bogus"] 也报成功、
/// ["meta"] 回两段，doctor ["--jsoon"] 悄悄退化成文本报告。
#[test]
fn mcp_doctor_and_image_guide_strict_args() {
    let home = temp_dir("mcphome-strict");
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", "/nonexistent-guardvet-test")
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        for line in [
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"image_guide","arguments":{"args":["bogus"]}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"image_guide","arguments":{"args":["meta"]}}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"image_guide","arguments":{"args":["meta","batch"]}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"doctor","arguments":{"args":["--jsoon"]}}}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"doctor","arguments":{"args":["--json"]}}}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"check_archive","arguments":{"file":"x.zip"}}}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"audit_files","arguments":{"args":[]}}}"#,
        ] {
            writeln!(stdin, "{}", line).unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "mcp server crashed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 7, "one reply per request: {}", stdout);
    assert!(
        lines[0].contains("\"isError\":true") && lines[0].contains("未知子命令"),
        "bogus image subcommand must error: {}",
        lines[0]
    );
    assert!(
        lines[1].contains("\"isError\":false")
            && lines[1].contains("metamop")
            && !lines[1].contains("dragpic-studio"),
        "meta must return only the meta section: {}",
        lines[1]
    );
    assert!(
        lines[2].contains("\"isError\":true"),
        "extra image args must error: {}",
        lines[2]
    );
    assert!(
        lines[3].contains("\"isError\":true") && lines[3].contains("未知参数"),
        "doctor --jsoon must error, not degrade to text: {}",
        lines[3]
    );
    // doctor --json：工具全缺失故 isError 为 true，但文本是 JSON 结构
    assert!(
        lines[4].contains("\\\"tool\\\":\\\"guardvet\\\"") && lines[4].contains("\\\"missing\\\""),
        "doctor --json must return the CLI JSON structure: {}",
        lines[4]
    );
    // 全部 MCP 工具结果统一以 [exit N] 结尾，N 与 CLI 退出码一致
    // （#3 剩余项：doctor/image_guide 此前不带，agent 解析规则不一）
    for (i, code) in [(0, 2), (1, 0), (2, 2), (3, 2), (4, 1), (5, 127), (6, 2)] {
        assert!(
            lines[i].contains(&format!("[exit {}]", code)),
            "reply {} must end with [exit {}]: {}",
            i,
            code,
            lines[i]
        );
    }
}

/// doctor/image/mcp 的未知参数是用法错误（退出 2），不静默忽略
/// （--jsoon 拼错不能悄悄退化成文本 doctor 还报成功路径）。
#[test]
fn cli_unknown_args_exit_2() {
    for args in [
        &["doctor", "--jsoon"][..],
        &["doctor", "--json", "extra"][..],
        &["image", "meta", "extra"][..],
        &["mcp", "extra"][..],
    ] {
        let (code, _, _) = run(args);
        assert_eq!(code, 2, "{:?} must exit 2", args);
    }
}

#[cfg(unix)]
#[test]
fn audit_unified_report_policy_and_evidence() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("auditbin");
    let fake = dir.join("svgvet");
    std::fs::write(&fake, "#!/bin/sh\necho '{\"ok\":true}'\nexit 0\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("audithome");
    let svg = dir.join("a.svg");
    std::fs::write(&svg, "<svg/>").unwrap();
    let ledger = dir.join("e.jsonl");
    let out = guardvet()
        .args(["audit", "--policy", "strict", "--evidence"])
        .arg(&ledger)
        .arg("--json")
        .arg(&svg)
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"pass\":true") && stdout.contains("file_sha256"),
        "{}",
        stdout
    );
    // 证据链可复核；篡改后断链
    let out = guardvet()
        .args(["audit", "--verify-evidence"])
        .arg(&ledger)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = std::fs::read_to_string(&ledger).unwrap();
    std::fs::write(&ledger, text.replace("\"pass\":true", "\"pass\":false")).unwrap();
    let out = guardvet()
        .args(["audit", "--verify-evidence"])
        .arg(&ledger)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    // skipped 不算通过
    let out = guardvet()
        .args(["audit", "x.rar"])
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}

/// audit 参数严格化：重复 --policy 后者覆盖可把 strict 静默降级、
/// 重复 --evidence 可换账本、--verify-evidence 与文件同给静默忽略
/// 文件——三者都必须报错退出 2。工具缺失时文本报告要给一键安装
/// 命令（与路由子命令同规矩），不能只报 missing。
#[test]
fn audit_rejects_duplicate_and_mixed_args_and_hints_missing_tool() {
    for args in [
        vec![
            "audit",
            "--policy",
            "strict",
            "--policy",
            "report-only",
            "x.svg",
        ],
        vec![
            "audit",
            "--evidence",
            "a.jsonl",
            "--evidence",
            "b.jsonl",
            "x.svg",
        ],
        vec!["audit", "--verify-evidence", "a.jsonl", "x.svg"],
        vec!["audit", "x.svg", "--verify-evidence", "a.jsonl"],
        vec![
            "audit",
            "--verify-evidence",
            "a.jsonl",
            "--verify-evidence",
            "b.jsonl",
        ],
        vec!["audit", "--json", "--verify-evidence", "a.jsonl"],
        // 带值选项不许把下一个开关当路径吞掉（此前 --evidence --json
        // 真建出名为 --json 的账本文件）。
        vec!["audit", "--evidence", "--json", "x.svg"],
        vec!["audit", "--evidence", "--policy", "strict", "x.svg"],
        vec![
            "audit",
            "--verify-evidence",
            "--expect-head",
            "0000000000000000000000000000000000000000000000000000000000000000",
        ],
        vec!["audit", "--evidence"],
        vec!["audit", "--verify-evidence"],
    ] {
        let (code, out, err) = run_isolated(&args);
        assert_eq!(code, 2, "{args:?} must exit 2: {out} {err}");
    }
    // --evidence --json 被拒时不得在当前目录建出名为 --json 的账本。
    let cwd = temp_dir("audit-swallow");
    let out = guardvet()
        .args(["audit", "--evidence", "--json", "x.svg"])
        .current_dir(&cwd)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(!cwd.join("--json").exists(), "ledger named --json created");
    let svg = temp_dir("audit-missing").join("x.svg");
    std::fs::write(&svg, "<svg/>").unwrap();
    let (code, out, _) = run_isolated(&["audit", svg.to_str().unwrap()]);
    assert_eq!(code, 1, "missing tool must not pass: {out}");
    assert!(out.contains("missing"), "{out}");
    assert!(
        out.contains("cargo install svgvet"),
        "missing tool must carry install command: {out}"
    );
}

/// uninstall 必须尊重 --dry-run/--skill-only/--mcp-only：此前这些开关
/// 被解析后丢弃，--dry-run 照样真删；--skill-only 与 --mcp-only 同给
/// 什么都不做却报成功。卸载只删自己的 SKILL.md，用户文件保留。
#[test]
fn uninstall_respects_dry_run_and_only_flags() {
    let home = temp_dir("uninstall-opts");
    let run_home = |args: &[&str]| {
        let out = guardvet()
            .args(args)
            .env("GUARDVET_HOME", &home)
            .env("HOME", &home)
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let skill_md = home.join(".claude/skills/guardvet/SKILL.md");
    let cfg = home.join(".claude.json");

    // 互斥开关同给：用法错误，不假成功
    let (code, _, err) = run_home(&["install", "claude", "--skill-only", "--mcp-only", "--yes"]);
    assert_eq!(code, 2, "both-only must be usage error: {}", err);
    assert!(!skill_md.exists() && !cfg.exists());

    let (code, _, _) = run_home(&["install", "claude", "--yes"]);
    assert_eq!(code, 0);
    assert!(skill_md.exists() && cfg.exists());
    // 用户放进 Skill 目录的文件
    let note = home.join(".claude/skills/guardvet/my-notes.txt");
    std::fs::write(&note, "mine").unwrap();

    // --dry-run 只预览：什么都不删
    let (code, out, _) = run_home(&["uninstall", "claude", "--dry-run", "--yes"]);
    assert_eq!(code, 0);
    assert!(out.contains("只预览"), "{}", out);
    assert!(skill_md.exists(), "dry-run must not delete skill");
    assert!(
        std::fs::read_to_string(&cfg).unwrap().contains("guardvet"),
        "dry-run must not touch MCP config"
    );

    // --skill-only 只删 Skill，MCP 条目保留；用户文件保留
    let (code, _, _) = run_home(&["uninstall", "claude", "--skill-only", "--yes"]);
    assert_eq!(code, 0);
    assert!(!skill_md.exists());
    assert!(note.exists(), "user file in skill dir must be kept");
    assert!(
        std::fs::read_to_string(&cfg).unwrap().contains("guardvet"),
        "skill-only must keep MCP entry"
    );

    // --mcp-only 只删 MCP 条目
    let (code, _, _) = run_home(&["uninstall", "claude", "--mcp-only", "--yes"]);
    assert_eq!(code, 0);
    assert!(
        !std::fs::read_to_string(&cfg).unwrap().contains("guardvet"),
        "mcp-only must remove MCP entry"
    );
    assert!(note.exists());

    // uninstall --list 是用法错误，不静默列探测
    let (code, _, _) = run_home(&["uninstall", "--list", "claude"]);
    assert_eq!(code, 2);
}

/// MCP 信封严格化（#3）：无 id 通知永不执行/不回复、params 未知键
/// 报错不执行、id 逐字回显、未知工具 -32602、坏信封 -32600。
/// 此前无 id 的 tools/call 会真跑工具并回 id:null。
#[cfg(unix)]
#[test]
fn mcp_envelope_strict_and_notifications_never_run() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-mcp-envelope");
    let marker = dir.join("ran.marker");
    let fake = dir.join("svgvet");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\ntouch \"{}\"\necho fake-svgvet\n",
            marker.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-mcp-envelope");
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", &dir)
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        for line in [
            // 无 id 的 tools/call：通知，不执行不回复
            r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"check_svg","arguments":{"file":"a.svg"}}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            // 大整数 id 逐字回显（此前经 f64 变 ...992）
            r#"{"jsonrpc":"2.0","id":9007199254740993,"method":"ping"}"#,
            // params 拼错键：-32602 不执行
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"check_svg","argument":{"file":"a.svg"}}}"#,
            // 未知工具：协议错误 -32602，不是 isError 结果
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#,
            // 坏信封：缺 jsonrpc / id 类型不对 / 顶层非对象 / 重复 id
            r#"{"id":4,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#,
            r#"42"#,
            r#"{"jsonrpc":"2.0","id":5,"id":6,"method":"ping"}"#,
            // tools/list 伪造 cursor 不假装第一页；_meta 正常放行
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/list","params":{"cursor":"abc"}}"#,
            r#"{"jsonrpc":"2.0","id":8,"method":"ping","params":{"_meta":{"progressToken":"t"}}}"#,
            // 带 id 的 notifications/* 不再让客户端干等
            r#"{"jsonrpc":"2.0","id":9,"method":"notifications/initialized"}"#,
            // 哨兵：证明服务器还活着且前面无多余回复
            r#"{"jsonrpc":"2.0","id":99,"method":"ping"}"#,
        ] {
            writeln!(stdin, "{}", line).unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "mcp server crashed");
    assert!(
        !marker.exists(),
        "notification / bad params must never run the tool"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.len(),
        11,
        "one reply per request, none for notifications: {}",
        stdout
    );
    assert!(lines[0].contains("\"id\":9007199254740993"), "{}", lines[0]);
    assert!(
        lines[1].contains("-32602") && lines[1].contains("\"id\":2"),
        "{}",
        lines[1]
    );
    assert!(
        lines[2].contains("-32602")
            && lines[2].contains("nope")
            && !lines[2].contains("\"result\""),
        "{}",
        lines[2]
    );
    assert!(
        lines[3].contains("-32600") && lines[3].contains("\"id\":4"),
        "{}",
        lines[3]
    );
    assert!(
        lines[4].contains("-32600") && lines[4].contains("\"id\":null"),
        "{}",
        lines[4]
    );
    assert!(
        lines[5].contains("-32600") && lines[5].contains("\"id\":null"),
        "{}",
        lines[5]
    );
    assert!(
        lines[6].contains("-32600") && lines[6].contains("\"id\":null"),
        "{}",
        lines[6]
    );
    assert!(
        lines[7].contains("-32602") && lines[7].contains("\"id\":7"),
        "{}",
        lines[7]
    );
    assert!(
        lines[8].contains("\"id\":8") && lines[8].contains("\"result\""),
        "{}",
        lines[8]
    );
    assert!(
        lines[9].contains("-32601") && lines[9].contains("\"id\":9"),
        "{}",
        lines[9]
    );
    assert!(lines[10].contains("\"id\":99"), "{}", lines[10]);
}

/// issue #4：空账本 verify 必须非零；strict 不得在已存在空账本上静默起新链。
#[test]
fn audit_evidence_empty_ledger_rejected() {
    let dir = temp_dir("audit-empty");
    let ledger = dir.join("e.jsonl");
    std::fs::write(&ledger, "").unwrap();
    let lp = ledger.to_str().unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", lp]);
    assert_ne!(code, 0, "empty ledger verify must fail: {}", out);
    assert!(out.contains("为空"), "{}", out);
    // strict + 已存在空账本：拒绝且不写入
    let (code, out, _) = run(&["audit", "--policy", "strict", "--evidence", lp, "x.rar"]);
    assert_ne!(code, 0, "strict on empty ledger must fail: {}", out);
    assert!(out.contains("空"), "{}", out);
    assert_eq!(std::fs::read_to_string(&ledger).unwrap(), "");
    // strict + 不存在账本：才是新链（x.rar skipped 门禁码 1，但证据应落账）
    let fresh = dir.join("fresh.jsonl");
    let fp = fresh.to_str().unwrap();
    let (code, out, _) = run(&["audit", "--policy", "strict", "--evidence", fp, "x.rar"]);
    assert_eq!(code, 1, "skipped gate: {}", out);
    assert!(fresh.exists());
    let (code, out, _) = run(&["audit", "--verify-evidence", fp]);
    assert_eq!(code, 0, "fresh chain verifies: {}", out);
}

/// issue #4：verify 必须真 JSON 严格解析——合法 JSON 加空格通过，
/// 额外/重复键、改 format、非 JSON 行一律拒绝。
#[test]
fn audit_evidence_verify_strict_json() {
    let dir = temp_dir("audit-strict-json");
    let ledger = dir.join("e.jsonl");
    let lp = ledger.to_str().unwrap().to_string();
    let (code, out, _) = run(&[
        "audit",
        "--policy",
        "report-only",
        "--evidence",
        &lp,
        "x.rar",
    ]);
    assert_eq!(code, 0, "{}", out);
    let orig = std::fs::read_to_string(&ledger).unwrap();

    // 合法 JSON 仅加空格（结构处）：应通过
    let spaced = orig
        .replace("\":\"", "\" : \"")
        .replace(",\"", ", \"")
        .replace("\":[", "\" : [")
        .replace("\":{", "\" : {")
        .replace("\":true", "\" : true")
        .replace("\":null", "\" : null");
    assert_ne!(spaced, orig);
    std::fs::write(&ledger, &spaced).unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", &lp]);
    assert_eq!(code, 0, "spaced legal JSON must pass: {}", out);

    // 顶层额外键：拒绝
    let extra = format!(
        "{},\"extra\":1}}\n",
        orig.trim_end().strip_suffix('}').unwrap()
    );
    std::fs::write(&ledger, &extra).unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", &lp]);
    assert_ne!(code, 0, "extra top-level key must fail: {}", out);

    // record 内额外键：拒绝
    let rec_extra = orig.replacen("\"entries\":[", "\"extra\":1,\"entries\":[", 1);
    std::fs::write(&ledger, &rec_extra).unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", &lp]);
    assert_ne!(code, 0, "extra record key must fail: {}", out);

    // 重复键：拒绝
    let dup = orig.replacen(
        "\"format\":\"guardvet-evidence/1\"",
        "\"format\":\"guardvet-evidence/1\",\"format\":\"guardvet-evidence/1\"",
        1,
    );
    std::fs::write(&ledger, &dup).unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", &lp]);
    assert_ne!(code, 0, "duplicate key must fail: {}", out);

    // 改 format 值：拒绝
    let badfmt = orig.replace("guardvet-evidence/1", "guardvet-evidence/2");
    std::fs::write(&ledger, &badfmt).unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", &lp]);
    assert_ne!(code, 0, "bad format must fail: {}", out);

    // 非 JSON 行：拒绝
    std::fs::write(&ledger, format!("{}not json\n", orig)).unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", &lp]);
    assert_ne!(code, 0, "non-JSON line must fail: {}", out);

    // 字段类型错（pass 改字符串）：拒绝
    let badtype = orig.replace("\"pass\":false", "\"pass\":\"false\"");
    std::fs::write(&ledger, &badtype).unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", &lp]);
    assert_ne!(code, 0, "wrong field type must fail: {}", out);
}

/// issue #4：--evidence 拒绝非普通文件与账本=被审文件。
#[cfg(unix)]
#[test]
fn audit_evidence_rejects_non_regular_and_self() {
    let dir = temp_dir("audit-nonregular");
    // /dev/null 作账本：不得报证据已追加
    let (code, out, _) = run(&[
        "audit",
        "--policy",
        "report-only",
        "--evidence",
        "/dev/null",
        "x.rar",
    ]);
    assert_ne!(code, 0, "/dev/null ledger must fail: {}", out);
    assert!(out.contains("非普通文件"), "{}", out);
    // verify /dev/null（空）同样非零
    let (code, out, _) = run(&["audit", "--verify-evidence", "/dev/null"]);
    assert_ne!(code, 0, "verify /dev/null must fail: {}", out);
    // 目录作账本
    let dp = dir.to_str().unwrap().to_string();
    let (code, out, _) = run(&[
        "audit",
        "--policy",
        "report-only",
        "--evidence",
        &dp,
        "x.rar",
    ]);
    assert_ne!(code, 0, "directory ledger must fail: {}", out);
    assert!(out.contains("非普通文件"), "{}", out);
    // 符号链接指向 /dev/null
    let link = dir.join("link.jsonl");
    std::os::unix::fs::symlink("/dev/null", &link).unwrap();
    let lp = link.to_str().unwrap().to_string();
    let (code, out, _) = run(&[
        "audit",
        "--policy",
        "report-only",
        "--evidence",
        &lp,
        "x.rar",
    ]);
    assert_ne!(code, 0, "symlink to /dev/null must fail: {}", out);
    assert!(out.contains("非普通文件"), "{}", out);
    // 账本 = 被审文件：拒绝且文件不变
    let target = dir.join("a.rar");
    std::fs::write(&target, "original").unwrap();
    let tp = target.to_str().unwrap().to_string();
    let (code, out, _) = run(&["audit", "--policy", "report-only", "--evidence", &tp, &tp]);
    assert_ne!(code, 0, "ledger==audited must fail: {}", out);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "original");
    // 经符号链接指向被审文件：同样拒绝
    let link2 = dir.join("link2.jsonl");
    std::os::unix::fs::symlink(&target, &link2).unwrap();
    let l2 = link2.to_str().unwrap().to_string();
    let (code, out, _) = run(&["audit", "--policy", "report-only", "--evidence", &l2, &tp]);
    assert_ne!(code, 0, "symlink ledger==audited must fail: {}", out);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "original");
}

/// issue #4：FIFO 作账本必须立即拒绝，不得挂起。
#[cfg(unix)]
#[test]
fn audit_evidence_rejects_fifo_without_hanging() {
    let dir = temp_dir("audit-fifo");
    let fifo = dir.join("e.fifo");
    let st = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(st.success());
    let fp = fifo.to_str().unwrap().to_string();
    let (code, out, _) = run(&[
        "audit",
        "--policy",
        "report-only",
        "--evidence",
        &fp,
        "x.rar",
    ]);
    assert_ne!(code, 0, "FIFO ledger must fail: {}", out);
    assert!(out.contains("非普通文件"), "{}", out);
    let (code, out, _) = run(&["audit", "--verify-evidence", &fp]);
    assert_ne!(code, 0, "verify FIFO must fail: {}", out);
}

/// issue #4：并发追加后链完整——多进程同时写同一账本，
/// 不得同 prev、不得粘行，verify 必须通过且条数齐全。
#[test]
fn audit_evidence_concurrent_appends_chain_intact() {
    let dir = temp_dir("audit-concurrent");
    let ledger = dir.join("e.jsonl");
    let lp = ledger.to_str().unwrap().to_string();
    let n = 24;
    let handles: Vec<_> = (0..n)
        .map(|_| {
            let lp = lp.clone();
            std::thread::spawn(move || {
                let out = guardvet()
                    .args([
                        "audit",
                        "--policy",
                        "report-only",
                        "--evidence",
                        &lp,
                        "x.rar",
                    ])
                    .output()
                    .unwrap();
                (
                    out.status.code().unwrap_or(-1),
                    String::from_utf8_lossy(&out.stdout).into_owned(),
                )
            })
        })
        .collect();
    for h in handles {
        let (code, out) = h.join().unwrap();
        assert_eq!(code, 0, "concurrent append must succeed: {}", out);
    }
    let text = std::fs::read_to_string(&ledger).unwrap();
    assert_eq!(
        text.lines().filter(|l| !l.trim().is_empty()).count(),
        n,
        "all records present, no glued lines:\n{}",
        text
    );
    let (code, out, _) = run(&["audit", "--verify-evidence", &lp]);
    assert_eq!(code, 0, "chain intact after concurrency: {}", out);
}

/// MCP 工具挂死不能把服务器无限拖住：超时杀直接子进程、报 [exit 124]
/// 与 isError，后续请求照答。此前 run_capture 无超时 child.wait() 死等。
#[cfg(unix)]
#[test]
fn mcp_tool_timeout_kills_hung_tool_and_server_survives() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-mcp-timeout");
    let fake = dir.join("svgvet");
    std::fs::write(&fake, "#!/bin/sh\necho start\n/bin/sleep 30\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-mcp-timeout");
    let started = std::time::Instant::now();
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", &dir)
        .env("HOME", &home)
        .env("GUARDVET_TOOL_TIMEOUT_SECS", "1")
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"check_svg","arguments":{{"file":"a.svg"}}}}}}"#
        )
        .unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"ping"}}"#).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "hung tool dragged MCP server: {:?}",
        started.elapsed()
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().unwrap_or("");
    assert!(first.contains("start"), "partial output kept: {}", first);
    assert!(first.contains("超时"), "timeout note missing: {}", first);
    assert!(first.contains("[exit 124]"), "exit 124 missing: {}", first);
    assert!(first.contains("\"isError\":true"), "{}", first);
    assert!(
        stdout.contains("\"id\":2"),
        "server did not answer ping after timeout: {}",
        stdout
    );
}

/// 工具已退出、孙进程占着输出管道：不能无限等读线程 join；宽限后
/// 返回已捕获输出并明示可能不完整，退出码如实 [exit 0] 但 isError。
#[cfg(unix)]
#[test]
fn mcp_grandchild_holding_pipe_does_not_hang() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-mcp-grandchild");
    let fake = dir.join("svgvet");
    std::fs::write(
        &fake,
        "#!/bin/sh\necho early\n(/bin/sleep 30; echo late) &\nexit 0\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-mcp-grandchild");
    let started = std::time::Instant::now();
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", &dir)
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"check_svg","arguments":{{"file":"a.svg"}}}}}}"#
        )
        .unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"ping"}}"#).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "grandchild pipe dragged MCP server: {:?}",
        started.elapsed()
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().unwrap_or("");
    assert!(first.contains("early"), "captured output kept: {}", first);
    assert!(
        first.contains("可能不完整"),
        "incomplete note missing: {}",
        first
    );
    assert!(first.contains("[exit 0]"), "real exit kept: {}", first);
    assert!(first.contains("\"isError\":true"), "{}", first);
    assert!(
        stdout.contains("\"id\":2"),
        "server did not answer ping: {}",
        stdout
    );
}

/// audit 里工具挂死同样超时：记 error + exit 124，门禁不通过，
/// 不无限等。此前 audit run_tool 无超时。
#[cfg(unix)]
#[test]
fn audit_tool_timeout_is_error_not_hang() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-audit-timeout");
    let fake = dir.join("svgvet");
    std::fs::write(&fake, "#!/bin/sh\n/bin/sleep 30\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-audit-timeout");
    let file = dir.join("a.svg");
    std::fs::write(&file, "<svg/>\n").unwrap();
    let started = std::time::Instant::now();
    let out = guardvet()
        .args(["audit", file.to_str().unwrap()])
        .env("PATH", &dir)
        .env("HOME", &home)
        .env("GUARDVET_TOOL_TIMEOUT_SECS", "1")
        .env_remove("USERPROFILE")
        .output()
        .unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "hung tool dragged audit: {:?}",
        started.elapsed()
    );
    assert_eq!(out.status.code(), Some(1), "audit gate must fail");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("error"), "status error: {}", stdout);
    assert!(stdout.contains("超时"), "timeout note: {}", stdout);
    // JSON 报告体（即证据记录体）里退出码记 124、状态 error
    let out = guardvet()
        .args(["audit", "--json", file.to_str().unwrap()])
        .env("PATH", &dir)
        .env("HOME", &home)
        .env("GUARDVET_TOOL_TIMEOUT_SECS", "1")
        .env_remove("USERPROFILE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"status\":\"error\",\"exit\":124"),
        "json exit 124: {}",
        stdout
    );
}

/// issue #4 收尾：哈希链不防截断，靠外部锚定 head。追加/复核输出
/// 必须带 head；--expect-head 与锚定值一致才通过，删尾条后链仍
/// 自洽但锚定比对必须失败；格式不对/没配 --verify-evidence/重复
/// 给出都退出 2，不静默忽略。
#[test]
fn audit_evidence_expect_head_detects_truncation() {
    let dir = temp_dir("audit-expect-head");
    let ledger = dir.join("e.jsonl");
    let lp = ledger.to_str().unwrap();
    for _ in 0..2 {
        let (code, out, _) = run(&["audit", "--evidence", lp, "x.rar"]);
        assert_eq!(code, 1, "skipped gate: {out}");
        assert!(out.contains(", head "), "append must print head: {out}");
    }
    let (code, out, _) = run(&["audit", "--verify-evidence", lp]);
    assert_eq!(code, 0, "{out}");
    let head = out.split(", head ").nth(1).unwrap().trim().to_string();
    assert_eq!(head.len(), 64, "{out}");
    let (code, out, _) = run(&["audit", "--verify-evidence", lp, "--expect-head", &head]);
    assert_eq!(code, 0, "anchored head matches: {out}");
    // 删尾条：链仍自洽，裸复核通过，锚定比对必须失败
    let text = std::fs::read_to_string(&ledger).unwrap();
    let first = text.lines().next().unwrap().to_string();
    std::fs::write(&ledger, format!("{first}\n")).unwrap();
    let (code, out, _) = run(&["audit", "--verify-evidence", lp]);
    assert_eq!(code, 0, "truncated chain is self-consistent: {out}");
    let (code, out, _) = run(&["audit", "--verify-evidence", lp, "--expect-head", &head]);
    assert_eq!(code, 1, "truncation must fail anchored verify: {out}");
    assert!(out.contains("截断"), "{out}");
    // 参数误用一律退出 2
    for args in [
        vec!["audit", "--verify-evidence", lp, "--expect-head", "xyz"],
        vec!["audit", "--expect-head", &head, "x.rar"],
        vec![
            "audit",
            "--verify-evidence",
            lp,
            "--expect-head",
            &head,
            "--expect-head",
            &head,
        ],
    ] {
        let (code, out, err) = run(&args);
        assert_eq!(code, 2, "{args:?} must exit 2: {out} {err}");
    }
}

#[test]
fn check_make_missing_subcommand_shows_usage_not_unknown() {
    for args in [&["check"][..], &["check", "bogus"][..], &["make"][..]] {
        let (code, _, err) = run(args);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.contains("用法: guardvet"), "{args:?}: {err}");
        assert!(!err.contains("未知子命令"), "{args:?}: {err}");
    }
    let (code, _, err) = run(&["boguscmd"]);
    assert_eq!(code, 2);
    assert!(err.contains("未知子命令"), "{err}");
}

/// 管道提前关闭（`| head -1`）不能 panic 崩溃：写失败安静忽略，
/// 退出码仍是命令本身的语义码。此前 println! panic + panic=abort
/// 直接退出 134 并打印 panic 信息。
#[test]
fn closed_stdout_pipe_no_panic_keeps_exit_code() {
    // 600 个长名 skipped 条目的 JSON 报告（约 95KB）超过管道缓冲，
    // 写入必然撞上已关闭的读端；参数总长控制在 Windows 命令行
    // 上限（32767 字符）之内。skipped 不算通过，退出码应为 1。
    let files: Vec<String> = (0..600)
        .map(|i| format!("nope-{i:04}-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx.txt"))
        .collect();
    let mut child = guardvet()
        .arg("audit")
        .arg("--json")
        .args(&files)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn guardvet");
    drop(child.stdout.take());
    let out = child.wait_with_output().expect("wait guardvet");
    assert_eq!(out.status.code(), Some(1), "status: {:?}", out.status);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("panicked"), "stderr: {err}");
}

/// 非 UTF-8 参数（GBK 字节文件名等）不能 panic 崩溃：转发命令把
/// 原始字节原样交给底层工具，内部命令明确报错退出 2。此前
/// env::args() 遇非 UTF-8 直接 panic + panic=abort 退出 134。
#[cfg(unix)]
#[test]
fn non_utf8_args_forward_verbatim_and_internal_cmds_error_not_panic() {
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-nonutf8");
    let fake = dir.join("unpackvet");
    // 把收到的第 2 个参数（文件名）以十六进制打印，验原始字节未被改写。
    std::fs::write(
        &fake,
        "#!/bin/sh\nprintf '%s' \"$2\" | od -An -tx1 | tr -d ' \\n'\necho\nexit 3\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-nonutf8");
    let bad_name = std::ffi::OsString::from_vec(b"\xff\xfe.zip".to_vec());
    let out = guardvet()
        .arg("check")
        .arg("archive")
        .arg(&bad_name)
        .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
        .env("HOME", &home)
        .output()
        .expect("run guardvet non-utf8 forward");
    assert_eq!(out.status.code(), Some(3), "status: {:?}", out.status);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "fffe2e7a6970",
        "原始字节应原样转发"
    );
    // 内部命令 audit 收到非 UTF-8 参数：明确报错退出 2，不崩溃。
    let out = guardvet()
        .arg("audit")
        .arg(&bad_name)
        .output()
        .expect("run guardvet non-utf8 audit");
    assert_eq!(out.status.code(), Some(2), "status: {:?}", out.status);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("UTF-8"), "{err}");
    assert!(!err.contains("panicked"), "{err}");
    // 未知非 UTF-8 子命令同样退出 2，不崩溃。
    let out = guardvet()
        .arg(&bad_name)
        .output()
        .expect("run guardvet non-utf8 unknown");
    assert_eq!(out.status.code(), Some(2), "status: {:?}", out.status);
}

#[test]
fn help_and_version_reject_extra_args() {
    for args in [
        &["--help", "bogus"][..],
        &["--version", "bogus"][..],
        &["help", "check"][..],
    ] {
        let (code, _, err) = run(args);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.contains("用法: guardvet"), "{args:?}: {err}");
    }
}

/// audit 输出截断必须明示：工具输出超 200000 字节时报告/账本带
/// output_truncated:true（output_sha256 只覆盖已捕获部分），strict
/// 证据门禁不通过；账本仍可复核。`-` 开头文件名经 audit 分发时
/// 加 ./ 前缀，不被底层工具当开关吞掉。
#[cfg(unix)]
#[test]
fn audit_truncated_output_marked_and_dash_file_not_swallowed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("audit-trunc-bin");
    let home = temp_dir("audit-trunc-home");
    // svgvet 假工具：输出 300KB 后 exit 0
    let fake = dir.join("svgvet");
    std::fs::write(&fake, "#!/bin/sh\nprintf '%300000s\\n' x\nexit 0\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let svg = dir.join("big.svg");
    std::fs::write(&svg, "<svg/>").unwrap();

    // standard：exit 0 照常 pass，但截断必须明示
    let out = guardvet()
        .args(["audit", "--json"])
        .arg(&svg)
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", stdout);
    assert!(stdout.contains("\"output_truncated\":true"), "{}", stdout);

    // strict：证据不完整，不通过；账本本身可复核
    let ledger = dir.join("led.jsonl");
    let out = guardvet()
        .args(["audit", "--policy", "strict", "--evidence"])
        .arg(&ledger)
        .arg("--json")
        .arg(&svg)
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{}", stdout);
    assert!(stdout.contains("\"pass\":false"), "{}", stdout);
    let out = guardvet()
        .args(["audit", "--verify-evidence"])
        .arg(&ledger)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "ledger with new field must verify"
    );

    // `-dash.zip`：转发时变 ./-dash.zip，假工具回显参数证明没被吞
    let fake = dir.join("unpackvet");
    std::fs::write(&fake, "#!/bin/sh\necho \"ARGS:$@\"\nexit 1\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(dir.join("-dash.zip"), "x").unwrap();
    let out = guardvet()
        .args(["audit", "--", "-dash.zip"])
        .current_dir(&dir)
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{}", stdout);
    assert!(stdout.contains("./-dash.zip"), "{}", stdout);
}

/// MCP 类型化 file 参数以 `-` 开头时不能被当开关吞掉：file:"--help"
/// 此前返回底层工具帮助 + [exit 0] + isError:false，文件根本没查。
/// 现在加 ./ 前缀按路径转发；file:"-" 明确报错。
#[cfg(unix)]
#[test]
fn mcp_file_dash_prefixed_not_swallowed_as_flag() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("mcp-dash-bin");
    let home = temp_dir("mcp-dash-home");
    let fake = dir.join("unpackvet");
    std::fs::write(&fake, "#!/bin/sh\necho \"ARGS:$@\"\nexit 0\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut child = guardvet()
        .arg("mcp")
        .current_dir(&dir)
        .env("PATH", &dir)
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"check_archive","arguments":{{"file":"--help"}}}}}}"#
        )
        .unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"check_archive","arguments":{{"file":"-"}}}}}}"#
        )
        .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{}", stdout);
    assert!(lines[0].contains("./--help"), "{}", lines[0]);
    assert!(lines[1].contains("[exit 2]"), "{}", lines[1]);
    assert!(lines[1].contains("\"isError\":true"), "{}", lines[1]);
}

/// 卸载 Skill 身份只认顶层 name：嵌套 metadata.name: guardvet +
/// 顶层 name 是用户自己的时，文件必须保留（此前误认后无备份删除）。
#[test]
fn uninstall_keeps_skill_with_nested_metadata_name() {
    let home = temp_dir("uninstall-nested");
    let skill_md = home.join(".claude/skills/guardvet/SKILL.md");
    std::fs::create_dir_all(skill_md.parent().unwrap()).unwrap();
    std::fs::write(
        &skill_md,
        "---\ndescription: mine\nmetadata:\n  name: guardvet\nname: my-own-skill\n---\nbody\n",
    )
    .unwrap();
    let out = guardvet()
        .args(["uninstall", "claude", "--skill-only", "--yes"])
        .env("GUARDVET_HOME", &home)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(skill_md.exists(), "user skill must be kept");
}

/// doctor 假就绪修复：工具文件在但 --version 非零退出（共享库
/// 缺失类），必须报 broken/异常且 doctor 非零退出，不能 [ok]
/// 「全部工具就绪」——agent 拿 doctor 当门禁会被假成功放行。
#[cfg(unix)]
#[test]
fn doctor_broken_tool_not_ready() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("fakebin-broken");
    let fake = dir.join("unpackvet");
    std::fs::write(
        &fake,
        "#!/bin/sh\necho 'FATAL: shared library missing'\nexit 3\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("home-broken");
    let out = guardvet()
        .args(["doctor", "--json"])
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"broken\":true"), "{}", stdout);
    assert!(stdout.contains("退出码 3"), "{}", stdout);
    assert!(
        !stdout.contains("FATAL"),
        "error line must not pose as version: {}",
        stdout
    );
    let out = guardvet()
        .args(["doctor"])
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("[异常]"), "{}", stdout);
    assert!(!stdout.contains("全部工具就绪"), "{}", stdout);
}

/// audit TOCTOU：文件在检查期间被换，pass 不能绑到没被检查过
/// 的字节上——检查后复算哈希，不一致记 error、strict 不通过。
#[cfg(unix)]
#[test]
fn audit_file_changed_during_check_is_error() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("audit-swap-bin");
    let zip = dir.join("swap.zip");
    std::fs::write(&zip, "MALICIOUS").unwrap();
    let fake = dir.join("unpackvet");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\nprintf CLEAN > '{}'\necho ok\nexit 0\n",
            zip.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("audit-swap-home");
    let out = guardvet()
        .args(["audit", "--policy", "strict", "--evidence"])
        .arg(dir.join("swap-led.jsonl"))
        .arg("--json")
        .arg(&zip)
        .env("PATH", &dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"status\":\"error\""), "{}", stdout);
    assert!(stdout.contains("\"pass\":false"), "{}", stdout);
}

/// audit 账本在检查期间被删：strict 拒绝静默起新链报通过，
/// 且不把账本文件建回来掩盖删除。
#[cfg(unix)]
#[test]
fn audit_ledger_deleted_during_check_fails() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("audit-ledger-bin");
    let zip = dir.join("a.zip");
    std::fs::write(&zip, "data").unwrap();
    let ledger = dir.join("led.jsonl");
    let fake = dir.join("unpackvet");
    std::fs::write(&fake, "#!/bin/sh\necho '{}'\nexit 0\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = temp_dir("audit-ledger-home");
    let run_audit = |dir: &PathBuf| {
        guardvet()
            .args(["audit", "--policy", "strict", "--evidence"])
            .arg(&ledger)
            .arg(&zip)
            .env("PATH", dir)
            .env("HOME", &home)
            .output()
            .unwrap()
    };
    assert_eq!(run_audit(&dir).status.code(), Some(0));
    assert!(ledger.exists());
    // 第二轮：工具在检查期间删账本
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n/bin/rm -f '{}'\necho '{{}}'\nexit 0\n",
            ledger.display()
        ),
    )
    .unwrap();
    let out = run_audit(&dir);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(!ledger.exists(), "ledger must not be silently recreated");
}

/// MCP 非 UTF-8 请求整行拒绝不执行：此前字符串值内的 GBK
/// 字节被 lossy 换成 U+FFFD 后照常调用，会查错文件。
#[cfg(unix)]
#[test]
fn mcp_non_utf8_request_not_executed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("mcp-utf8-bin");
    let home = temp_dir("mcp-utf8-home");
    let fake = dir.join("unpackvet");
    std::fs::write(&fake, "#!/bin/sh\necho RAN\nexit 0\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut child = guardvet()
        .arg("mcp")
        .env("PATH", &dir)
        .env("HOME", &home)
        .env_remove("USERPROFILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        let mut req = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"check_archive\",\"arguments\":{\"file\":\"".to_vec();
        req.extend_from_slice(&[0xC4, 0xE3, 0xBA, 0xC3]);
        req.extend_from_slice(b".zip\"}}}\n");
        stdin.write_all(&req).unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"ping"}}"#).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("-32700"), "{}", stdout);
    assert!(!stdout.contains("RAN"), "tool must not run: {}", stdout);
    assert!(stdout.contains("\"id\":2"), "server survives: {}", stdout);
}

/// install 半装修复：MCP 配置是断链符号链接时整单拒绝，
/// Skill 不先写（此前 Skill 写成功、MCP 失败留半装）。
#[cfg(unix)]
#[test]
fn install_broken_symlink_mcp_refused_nothing_written() {
    let home = temp_dir("install-brokenlink");
    std::os::unix::fs::symlink(home.join("nope/config.json"), home.join(".claude.json")).unwrap();
    let out = guardvet()
        .args(["install", "claude", "--yes"])
        .env("GUARDVET_HOME", &home)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        !home.join(".claude/skills/guardvet/SKILL.md").exists(),
        "skill must not be written when MCP target is a broken symlink"
    );
}

/// 卸载 Skill 删前备份：用户改过的 guardvet Skill（自己的
/// 笔记）卸载后能在备份里找回，不永久丢失。
#[test]
fn uninstall_skill_backed_up_before_delete() {
    let home = temp_dir("uninstall-backup");
    let skill_md = home.join(".claude/skills/guardvet/SKILL.md");
    std::fs::create_dir_all(skill_md.parent().unwrap()).unwrap();
    std::fs::write(&skill_md, "---\nname: guardvet\n---\nUSER NOTES\n").unwrap();
    let out = guardvet()
        .args(["uninstall", "claude", "--skill-only", "--yes"])
        .env("GUARDVET_HOME", &home)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(!skill_md.exists());
    let backups: Vec<_> = std::fs::read_dir(skill_md.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("guardvet-bak"))
        .collect();
    assert_eq!(backups.len(), 1, "exactly one backup kept");
    let text = std::fs::read_to_string(backups[0].path()).unwrap();
    assert!(text.contains("USER NOTES"), "{}", text);
}
