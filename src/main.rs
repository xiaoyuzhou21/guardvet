//! guardvet — vet 系工具统一入口（聚合层）
//!
//! 一个二进制、一个 MCP 服务器、一个路由 Skill，把已安装的 vet 系工具
//! 聚合到同一组子命令下。guardvet 本身不内嵌任何检查逻辑：它只做路由，
//! 把参数原样转发给对应的独立工具并透传退出码。工具没装时，给出中文
//! 一键安装命令，而不是假装能跑。
//!
//! guardvet is an aggregation layer only: it routes subcommands to the
//! independently installed vet tools and passes through their exit codes.
//! It embeds no checking logic of its own.

#![forbid(unsafe_code)]

mod audit;

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const VERSION: &str = env!("CARGO_PKG_VERSION");

// 输出一律走下面四个宏，不用 println!/eprintln!：管道被提前关闭时
// （`guardvet doctor | head -1`、agent 只读首行就关掉 stdout）
// println! 会 panic，本包 panic=abort 直接崩溃退出 134 并打印
// panic 信息。写失败在这里安静忽略，退出码仍是命令本身的语义码。
macro_rules! sayln {
    () => {{
        use std::io::Write as _;
        let _ = writeln!(io::stdout().lock());
    }};
    ($($t:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(io::stdout().lock(), $($t)*);
    }};
}
macro_rules! esayln {
    () => {{
        use std::io::Write as _;
        let _ = writeln!(io::stderr().lock());
    }};
    ($($t:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(io::stderr().lock(), $($t)*);
    }};
}
macro_rules! say {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        let _ = write!(io::stdout().lock(), $($t)*);
    }};
}
macro_rules! esay {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        let _ = write!(io::stderr().lock(), $($t)*);
    }};
}

// ---------------------------------------------------------------- 语言 lang

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Lang {
    Zh,
    En,
}

impl Lang {
    fn code(self) -> &'static str {
        match self {
            Lang::Zh => "zh",
            Lang::En => "en",
        }
    }
    /// pick(zh, en)
    fn t<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }
}

/// 从参数里抽出 guardvet 自己的 --lang zh|en（任意位置），其余原样保留。
/// 中文是默认语言。返回 Err(()) 表示 --lang 值不合法。
/// 参数全程用 OsString：非 UTF-8 的文件名（如 GBK 字节名）不是开关，
/// 原样保留转发给底层工具，绝不像 env::args() 那样 panic 崩溃。
fn extract_lang(args: &[OsString]) -> Result<(Lang, Vec<OsString>), ()> {
    let mut lang = Lang::Zh;
    let mut seen_lang = false;
    let mut rest = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a.to_str() == Some("--") {
            // `--` 之后是给底层工具的位置参数，原样透传，
            // 其中即使出现 --lang 也不再是 guardvet 的开关。
            rest.extend(args[i..].iter().cloned());
            break;
        }
        // 带值选项的值不是 guardvet 开关：--out --lang 时 --lang 是
        // 输出文件名，不能抽走。已知带值选项后的 token 原样保留。
        if matches!(
            a.to_str(),
            Some("--out" | "--output" | "--evidence" | "--policy" | "--expect-head" | "--seed")
        ) {
            rest.push(a.clone());
            if let Some(v) = args.get(i + 1) {
                rest.push(v.clone());
                i += 2;
            } else {
                i += 1;
            }
        } else if a.to_str() == Some("--lang") {
            if seen_lang {
                return Err(());
            }
            seen_lang = true;
            let v = args.get(i + 1).and_then(|v| v.to_str()).ok_or(())?;
            lang = parse_lang(v)?;
            i += 2;
        } else if let Some(v) = a.to_str().and_then(|a| a.strip_prefix("--lang=")) {
            if seen_lang {
                return Err(());
            }
            seen_lang = true;
            lang = parse_lang(v)?;
            i += 1;
        } else {
            rest.push(a.clone());
            i += 1;
        }
    }
    Ok((lang, rest))
}

fn parse_lang(v: &str) -> Result<Lang, ()> {
    match v {
        "zh" | "zh-CN" | "cn" => Ok(Lang::Zh),
        "en" | "en-US" => Ok(Lang::En),
        _ => Err(()),
    }
}

// ------------------------------------------------------------ 工具注册表 tools

struct Tool {
    /// 二进制名（PATH 上查找的名字）
    bin: &'static str,
    /// GitHub 仓（owner/repo）
    repo: &'static str,
    /// crates.io 包名（None = 不在 crates 上）
    krate: Option<&'static str>,
    /// 仓里是否有 install.sh 一键脚本
    install_sh: bool,
    /// 该工具是否接受 --lang zh|en（接受才转发，避免未知参数报错）。
    /// 2026-12-28 同步：svgvet>=0.1.1 / mojivet>=0.1.2 /
    /// ingestvet>=0.1.3 / routeposter>=0.1.4 已补齐 --lang，全部转发。
    lang_forward: bool,
    desc_zh: &'static str,
    desc_en: &'static str,
}

const TOOLS: &[Tool] = &[
    Tool {
        bin: "unpackvet",
        repo: "xiaoyuzhou21/unpackvet",
        krate: Some("unpackvet"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "解压前体检 ZIP/TAR/gzip：穿越、链接逃逸、压缩炸弹、乱码",
        desc_en: "Vet ZIP/TAR/gzip before extraction: traversal, link escape, bombs, mojibake",
    },
    Tool {
        bin: "sendvet",
        repo: "xiaoyuzhou21/sendvet",
        krate: Some("sendvet"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "发 Office 文件前查隐藏表/修订/批注等泄漏，只报不改",
        desc_en: "Check Office files for hidden sheets/revisions/comments before sending",
    },
    Tool {
        bin: "svgvet",
        repo: "xiaoyuzhou21/svgvet",
        krate: Some("svgvet"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "AI 生成 SVG 入库前安全+质量双轴审查，只报不改",
        desc_en: "Security + quality vetting for AI-generated SVG, report-only",
    },
    Tool {
        bin: "mojivet",
        repo: "xiaoyuzhou21/mojivet",
        krate: Some("mojivet"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "中文 CSV 进 Excel 前查 GBK 乱码/长数字/公式注入，可修复",
        desc_en: "Chinese CSV mojibake / long-number / formula-injection check and fix",
    },
    Tool {
        bin: "allowvet",
        repo: "xiaoyuzhou21/allowvet",
        krate: Some("allowvet"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "拿危险命令语料模拟三家 agent 放行规则，找白名单静默放行",
        desc_en: "Simulate agent allowlist rules against a dangerous-command corpus",
    },
    Tool {
        bin: "ingestvet",
        repo: "xiaoyuzhou21/ingestvet",
        krate: Some("ingestvet"),
        install_sh: false,
        lang_forward: true,
        desc_zh: "文件喂 agent 前确定性打包 JSONL + 回执对账",
        desc_en: "Deterministic pack + receipt before feeding files to an agent",
    },
    Tool {
        bin: "receiptvet",
        repo: "xiaoyuzhou21/receiptvet",
        krate: Some("receiptvet"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "确定性回执账本 receipt/1 + 污点授权 taint/1",
        desc_en: "Deterministic receipt ledger (receipt/1) + taint authorization (taint/1)",
    },
    Tool {
        bin: "probevet",
        repo: "xiaoyuzhou21/probevet",
        krate: Some("probevet"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "有界并行跑外部命令：超时/进程组 kill/输出上限/预算",
        desc_en: "Bounded parallel command runner: timeouts, output caps, budgets",
    },
    Tool {
        bin: "ctxscrub",
        repo: "xiaoyuzhou21/ctxscrub",
        krate: Some("ctxscrub"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "上下文治理：provenance 打标、写入闸门、可撤销哈希账本",
        desc_en: "Context governance: provenance tags, write gates, revocable hash ledger",
    },
    Tool {
        bin: "dioramafit",
        repo: "xiaoyuzhou21/dioramafit",
        krate: Some("dioramafit"),
        install_sh: true,
        lang_forward: true,
        desc_zh: "一颗种子生成微缩岛屿 GLB + 等距预览 + JSON 清单",
        desc_en: "Seeded miniature island dioramas: GLB + isometric preview + manifest",
    },
    Tool {
        bin: "routeposter",
        repo: "xiaoyuzhou21/routeposter",
        krate: Some("routeposter"),
        install_sh: false,
        lang_forward: true,
        desc_zh: "GPX 轨迹生成 1080×1920 竖屏动画 SVG 海报",
        desc_en: "GPX track to a 1080x1920 vertical animated SVG route poster",
    },
];

pub(crate) fn tool(bin: &str) -> &'static Tool {
    TOOLS
        .iter()
        .find(|t| t.bin == bin)
        .expect("registered tool")
}

/// 给缺失工具的一键安装命令（按可用渠道诚实列出）。
pub(crate) fn install_hint(t: &Tool, lang: Lang) -> String {
    let mut s = String::new();
    s.push_str(lang.t(
        &format!(
            "未找到工具 `{}`（{}）。\nguardvet 是聚合入口，不内嵌该工具；请先安装它，任选一种方式：\n",
            t.bin, t.desc_zh
        ),
        &format!(
            "Tool `{}` not found ({}).\nguardvet is an aggregation entry point and does not embed it; install it first, any one way:\n",
            t.bin, t.desc_en
        ),
    ));
    if t.install_sh {
        s.push_str(&format!(
            "  curl -fsSL https://raw.githubusercontent.com/{}/main/install.sh | sh\n",
            t.repo
        ));
    }
    if let Some(k) = t.krate {
        s.push_str(&format!("  cargo install {}\n", k));
    }
    s.push_str(&format!(
        "  {}\n",
        lang.t(
            &format!(
                "或到 https://github.com/{}/releases 下载预编译包放进 PATH。",
                t.repo
            ),
            &format!(
                "or download a prebuilt binary from https://github.com/{}/releases and put it on PATH.",
                t.repo
            ),
        )
    ));
    s.push_str(lang.t(
        "装好后跑 `guardvet doctor` 复查全部工具状态。",
        "Then run `guardvet doctor` to re-check every tool.",
    ));
    s
}

// ---------------------------------------------------------- 查找二进制 locate

/// 在 PATH 以及常见安装目录（~/.local/bin、~/.cargo/bin）里找二进制。
pub(crate) fn locate(bin: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(path) = env::var_os("PATH") {
        dirs.extend(env::split_paths(&path).filter(|d| !d.as_os_str().is_empty()));
    }
    if let Some(home) = home_dir() {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".cargo").join("bin"));
    }
    for dir in dirs {
        for cand in candidates(&dir, bin) {
            if is_executable(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

fn candidates(dir: &Path, bin: &str) -> Vec<PathBuf> {
    if cfg!(windows) {
        let exts = env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string());
        let mut v = vec![dir.join(bin)];
        for e in exts.split(';').filter(|e| !e.is_empty()) {
            v.push(dir.join(format!("{}{}", bin, e.to_lowercase())));
            v.push(dir.join(format!("{}{}", bin, e.to_uppercase())));
        }
        v
    } else {
        vec![dir.join(bin)]
    }
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p)
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

// ---------------------------------------------------------------- 路由 route

/// 一次转发调用：目标工具 + 前缀参数 + 用户参数。
#[derive(Debug, PartialEq)]
struct Invocation {
    bin: &'static str,
    argv: Vec<OsString>,
}

fn inv(bin: &'static str, prefix: &[&str], rest: &[OsString]) -> Invocation {
    let mut argv: Vec<OsString> = prefix.iter().map(OsString::from).collect();
    argv.extend(rest.iter().cloned());
    Invocation { bin, argv }
}

/// 把 guardvet 子命令映射到目标工具调用。Err(()) = 用法错误（调用方打印帮助）。
fn route(args: &[OsString]) -> Result<Invocation, ()> {
    let (cmd, rest) = args.split_first().ok_or(())?;
    match cmd.to_str().unwrap_or("") {
        "check" => {
            let (what, rest) = rest.split_first().ok_or(())?;
            match what.to_str().unwrap_or("") {
                "archive" => Ok(inv("unpackvet", &["check"], rest)),
                "office" => Ok(inv("sendvet", &["check"], rest)),
                "svg" => Ok(inv("svgvet", &["check"], rest)),
                "csv" => {
                    // --fix 是 guardvet 侧的开关：转到 mojivet fix（需 --out）。
                    // 只认 `--` 之前的 --fix；其后是位置参数（如名为 --fix 的文件）。
                    let sep = rest
                        .iter()
                        .position(|a| a.to_str() == Some("--"))
                        .unwrap_or(rest.len());
                    if rest[..sep].iter().any(|a| a.to_str() == Some("--fix")) {
                        let rest: Vec<OsString> = rest
                            .iter()
                            .enumerate()
                            .filter(|(i, a)| *i >= sep || a.to_str() != Some("--fix"))
                            .map(|(_, a)| a.clone())
                            .collect();
                        Ok(inv("mojivet", &["fix"], &rest))
                    } else {
                        Ok(inv("mojivet", &["check"], rest))
                    }
                }
                _ => Err(()),
            }
        }
        "audit" => {
            let (what, rest) = rest.split_first().ok_or(())?;
            match what.to_str().unwrap_or("") {
                "allow" => {
                    // allowvet corpus 直接透传，其余默认 scan。
                    if rest.first().and_then(|s| s.to_str()) == Some("corpus") {
                        Ok(inv("allowvet", &[], rest))
                    } else {
                        Ok(inv("allowvet", &["scan"], rest))
                    }
                }
                _ => Err(()),
            }
        }
        "ingest" => Ok(inv("ingestvet", &[], rest)),
        "receipt" => Ok(inv("receiptvet", &[], rest)),
        "probe" => Ok(inv("probevet", &[], rest)),
        "ctx" => Ok(inv("ctxscrub", &[], rest)),
        "make" => {
            let (what, rest) = rest.split_first().ok_or(())?;
            match what.to_str().unwrap_or("") {
                "diorama" => Ok(inv("dioramafit", &[], rest)),
                "poster" => Ok(inv("routeposter", &[], rest)),
                _ => Err(()),
            }
        }
        _ => Err(()),
    }
}

// ---------------------------------------------------------------- 执行 exec

/// 给转发参数补 --lang（工具已收到用户自带的 --lang 时不重复补：
/// ingestvet/routeposter 等对重复 --lang 直接报错，MCP args 里可能自带）。
pub(crate) fn append_lang<T: AsRef<OsStr> + for<'a> From<&'a str>>(argv: &mut Vec<T>, lang: Lang) {
    // `--` 之后是位置参数：那里的 --lang 不算已带，补的 --lang 也
    // 必须插到 `--` 之前，否则会被底层工具当成文件名。
    let sep = argv
        .iter()
        .position(|a| a.as_ref().to_str() == Some("--"))
        .unwrap_or(argv.len());
    if !argv[..sep].iter().any(|a| {
        a.as_ref()
            .to_str()
            .is_some_and(|a| a == "--lang" || a.starts_with("--lang="))
    }) {
        argv.insert(sep, T::from(lang.code()));
        argv.insert(sep, T::from("--lang"));
    }
}

/// 子进程退出码透传：正常退出用其码；被信号杀死（Unix）按 shell
/// 惯例报 128+信号号，不笼统报 1，免得调用方分不清失败原因。
pub(crate) fn status_code(status: &std::process::ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return 128 + sig;
        }
    }
    1
}

/// 转发执行：继承 stdio，透传退出码。工具缺失 → 安装提示 + 127。
fn exec_invocation(iv: &Invocation, lang: Lang) -> i32 {
    let t = tool(iv.bin);
    let Some(path) = locate(iv.bin) else {
        esayln!("{}", install_hint(t, lang));
        return 127;
    };
    let mut argv = iv.argv.clone();
    if t.lang_forward {
        append_lang(&mut argv, lang);
    }
    match Command::new(&path).args(&argv).status() {
        Ok(status) => status_code(&status),
        Err(e) => {
            esayln!(
                "{}",
                lang.t(
                    &format!("无法启动 {}（{}）：{}", iv.bin, path.display(), e),
                    &format!("Failed to start {} ({}): {}", iv.bin, path.display(), e),
                )
            );
            127
        }
    }
}

/// coursevet 是 Skill（零依赖 Python 脚本），不是二进制：
/// 依次找 PATH 上的 coursevet、常见 skills 目录里的 scripts/coursevet.py。
fn course_script() -> Option<PathBuf> {
    if let Some(p) = locate("coursevet") {
        return Some(p);
    }
    if let Ok(dir) = env::var("COURSEVET_SKILLS_DIR") {
        let p = PathBuf::from(dir)
            .join("coursevet")
            .join("scripts")
            .join("coursevet.py");
        if p.is_file() {
            return Some(p);
        }
    }
    let home = home_dir()?;
    for base in [
        home.join(".claude").join("skills"),
        home.join(".cursor").join("skills"),
        home.join(".codex").join("skills"),
        home.join(".config").join("skills"),
    ] {
        let p = base.join("coursevet").join("scripts").join("coursevet.py");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn exec_course(rest: &[OsString], lang: Lang) -> i32 {
    match course_script() {
        Some(p) if p.extension().map(|e| e == "py").unwrap_or(false) => {
            let py = locate("python3").or_else(|| locate("python"));
            match py {
                Some(py) => match Command::new(&py).arg(&p).args(rest).status() {
                    Ok(s) => status_code(&s),
                    Err(e) => {
                        esayln!("coursevet: {}", e);
                        127
                    }
                },
                None => {
                    esayln!(
                        "{}",
                        lang.t(
                            "coursevet 脚本需要 Python 3.9+，但 PATH 上没找到 python3。",
                            "The coursevet script needs Python 3.9+, but python3 was not found on PATH.",
                        )
                    );
                    127
                }
            }
        }
        Some(p) => match Command::new(&p).args(rest).status() {
            Ok(s) => status_code(&s),
            Err(e) => {
                esayln!("coursevet: {}", e);
                127
            }
        },
        None => {
            esayln!(
                "{}",
                lang.t(
                    "未找到 coursevet（航向体检 Skill：治上下文污染/钻牛角尖/假成功）。\n它以 Skill 形式分发，不是二进制；一键安装（装进 agent 的 skills 目录）：\n  curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/coursevet/main/install.sh | sh\n装好后 `guardvet course stoploss|gate|scan|init ...` 会自动找到它。\n规程本体见 https://github.com/xiaoyuzhou21/coursevet",
                    "coursevet not found (course-check Skill against context pollution / rabbit-holing / false success).\nIt ships as a Skill, not a binary; one-line install into your agent's skills dir:\n  curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/coursevet/main/install.sh | sh\nAfter that, `guardvet course stoploss|gate|scan|init ...` finds it automatically.\nSee https://github.com/xiaoyuzhou21/coursevet",
                )
            );
            127
        }
    }
}

/// image 组是网页工具（metamop / dragpic-studio），没有 CLI：
/// 诚实给出入口，不假装能在终端里跑。
/// image 组说明文本（CLI 与 MCP 共用一份，避免两处文案漂移）：
/// meta/batch 只给对应一段，无参数给两段，未知子命令明确报错。
fn image_guide_text(what: Option<&str>, lang: Lang) -> Result<String, String> {
    let meta = lang.t(
        "image meta — 发照片前查 GPS/设备等元数据泄漏（metamop，网页版，本地处理不上传）\n  在线/下载：https://github.com/xiaoyuzhou21/metamop\n  它是单页网页工具，没有 CLI；把照片拖进页面即可，三档清除后会复检。",
        "image meta — check photos for GPS/device metadata leaks before sending (metamop, web app, local-only)\n  Get it: https://github.com/xiaoyuzhou21/metamop\n  It is a single-page web tool with no CLI; drop photos into the page.",
    );
    let batch = lang.t(
        "image batch — 批量图片转格式/改尺寸/压缩/水印（dragpic-studio，网页版，本地处理不上传）\n  在线/离线单文件版：https://github.com/xiaoyuzhou21/dragpic-studio/releases\n  它是浏览器工具（ImageMagick WASM），没有 CLI；下载离线版双击 HTML 即可用。",
        "image batch — batch convert/resize/compress/watermark images (dragpic-studio, web app, local-only)\n  Get it: https://github.com/xiaoyuzhou21/dragpic-studio/releases\n  It is a browser tool (ImageMagick WASM) with no CLI; the offline single-file build opens by double-click.",
    );
    match what {
        Some("meta") => Ok(meta.to_string()),
        Some("batch") => Ok(batch.to_string()),
        None => Ok(format!("{}\n\n{}", meta, batch)),
        Some(other) => Err(lang
            .t(
                &format!(
                    "未知子命令 `image {}`，可用：image meta | image batch",
                    other
                ),
                &format!(
                    "Unknown subcommand `image {}`, use: image meta | image batch",
                    other
                ),
            )
            .to_string()),
    }
}

fn image_guide(what: Option<&str>, lang: Lang) -> i32 {
    match image_guide_text(what, lang) {
        Ok(text) => {
            sayln!("{}", text);
            0
        }
        Err(e) => {
            esayln!("{}", e);
            2
        }
    }
}

// -------------------------------------------------------------- doctor 体检

struct DoctorRow {
    name: &'static str,
    kind: &'static str, // "cli" | "skill" | "web"
    found: bool,
    path: Option<String>,
    version: Option<String>,
    hint: Option<String>,
    /// 文件在但跑不起来（--version 非零退出/无法启动/无输出/挂死，
    /// 或 coursevet 脚本缺 python3）：doctor 必须报异常而不是 [ok]，
    /// agent 拿 doctor 当门禁时假就绪等于假成功放行。
    broken: Option<String>,
}

/// MCP/audit 里跑外部工具的默认超时（秒）。直接转发子命令不设超时
/// （用户在终端前，可 Ctrl-C、参数与退出码原样透传）；但 MCP 服务器
/// 与 audit 是无人值守的：工具挂死不能把服务器/门禁无限拖住。
/// `GUARDVET_TOOL_TIMEOUT_SECS` 可调（1..=86400 的整数，非法值回默认）。
pub(crate) const TOOL_TIMEOUT_DEFAULT_SECS: u64 = 300;

pub(crate) fn tool_timeout_from(raw: Option<&str>) -> std::time::Duration {
    let secs = raw
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|s| (1..=86_400).contains(s))
        .unwrap_or(TOOL_TIMEOUT_DEFAULT_SECS);
    std::time::Duration::from_secs(secs)
}

fn tool_timeout() -> std::time::Duration {
    tool_timeout_from(env::var("GUARDVET_TOOL_TIMEOUT_SECS").ok().as_deref())
}

pub(crate) struct Captured {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub truncated: bool,
    pub timed_out: bool,
    /// 子进程已退出/被杀，但其后代仍占着输出管道：宽限后返回已捕获
    /// 部分，输出可能不完整，调用方必须明示、不能当完整结果。
    pub pipe_held: bool,
    pub timeout_secs: u64,
}

#[derive(Default)]
struct CaptureState {
    kept: Vec<u8>,
    truncated: bool,
    done: bool,
}

/// 有界捕获跑一个外部工具：双流线程增量排空（防管道堵死/内存无界），
/// 带超时（到时杀直接子进程、code=124）。子进程退出后只给读线程
/// 2 秒宽限排空：孙进程占着管道时不再无限等 join，返回已捕获部分
/// 并置 pipe_held。注意只杀直接子进程、不杀进程组，后代可能仍在跑。
pub(crate) fn run_captured<T: AsRef<OsStr>>(
    prog: &Path,
    argv: &[T],
    cap: usize,
) -> Result<Captured, String> {
    let timeout = tool_timeout();
    let mut child = Command::new(prog)
        .args(argv)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let spawn_reader = |pipe: Option<Box<dyn Read + Send>>| {
        let state = std::sync::Arc::new(std::sync::Mutex::new(CaptureState::default()));
        if let Some(mut r) = pipe {
            let state2 = state.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match r.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if let Ok(mut s) = state2.lock() {
                                if s.kept.len() < cap {
                                    let take = (cap - s.kept.len()).min(n);
                                    s.kept.extend_from_slice(&buf[..take]);
                                    s.truncated |= take < n;
                                } else {
                                    s.truncated = true;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                if let Ok(mut s) = state2.lock() {
                    s.done = true;
                }
            });
        } else if let Ok(mut s) = state.lock() {
            s.done = true;
        }
        state
    };
    let out_state = spawn_reader(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    );
    let err_state = spawn_reader(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    );
    let deadline = std::time::Instant::now() + timeout;
    let mut timed_out = false;
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status_code(&status),
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break 124;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    // 宽限排空：正常 EOF 立刻 done；后代占管道则 2 秒后带已捕获部分走。
    let grace_end = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let is_done = |s: &std::sync::Arc<std::sync::Mutex<CaptureState>>| {
        s.lock().map(|g| g.done).unwrap_or(true)
    };
    while !(is_done(&out_state) && is_done(&err_state)) && std::time::Instant::now() < grace_end {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let pipe_held = !(is_done(&out_state) && is_done(&err_state));
    let snapshot = |s: &std::sync::Arc<std::sync::Mutex<CaptureState>>| match s.lock() {
        Ok(g) => (g.kept.clone(), g.truncated),
        Err(_) => (Vec::new(), false),
    };
    let (stdout, out_truncated) = snapshot(&out_state);
    let (stderr, err_truncated) = snapshot(&err_state);
    Ok(Captured {
        code,
        stdout,
        stderr,
        truncated: out_truncated || err_truncated,
        timed_out,
        pipe_held,
        timeout_secs: timeout.as_secs(),
    })
}

/// 探版本结果：Ok(版本首行) 或 Broken(原因)。文件在但跑不起来
/// 绝不能报 [ok]——此前只看首行不看退出码，工具全坏（共享库缺失
/// exit 3、格式损坏无法启动）doctor 仍报「全部工具就绪」exit 0，
/// agent 拿 doctor 当门禁会被假就绪放行。
enum Probe {
    Ok(String),
    Broken(ProbeFail),
}

enum ProbeFail {
    /// --version 非零退出（带退出码）
    Exit(i32),
    /// 被信号杀死
    Signal,
    /// 无法启动（格式损坏/权限等）
    Spawn,
    /// 退出 0 但没打印任何版本行
    NoOutput,
    /// 2 秒内既不退出也不打印
    Timeout,
}

impl ProbeFail {
    fn describe(&self, lang: Lang) -> String {
        match self {
            ProbeFail::Exit(c) => lang
                .t(
                    &format!("--version 退出码 {}，工具跑不起来", c),
                    &format!("--version exited {}; tool does not run", c),
                )
                .to_string(),
            ProbeFail::Signal => lang
                .t(
                    "--version 被信号杀死，工具跑不起来",
                    "--version killed by signal; tool does not run",
                )
                .to_string(),
            ProbeFail::Spawn => lang
                .t(
                    "无法启动（文件格式损坏或无执行权限）",
                    "cannot start (corrupt file or not executable)",
                )
                .to_string(),
            ProbeFail::NoOutput => lang
                .t("--version 无任何输出", "--version printed nothing")
                .to_string(),
            ProbeFail::Timeout => lang
                .t(
                    "--version 2 秒无响应（挂死）",
                    "--version unresponsive for 2s (hung)",
                )
                .to_string(),
        }
    }
}

/// 探版本带 2 秒超时：PATH 上若有个挂死/等输入的同名坏二进制，
/// doctor（和 MCP doctor）不能跟着无限挂。stdout 由线程有界排空：
/// 版本输出再长也不会堵满管道被误判挂死。首行到达后给 300ms
/// 宽限看退出码：坏工具打印错误行后立刻非零退出，要判异常；
/// 宽限内还没退出的（打印版本后挂住/孙进程占管道）杀掉按版本行
/// 报 Ok，不无限等。
fn probe_version(path: &Path) -> Probe {
    let mut child = match Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return Probe::Broken(ProbeFail::Spawn),
    };
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Probe::Broken(ProbeFail::Spawn);
    };
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut kept: Vec<u8> = Vec::new();
        let mut sent = false;
        let mut buf = [0u8; 8192];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if sent {
                        continue; // 已报首行，其余只排空防堵管道
                    }
                    let room = 8192usize.saturating_sub(kept.len());
                    kept.extend_from_slice(&buf[..room.min(n)]);
                    if let Some(pos) = kept.iter().position(|&b| b == b'\n') {
                        kept.truncate(pos);
                        let _ = tx.send(std::mem::take(&mut kept));
                        sent = true;
                    } else if kept.len() >= 8192 {
                        let _ = tx.send(std::mem::take(&mut kept));
                        sent = true;
                    }
                }
                Err(_) => break,
            }
        }
        if !sent {
            let _ = tx.send(kept);
        }
    });
    let parse = |bytes: &[u8]| -> Option<String> {
        let text = String::from_utf8_lossy(bytes);
        let line = text.lines().next()?.trim().to_string();
        // 版本行必须含数字：打印错误行后慢失败的坏工具不能假就绪。
        if line.is_empty() || !line.chars().any(|c| c.is_ascii_digit()) {
            None
        } else {
            Some(line)
        }
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    // 首行（解析后）与宽限截止：None=还没收到，Some(None)=收到空行
    let mut line: Option<Option<String>> = None;
    let mut grace_until: Option<std::time::Instant> = None;
    loop {
        if line.is_none() {
            if let Ok(bytes) = rx.try_recv() {
                line = Some(parse(&bytes));
                grace_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_millis(300));
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                // 已退出：首行可能还没送达（无换行输出/读线程慢），
                // 给足宽限收首行，慢机上 500ms 不够读线程跑完排空。
                let version = match line {
                    Some(v) => v,
                    None => rx
                        .recv_timeout(std::time::Duration::from_secs(2))
                        .ok()
                        .and_then(|b| parse(&b)),
                };
                return match (status.success(), version) {
                    (true, Some(v)) => Probe::Ok(v),
                    (true, None) => Probe::Broken(ProbeFail::NoOutput),
                    (false, _) => match status.code() {
                        Some(c) => Probe::Broken(ProbeFail::Exit(c)),
                        None => Probe::Broken(ProbeFail::Signal),
                    },
                };
            }
            Ok(None) => {
                let now = std::time::Instant::now();
                if let Some(g) = grace_until {
                    if now >= g {
                        // 打印了首行但宽限内不退出：杀掉按首行判定，
                        // 不让挂住的工具拖住 doctor。
                        let _ = child.kill();
                        let _ = child.wait();
                        return match line {
                            Some(Some(v)) => Probe::Ok(v),
                            _ => Probe::Broken(ProbeFail::NoOutput),
                        };
                    }
                }
                if now >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    // 杀掉后首行可能刚送达，别把已探到的版本丢掉。
                    let version = match line {
                        Some(v) => v,
                        None => rx.try_recv().ok().and_then(|b| parse(&b)),
                    };
                    return match version {
                        Some(v) => Probe::Ok(v),
                        None => Probe::Broken(ProbeFail::Timeout),
                    };
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(_) => return Probe::Broken(ProbeFail::Spawn),
        }
    }
}

fn doctor_rows(lang: Lang) -> Vec<DoctorRow> {
    let mut rows = Vec::new();
    for t in TOOLS {
        match locate(t.bin) {
            Some(p) => {
                let (version, broken) = match probe_version(&p) {
                    Probe::Ok(v) => (Some(v), None),
                    Probe::Broken(f) => (None, Some(f.describe(lang))),
                };
                rows.push(DoctorRow {
                    name: t.bin,
                    kind: "cli",
                    found: true,
                    version,
                    path: Some(p.display().to_string()),
                    // 坏工具同样给安装命令：重装是最直接的修法。
                    hint: if broken.is_some() {
                        Some(install_hint(t, lang))
                    } else {
                        None
                    },
                    broken,
                })
            }
            None => rows.push(DoctorRow {
                name: t.bin,
                kind: "cli",
                found: false,
                path: None,
                version: None,
                hint: Some(install_hint(t, lang)),
                broken: None,
            }),
        }
    }
    match course_script() {
        Some(p) => {
            // 脚本在但没 python3 时 course 子命令实际 exit 127，
            // doctor 不能报 [ok] 假就绪。
            let broken = if p.extension().map(|e| e == "py").unwrap_or(false)
                && locate("python3").is_none()
                && locate("python").is_none()
            {
                Some(
                    lang.t(
                        "脚本需要 Python 3.9+，但 PATH 上没找到 python3",
                        "script needs Python 3.9+, but python3 was not found on PATH",
                    )
                    .to_string(),
                )
            } else {
                None
            };
            rows.push(DoctorRow {
                name: "coursevet",
                kind: "skill",
                found: true,
                path: Some(p.display().to_string()),
                version: None,
                hint: None,
                broken,
            })
        }
        None => rows.push(DoctorRow {
            name: "coursevet",
            kind: "skill",
            found: false,
            path: None,
            version: None,
            hint: Some(
                "curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/coursevet/main/install.sh | sh"
                    .to_string(),
            ),
            broken: None,
        }),
    }
    for (name, url) in [
        ("metamop", "https://github.com/xiaoyuzhou21/metamop"),
        (
            "dragpic-studio",
            "https://github.com/xiaoyuzhou21/dragpic-studio/releases",
        ),
    ] {
        rows.push(DoctorRow {
            name,
            kind: "web",
            found: true,
            path: Some(url.to_string()),
            version: None,
            hint: None,
            broken: None,
        });
    }
    rows
}

/// doctor 的 JSON 报告（CLI --json 与 MCP doctor 共用同一份结构）。
fn doctor_json(rows: &[DoctorRow], missing: usize, broken: usize) -> String {
    let mut s = String::from("{\"tool\":\"guardvet\",\"version\":\"");
    s.push_str(VERSION);
    s.push_str("\",\"tools\":[");
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "{{\"name\":\"{}\",\"kind\":\"{}\",\"found\":{},\"path\":{},\"version\":{},\"install_hint\":{},\"broken\":{},\"broken_reason\":{}}}",
            r.name,
            r.kind,
            r.found,
            json_opt_str(r.path.as_deref()),
            json_opt_str(r.version.as_deref()),
            json_opt_str(r.hint.as_deref()),
            r.broken.is_some(),
            json_opt_str(r.broken.as_deref()),
        ));
    }
    s.push_str(&format!(
        "],\"missing\":{},\"broken\":{}}}",
        missing, broken
    ));
    s
}

fn doctor(lang: Lang, json: bool) -> i32 {
    let rows = doctor_rows(lang);
    let missing = rows.iter().filter(|r| !r.found).count();
    let broken = rows.iter().filter(|r| r.broken.is_some()).count();
    if json {
        sayln!("{}", doctor_json(&rows, missing, broken));
    } else {
        sayln!(
            "{}",
            lang.t(
                &format!(
                    "guardvet {} · 工具安装状态（聚合入口，不内嵌各工具）",
                    VERSION
                ),
                &format!(
                    "guardvet {} · tool installation status (aggregation entry, tools not embedded)",
                    VERSION
                ),
            )
        );
        for r in &rows {
            if let Some(reason) = &r.broken {
                sayln!(
                    "  [{}] {:<15} {:<6} {}（{}）",
                    lang.t("异常", "bad!"),
                    r.name,
                    r.kind,
                    r.path.as_deref().unwrap_or(""),
                    reason
                );
            } else if r.found {
                let ver = r.version.as_deref().unwrap_or("");
                sayln!(
                    "  [ok]   {:<15} {:<6} {} {}",
                    r.name,
                    r.kind,
                    r.path.as_deref().unwrap_or(""),
                    ver
                );
            } else {
                sayln!(
                    "  [{}] {:<15} {:<6} {}",
                    lang.t("缺失", "miss"),
                    r.name,
                    r.kind,
                    lang.t("未安装，安装命令见下", "not installed, see below")
                );
            }
        }
        if missing > 0 || broken > 0 {
            sayln!();
            for r in rows.iter().filter(|r| !r.found || r.broken.is_some()) {
                if let Some(h) = &r.hint {
                    sayln!("--- {}\n{}", r.name, h);
                }
            }
        } else {
            sayln!(
                "{}",
                lang.t(
                    "全部工具就绪。`guardvet --help` 看子命令表。",
                    "All tools ready. See `guardvet --help` for the subcommand table.",
                )
            );
        }
    }
    if missing == 0 && broken == 0 {
        0
    } else {
        1
    }
}

fn json_opt_str(v: Option<&str>) -> String {
    match v {
        Some(s) => format!("\"{}\"", json_escape(s)),
        None => "null".to_string(),
    }
}

pub(crate) fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------- 极简 JSON 解析

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    /// 数字存原始词素：大整数/高精度小数逐字保留，不经 f64 改写
    /// （MCP id 回显与 install 合并用户配置都靠这个保真）。
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    /// 序列化回 JSON（用于回显 id 等）。
    pub(crate) fn dump(&self) -> String {
        match self {
            Json::Null => "null".to_string(),
            Json::Bool(b) => b.to_string(),
            Json::Num(n) => n.clone(),
            Json::Str(s) => format!("\"{}\"", json_escape(s)),
            Json::Arr(items) => format!(
                "[{}]",
                items.iter().map(|i| i.dump()).collect::<Vec<_>>().join(",")
            ),
            Json::Obj(pairs) => format!(
                "{{{}}}",
                pairs
                    .iter()
                    .map(|(k, v)| format!("\"{}\":{}", json_escape(k), v.dump()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
    depth: usize,
    /// 配置合并专用：任一层级重复键即拒绝（主流解析器 last-wins，
    /// 只改第一个键会假成功）。MCP 请求不走这条，信封层单独查。
    strict_duplicates: bool,
    nodes: usize,
}

/// JSON 嵌套深度上限：MCP 请求与 agent 配置都经此解析，深嵌套输入
/// 不能靠递归把服务器/安装流程栈溢出崩掉；超限按解析失败处理。
const MAX_JSON_DEPTH: usize = 128;

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.b.get(self.i).copied()
    }
    fn value(&mut self) -> Option<Json> {
        self.nodes += 1;
        if self.nodes > 200_000 || self.depth > MAX_JSON_DEPTH {
            return None;
        }
        match self.peek()? {
            b'{' => {
                self.i += 1;
                self.depth += 1;
                let mut pairs = Vec::new();
                if self.peek() == Some(b'}') {
                    self.i += 1;
                    self.depth -= 1;
                    return Some(Json::Obj(pairs));
                }
                let out = loop {
                    let key = match self.value() {
                        Some(Json::Str(s)) => s,
                        _ => break None,
                    };
                    if self.peek() != Some(b':') {
                        break None;
                    }
                    if self.strict_duplicates && pairs.iter().any(|(k, _)| *k == key) {
                        break None;
                    }
                    self.i += 1;
                    let Some(val) = self.value() else { break None };
                    pairs.push((key, val));
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            break Some(Json::Obj(pairs));
                        }
                        _ => break None,
                    }
                };
                self.depth -= 1;
                out
            }
            b'[' => {
                self.i += 1;
                self.depth += 1;
                let mut items = Vec::new();
                if self.peek() == Some(b']') {
                    self.i += 1;
                    self.depth -= 1;
                    return Some(Json::Arr(items));
                }
                let out = loop {
                    let Some(item) = self.value() else { break None };
                    items.push(item);
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            break Some(Json::Arr(items));
                        }
                        _ => break None,
                    }
                };
                self.depth -= 1;
                out
            }
            b'"' => self.string().map(Json::Str),
            b't' => self.lit("true").map(|_| Json::Bool(true)),
            b'f' => self.lit("false").map(|_| Json::Bool(false)),
            b'n' => self.lit("null").map(|_| Json::Null),
            _ => self.number(),
        }
    }
    fn lit(&mut self, s: &str) -> Option<()> {
        if self.b[self.i..].starts_with(s.as_bytes()) {
            self.i += s.len();
            Some(())
        } else {
            None
        }
    }
    fn number(&mut self) -> Option<Json> {
        // 严格 JSON 数字文法 -?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?：
        // 01/+2/.5/1. 都不是合法 JSON，接受了就是把坏配置当好配置改写。
        // 存原始词素逐字回写；仍验 f64 有限性，1e999 溢出 inf 拒绝。
        let start = self.i;
        let b = self.b;
        let mut i = self.i;
        if b.get(i) == Some(&b'-') {
            i += 1;
        }
        match b.get(i) {
            Some(b'0') => i += 1,
            Some(b'1'..=b'9') => {
                while matches!(b.get(i), Some(b'0'..=b'9')) {
                    i += 1;
                }
            }
            _ => return None,
        }
        if b.get(i) == Some(&b'.') {
            i += 1;
            if !matches!(b.get(i), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(b.get(i), Some(b'0'..=b'9')) {
                i += 1;
            }
        }
        if matches!(b.get(i), Some(b'e' | b'E')) {
            i += 1;
            if matches!(b.get(i), Some(b'+' | b'-')) {
                i += 1;
            }
            if !matches!(b.get(i), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(b.get(i), Some(b'0'..=b'9')) {
                i += 1;
            }
        }
        self.i = i;
        let lit = std::str::from_utf8(&b[start..i]).ok()?;
        lit.parse::<f64>()
            .ok()
            .filter(|n: &f64| n.is_finite())
            .map(|_| Json::Num(lit.to_string()))
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            let mut cp = u32::from_str_radix(hex, 16).ok()?;
                            self.i += 4;
                            // 孤代理不是合法 JSON 字符串：此前静默替换成
                            // U+FFFD 后还报成功，等于改写用户数据。严格拒绝。
                            if (0xD800..0xDC00).contains(&cp) {
                                if self.b.get(self.i..self.i + 2) != Some(b"\\u".as_slice()) {
                                    return None;
                                }
                                let hex2 = std::str::from_utf8(self.b.get(self.i + 2..self.i + 6)?)
                                    .ok()?;
                                let lo = u32::from_str_radix(hex2, 16).ok()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return None;
                                }
                                cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                self.i += 6;
                            } else if (0xDC00..0xE000).contains(&cp) {
                                return None;
                            }
                            out.push(char::from_u32(cp)?);
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // 未转义控制字符不是合法 JSON
                    if c < 0x20 {
                        return None;
                    }
                    // UTF-8 多字节：把整个字符收进来
                    let start = self.i - 1;
                    let mut end = self.i;
                    while end < self.b.len() && (self.b[end] & 0xC0) == 0x80 {
                        end += 1;
                    }
                    out.push_str(std::str::from_utf8(&self.b[start..end]).ok()?);
                    self.i = end;
                }
            }
        }
    }
}

fn parse_json(s: &str) -> Option<Json> {
    parse_json_mode(s, false)
}

/// 配置文件专用：重复键一律拒绝（见 Parser::strict_duplicates）。
pub(crate) fn parse_json_strict(s: &str) -> Option<Json> {
    parse_json_mode(s, true)
}

fn parse_json_mode(s: &str, strict_duplicates: bool) -> Option<Json> {
    let mut p = Parser {
        b: s.as_bytes(),
        i: 0,
        depth: 0,
        strict_duplicates,
        nodes: 0,
    };
    let v = p.value()?;
    p.ws();
    if p.i == p.b.len() {
        Some(v)
    } else {
        None
    }
}

// ---------------------------------------------------------------- MCP 服务器

struct McpTool {
    name: &'static str,
    desc_zh: &'static str,
    desc_en: &'static str,
    /// 对应的 guardvet 子命令前缀（route 的输入）
    prefix: &'static [&'static str],
    /// 是否接受 file 参数（check 类）
    file_arg: bool,
}

const MCP_TOOLS: &[McpTool] = &[
    McpTool { name: "check_archive", prefix: &["check", "archive"], file_arg: true,
        desc_zh: "解压前体检压缩包（unpackvet check）：穿越/链接逃逸/压缩炸弹/乱码，只报不解压。参数 file=路径，或 args 数组原样传给 unpackvet check（如 [\"--json\"]）。",
        desc_en: "Vet an archive before extraction (unpackvet check). Args: file=path, or args array passed to `unpackvet check`." },
    McpTool { name: "check_office", prefix: &["check", "office"], file_arg: true,
        desc_zh: "发 Office 文件前查泄漏（sendvet check）：隐藏表/修订/批注等，只报不改。参数 file=路径，或 args 数组（如 [\"--json\"]）。",
        desc_en: "Check an Office file for leaks before sending (sendvet check). Args: file=path, or args array." },
    McpTool { name: "check_svg", prefix: &["check", "svg"], file_arg: true,
        desc_zh: "AI 生成 SVG 入库前双轴审查（svgvet check），只报不改。参数 file=路径，或 args 数组（如 [\"--json\"]）。",
        desc_en: "Vet AI-generated SVG (svgvet check), report-only. Args: file=path, or args array." },
    McpTool { name: "check_csv", prefix: &["check", "csv"], file_arg: true,
        desc_zh: "中文 CSV 乱码/长数字/公式注入检查（mojivet check）；args 里加 \"--fix\" 且给 --out 则修复写新文件。参数 file=路径，或 args 数组。",
        desc_en: "Chinese CSV mojibake/long-number/formula check (mojivet check); add \"--fix\" plus --out in args to write a fixed file. Args: file=path, or args array." },
    McpTool { name: "audit_allow", prefix: &["audit", "allow"], file_arg: false,
        desc_zh: "审计 agent 放行白名单（allowvet scan）：危险命令语料模拟三家规则。args 数组，如 [\"--json\"] 或 [\"路径\",\"--json\"]；[\"corpus\"] 看语料。",
        desc_en: "Audit agent allowlists (allowvet scan). args array, e.g. [\"--json\"] or [\"corpus\"]." },
    McpTool { name: "ingest", prefix: &["ingest"], file_arg: false,
        desc_zh: "文件喂 agent 前打包+回执（ingestvet）。args 数组，如 [\"pack\",\"in.xlsx\",\"--out\",\"bundle\"] / [\"verify\",\"bundle\",\"--json\"] / [\"check\",\"in.csv\",\"--json\"]。",
        desc_en: "Pack + receipt before feeding files to an agent (ingestvet). args array, e.g. [\"pack\",...] / [\"verify\",...]." },
    McpTool { name: "receipt", prefix: &["receipt"], file_arg: false,
        desc_zh: "确定性回执账本+污点授权（receiptvet）。args 数组，如 [\"seal\",\"draft.json\"] / [\"verify\",\"receipt.json\"] / [\"authorize\",\"call.json\"]。",
        desc_en: "Deterministic receipt ledger + taint authorization (receiptvet). args array, e.g. [\"seal\",...] / [\"verify\",...]." },
    McpTool { name: "probe", prefix: &["probe"], file_arg: false,
        desc_zh: "有界并行跑外部命令（probevet）。args 数组，如 [\"run\",\"--\",\"git\",\"--version\"] / [\"batch\",\"spec.jsonl\"] / [\"doctor\",\"--json\"]。",
        desc_en: "Bounded parallel command runner (probevet). args array, e.g. [\"run\",\"--\",...] / [\"doctor\"]." },
    McpTool { name: "ctx", prefix: &["ctx"], file_arg: false,
        desc_zh: "上下文治理账本（ctxscrub）。args 数组，如 [\"query\",\"--json\"] / [\"scan\"] / [\"verify\"] / [\"assert\",...]。",
        desc_en: "Context governance ledger (ctxscrub). args array, e.g. [\"query\"] / [\"scan\"] / [\"verify\"]." },
    McpTool { name: "course", prefix: &["course"], file_arg: false,
        desc_zh: "航向体检（coursevet Skill 脚本）：止损/交付闸门/污染扫描。args 数组，如 [\"stoploss\",...] / [\"gate\",...]。",
        desc_en: "Course check (coursevet Skill script): stoploss/gate/scan. args array." },
    McpTool { name: "make_diorama", prefix: &["make", "diorama"], file_arg: false,
        desc_zh: "种子生成微缩岛屿 GLB+预览（dioramafit）。args 数组，如 [\"--seed\",\"7\",\"--json\"] / [\"themes\"]。",
        desc_en: "Seeded miniature island diorama (dioramafit). args array, e.g. [\"--seed\",\"7\"]." },
    McpTool { name: "make_poster", prefix: &["make", "poster"], file_arg: false,
        desc_zh: "GPX 生成竖屏动画 SVG 海报（routeposter）。args 数组，如 [\"track.gpx\",\"--json\"] / [\"themes\"]。",
        desc_en: "GPX to vertical animated SVG poster (routeposter). args array, e.g. [\"track.gpx\"]." },
    McpTool { name: "audit_files", prefix: &["audit"], file_arg: false,
        desc_zh: "跨工具统一体检（guardvet 自有编排）：按扩展名分发一批文件、统一报告、策略门禁、哈希链证据账本。args 数组，如 [\"--json\",\"a.zip\",\"b.svg\"] / [\"--verify-evidence\",\"e.jsonl\",\"--expect-head\",\"<64位head>\"]（head 从追加/复核输出取、锚定在账本之外，比对可检出截断）。",
        desc_en: "Unified cross-tool audit (guardvet-native): dispatch files by extension, one report, policy gate, hash-chain evidence. args array." },
    McpTool { name: "doctor", prefix: &["doctor"], file_arg: false,
        desc_zh: "查全部 vet 工具的安装状态与版本，缺失的给出安装命令。args 可选 [\"--json\"] 返回与 CLI doctor --json 相同的 JSON；未知参数报错，不静默忽略。",
        desc_en: "Report installation status of every vet tool, with install commands for missing ones. Optional args [\"--json\"] for the same JSON as CLI `doctor --json`; unknown args are an error, never ignored." },
    McpTool { name: "image_guide", prefix: &["image"], file_arg: false,
        desc_zh: "图像组入口说明：metamop（照片元数据泄漏）/ dragpic-studio（批量图片处理）是网页工具、无 CLI，返回获取地址。args 可选 [\"meta\"] 或 [\"batch\"]。",
        desc_en: "Image tools guide: metamop / dragpic-studio are web tools with no CLI; returns where to get them. Optional args [\"meta\"] or [\"batch\"]." },
];

fn mcp_tools_list(lang: Lang) -> String {
    let mut s = String::from("{\"tools\":[");
    for (i, t) in MCP_TOOLS.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let file_prop = if t.file_arg {
            "\"file\":{\"type\":\"string\",\"description\":\"file path\"},"
        } else {
            ""
        };
        s.push_str(&format!(
            "{{\"name\":\"{}\",\"description\":\"{}\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{{} \"args\":{{\"type\":\"array\",\"items\":{{\"type\":\"string\"}},\"description\":\"extra arguments passed through verbatim\"}}}},\"additionalProperties\":false}}}}",
            t.name,
            json_escape(lang.t(t.desc_zh, t.desc_en)),
            file_prop
        ));
    }
    s.push_str("]}");
    s
}

/// MCP 工具结果统一以 `[exit N]` 结尾（docs/mcp.md 的承诺）：
/// N 与对应 CLI 子命令的退出码一致（doctor 缺工具 1、参数错 2、
/// 工具缺失 127、audit 原样透传），agent 只需一套解析规则。
fn with_exit(mut text: String, code: i32) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("[exit {}]", code));
    text
}

/// MCP 调用一个工具：捕获输出，返回 (文本, is_error)。
fn mcp_call(name: &str, params: Option<&Json>, lang: Lang) -> (String, bool) {
    let Some(t) = MCP_TOOLS.iter().find(|t| t.name == name) else {
        return (
            lang.t(
                &format!("未知工具 `{}`", name),
                &format!("Unknown tool `{}`", name),
            )
            .to_string(),
            true,
        );
    };
    let arguments = params.and_then(|p| p.get("arguments"));
    let mut extra: Vec<String> = Vec::new();
    if let Some(a) = arguments {
        // 参数类型不对就明确报错，绝不静默丢弃后拿残缺参数去跑工具
        // （那会查错文件/漏参数还报成功）。
        let bad = |what: &str| -> (String, bool) {
            let text = lang
                .t(
                    &format!("参数类型错误：{}；未执行任何工具。", what),
                    &format!("Invalid argument type: {}; no tool was run.", what),
                )
                .to_string();
            (with_exit(text, 2), true)
        };
        if !matches!(a, Json::Obj(_)) {
            return bad("arguments 必须是对象 / arguments must be an object");
        }
        // 未知/重复键明确报错：参数名拼错（如 flies）若被静默忽略，
        // 工具会拿残缺参数跑、甚至报成功，比直接报错危险得多。
        if let Json::Obj(pairs) = a {
            let mut seen: Vec<&str> = Vec::new();
            for (k, _) in pairs {
                let known = k == "args" || (t.file_arg && k == "file");
                if !known || seen.contains(&k.as_str()) {
                    return bad(&format!(
                        "未知或重复的参数 `{}`（可用：{}）/ unknown or duplicate argument `{}`",
                        k,
                        if t.file_arg { "file, args" } else { "args" },
                        k
                    ));
                }
                seen.push(k.as_str());
            }
        }
        if t.file_arg {
            match a.get("file") {
                Some(Json::Str(f)) if f == "-" => {
                    return bad(
                        "file 不能是 `-`（stdin 约定）：请给真实文件路径 / file must be a real path, not `-`",
                    )
                }
                // file 是类型化路径参数不是开关：`-h`/`--help`/`--fix`
                // 这类文件名直接转发会被底层工具（或 check_csv 的
                // --fix 路由）当开关吞掉，文件没查却回 exit 0 假成功。
                // 加 ./ 前缀按路径解析，与 audit 分发同规矩。
                Some(Json::Str(f)) if f.starts_with('-') => extra.push(format!("./{}", f)),
                Some(Json::Str(f)) => extra.push(f.clone()),
                Some(_) => return bad("file 必须是字符串 / file must be a string"),
                None => {}
            }
        }
        match a.get("args") {
            Some(Json::Arr(items)) => {
                for it in items {
                    match it {
                        Json::Str(s) => extra.push(s.clone()),
                        _ => {
                            return bad("args 必须是字符串数组 / args must be an array of strings")
                        }
                    }
                }
            }
            Some(_) => return bad("args 必须是字符串数组 / args must be an array of strings"),
            None => {}
        }
    }
    // doctor / image / course 不走 route（内部或特殊处理），捕获其文本输出。
    match name {
        "audit_files" => {
            let (out, code) = audit::execute(&extra, lang);
            return (with_exit(out, code), code != 0);
        }
        "doctor" => {
            // 与 CLI 一致：只认无参数或 --json，未知参数明确报错，
            // 不静默忽略后拿文本报告冒充成功（拼错 --jsoon 同理）。
            let json = match extra.as_slice() {
                [] => false,
                [a] if a == "--json" => true,
                _ => {
                    let text = lang
                        .t(
                            &format!(
                                "未知参数 `{}`：doctor 只接受无参数或 [\"--json\"]；未执行。",
                                extra.join(" ")
                            ),
                            &format!(
                                "Unknown argument(s) `{}`: doctor accepts no args or [\"--json\"]; nothing was run.",
                                extra.join(" ")
                            ),
                        )
                        .to_string();
                    return (with_exit(text, 2), true);
                }
            };
            let rows = doctor_rows(lang);
            let missing = rows.iter().filter(|r| !r.found).count();
            let broken = rows.iter().filter(|r| r.broken.is_some()).count();
            let code = if missing == 0 && broken == 0 { 0 } else { 1 };
            if json {
                return (
                    with_exit(doctor_json(&rows, missing, broken), code),
                    code != 0,
                );
            }
            let mut text = String::new();
            for r in &rows {
                text.push_str(&format!(
                    "{} {} {} {}\n",
                    if r.broken.is_some() {
                        "[broken]"
                    } else if r.found {
                        "[ok]"
                    } else {
                        "[missing]"
                    },
                    r.name,
                    r.path.as_deref().unwrap_or(""),
                    r.broken
                        .as_deref()
                        .unwrap_or_else(|| r.version.as_deref().unwrap_or(""))
                ));
                if let Some(h) = &r.hint {
                    text.push_str(h);
                    text.push('\n');
                }
            }
            return (with_exit(text, code), code != 0);
        }
        "image_guide" => {
            // 与 CLI image 一致：meta/batch 只回对应一段，未知子命令
            // 或多余参数报错，绝不静默回两段链接冒充成功。
            let what = match extra.as_slice() {
                [] => None,
                [a] => Some(a.as_str()),
                _ => {
                    let text = lang
                        .t(
                            &format!(
                                "参数过多 `{}`：image_guide 只接受 []、[\"meta\"] 或 [\"batch\"]；未执行。",
                                extra.join(" ")
                            ),
                            &format!(
                                "Too many arguments `{}`: image_guide accepts [], [\"meta\"] or [\"batch\"]; nothing was run.",
                                extra.join(" ")
                            ),
                        )
                        .to_string();
                    return (with_exit(text, 2), true);
                }
            };
            return match image_guide_text(what, lang) {
                Ok(text) => (with_exit(text, 0), false),
                Err(e) => (with_exit(e, 2), true),
            };
        }
        "course" => {
            return match course_script() {
                Some(p) => {
                    let (prog, mut argv): (PathBuf, Vec<String>) =
                        if p.extension().map(|e| e == "py").unwrap_or(false) {
                            match locate("python3").or_else(|| locate("python")) {
                                Some(py) => (py, vec![p.display().to_string()]),
                                None => {
                                    return (
                                        with_exit(
                                            "python3 not found on PATH".to_string(),
                                            127,
                                        ),
                                        true,
                                    )
                                }
                            }
                        } else {
                            (p, Vec::new())
                        };
                    argv.extend(extra);
                    run_capture(&prog, &argv, lang)
                }
                None => (
                    with_exit(
                        lang.t(
                            "未找到 coursevet Skill。安装：curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/coursevet/main/install.sh | sh",
                            "coursevet Skill not found. Install: curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/coursevet/main/install.sh | sh",
                        )
                        .to_string(),
                        127,
                    ),
                    true,
                ),
            };
        }
        _ => {}
    }
    let mut full: Vec<OsString> = t.prefix.iter().map(OsString::from).collect();
    full.extend(extra.into_iter().map(OsString::from));
    let iv = match route(&full) {
        Ok(iv) => iv,
        Err(()) => return (with_exit("internal routing error".to_string(), 2), true),
    };
    let tool_info = tool(iv.bin);
    let Some(path) = locate(iv.bin) else {
        return (with_exit(install_hint(tool_info, lang), 127), true);
    };
    let mut argv = iv.argv.clone();
    if tool_info.lang_forward {
        append_lang(&mut argv, lang);
    }
    run_capture(&path, &argv, lang)
}

/// MCP 捕获上限（字节）：stdout/stderr 各保留这么多，其余排空丢弃。
/// 此前用 Command::output() 无界收集、收集完才截断——工具喷大输出
/// 时截断来不及，内存先被撑爆，MCP 服务器跟着崩。
const MCP_CAPTURE_CAP: usize = 200_000;

fn run_capture<T: AsRef<OsStr>>(prog: &Path, argv: &[T], lang: Lang) -> (String, bool) {
    let cap = match run_captured(prog, argv, MCP_CAPTURE_CAP) {
        Ok(c) => c,
        Err(e) => return (with_exit(format!("{}: {}", prog.display(), e), 127), true),
    };
    let mut text = String::from_utf8_lossy(&cap.stdout).into_owned();
    let err = String::from_utf8_lossy(&cap.stderr);
    if !err.trim().is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&err);
    }
    if cap.truncated || text.len() > MCP_CAPTURE_CAP {
        // 按字符边界截断：直接 truncate(200_000) 若切点落在
        // 中文等多字节字符中间会 panic，MCP 服务器当场崩。
        if text.len() > MCP_CAPTURE_CAP {
            let mut cut = MCP_CAPTURE_CAP;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
        }
        text.push_str(lang.t("\n…（输出过长，已截断）", "\n...(output truncated)"));
    }
    if cap.timed_out {
        let note = match lang {
            Lang::Zh => format!(
                "\n…（工具运行超过 {} 秒超时，已杀掉直接子进程；其后代进程可能仍在运行。可用 GUARDVET_TOOL_TIMEOUT_SECS 调整）",
                cap.timeout_secs
            ),
            Lang::En => format!(
                "\n...(tool timed out after {}s; direct child killed, descendants may still run. Tune with GUARDVET_TOOL_TIMEOUT_SECS)",
                cap.timeout_secs
            ),
        };
        text.push_str(&note);
    } else if cap.pipe_held {
        text.push_str(lang.t(
            "\n…（工具已退出但其后代仍占输出管道，以上输出可能不完整）",
            "\n...(tool exited but a descendant still holds the output pipe; output above may be incomplete)",
        ));
    }
    (with_exit(text, cap.code), cap.code != 0 || cap.pipe_held)
}

fn rpc_result(id: &Json, result_json: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{}}}",
        id.dump(),
        result_json
    )
}

fn rpc_error(id: &Json, code: i64, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":{},\"message\":\"{}\"}}}}",
        id.dump(),
        code,
        json_escape(message)
    )
}

/// MCP 单条请求上限（字节）：逐行读若无界，一条没换行的超大输入
/// 能把服务器内存撑爆。超限的整行排空丢弃、回 parse error，
/// 后续请求照答（与输出侧有界捕获对称）。
const MCP_REQUEST_CAP: usize = 4 * 1024 * 1024;

enum RequestLine {
    Line(String),
    TooLong,
    /// 整行不是合法 UTF-8：回 parse error 且绝不执行。此前
    /// from_utf8_lossy 把字符串值内的 GBK 等字节静默换成 U+FFFD
    /// 后照常解析调用，会查错文件甚至报通过。
    BadUtf8,
}

fn read_request_line<R: BufRead>(reader: &mut R) -> Option<RequestLine> {
    let mut buf: Vec<u8> = Vec::new();
    let mut too_long = false;
    loop {
        let chunk = match reader.fill_buf() {
            Ok(c) => c,
            Err(_) => return None,
        };
        if chunk.is_empty() {
            // EOF：有残行就交出去解析，空则结束
            if buf.is_empty() && !too_long {
                return None;
            }
            break;
        }
        let (take, done) = match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => (i + 1, true),
            None => (chunk.len(), false),
        };
        if !too_long {
            if buf.len() + take > MCP_REQUEST_CAP {
                too_long = true;
                buf.clear();
                buf.shrink_to_fit();
            } else {
                buf.extend_from_slice(&chunk[..take]);
            }
        }
        reader.consume(take);
        if done {
            break;
        }
    }
    if too_long {
        Some(RequestLine::TooLong)
    } else {
        match String::from_utf8(buf) {
            Ok(line) => Some(RequestLine::Line(line)),
            Err(_) => Some(RequestLine::BadUtf8),
        }
    }
}

/// params 白名单校验：未知/重复键、类型不对一律 -32602 不执行。
/// 此前 params 层拼错键（如 argument）被静默忽略照常执行，与
/// arguments 层的严格规矩不一致。_meta 是 MCP 正常客户端会带的
/// 字段（progressToken 等），必须放行；其内部键不设白名单。
fn mcp_validate_params(method: &str, params: Option<&Json>) -> Result<(), String> {
    let allowed: &[&str] = match method {
        "initialize" => &["protocolVersion", "capabilities", "clientInfo", "_meta"],
        "ping" => &["_meta"],
        "tools/list" => &["cursor", "_meta"],
        "tools/call" => &["name", "arguments", "_meta"],
        _ => return Ok(()),
    };
    let pairs = match params {
        None | Some(Json::Null) => {
            if method == "tools/call" {
                return Err("tools/call 缺少 params.name / missing params.name".to_string());
            }
            return Ok(());
        }
        Some(Json::Obj(pairs)) => pairs,
        Some(_) => return Err("params 必须是对象 / params must be an object".to_string()),
    };
    let mut seen: Vec<&str> = Vec::new();
    for (k, v) in pairs {
        if !allowed.contains(&k.as_str()) || seen.contains(&k.as_str()) {
            return Err(format!(
                "未知或重复的 params 键 `{}` / unknown or duplicate params key `{}`",
                k, k
            ));
        }
        seen.push(k.as_str());
        if k == "_meta" && !matches!(v, Json::Obj(_)) {
            return Err("_meta 必须是对象 / _meta must be an object".to_string());
        }
    }
    let get = |key: &str| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v);
    match method {
        "initialize" => {
            if let Some(v) = get("protocolVersion") {
                if v.as_str().is_none() {
                    return Err(
                        "protocolVersion 必须是字符串 / protocolVersion must be a string"
                            .to_string(),
                    );
                }
            }
            for key in ["capabilities", "clientInfo"] {
                if let Some(v) = get(key) {
                    if !matches!(v, Json::Obj(_)) {
                        return Err(format!("{} 必须是对象 / {} must be an object", key, key));
                    }
                }
            }
        }
        "tools/list" => {
            // 本服务器一次返回全部工具、从不发 nextCursor：任何非空
            // cursor 都是过期/伪造的，报错而不是假装第一页。
            if let Some(v) = get("cursor") {
                if !matches!(v, Json::Null) {
                    return Err(
                        "不支持分页 cursor（工具一次返回全部）/ pagination cursor not supported"
                            .to_string(),
                    );
                }
            }
        }
        "tools/call" => match get("name") {
            Some(Json::Str(n)) if !n.is_empty() => {}
            _ => {
                return Err(
                    "params.name 必须是非空字符串 / params.name must be a non-empty string"
                        .to_string(),
                )
            }
        },
        _ => {}
    }
    Ok(())
}

/// 处理一条 MCP 请求，返回要写回的一行（通知返回 None）。
/// 信封严格化：顶层非对象/重复键/id 类型不对/缺 jsonrpc 都回
/// -32600 且不执行；无 id 是通知——永不执行、永不回复（此前无 id
/// 的 tools/call 会真跑工具并回 id:null，副作用可被通知触发）。
fn mcp_handle(req: &Json, lang: Lang) -> Option<String> {
    let pairs = match req {
        Json::Obj(pairs) => pairs,
        _ => {
            return Some(rpc_error(
                &Json::Null,
                -32600,
                "invalid request: top level must be an object / 顶层必须是对象",
            ))
        }
    };
    // 顶层重复键：id 重复时不知道回哪个，回 null；其余回合法 id。
    let valid_id = |v: &Json| match v {
        Json::Str(_) => true,
        Json::Num(n) => !n.contains(['.', 'e', 'E']),
        _ => false,
    };
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (k, _) in pairs {
        if !matches!(k.as_str(), "jsonrpc" | "id" | "method" | "params") {
            let id = req
                .get("id")
                .filter(|v| valid_id(v))
                .cloned()
                .unwrap_or(Json::Null);
            return Some(rpc_error(
                &id,
                -32600,
                &format!(
                    "invalid request: unknown top-level key `{}` / 未知顶层键 `{}`",
                    k, k
                ),
            ));
        }
        if seen.contains(k.as_str()) {
            let id = if k == "id" {
                Json::Null
            } else {
                req.get("id")
                    .filter(|v| valid_id(v))
                    .cloned()
                    .unwrap_or(Json::Null)
            };
            return Some(rpc_error(
                &id,
                -32600,
                &format!("invalid request: duplicate key `{}` / 重复键 `{}`", k, k),
            ));
        }
        seen.insert(k.as_str());
    }
    let id_opt = req.get("id");
    if let Some(id) = id_opt {
        if !valid_id(id) {
            return Some(rpc_error(
                &Json::Null,
                -32600,
                "invalid request: id must be a string or number / id 必须是字符串或数字",
            ));
        }
    }
    let method = match req.get("method").and_then(|m| m.as_str()) {
        Some(m) if !m.is_empty() => m,
        _ => {
            return Some(rpc_error(
                id_opt.cloned().as_ref().unwrap_or(&Json::Null),
                -32600,
                "invalid request: method must be a non-empty string / method 必须是非空字符串",
            ))
        }
    };
    // 无 id = 通知：不执行、不回复，无论方法是什么。
    let id = id_opt?.clone();
    if req.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
        return Some(rpc_error(
            &id,
            -32600,
            "invalid request: jsonrpc must be \"2.0\" / jsonrpc 必须是 \"2.0\"",
        ));
    }
    if method.starts_with("notifications/") {
        return Some(rpc_error(&id, -32601, "method not found"));
    }
    if let Err(msg) = mcp_validate_params(method, req.get("params")) {
        return Some(rpc_error(&id, -32602, &msg));
    }
    match method {
        "initialize" => {
            // 协议版本协商：只回自己真支持的版本，客户端报未知/未来
            // 版本时回最新支持版，不原样回显假装支持。
            const MCP_VERSIONS: [&str; 4] =
                ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
            let asked = req
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let proto = if MCP_VERSIONS.contains(&asked) {
                asked
            } else {
                MCP_VERSIONS[0]
            };
            Some(rpc_result(
                &id,
                &format!(
                    "{{\"protocolVersion\":\"{}\",\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{{\"name\":\"guardvet\",\"version\":\"{}\"}}}}",
                    json_escape(proto),
                    VERSION
                ),
            ))
        }
        "ping" => Some(rpc_result(&id, "{}")),
        "tools/list" => Some(rpc_result(&id, &mcp_tools_list(lang))),
        "tools/call" => {
            let params = req.get("params");
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            // 未知工具是协议层参数错误 -32602，不是工具执行失败；
            // 工具真跑了但失败（未装/退出码非零）仍是 isError。
            if !MCP_TOOLS.iter().any(|t| t.name == name) {
                return Some(rpc_error(
                    &id,
                    -32602,
                    &format!("未知工具 `{}` / unknown tool `{}`", name, name),
                ));
            }
            let (text, is_error) = mcp_call(name, params, lang);
            Some(rpc_result(
                &id,
                &format!(
                    "{{\"content\":[{{\"type\":\"text\",\"text\":\"{}\"}}],\"isError\":{}}}",
                    json_escape(&text),
                    is_error
                ),
            ))
        }
        _ => Some(rpc_error(&id, -32601, "method not found")),
    }
}

/// MCP stdio 服务器：逐行 JSON-RPC。聚合全部子命令为工具。
fn mcp_server(lang: Lang) -> i32 {
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut out = io::stdout().lock();
    // 写响应失败（客户端已断开/EPIPE）就退出：此前忽略写错误，
    // 客户端断开后后续 tools/call 仍被真执行、结果无人接收，
    // 带副作用的调用（--fix/seal/assert）不该在无人看守时跑。
    macro_rules! reply {
        ($text:expr) => {
            if writeln!(out, "{}", $text).is_err() || out.flush().is_err() {
                return 0;
            }
        };
    }
    while let Some(req_line) = read_request_line(&mut reader) {
        let line = match req_line {
            RequestLine::Line(l) => l,
            RequestLine::TooLong => {
                reply!(rpc_error(
                    &Json::Null,
                    -32700,
                    "request too large / 请求过大"
                ));
                continue;
            }
            RequestLine::BadUtf8 => {
                reply!(rpc_error(
                    &Json::Null,
                    -32700,
                    "parse error: request is not valid UTF-8 / 请求不是合法 UTF-8，未执行"
                ));
                continue;
            }
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(req) = parse_json(line) else {
            reply!(rpc_error(&Json::Null, -32700, "parse error"));
            continue;
        };
        if let Some(r) = mcp_handle(&req, lang) {
            reply!(r);
        }
    }
    0
}

// ------------------------------------------------- install 一键装进 agent app
//
// `guardvet install <agent>` 把主 Skill + MCP 配置一键写进用户指定的
// agent app（Claude Code / Codex / Cursor / Windsurf / Gemini CLI）。
// 安全规矩：只写用户点名的目标；写入前预览计划（不回显原配置的任何
// 值，里面可能有密钥）；改动已有文件前先备份（*.guardvet-bak-<时间>）；
// 非交互且没给 --yes 时只预览不落盘；`guardvet uninstall <agent>` 回滚。
// Skill 本体随二进制内嵌（skills/guardvet/SKILL.md），不联网。

const SKILL_MD: &str = include_str!("../skills/guardvet/SKILL.md");

struct AgentApp {
    id: &'static str,
    name: &'static str,
    /// 探测用二进制名（PATH 上有 = 大概率装了）
    bin: &'static str,
    /// 配置根目录（相对 home）
    root: &'static [&'static str],
    /// Skill 目录（相对 home），None = 该 app 无 Skill 目录概念
    skills_dir: Option<&'static [&'static str]>,
    /// MCP 配置文件（相对 home）
    mcp_file: &'static [&'static str],
    /// MCP 配置格式：json（mcpServers 键）或 codex-toml
    mcp_kind: &'static str,
}

const AGENTS: &[AgentApp] = &[
    AgentApp {
        id: "claude",
        name: "Claude Code",
        bin: "claude",
        root: &[".claude"],
        skills_dir: Some(&[".claude", "skills"]),
        mcp_file: &[".claude.json"],
        mcp_kind: "json",
    },
    AgentApp {
        id: "codex",
        name: "Codex",
        bin: "codex",
        root: &[".codex"],
        skills_dir: Some(&[".codex", "skills"]),
        mcp_file: &[".codex", "config.toml"],
        mcp_kind: "codex-toml",
    },
    AgentApp {
        id: "cursor",
        name: "Cursor",
        bin: "cursor",
        root: &[".cursor"],
        skills_dir: Some(&[".cursor", "skills"]),
        mcp_file: &[".cursor", "mcp.json"],
        mcp_kind: "json",
    },
    AgentApp {
        id: "windsurf",
        name: "Windsurf",
        bin: "windsurf",
        root: &[".codeium", "windsurf"],
        skills_dir: Some(&[".codeium", "windsurf", "skills"]),
        mcp_file: &[".codeium", "windsurf", "mcp_config.json"],
        mcp_kind: "json",
    },
    AgentApp {
        id: "gemini",
        name: "Gemini CLI",
        bin: "gemini",
        root: &[".gemini"],
        skills_dir: Some(&[".gemini", "skills"]),
        mcp_file: &[".gemini", "settings.json"],
        mcp_kind: "json",
    },
];

fn agent_home() -> Option<PathBuf> {
    // GUARDVET_HOME 仅供测试/便携场景覆盖 home 根目录；旧名 VETKIT_HOME 兼容。
    if let Ok(h) = env::var("GUARDVET_HOME").or_else(|_| env::var("VETKIT_HOME")) {
        if !h.is_empty() {
            return Some(PathBuf::from(h));
        }
    }
    home_dir()
}

fn join_rel(home: &Path, rel: &[&str]) -> PathBuf {
    rel.iter().fold(home.to_path_buf(), |p, c| p.join(c))
}

fn agent_detected(a: &AgentApp, home: &Path) -> bool {
    join_rel(home, a.root).is_dir() || locate(a.bin).is_some()
}

/// MCP 条目：command 用当前 guardvet 可执行文件的绝对路径（App sidecar
/// 场景下 PATH 上未必有 guardvet），拿不到才退回裸名。
fn mcp_entry_json() -> Json {
    let cmd = env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "guardvet".to_string());
    Json::Obj(vec![
        ("command".to_string(), Json::Str(cmd)),
        (
            "args".to_string(),
            Json::Arr(vec![Json::Str("mcp".to_string())]),
        ),
    ])
}

fn json_pretty(v: &Json, indent: usize) -> String {
    let pad = "  ".repeat(indent);
    let pad2 = "  ".repeat(indent + 1);
    match v {
        Json::Obj(pairs) if !pairs.is_empty() => {
            let items: Vec<String> = pairs
                .iter()
                .map(|(k, val)| {
                    format!(
                        "{}\"{}\": {}",
                        pad2,
                        json_escape(k),
                        json_pretty(val, indent + 1)
                    )
                })
                .collect();
            format!("{{\n{}\n{}}}", items.join(",\n"), pad)
        }
        Json::Arr(items) if !items.is_empty() => {
            let parts: Vec<String> = items
                .iter()
                .map(|i| format!("{}{}", pad2, json_pretty(i, indent + 1)))
                .collect();
            format!("[\n{}\n{}]", parts.join(",\n"), pad)
        }
        other => other.dump(),
    }
}

/// 把 mcpServers.guardvet 并入已有 JSON 文本（保留其它键与顺序）。
/// Err = 原文件不是合法 JSON 对象，拒绝覆盖（不假成功）。
fn merge_mcp_json(existing: &str) -> Result<String, String> {
    let mut root = if existing.trim().is_empty() {
        Json::Obj(Vec::new())
    } else {
        match parse_json_strict(existing) {
            Some(j @ Json::Obj(_)) => j,
            _ => return Err("not-json-object".to_string()),
        }
    };
    if let Json::Obj(pairs) = &mut root {
        let servers = match pairs.iter_mut().find(|(k, _)| k == "mcpServers") {
            Some((_, v)) => v,
            None => {
                pairs.push(("mcpServers".to_string(), Json::Obj(Vec::new())));
                &mut pairs.last_mut().unwrap().1
            }
        };
        match servers {
            Json::Obj(sp) => {
                if let Some(slot) = sp.iter_mut().find(|(k, _)| k == "guardvet") {
                    slot.1 = mcp_entry_json();
                } else {
                    sp.push(("guardvet".to_string(), mcp_entry_json()));
                }
            }
            _ => return Err("mcpServers-not-object".to_string()),
        }
    }
    Ok(json_pretty(&root, 0) + "\n")
}

fn remove_mcp_json(existing: &str) -> Result<Option<String>, String> {
    let mut root = match parse_json_strict(existing) {
        Some(j @ Json::Obj(_)) => j,
        _ => return Err("not-json-object".to_string()),
    };
    let mut removed = false;
    if let Json::Obj(pairs) = &mut root {
        if let Some((_, Json::Obj(sp))) = pairs.iter_mut().find(|(k, _)| k == "mcpServers") {
            let before = sp.len();
            sp.retain(|(k, _)| k != "guardvet");
            removed = sp.len() != before;
        }
    }
    Ok(if removed {
        Some(json_pretty(&root, 0) + "\n")
    } else {
        None
    })
}

const CODEX_SECTION: &str = "[mcp_servers.guardvet]";

fn codex_section_text() -> String {
    let cmd = env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "guardvet".to_string());
    format!(
        "{}\ncommand = \"{}\"\nargs = [\"mcp\"]\n",
        CODEX_SECTION,
        cmd.replace('\\', "\\\\").replace('"', "\\\"")
    )
}

/// 解析 TOML 点式键（表头内或 `=` 左边）：裸键/基本引号键/字面引号键，
/// 段间可有空白。解析不了返回 None（调用方按坏 TOML 拒绝）。
fn parse_toml_dotted_key(s: &str) -> Option<Vec<String>> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut parts = Vec::new();
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if i >= b.len() {
            return None;
        }
        let part = if b[i] == b'"' || b[i] == b'\'' {
            let quote = b[i];
            i += 1;
            let mut out = String::new();
            loop {
                if i >= b.len() {
                    return None;
                }
                let c = b[i];
                if c == quote {
                    i += 1;
                    break;
                }
                if quote == b'"' && c == b'\\' {
                    // 只需认出与目标键等价的转义；其余转义按字面收下，
                    // 比较结果不对就不会误认成 guardvet。
                    i += 1;
                    if i >= b.len() {
                        return None;
                    }
                    match b[i] {
                        b'n' => out.push('\n'),
                        b't' => out.push('\t'),
                        b'r' => out.push('\r'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        // \u0067 就是 g：转义键与目标键等价，必须真解码，
                        // 否则认不出已有 [mcp_servers.guardvet] 段、
                        // 再追加一份重复表把整个 config.toml 写坏还报成功。
                        b'u' | b'U' => {
                            let digits = if b[i] == b'u' { 4 } else { 8 };
                            let hex = s.get(i + 1..i + 1 + digits)?;
                            if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                                return None;
                            }
                            let cp = u32::from_str_radix(hex, 16).ok()?;
                            out.push(char::from_u32(cp)?);
                            i += digits;
                        }
                        // TOML 不认的转义是坏配置：拒绝，不按字面猜。
                        _ => return None,
                    }
                    i += 1;
                } else {
                    // 按 UTF-8 逐字收，避免切坏多字节字符
                    let ch_len = s[i..].chars().next()?.len_utf8();
                    out.push_str(&s[i..i + ch_len]);
                    i += ch_len;
                }
            }
            out
        } else {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'-') {
                i += 1;
            }
            if i == start {
                return None;
            }
            s[start..i].to_string()
        };
        parts.push(part);
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if i >= b.len() {
            return Some(parts);
        }
        if b[i] != b'.' {
            return None;
        }
        i += 1;
    }
}

/// 扫描一行对括号深度与多行字符串状态的影响。字符串/注释里的
/// 括号不计数。返回 Err 表示单行字符串未闭合等明显坏 TOML。
fn toml_line_scan(line: &str, depth: &mut i32, ml: &mut Option<&'static str>) -> Result<(), ()> {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if let Some(delim) = *ml {
            if line[i..].starts_with(delim) {
                *ml = None;
                i += delim.len();
            } else {
                i += line[i..].chars().next().map_or(1, |c| c.len_utf8());
            }
            continue;
        }
        match b[i] {
            b'#' => break,
            b'"' | b'\'' => {
                let quote = b[i];
                let triple = if quote == b'"' { "\"\"\"" } else { "'''" };
                if line[i..].starts_with(triple) {
                    *ml = Some(if quote == b'"' { "\"\"\"" } else { "'''" });
                    i += 3;
                    continue;
                }
                i += 1;
                loop {
                    if i >= b.len() {
                        return Err(());
                    }
                    if quote == b'"' && b[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if b[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            b'[' | b'{' => {
                *depth += 1;
                i += 1;
            }
            b']' | b'}' => {
                *depth -= 1;
                if *depth < 0 {
                    return Err(());
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    Ok(())
}

struct CodexTomlScan {
    /// [mcp_servers.guardvet] 主段字节范围（表头行首到下一表头行首）
    main: Option<(usize, usize)>,
    /// [mcp_servers.guardvet.*] 子表字节范围
    subtables: Vec<(usize, usize)>,
}

/// 按行识别 Codex config.toml 的表头（#2）：注释/字符串里的
/// `[mcp_servers.guardvet]` 字面量不当表头；带空格/引号的表头
/// 照样认出（替换而不是再追加一份重复表）；重复表头、点式键/
/// 内联表定义 guardvet、明显坏 TOML（表头残缺、无 `=` 的行、
/// 括号不平衡、字符串未闭合）一律 Err，调用方拒绝且不动文件，
/// 不报假成功。只校验结构骨架，不冒充完整 TOML 解析器。
fn scan_codex_toml(existing: &str) -> Result<CodexTomlScan, ()> {
    // 先切行（保留字节偏移）
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut off = 0;
    for part in existing.split_inclusive('\n') {
        lines.push((off, part.trim_end_matches(['\n', '\r'])));
        off += part.len();
    }
    if existing.is_empty() {
        lines.clear();
    }

    let mut main_start: Option<usize> = None;
    let mut sub_starts: Vec<usize> = Vec::new();
    let mut header_starts: Vec<usize> = Vec::new();
    let mut current_table: Vec<String> = Vec::new();
    let mut depth: i32 = 0;
    let mut ml: Option<&'static str> = None;

    for (line_off, line) in &lines {
        let at_top = depth == 0 && ml.is_none();
        let trimmed = line.trim_start();
        if at_top && !trimmed.is_empty() && !trimmed.starts_with('#') {
            if trimmed.starts_with('[') {
                // 表头行：[path] 或 [[path]]，其后只许空白/注释
                let array = trimmed.starts_with("[[");
                let open = if array { 2 } else { 1 };
                let close_pat = if array { "]]" } else { "]" };
                // 表头内引号键可含 ]，逐字找闭合：简化为找最后一个
                // 闭合符且其后只剩空白/注释
                let mut close: Option<usize> = None;
                for (idx, _) in trimmed.char_indices().skip(open) {
                    if trimmed[idx..].starts_with(close_pat) {
                        let rest = trimmed[idx + close_pat.len()..].trim_start();
                        if rest.is_empty() || rest.starts_with('#') {
                            close = Some(idx);
                        }
                    }
                }
                let close = close.ok_or(())?;
                let path = parse_toml_dotted_key(&trimmed[open..close]).ok_or(())?;
                header_starts.push(*line_off);
                let is_guardvet =
                    path.len() >= 2 && path[0] == "mcp_servers" && path[1] == "guardvet";
                if is_guardvet && array {
                    // [[mcp_servers.guardvet]] 与普通表冲突，拒绝
                    return Err(());
                }
                if is_guardvet && path.len() == 2 {
                    if main_start.is_some() {
                        return Err(()); // 重复表头，拒绝
                    }
                    main_start = Some(*line_off);
                } else if is_guardvet {
                    sub_starts.push(*line_off);
                }
                current_table = path;
            } else {
                // 键值行：必须有 `=`（在字符串外）
                let eq = {
                    let b = trimmed.as_bytes();
                    let mut i = 0;
                    let mut found = None;
                    while i < b.len() {
                        match b[i] {
                            b'#' => break,
                            b'"' | b'\'' => {
                                let quote = b[i];
                                i += 1;
                                while i < b.len() && b[i] != quote {
                                    if quote == b'"' && b[i] == b'\\' {
                                        i += 1;
                                    }
                                    i += 1;
                                }
                                i += 1;
                            }
                            b'=' => {
                                found = Some(i);
                                break;
                            }
                            _ => i += 1,
                        }
                    }
                    found
                }
                .ok_or(())?;
                let key = parse_toml_dotted_key(trimmed[..eq].trim_end()).ok_or(())?;
                let value = &trimmed[eq + 1..];
                // 点式键/内联表定义 guardvet：追加或删除表段都会
                // 造重复定义或漏删，拒绝并让用户手动处理
                let full: Vec<&str> = current_table
                    .iter()
                    .map(|s| s.as_str())
                    .chain(key.iter().map(|s| s.as_str()))
                    .collect();
                // 从更浅的表用点式键伸进 guardvet 才算冲突定义；
                // 已在 [mcp_servers.guardvet]（或其子表）内的普通键正常
                if current_table.len() < 2
                    && full.len() >= 2
                    && full[0] == "mcp_servers"
                    && full[1] == "guardvet"
                {
                    return Err(());
                }
                // 顶层点式键建的 mcp_servers 表不能再用表头扩展；
                // 内联表同理（追加 [mcp_servers.guardvet] 会成坏 TOML）
                if current_table.is_empty() && key.len() >= 2 && key[0] == "mcp_servers" {
                    return Err(());
                }
                if full.len() == 1 && full[0] == "mcp_servers" {
                    // mcp_servers = { ... } 内联表不可扩展，一律拒绝
                    let _ = value;
                    return Err(());
                }
            }
        }
        toml_line_scan(line, &mut depth, &mut ml)?;
    }
    if depth != 0 || ml.is_some() {
        return Err(());
    }

    let section_end = |start: usize| -> usize {
        header_starts
            .iter()
            .copied()
            .filter(|h| *h > start)
            .min()
            .unwrap_or(existing.len())
    };
    Ok(CodexTomlScan {
        main: main_start.map(|s| (s, section_end(s))),
        subtables: sub_starts.iter().map(|s| (*s, section_end(*s))).collect(),
    })
}

/// Codex config.toml：已有 [mcp_servers.guardvet] 段则整段替换
/// （子表如 .env 保留），否则追加。结构有问题返回 Err。
fn merge_codex_toml(existing: &str) -> Result<String, ()> {
    let scan = scan_codex_toml(existing)?;
    let section = codex_section_text();
    if let Some((start, end)) = scan.main {
        Ok(format!(
            "{}{}{}",
            &existing[..start],
            section,
            &existing[end..]
        ))
    } else if existing.trim().is_empty() {
        Ok(section)
    } else {
        Ok(format!("{}\n\n{}", existing.trim_end(), section))
    }
}

/// 删除 guardvet 主段及其子表；没有条目返回 Ok(None)，
/// 结构有问题返回 Err（绝不报「无条目」假成功）。
fn remove_codex_toml(existing: &str) -> Result<Option<String>, ()> {
    let scan = scan_codex_toml(existing)?;
    let mut ranges: Vec<(usize, usize)> = scan.subtables;
    if let Some(main) = scan.main {
        ranges.push(main);
    }
    if ranges.is_empty() {
        return Ok(None);
    }
    ranges.sort_unstable();
    let mut out = String::new();
    let mut pos = 0;
    for (start, end) in ranges {
        out.push_str(&existing[pos..start]);
        pos = end;
    }
    out.push_str(&existing[pos..]);
    Ok(Some(out))
}

fn backup_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}", secs)
}

/// 写文件前备份已有文件，返回备份路径（新建文件无备份）。
fn backup_if_exists(path: &Path) -> io::Result<Option<PathBuf>> {
    if path.is_file() {
        // 同秒连装/重试不得覆盖上一份备份（原始配置备份会被已合并
        // 配置顶掉）：已存在就加序号后缀，绝不覆盖已有备份。
        let base = format!("{}.guardvet-bak-{}", path.display(), backup_stamp());
        let mut bak = PathBuf::from(&base);
        let mut n = 1;
        while bak.exists() {
            n += 1;
            bak = PathBuf::from(format!("{}-{}", base, n));
        }
        std::fs::copy(path, &bak)?;
        Ok(Some(bak))
    } else {
        Ok(None)
    }
}

fn write_with_backup(path: &Path, content: &str) -> io::Result<Option<PathBuf>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bak = backup_if_exists(path)?;
    std::fs::write(path, content)?;
    Ok(bak)
}

struct InstallOpts {
    skill: bool,
    mcp: bool,
    dry_run: bool,
    yes: bool,
}

fn install_list(lang: Lang) -> i32 {
    let Some(home) = agent_home() else {
        esayln!(
            "{}",
            lang.t("找不到 home 目录。", "Home directory not found.")
        );
        return 2;
    };
    sayln!(
        "{}",
        lang.t(
            "本机 agent app 探测（配置目录或命令存在即视为已装）：",
            "Detected agent apps on this machine (config dir or binary present):"
        )
    );
    for a in AGENTS {
        let found = agent_detected(a, &home);
        let skill_path = a
            .skills_dir
            .map(|d| join_rel(&home, d).join("guardvet").join("SKILL.md"));
        let skill_installed = skill_path.as_ref().map(|p| p.is_file()).unwrap_or(false);
        sayln!(
            "  {:<9} {:<12} {}  {}",
            a.id,
            a.name,
            if found {
                lang.t("[已探测到]", "[detected]")
            } else {
                lang.t("[未探测到]", "[not detected]")
            },
            if skill_installed {
                lang.t("guardvet Skill 已装", "guardvet Skill installed")
            } else {
                ""
            }
        );
    }
    sayln!(
        "{}",
        lang.t(
            "一键安装：guardvet install <claude|codex|cursor|windsurf|gemini>（写入前预览，确认后落盘；--yes 跳过确认，--dry-run 只预览）\n卸载回滚：guardvet uninstall <agent>",
            "Install: guardvet install <claude|codex|cursor|windsurf|gemini> (preview first; --yes to skip confirm, --dry-run to preview only)\nUninstall: guardvet uninstall <agent>"
        )
    );
    0
}

/// 读已有配置文件：不存在 = None；存在但读不了（非 UTF-8/无权限）
/// = Err，调用方必须拒绝覆盖——此前 read_to_string 失败被当成空
/// 文件，原配置被静默冲掉还宣称「其余配置原样保留」。
fn read_existing(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// 落盘前预检目标路径：断链符号链接、目标是目录、父链上有普通
/// 文件挡路，都在动任何文件之前拒绝。此前断链 MCP 配置被预览成
/// 「新建配置文件」，Skill 先写成功、MCP 再失败，留下半装状态。
fn precheck_target(path: &Path, lang: Lang) -> Result<(), String> {
    if std::fs::symlink_metadata(path).is_ok() {
        match std::fs::metadata(path) {
            Ok(m) if m.is_file() => return Ok(()),
            Ok(_) => {
                return Err(lang
                    .t(
                        &format!("目标 {} 不是普通文件，拒绝写入（没动任何文件）。", path.display()),
                        &format!(
                            "Target {} is not a regular file; refusing to write (nothing changed).",
                            path.display()
                        ),
                    )
                    .to_string())
            }
            Err(_) => {
                return Err(lang
                    .t(
                        &format!(
                            "目标 {} 是断链符号链接（指向不存在的位置），拒绝写入（没动任何文件）。请先修好链接或删掉它再重试。",
                            path.display()
                        ),
                        &format!(
                            "Target {} is a broken symlink; refusing to write (nothing changed). Fix or remove the link first.",
                            path.display()
                        ),
                    )
                    .to_string())
            }
        }
    }
    // 父链：最近的已存在祖先必须是目录，否则建目录必失败。
    let mut anc = path.parent();
    while let Some(a) = anc {
        if std::fs::symlink_metadata(a).is_ok() {
            if !a.is_dir() {
                return Err(lang
                    .t(
                        &format!(
                            "目标 {} 的父路径 {} 不是目录，拒绝写入（没动任何文件）。",
                            path.display(),
                            a.display()
                        ),
                        &format!(
                            "Parent {} of target {} is not a directory; refusing to write (nothing changed).",
                            a.display(),
                            path.display()
                        ),
                    )
                    .to_string());
            }
            break;
        }
        anc = a.parent();
    }
    Ok(())
}

fn install_agent(lang: Lang, a: &AgentApp, opts: &InstallOpts) -> i32 {
    let Some(home) = agent_home() else {
        esayln!(
            "{}",
            lang.t("找不到 home 目录。", "Home directory not found.")
        );
        return 2;
    };
    let skill_path = a
        .skills_dir
        .map(|d| join_rel(&home, d).join("guardvet").join("SKILL.md"));
    let mcp_path = join_rel(&home, a.mcp_file);

    // 先算好 MCP 新内容（原文件坏了就停，绝不覆盖）。
    let mcp_new: Option<String> = if opts.mcp {
        let existing = match read_existing(&mcp_path) {
            Ok(v) => v.unwrap_or_default(),
            Err(e) => {
                esayln!(
                    "{}",
                    lang.t(
                        &format!(
                            "{} 的 MCP 配置 {} 存在但读不了（{}），拒绝覆盖。请先修好它再重试（guardvet 没动任何文件）。",
                            a.name,
                            mcp_path.display(),
                            e
                        ),
                        &format!(
                            "{}'s MCP config {} exists but cannot be read ({}); refusing to overwrite. Fix it first (guardvet changed nothing).",
                            a.name,
                            mcp_path.display(),
                            e
                        )
                    )
                );
                return 1;
            }
        };
        let merged = if a.mcp_kind == "codex-toml" {
            merge_codex_toml(&existing)
        } else {
            merge_mcp_json(&existing).map_err(|_| ())
        };
        match merged {
            Ok(text) => Some(text),
            Err(_) => {
                let (zh, en) = if a.mcp_kind == "codex-toml" {
                    (
                            format!(
                                "{} 的 MCP 配置 {} 的 TOML 结构有问题（表头残缺/重复表/括号不平衡，或 guardvet 用点式键/内联表定义），拒绝覆盖。请先修好它或手动处理 guardvet 条目再重试（guardvet 没动任何文件）。",
                                a.name,
                                mcp_path.display()
                            ),
                            format!(
                                "{}'s MCP config {} has a TOML structure problem (malformed or duplicate table header, unbalanced brackets, or guardvet defined via dotted key / inline table); refusing to overwrite. Fix it or handle the guardvet entry manually first (guardvet changed nothing).",
                                a.name,
                                mcp_path.display()
                            )
                        )
                } else {
                    (
                            format!(
                                "{} 的 MCP 配置 {} 不是合法 JSON 对象（或含重复键），拒绝覆盖。请先修好它再重试（guardvet 没动任何文件）。",
                                a.name,
                                mcp_path.display()
                            ),
                            format!(
                                "{}'s MCP config {} is not a valid JSON object (or has duplicate keys); refusing to overwrite. Fix it first (guardvet changed nothing).",
                                a.name,
                                mcp_path.display()
                            )
                        )
                };
                esayln!("{}", lang.t(&zh, &en));
                return 1;
            }
        }
    } else {
        None
    };

    // 落盘预检：两处目标都先验，任一处注定写不进去就整单拒绝，
    // 不先写 Skill 再在 MCP 上失败留半装。
    if opts.skill {
        if let Some(sp) = &skill_path {
            if let Err(e) = precheck_target(sp, lang) {
                esayln!("{}", e);
                return 1;
            }
        }
    }
    if mcp_new.is_some() {
        if let Err(e) = precheck_target(&mcp_path, lang) {
            esayln!("{}", e);
            return 1;
        }
    }

    // 预览（diff 摘要）：只报将写什么、写到哪，不回显原配置的值。
    sayln!(
        "{}",
        lang.t(
            &format!("将把 guardvet 装进 {}（{}）：", a.name, a.id),
            &format!("Installing guardvet into {} ({}):", a.name, a.id)
        )
    );
    if !agent_detected(a, &home) {
        sayln!(
            "{}",
            lang.t(
                "  注意：本机没探测到这个 app（无配置目录也无命令），仍按你指定的目标写入，装好 app 后即生效。",
                "  Note: this app was not detected locally; writing to your chosen target anyway — it takes effect once the app is installed."
            )
        );
    }
    if opts.skill {
        if let Some(sp) = &skill_path {
            sayln!(
                "  Skill → {}（{}，{} 字节）",
                sp.display(),
                if sp.is_file() {
                    lang.t(
                        "覆盖已有，旧文件先备份",
                        "overwrite, old file backed up first",
                    )
                } else {
                    lang.t("新建", "new file")
                },
                SKILL_MD.len()
            );
        }
    }
    if mcp_new.is_some() {
        sayln!(
            "  MCP   → {}（{}，新增/更新 mcpServers.guardvet 一条，其余配置原样保留）",
            mcp_path.display(),
            if mcp_path.is_file() {
                lang.t(
                    "合并进已有配置，先备份",
                    "merge into existing config, backed up first",
                )
            } else {
                lang.t("新建配置文件", "new config file")
            }
        );
        sayln!("        guardvet = {}", mcp_entry_json().dump());
    }

    if opts.dry_run {
        sayln!(
            "{}",
            lang.t(
                "（--dry-run：只预览，没有写任何文件。）",
                "(--dry-run: preview only, nothing written.)"
            )
        );
        return 0;
    }
    if !opts.yes {
        use std::io::IsTerminal;
        if !io::stdin().is_terminal() {
            sayln!(
                "{}",
                lang.t(
                    "（非交互环境且未给 --yes：只预览不落盘。确认无误后加 --yes 重跑。）",
                    "(Non-interactive and no --yes: preview only. Re-run with --yes to apply.)"
                )
            );
            return 0;
        }
        say!(
            "{}",
            lang.t("确认写入？[y/N] ", "Write these files? [y/N] ")
        );
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err()
            || !matches!(line.trim().to_lowercase().as_str(), "y" | "yes")
        {
            sayln!(
                "{}",
                lang.t("已取消，没写任何文件。", "Cancelled, nothing written.")
            );
            return 0;
        }
    }

    // 落盘：任一步失败如实报，不假成功。
    if opts.skill {
        if let Some(sp) = &skill_path {
            match write_with_backup(sp, SKILL_MD) {
                Ok(bak) => {
                    sayln!("  ✓ Skill {}", sp.display());
                    if let Some(b) = bak {
                        sayln!("    {} {}", lang.t("旧文件备份：", "backup:"), b.display());
                    }
                }
                Err(e) => {
                    esayln!("  ✗ Skill {}: {}", sp.display(), e);
                    return 1;
                }
            }
        }
    }
    if let Some(text) = &mcp_new {
        match write_with_backup(&mcp_path, text) {
            Ok(bak) => {
                sayln!("  ✓ MCP {}", mcp_path.display());
                if let Some(b) = bak {
                    sayln!("    {} {}", lang.t("原配置备份：", "backup:"), b.display());
                }
            }
            Err(e) => {
                esayln!("  ✗ MCP {}: {}", mcp_path.display(), e);
                return 1;
            }
        }
    }
    sayln!(
        "{}",
        lang.t(
            &format!(
                "完成。重启 {} 后，guardvet Skill 与 MCP 工具即可用；卸载回滚：guardvet uninstall {}",
                a.name, a.id
            ),
            &format!(
                "Done. Restart {} to pick up the guardvet Skill and MCP tools; roll back with: guardvet uninstall {}",
                a.name, a.id
            )
        )
    );
    0
}

/// 解析 SKILL.md frontmatter（首个 --- 块）里的 name 值。
/// Skill 身份只认 frontmatter 顶层（无缩进）的 `name:`。嵌套映射
/// （`metadata:` 下的 `name: guardvet`）或块标量里的同名行不是
/// Skill 名——此前 trim 后匹配会误认，卸载时无备份删掉用户自己的
/// SKILL.md。frontmatter 未闭合、顶层 name 重复出现都判不出身份
/// （返回 None，卸载保留文件），不猜。
fn skill_frontmatter_name(text: &str) -> Option<String> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut name: Option<String> = None;
    for line in lines {
        if line.trim() == "---" {
            return name;
        }
        // 顶层键行首即键名；有缩进的是嵌套/块标量内容，不参与判定。
        if let Some(v) = line.strip_prefix("name:") {
            if name.is_some() {
                return None; // 重复顶层 name：身份含糊，不删
            }
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|x| x.strip_suffix('"'))
                .or_else(|| v.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
                .unwrap_or(v);
            name = Some(v.to_string());
        }
    }
    None // frontmatter 未闭合：不认
}

fn uninstall_agent(lang: Lang, a: &AgentApp, opts: &InstallOpts) -> i32 {
    let Some(home) = agent_home() else {
        esayln!(
            "{}",
            lang.t("找不到 home 目录。", "Home directory not found.")
        );
        return 2;
    };
    let skill_dir = a.skills_dir.map(|d| join_rel(&home, d).join("guardvet"));
    let mcp_path = join_rel(&home, a.mcp_file);
    // 先算好 MCP 卸载结果：配置读不了/不是合法 JSON 就在动任何
    // 文件之前停下，不删一半 Skill 再报失败。
    let mcp_removed: Option<String> = if !opts.mcp {
        None
    } else {
        match read_existing(&mcp_path) {
            Ok(None) => None,
            Ok(Some(existing)) => {
                let removed = if a.mcp_kind == "codex-toml" {
                    remove_codex_toml(&existing)
                } else {
                    remove_mcp_json(&existing).map_err(|_| ())
                };
                match removed {
                    Ok(v) => v,
                    Err(_) => {
                        esayln!(
                            "{}",
                            if a.mcp_kind == "codex-toml" {
                                lang.t(
                                    "MCP 配置的 TOML 结构有问题（表头残缺/重复表/括号不平衡，或 guardvet 用点式键/内联表定义），未动任何文件；请手动处理 guardvet 条目。",
                                    "MCP config has a TOML structure problem (malformed or duplicate table header, unbalanced brackets, or guardvet defined via dotted key / inline table); nothing was changed — handle the guardvet entry manually."
                                )
                            } else {
                                lang.t(
                                    "MCP 配置不是合法 JSON（或含重复键），未动任何文件。",
                                    "MCP config is not valid JSON (or has duplicate keys); nothing was changed."
                                )
                            }
                        );
                        return 1;
                    }
                }
            }
            Err(e) => {
                esayln!(
                    "{}",
                    lang.t(
                        &format!(
                            "MCP 配置 {} 存在但读不了（{}），未动任何文件。",
                            mcp_path.display(),
                            e
                        ),
                        &format!(
                            "MCP config {} exists but cannot be read ({}); nothing was changed.",
                            mcp_path.display(),
                            e
                        )
                    )
                );
                return 1;
            }
        }
    };
    if mcp_removed.is_some() {
        if let Err(e) = precheck_target(&mcp_path, lang) {
            esayln!("{}", e);
            return 1;
        }
    }
    sayln!(
        "{}",
        lang.t(
            &format!("将从 {} 卸载 guardvet：", a.name),
            &format!("Uninstalling guardvet from {}:", a.name)
        )
    );
    if opts.skill {
        if let Some(sd) = &skill_dir {
            sayln!(
                "  Skill 目录 {}（仅当确为 guardvet Skill 时删除）",
                sd.display()
            );
        }
    }
    if opts.mcp {
        sayln!(
            "  MCP 条目 {} 里的 guardvet 一条（其余配置保留，先备份）",
            mcp_path.display()
        );
    }
    if opts.dry_run {
        sayln!(
            "{}",
            lang.t(
                "（--dry-run：只预览，没有删任何文件。）",
                "(--dry-run: preview only, nothing deleted.)"
            )
        );
        return 0;
    }
    if !opts.yes {
        use std::io::IsTerminal;
        if !io::stdin().is_terminal() {
            sayln!(
                "{}",
                lang.t(
                    "（非交互且未给 --yes：只预览。加 --yes 执行卸载。）",
                    "(Non-interactive and no --yes: preview only. Add --yes to uninstall.)"
                )
            );
            return 0;
        }
        say!("{}", lang.t("确认卸载？[y/N] ", "Uninstall? [y/N] "));
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err()
            || !matches!(line.trim().to_lowercase().as_str(), "y" | "yes")
        {
            sayln!("{}", lang.t("已取消。", "Cancelled."));
            return 0;
        }
    }
    if opts.skill {
        if let Some(sd) = &skill_dir {
            let skill_md = sd.join("SKILL.md");
            // 身份判定认 frontmatter 里精确的 name 行，不认正文子串；
            // 只删自己装的 SKILL.md，用户放进目录的其它文件保留。
            let is_ours = std::fs::read_to_string(&skill_md)
                .map(|t| skill_frontmatter_name(&t).as_deref() == Some("guardvet"))
                .unwrap_or(false);
            if is_ours {
                // 删前先备份：用户改过的 guardvet Skill（加了自己
                // 的笔记）卸载不能永久丢失，与 MCP 配置同规矩。
                match backup_if_exists(&skill_md) {
                    Ok(bak) => {
                        if let Some(b) = bak {
                            sayln!(
                                "    {} {}",
                                lang.t("Skill 备份：", "skill backup:"),
                                b.display()
                            );
                        }
                    }
                    Err(e) => {
                        esayln!(
                            "  ✗ {}: {}",
                            skill_md.display(),
                            lang.t(
                                &format!("备份失败（{}），未删除。", e),
                                &format!("backup failed ({}); not deleted.", e)
                            )
                        );
                        return 1;
                    }
                }
                match std::fs::remove_file(&skill_md) {
                    Ok(()) => {
                        sayln!("  ✓ {}", skill_md.display());
                        if std::fs::remove_dir(sd).is_err() && sd.exists() {
                            sayln!(
                                "{}",
                                lang.t(
                                    &format!(
                                        "  Skill 目录 {} 里还有其它文件，保留不动。",
                                        sd.display()
                                    ),
                                    &format!(
                                        "  Skill dir {} still holds other files; kept.",
                                        sd.display()
                                    )
                                )
                            );
                        }
                    }
                    Err(e) => {
                        esayln!("  ✗ {}: {}", skill_md.display(), e);
                        return 1;
                    }
                }
            } else if sd.exists() {
                sayln!(
                    "{}",
                    lang.t(
                        "  跳过 Skill 目录：里面不是 guardvet 的 SKILL.md，不动它。",
                        "  Skipped skill dir: not guardvet's SKILL.md, left untouched."
                    )
                );
            }
        }
    }
    if opts.mcp {
        match mcp_removed {
            Some(text) => match write_with_backup(&mcp_path, &text) {
                Ok(_) => sayln!("  ✓ MCP {}", mcp_path.display()),
                Err(e) => {
                    esayln!("  ✗ MCP {}: {}", mcp_path.display(), e);
                    return 1;
                }
            },
            None => sayln!(
                "{}",
                lang.t(
                    "  MCP 配置里没有 guardvet 条目，无需改。",
                    "  No guardvet MCP entry present; nothing to change."
                )
            ),
        }
    }
    sayln!(
        "{}",
        lang.t(
            "卸载完成。备份文件（*.guardvet-bak-*）保留，可手动恢复。",
            "Uninstalled. Backup files (*.guardvet-bak-*) are kept for manual restore."
        )
    );
    0
}

fn install_cmd(lang: Lang, rest: &[String], uninstall: bool) -> i32 {
    let mut target: Option<&str> = None;
    let mut opts = InstallOpts {
        skill: true,
        mcp: true,
        dry_run: false,
        yes: false,
    };
    let mut list = false;
    for a in rest {
        match a.as_str() {
            "--list" | "list" => list = true,
            "--dry-run" => opts.dry_run = true,
            "--yes" | "-y" => opts.yes = true,
            "--skill-only" => opts.mcp = false,
            "--mcp-only" => opts.skill = false,
            other if !other.starts_with('-') && target.is_none() => target = Some(other),
            other => {
                esayln!(
                    "{}",
                    lang.t(
                        &format!("未知参数 `{}`。用法: guardvet {} <claude|codex|cursor|windsurf|gemini> [--skill-only|--mcp-only] [--dry-run] [--yes]；guardvet install --list 看探测结果", other, if uninstall { "uninstall" } else { "install" }),
                        &format!("Unknown argument `{}`. Usage: guardvet {} <claude|codex|cursor|windsurf|gemini> [--skill-only|--mcp-only] [--dry-run] [--yes]; guardvet install --list to detect", other, if uninstall { "uninstall" } else { "install" })
                    )
                );
                return 2;
            }
        }
    }
    if list {
        // --list 只做探测：与目标/其它开关同给、或用在 uninstall 下，
        // 都是用法错误，不静默吞掉多余参数。
        if uninstall || target.is_some() || opts.dry_run || opts.yes || !opts.skill || !opts.mcp {
            esayln!(
                "{}",
                lang.t(
                    "用法错误：--list 只能单独用（guardvet install --list），不能带目标或其它开关，uninstall 也没有 --list。",
                    "Usage error: --list stands alone (guardvet install --list); no target or other flags, and uninstall has no --list."
                )
            );
            return 2;
        }
        return install_list(lang);
    }
    if !opts.skill && !opts.mcp {
        esayln!(
            "{}",
            lang.t(
                "用法错误：--skill-only 与 --mcp-only 互斥，不能同给（那样什么都不做）。",
                "Usage error: --skill-only and --mcp-only are mutually exclusive."
            )
        );
        return 2;
    }
    let Some(target) = target else {
        if uninstall {
            esayln!(
                "{}",
                lang.t(
                    "用法错误：uninstall 要给目标 agent（claude/codex/cursor/windsurf/gemini）。",
                    "Usage error: uninstall needs a target agent (claude/codex/cursor/windsurf/gemini)."
                )
            );
            return 2;
        }
        return install_list(lang);
    };
    let Some(agent) = AGENTS.iter().find(|a| a.id == target) else {
        esayln!(
            "{}",
            lang.t(
                &format!("不认识的 agent `{}`，支持：claude / codex / cursor / windsurf / gemini。guardvet install --list 看本机探测。", target),
                &format!("Unknown agent `{}`; supported: claude / codex / cursor / windsurf / gemini. Run guardvet install --list.", target)
            )
        );
        return 2;
    };
    if uninstall {
        uninstall_agent(lang, agent, &opts)
    } else {
        install_agent(lang, agent, &opts)
    }
}

// ---------------------------------------------------------------- 帮助 help

fn help(lang: Lang) -> String {
    match lang {
        Lang::Zh => format!(
            "guardvet {VERSION} — vet 系工具统一入口（一个二进制 + 一个 MCP 服务器 + 一个路由 Skill）\n\
\n\
guardvet 是聚合层：子命令转发给已安装的独立工具并透传退出码，不内嵌检查逻辑。\n\
工具没装时给出中文一键安装命令。先跑 `guardvet doctor` 看装了哪些。\n\
\n\
用法:\n\
  guardvet check archive <文件> [参数...]   解压前体检压缩包（unpackvet）\n\
  guardvet check office  <文件> [参数...]   发 Office 文件前查泄漏（sendvet）\n\
  guardvet check svg     <文件> [参数...]   AI 生成 SVG 双轴审查（svgvet）\n\
  guardvet check csv     <文件> [参数...]   中文 CSV 乱码/长数字/公式注入（mojivet）\n\
  guardvet check csv     <文件> --fix --out <新文件>   修复写新文件（mojivet fix）\n\
  guardvet audit allow   [路径] [参数...]   审计 agent 放行白名单（allowvet scan）\n\
  guardvet audit [--policy strict|standard|report-only] [--evidence <账本>] <文件...>  跨工具统一体检+策略门禁+哈希链证据（guardvet 自有）\n\
  guardvet ingest  pack|verify|check|...    喂 agent 前打包+回执（ingestvet）\n\
  guardvet receipt seal|verify|run|...      确定性回执账本+污点授权（receiptvet）\n\
  guardvet probe   run|batch|doctor ...     有界并行跑命令（probevet）\n\
  guardvet ctx     assert|query|scan|...    上下文治理账本（ctxscrub）\n\
  guardvet course  stoploss|gate|scan|init  航向体检 Skill 脚本（coursevet）\n\
  guardvet make diorama [参数...]           种子生成微缩岛屿（dioramafit）\n\
  guardvet make poster  <文件.gpx> [...]    GPX 竖屏动画海报（routeposter）\n\
  guardvet image meta|batch                 图像网页工具入口（metamop / dragpic-studio，无 CLI）\n\
  guardvet doctor [--json]                  查全部工具安装状态（缺失给安装命令）\n\
  guardvet install --list                   探测本机 agent app（Claude Code/Codex/Cursor/Windsurf/Gemini）\n\
  guardvet install <agent> [--yes]          一键把主 Skill+MCP 装进指定 agent（预览/备份/可卸载）\n\
  guardvet uninstall <agent> [--skill-only|--mcp-only] [--dry-run] [--yes]        从指定 agent 卸载 guardvet（回滚）\n\
  guardvet mcp                              单 MCP 服务器（stdio，聚合全部子命令为工具）\n\
  guardvet --help | --version               帮助 / 版本\n\
\n\
全局: --lang zh|en（任意位置，默认中文；全部 CLI 工具都会收到转发）\n\
参数除 --lang 外原样转发给目标工具，各工具自己的 --help 看完整参数与退出码。\n\
退出码: 透传目标工具的退出码；工具未安装 127；用法错误 2；doctor 有缺失 1。\n\
\n\
不并入: pipefit（独立主线）、descfit（合并 pipefit describe 在途）、\n\
enclofit（硬件玩具分区）——见 https://github.com/xiaoyuzhou21/guardvet\n"
        ),
        Lang::En => format!(
            "guardvet {VERSION} — one entry point for the vet tool family (one binary + one MCP server + one routing Skill)\n\
\n\
guardvet is an aggregation layer: subcommands forward to the independently\n\
installed tools and pass through their exit codes; no checking logic is\n\
embedded. Missing tools print a one-line install command. Start with\n\
`guardvet doctor` to see what is installed.\n\
\n\
USAGE:\n\
  guardvet check archive <file> [args...]   vet an archive before extraction (unpackvet)\n\
  guardvet check office  <file> [args...]   check an Office file before sending (sendvet)\n\
  guardvet check svg     <file> [args...]   vet AI-generated SVG (svgvet)\n\
  guardvet check csv     <file> [args...]   Chinese CSV mojibake/long-number/formula (mojivet)\n\
  guardvet check csv     <file> --fix --out <new>   write a fixed CSV (mojivet fix)\n\
  guardvet audit allow   [path] [args...]   audit agent allowlists (allowvet scan)\n\
  guardvet audit [--policy strict|standard|report-only] [--evidence <ledger>] <files...>  unified cross-tool audit + policy gate + hash-chain evidence (guardvet-native)\n\
  guardvet ingest  pack|verify|check|...    pack + receipt before feeding an agent (ingestvet)\n\
  guardvet receipt seal|verify|run|...      deterministic receipt ledger + taint (receiptvet)\n\
  guardvet probe   run|batch|doctor ...     bounded parallel command runner (probevet)\n\
  guardvet ctx     assert|query|scan|...    context governance ledger (ctxscrub)\n\
  guardvet course  stoploss|gate|scan|init  course-check Skill script (coursevet)\n\
  guardvet make diorama [args...]           seeded miniature island (dioramafit)\n\
  guardvet make poster  <file.gpx> [...]    GPX vertical animated poster (routeposter)\n\
  guardvet image meta|batch                 image web tools (metamop / dragpic-studio, no CLI)\n\
  guardvet doctor [--json]                  installation status of every tool\n\
  guardvet install --list                   detect local agent apps (Claude Code/Codex/Cursor/Windsurf/Gemini)\n\
  guardvet install <agent> [--yes]          one-click install Skill+MCP into an agent (preview/backup/uninstall)\n\
  guardvet uninstall <agent> [--skill-only|--mcp-only] [--dry-run] [--yes]        remove guardvet from an agent (rollback)\n\
  guardvet mcp                              single MCP server over stdio (all subcommands as tools)\n\
  guardvet --help | --version               help / version\n\
\n\
Global: --lang zh|en (any position, default Chinese; forwarded to tools that accept it).\n\
All other arguments pass through verbatim; see each tool's own --help for\n\
its flags and exit codes. Exit codes: the target tool's own; 127 tool not\n\
installed; 2 usage error; doctor exits 1 when something is missing.\n\
\n\
Not merged in: pipefit (independent mainline), descfit (merging into\n\
pipefit describe), enclofit (hardware-toy corner). See\n\
https://github.com/xiaoyuzhou21/guardvet\n"
        ),
    }
}

// ---------------------------------------------------------------- 入口 main

fn main() {
    // args_os 而非 args：非 UTF-8 参数（GBK 字节文件名等）不能让
    // 进程 panic 崩溃；转发命令原样透传，内部命令明确报错。
    let raw: Vec<OsString> = env::args_os().skip(1).collect();
    let (lang, args) = match extract_lang(&raw) {
        Ok(v) => v,
        Err(()) => {
            esayln!("--lang 只接受 zh 或 en / --lang accepts only zh or en");
            std::process::exit(2);
        }
    };
    let code = run(lang, &args);
    std::process::exit(code);
}

/// 内部命令（audit/install/uninstall）的参数必须是 UTF-8 文本；
/// 非 UTF-8 时明确报错退出 2，不崩溃、不假装执行。转发命令不走这里。
fn utf8_args(lang: Lang, rest: &[OsString], cmd: &str) -> Result<Vec<String>, i32> {
    rest.iter()
        .map(|a| a.to_str().map(str::to_string))
        .collect::<Option<Vec<String>>>()
        .ok_or_else(|| {
            esayln!(
                "{}",
                lang.t(
                    &format!(
                        "guardvet {} 的参数必须是 UTF-8 文本，收到非 UTF-8 参数（如 GBK 字节文件名），未执行。查单个文件可用 guardvet check archive|office|svg|csv 原样转发，或先改名。",
                        cmd
                    ),
                    &format!(
                        "guardvet {} arguments must be UTF-8 text; got a non-UTF-8 argument (e.g. a GBK-byte filename), nothing was run. Use guardvet check archive|office|svg|csv to forward a single file verbatim, or rename it first.",
                        cmd
                    ),
                )
            );
            2
        })
}

fn run(lang: Lang, args: &[OsString]) -> i32 {
    let Some((cmd, rest)) = args.split_first() else {
        say!("{}", help(lang));
        return 0;
    };
    match cmd.to_str().unwrap_or("") {
        "--help" | "-h" | "help" if rest.is_empty() => {
            say!("{}", help(lang));
            0
        }
        "--version" | "-V" | "version" if rest.is_empty() => {
            sayln!("guardvet {}", VERSION);
            0
        }
        "--help" | "-h" | "help" | "--version" | "-V" | "version" => {
            // 多余参数不静默忽略，与 doctor/mcp 同规矩。
            esayln!(
                "{}",
                lang.t(
                    "用法: guardvet --help | guardvet --version（无多余参数，未知参数不静默忽略）",
                    "Usage: guardvet --help | guardvet --version (no extra arguments; unknown arguments are not ignored)",
                )
            );
            2
        }
        "doctor" => match rest {
            [] => doctor(lang, false),
            [a] if a.to_str() == Some("--json") => doctor(lang, true),
            _ => {
                esayln!(
                    "{}",
                    lang.t(
                        "用法: guardvet doctor [--json]（未知参数不静默忽略）",
                        "Usage: guardvet doctor [--json] (unknown arguments are not ignored)",
                    )
                );
                2
            }
        },
        "audit" if rest.first().and_then(|s| s.to_str()) != Some("allow") => {
            match utf8_args(lang, rest, "audit") {
                Ok(rest) => {
                    let (out, code) = audit::execute(&rest, lang);
                    sayln!("{}", out);
                    code
                }
                Err(code) => code,
            }
        }
        "install" | "uninstall" => {
            let cmd = cmd.to_str().unwrap_or("");
            match utf8_args(lang, rest, cmd) {
                Ok(rest) => install_cmd(lang, &rest, cmd == "uninstall"),
                Err(code) => code,
            }
        }
        "mcp" => {
            if rest.is_empty() {
                mcp_server(lang)
            } else {
                esayln!(
                    "{}",
                    lang.t(
                        "用法: guardvet mcp（无参数，stdio JSON-RPC）",
                        "Usage: guardvet mcp (no arguments, stdio JSON-RPC)",
                    )
                );
                2
            }
        }
        "course" => {
            if rest.is_empty() {
                esayln!(
                    "{}",
                    lang.t(
                        "用法: guardvet course stoploss|gate|scan|init [参数...]（coursevet 航向体检）",
                        "Usage: guardvet course stoploss|gate|scan|init [args...] (coursevet)",
                    )
                );
                2
            } else {
                exec_course(rest, lang)
            }
        }
        "image" => {
            if rest.len() > 1 {
                esayln!(
                    "{}",
                    lang.t(
                        "用法: guardvet image meta|batch",
                        "Usage: guardvet image meta|batch",
                    )
                );
                2
            } else {
                let what = rest.first().map(|s| s.to_string_lossy().into_owned());
                image_guide(what.as_deref(), lang)
            }
        }
        _ => match route(args) {
            Ok(iv) => exec_invocation(&iv, lang),
            Err(()) => {
                // check/make 是已知的一级命令、只是缺/错二级子命令，
                // 报「未知子命令 `check`」会误导用户以为命令不存在。
                let shown = args
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect::<Vec<String>>()
                    .join(" ");
                let msg = match cmd.to_str().unwrap_or("") {
                    "check" => lang
                        .t(
                            "用法: guardvet check archive|office|svg|csv <文件> [参数...]\n",
                            "Usage: guardvet check archive|office|svg|csv <file> [args...]\n",
                        )
                        .to_string(),
                    "make" => lang
                        .t(
                            "用法: guardvet make diorama|poster [参数...]\n",
                            "Usage: guardvet make diorama|poster [args...]\n",
                        )
                        .to_string(),
                    _ => lang
                        .t(
                            &format!("未知子命令 `{}`。\n", shown),
                            &format!("Unknown subcommand `{}`.\n", shown),
                        )
                        .to_string(),
                };
                esayln!("{}", msg);
                esay!("{}", help(lang));
                2
            }
        },
    }
}

// ---------------------------------------------------------------- 单元测试

#[cfg(test)]
mod tests {
    use super::*;

    fn v(parts: &[&str]) -> Vec<OsString> {
        parts.iter().map(OsString::from).collect()
    }

    #[test]
    fn lang_default_zh_and_extract() {
        let (lang, rest) = extract_lang(&v(&["check", "svg", "a.svg"])).unwrap();
        assert_eq!(lang, Lang::Zh);
        assert_eq!(rest, v(&["check", "svg", "a.svg"]));
        let (lang, rest) = extract_lang(&v(&["--lang", "en", "doctor"])).unwrap();
        assert_eq!(lang, Lang::En);
        assert_eq!(rest, v(&["doctor"]));
        let (lang, _) = extract_lang(&v(&["doctor", "--lang=zh"])).unwrap();
        assert_eq!(lang, Lang::Zh);
        assert!(extract_lang(&v(&["--lang", "fr"])).is_err());
        assert!(extract_lang(&v(&["--lang"])).is_err());
    }

    #[test]
    fn double_dash_args_pass_through_verbatim() {
        // `--` 后的 --lang 是位置参数，不被 guardvet 吞掉也不改语言
        let (lang, rest) = extract_lang(&v(&["check", "csv", "--", "--lang", "en"])).unwrap();
        assert_eq!(lang, Lang::Zh);
        assert_eq!(rest, v(&["check", "csv", "--", "--lang", "en"]));
        // `--` 后的 --fix 不是 guardvet 开关，不转 mojivet fix
        assert_eq!(
            route(&v(&["check", "csv", "--", "--fix"])).unwrap(),
            inv("mojivet", &["check"], &v(&["--", "--fix"]))
        );
        // 补的 --lang 插到 `--` 之前
        let mut argv = v(&["check", "--", "-weird.csv"]);
        append_lang(&mut argv, Lang::En);
        assert_eq!(argv, v(&["check", "--lang", "en", "--", "-weird.csv"]));
        // `--` 后的 --lang 不算已带，仍要补
        let mut argv = v(&["check", "--", "--lang"]);
        append_lang(&mut argv, Lang::Zh);
        assert_eq!(argv, v(&["check", "--lang", "zh", "--", "--lang"]));
        // 已带 --lang 不重复补
        let mut argv = v(&["check", "--lang=en", "a.csv"]);
        append_lang(&mut argv, Lang::Zh);
        assert_eq!(argv, v(&["check", "--lang=en", "a.csv"]));
    }

    #[test]
    fn route_check_family() {
        assert_eq!(
            route(&v(&["check", "archive", "a.zip", "--json"])).unwrap(),
            inv("unpackvet", &["check"], &v(&["a.zip", "--json"]))
        );
        assert_eq!(
            route(&v(&["check", "office", "a.docx"])).unwrap().bin,
            "sendvet"
        );
        assert_eq!(route(&v(&["check", "svg", "a.svg"])).unwrap().bin, "svgvet");
        assert_eq!(
            route(&v(&["check", "csv", "a.csv"])).unwrap(),
            inv("mojivet", &["check"], &v(&["a.csv"]))
        );
        // --fix 转 mojivet fix 且开关本身不转发
        assert_eq!(
            route(&v(&["check", "csv", "a.csv", "--fix", "--out", "b.csv"])).unwrap(),
            inv("mojivet", &["fix"], &v(&["a.csv", "--out", "b.csv"]))
        );
        assert!(route(&v(&["check"])).is_err());
        assert!(route(&v(&["check", "nope", "x"])).is_err());
    }

    #[test]
    fn route_governance_and_make() {
        assert_eq!(
            route(&v(&["audit", "allow", "--json"])).unwrap(),
            inv("allowvet", &["scan"], &v(&["--json"]))
        );
        assert_eq!(
            route(&v(&["audit", "allow", "corpus"])).unwrap(),
            inv("allowvet", &[], &v(&["corpus"]))
        );
        assert_eq!(
            route(&v(&["ingest", "pack", "x"])).unwrap().bin,
            "ingestvet"
        );
        assert_eq!(
            route(&v(&["receipt", "seal", "x"])).unwrap().bin,
            "receiptvet"
        );
        assert_eq!(route(&v(&["probe", "doctor"])).unwrap().bin, "probevet");
        assert_eq!(route(&v(&["ctx", "query"])).unwrap().bin, "ctxscrub");
        assert_eq!(route(&v(&["make", "diorama"])).unwrap().bin, "dioramafit");
        assert_eq!(
            route(&v(&["make", "poster", "a.gpx"])).unwrap().bin,
            "routeposter"
        );
        assert!(route(&v(&["make"])).is_err());
        assert!(route(&v(&["pipefit"])).is_err()); // pipefit 不并入
        assert!(route(&v(&[])).is_err());
    }

    #[test]
    fn tool_timeout_env_parse() {
        use std::time::Duration;
        assert_eq!(tool_timeout_from(None), Duration::from_secs(300));
        assert_eq!(tool_timeout_from(Some("1")), Duration::from_secs(1));
        assert_eq!(tool_timeout_from(Some(" 60 ")), Duration::from_secs(60));
        // 0/负数/非数字/过大一律回默认，不允许关掉超时把 MCP 挂死
        for bad in ["0", "-5", "abc", "86401", ""] {
            assert_eq!(
                tool_timeout_from(Some(bad)),
                Duration::from_secs(300),
                "{}",
                bad
            );
        }
    }

    #[test]
    fn install_hint_has_one_liner() {
        let hint = install_hint(tool("svgvet"), Lang::Zh);
        assert!(hint.contains(
            "curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/svgvet/main/install.sh | sh"
        ));
        assert!(hint.contains("cargo install svgvet"));
        assert!(hint.contains("不内嵌"));
        // ingestvet 无 install.sh：只给 cargo + releases，不编造脚本
        let hint = install_hint(tool("ingestvet"), Lang::Zh);
        assert!(!hint.contains("install.sh"));
        assert!(hint.contains("cargo install ingestvet"));
    }

    #[test]
    fn json_parse_and_dump() {
        let j = parse_json(r#"{"a":1,"b":[true,null,"x\n中文"],"c":{"d":-2.5}}"#).unwrap();
        assert_eq!(j.get("a"), Some(&Json::Num("1".to_string())));
        assert_eq!(
            j.get("b"),
            Some(&Json::Arr(vec![
                Json::Bool(true),
                Json::Null,
                Json::Str("x\n中文".to_string())
            ]))
        );
        assert_eq!(parse_json(&j.dump()).unwrap(), j);
        assert!(parse_json("{oops").is_none());
        // 溢出成 inf 的数字拒绝，免得 dump 出非法 JSON
        assert!(parse_json("1e999").is_none());
        assert!(parse_json("").is_none());
        let j = parse_json(r#""\ud83d\ude00""#).unwrap();
        assert_eq!(j, Json::Str("😀".to_string()));
        // 数字原始词素逐字保留：大整数/高精度小数不经 f64 改写
        for lit in [
            "9007199254740993",
            "0.12345678901234567890123456789",
            "1.0",
            "-0",
            "1E+09",
        ] {
            assert_eq!(parse_json(lit).unwrap().dump(), lit);
        }
        // 非法数字/孤代理/未转义控制字符不是合法 JSON，严格拒绝
        for bad in ["01", "-01", "+2", ".5", "1.", "1e", "1e+", "-"] {
            assert!(parse_json(bad).is_none(), "bad number {}", bad);
        }
        assert!(parse_json(r#""\ud800""#).is_none());
        assert!(parse_json(r#""\udc00""#).is_none());
        assert!(parse_json(r#""\ud800\u0041""#).is_none());
        assert!(parse_json("\"a\nb\"").is_none());
    }

    #[test]
    fn mcp_tools_cover_subcommands() {
        let list = mcp_tools_list(Lang::Zh);
        let parsed = parse_json(&list).unwrap();
        let tools = match parsed.get("tools") {
            Some(Json::Arr(t)) => t.clone(),
            _ => panic!("tools array missing"),
        };
        assert_eq!(tools.len(), MCP_TOOLS.len());
        for name in [
            "check_archive",
            "check_office",
            "check_svg",
            "check_csv",
            "audit_allow",
            "ingest",
            "receipt",
            "probe",
            "ctx",
            "course",
            "make_diorama",
            "make_poster",
            "doctor",
            "image_guide",
        ] {
            assert!(
                tools
                    .iter()
                    .any(|t| t.get("name").and_then(|n| n.as_str()) == Some(name)),
                "missing MCP tool {}",
                name
            );
        }
    }

    #[test]
    fn install_merge_mcp_json_preserves_others() {
        let existing = r#"{"theme":"dark","mcpServers":{"other":{"command":"x","env":{"TOKEN":"secret-canary"}}}}"#;
        let merged = merge_mcp_json(existing).unwrap();
        let j = parse_json(&merged).unwrap();
        assert_eq!(j.get("theme").and_then(|v| v.as_str()), Some("dark"));
        let servers = j.get("mcpServers").unwrap();
        assert!(servers.get("other").is_some());
        assert!(servers.get("guardvet").is_some());
        // 坏 JSON 拒绝，不覆盖
        assert!(merge_mcp_json("{oops").is_err());
        assert!(merge_mcp_json("[1,2]").is_err());
        // 空文件可新建；卸载只删 guardvet 一条
        let fresh = merge_mcp_json("").unwrap();
        let removed = remove_mcp_json(&merged).unwrap().unwrap();
        let j2 = parse_json(&removed).unwrap();
        assert!(j2.get("mcpServers").unwrap().get("guardvet").is_none());
        assert!(j2.get("mcpServers").unwrap().get("other").is_some());
        assert!(parse_json(&fresh).unwrap().get("mcpServers").is_some());
        // 重复键拒绝（主流解析器 last-wins，只改第一个会假成功）：
        // 根级/mcpServers 内/无关嵌套/转义等价键都算
        for dup in [
            r#"{"mcpServers":{},"mcpServers":{"other":{}}}"#,
            r#"{"mcpServers":{"guardvet":{},"guardvet":{}}}"#,
            r#"{"x":{"a":1,"a":2}}"#,
            "{\"a\":1,\"\\u0061\":2}",
        ] {
            assert!(merge_mcp_json(dup).is_err(), "dup {}", dup);
            assert!(remove_mcp_json(dup).is_err(), "dup {}", dup);
        }
        // 用户配置里的大数字逐字保留，合并/卸载都不改写
        let big = r#"{"limit":9007199254740993,"ratio":0.123456789012345678}"#;
        let merged = merge_mcp_json(big).unwrap();
        assert!(merged.contains("9007199254740993"), "{}", merged);
        assert!(merged.contains("0.123456789012345678"), "{}", merged);
        let removed = remove_mcp_json(&merged).unwrap().unwrap();
        assert!(removed.contains("9007199254740993"), "{}", removed);
    }

    #[test]
    fn install_codex_toml_roundtrip() {
        let existing = "model = \"gpt-x\"\n\n[mcp_servers.other]\ncommand = \"y\"\n";
        let merged = merge_codex_toml(existing).unwrap();
        assert!(merged.contains("model = \"gpt-x\""));
        assert!(merged.contains(CODEX_SECTION));
        // 重复合并只替换不叠加
        let merged2 = merge_codex_toml(&merged).unwrap();
        assert_eq!(merged2.matches(CODEX_SECTION).count(), 1);
        let removed = remove_codex_toml(&merged2).unwrap().unwrap();
        assert!(!removed.contains("guardvet"));
        assert!(removed.contains("[mcp_servers.other]"));
    }

    #[test]
    fn install_codex_toml_header_recognition() {
        // 注释/字符串里的字面量不当表头：合并应追加真段、注释行保留；
        // 卸载不能删注释行冒充删了条目
        let commented = "# [mcp_servers.guardvet] 以前手动加过\nmodel = \"x\"\nnote = \"[mcp_servers.guardvet]\"\n";
        let merged = merge_codex_toml(commented).unwrap();
        assert!(merged.contains("# [mcp_servers.guardvet] 以前手动加过"));
        assert_eq!(merged.matches(CODEX_SECTION).count(), 3); // 注释+字符串+真段
        let removed = remove_codex_toml(&merged).unwrap().unwrap();
        assert!(removed.contains("# [mcp_servers.guardvet] 以前手动加过"));
        assert!(removed.contains("note = \"[mcp_servers.guardvet]\""));
        assert!(!removed.contains("args = [\"mcp\"]"));
        // 只有注释时卸载报无条目，不动注释
        assert!(remove_codex_toml(commented).unwrap().is_none());

        // 带空格/引号表头照样认出并替换，不生成重复表
        for variant in [
            "[ mcp_servers . guardvet ]\ncommand = \"old\"\n",
            "[\"mcp_servers\".'guardvet']\ncommand = \"old\"\n",
            "  [mcp_servers.guardvet] # 注释\ncommand = \"old\"\n",
        ] {
            let merged = merge_codex_toml(variant).unwrap();
            assert_eq!(merged.matches(CODEX_SECTION).count(), 1, "{}", merged);
            assert!(!merged.contains("\"old\""), "{}", merged);
            let removed = remove_codex_toml(variant).unwrap().unwrap();
            assert!(!removed.contains("guardvet"), "{}", removed);
        }

        // 子表：合并保留 .env，卸载主段+子表一起删
        let with_env = "[mcp_servers.guardvet]\ncommand = \"old\"\n\n[mcp_servers.guardvet.env]\nFOO = \"bar\"\n\n[mcp_servers.other]\ncommand = \"y\"\n";
        let merged = merge_codex_toml(with_env).unwrap();
        assert!(merged.contains("[mcp_servers.guardvet.env]"));
        assert!(merged.contains("FOO = \"bar\""));
        let removed = remove_codex_toml(with_env).unwrap().unwrap();
        assert!(!removed.contains("guardvet"), "{}", removed);
        assert!(removed.contains("[mcp_servers.other]"));

        // 多行字符串/数组里的表头字面量不当表头
        let ml = "prompt = \"\"\"\n中文说明\n[mcp_servers.guardvet]\n\"\"\"\nlist = [\n  \"[mcp_servers.guardvet]\",\n]\n";
        let merged = merge_codex_toml(ml).unwrap();
        assert!(merged.contains("prompt = \"\"\""));
        assert_eq!(merged.matches(CODEX_SECTION).count(), 3);
    }

    #[test]
    fn install_codex_toml_rejects_unsafe() {
        // 重复表头/点式键/内联表/坏结构：合并与卸载都拒绝，不假成功
        for bad in [
            "[mcp_servers.guardvet]\ncommand = \"a\"\n[mcp_servers.guardvet]\ncommand = \"b\"\n",
            "mcp_servers.guardvet = { command = \"x\" }\n",
            "[mcp_servers]\nguardvet = { command = \"x\" }\n",
            "[mcp_servers]\nguardvet.command = \"x\"\n",
            "mcp_servers = { guardvet = { command = \"x\" } }\n",
            "mcp_servers = { other = { command = \"y\" } }\n",
            "mcp_servers.other.command = \"y\"\n",
            "[[mcp_servers.guardvet]]\ncommand = \"x\"\n",
            "[mcp_servers.guardvet\ncommand = \"x\"\n",
            "this is not toml\n",
            "list = [\n  1,\n",
            "s = \"unterminated\n",
        ] {
            assert!(merge_codex_toml(bad).is_err(), "merge {}", bad);
            assert!(remove_codex_toml(bad).is_err(), "remove {}", bad);
        }
        // 无关配置里字符串含 guardvet 不误拒
        let ok = "other = { command = \"guardvet\" }\n[mcp_servers.other]\ncommand = \"y\"\n";
        assert!(merge_codex_toml(ok).is_ok());
    }

    #[test]
    fn install_agents_cover_mainstream() {
        for id in ["claude", "codex", "cursor", "windsurf", "gemini"] {
            assert!(AGENTS.iter().any(|a| a.id == id), "missing agent {}", id);
        }
        assert!(SKILL_MD.contains("name: guardvet"));
    }

    #[test]
    fn help_mentions_every_subcommand() {
        for lang in [Lang::Zh, Lang::En] {
            let h = help(lang);
            for kw in [
                "check archive",
                "check office",
                "check svg",
                "check csv",
                "audit allow",
                "ingest",
                "receipt",
                "probe",
                "ctx",
                "course",
                "make diorama",
                "make poster",
                "image",
                "doctor",
                "mcp",
                "install",
                "uninstall",
            ] {
                assert!(h.contains(kw), "help missing {}", kw);
            }
        }
    }

    #[test]
    fn skill_identity_top_level_name_only() {
        // 嵌套 metadata.name 不是 Skill 名：卸载不得误删用户文件
        assert_eq!(
            skill_frontmatter_name(
                "---\ndescription: mine\nmetadata:\n  name: guardvet\nname: my-own\n---\nbody\n"
            )
            .as_deref(),
            Some("my-own")
        );
        // 块标量里的缩进 name 行同样不算
        assert_eq!(
            skill_frontmatter_name("---\ndescription: |\n  name: guardvet\nname: mine\n---\n")
                .as_deref(),
            Some("mine")
        );
        // 真 guardvet Skill 照常认出（含引号值）
        assert_eq!(
            skill_frontmatter_name("---\nname: guardvet\ndescription: x\n---\n").as_deref(),
            Some("guardvet")
        );
        assert_eq!(
            skill_frontmatter_name("---\nname: \"guardvet\"\n---\n").as_deref(),
            Some("guardvet")
        );
        // 未闭合 frontmatter / 重复顶层 name：判不出身份，不删
        assert_eq!(skill_frontmatter_name("---\nname: guardvet\n"), None);
        assert_eq!(
            skill_frontmatter_name("---\nname: guardvet\nname: other\n---\n"),
            None
        );
    }

    #[test]
    fn codex_toml_escaped_quoted_key_recognized() {
        // \\u0067 就是 g：转义表头与 [mcp_servers.guardvet] 等价，
        // 必须认出并整段替换，不能再追加一份重复表写坏配置。
        let existing =
            "[\"mcp_servers\".\"\\u0067uardvet\"]\ncommand = \"old\"\nargs = [\"mcp\"]\n";
        let merged = merge_codex_toml(existing).expect("escaped header must merge");
        assert_eq!(
            merged.matches("[mcp_servers.guardvet]").count(),
            1,
            "{}",
            merged
        );
        assert!(!merged.contains("old"), "{}", merged);
        let removed = remove_codex_toml(existing).expect("escaped header must remove");
        assert!(removed.is_some(), "uninstall must find the entry");
        // 非法转义是坏 TOML：拒绝，不按字面猜
        assert!(merge_codex_toml("[\"mcp_servers\".\"\\qguardvet\"]\ncommand = \"x\"\n").is_err());
    }
}
