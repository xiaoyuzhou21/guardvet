//! guardvet audit — 跨工具统一体检（guardvet 自有编排价值）
//!
//! 单个工具只查自己那一类文件；audit 按扩展名把一批文件分发给对应
//! 工具，汇总成一份统一报告，按策略（strict/standard/report-only）
//! 给出门禁退出码，并可把每次运行追加进哈希链证据账本
//! （guardvet-evidence/1）：每条记录含文件与工具输出的 SHA-256、
//! 上一条记录的哈希，事后改任何一条都会断链，可 --verify-evidence 复核。
//! 工具缺失/不支持的格式如实标 missing/skipped，绝不算通过。

use crate::{
    install_hint, json_escape, locate, parse_json_strict, run_captured, tool, Json, Lang, VERSION,
};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

// ------------------------------------------------------------ SHA-256（自有实现，零依赖）

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total: u64,
}

impl Sha256 {
    fn new() -> Self {
        Sha256 {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total: 0,
        }
    }

    fn compress(h: &mut [u32; 8], chunk: &[u8]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (hi, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *hi = hi.wrapping_add(v);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.h, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            Self::compress(&mut self.h, &data[..64]);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> String {
        let bitlen = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buf_len != 56 {
            self.update(&[0]);
        }
        // 长度字段直接拼进最后一块（update 会改 total，故不用它）
        self.buf[56..64].copy_from_slice(&bitlen.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.h, &block);
        self.h.iter().map(|x| format!("{:08x}", x)).collect()
    }
}

pub(crate) fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize()
}

fn sha256_file(path: &Path) -> Option<String> {
    // 流式哈希，无大小上限：证据里必须是被审文件的全量哈希；
    // 读不了才返回 None（strict 下哈希缺失算不完整、不通过）。
    if !std::fs::metadata(path)
        .map(|m| m.is_file())
        .unwrap_or(false)
    {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize())
}

// ---------------------------------------------------------------- 策略与分发

#[derive(Clone, Copy, PartialEq, Debug)]
enum Policy {
    Strict,
    Standard,
    ReportOnly,
}

impl Policy {
    fn name(self) -> &'static str {
        match self {
            Policy::Strict => "strict",
            Policy::Standard => "standard",
            Policy::ReportOnly => "report-only",
        }
    }
}

/// 扩展名 → (工具, 前缀参数)。None = 不支持，如实 skipped。
/// 用 Path::extension 语义：无点文件名（如就叫 `zip`/`csv`）和
/// 纯隐藏名（`.zip`）没有扩展名，不按名字本身误分发；
/// 目录名里的点（`a.zip/b`）也不算扩展名。
fn dispatch(path: &str) -> Option<(&'static str, &'static [&'static str])> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "tbz2" => Some(("unpackvet", &["check"])),
        "docx" | "xlsx" | "pptx" => Some(("sendvet", &["check"])),
        "svg" => Some(("svgvet", &["check"])),
        "csv" => Some(("mojivet", &["check"])),
        _ => None,
    }
}

struct Entry {
    file: String,
    tool: Option<&'static str>,
    status: &'static str, // pass | findings | error | missing | skipped
    exit: Option<i32>,
    file_sha256: Option<String>,
    output_sha256: Option<String>,
    /// 工具输出超过捕获上限被截断：output_sha256 只覆盖已捕获
    /// 部分，必须在报告/账本里明示，不能冒充全量输出哈希。
    output_truncated: bool,
    detail: String,
}

/// 返回（退出码， 输出， 输出不完整）。超时 code=124；工具已退出但
/// 后代占管道时退出码如实保留、但 incomplete=true，状态记 error 不算
/// pass——输出可能没收全，不能拿半截报告当检查通过。
fn run_tool(bin: &str, prefix: &[&str], file: &str, lang: Lang) -> (i32, String, bool, bool, bool) {
    let Some(prog) = locate(bin) else {
        return (127, String::new(), false, false, false);
    };
    let mut argv: Vec<String> = prefix.iter().map(|s| s.to_string()).collect();
    // `-` 开头的文件名（如 `-dash.zip`，经 `audit -- -dash.zip` 传入）
    // 直接转发会被底层工具当开关吞掉；加 ./ 前缀让它按路径解析。
    argv.push(if file.starts_with('-') {
        format!("./{}", file)
    } else {
        file.to_string()
    });
    argv.push("--json".to_string());
    crate::append_lang(&mut argv, lang);
    let cap = match run_captured(&prog, &argv, 200_000) {
        Ok(c) => c,
        Err(e) => return (3, e, false, false, false),
    };
    let mut text = String::new();
    // 超时/不完整说明放最前：detail 只留前 400 字，放后面会被截掉。
    if cap.timed_out {
        text.push_str(&match lang {
            Lang::Zh => format!(
                "工具运行超过 {} 秒超时，已杀掉直接子进程（后代可能仍在运行），未完成检查。可用 GUARDVET_TOOL_TIMEOUT_SECS 调整。\n",
                cap.timeout_secs
            ),
            Lang::En => format!(
                "Tool timed out after {}s; direct child killed (descendants may still run), check incomplete. Tune with GUARDVET_TOOL_TIMEOUT_SECS.\n",
                cap.timeout_secs
            ),
        });
    } else if cap.pipe_held {
        text.push_str(lang.t(
            "工具已退出但其后代仍占输出管道，输出可能不完整，未按通过处理。\n",
            "Tool exited but a descendant still holds the output pipe; output may be incomplete, not treated as pass.\n",
        ));
    }
    if cap.truncated {
        text.push_str(lang.t(
            "工具输出超过 200000 字节捕获上限已截断：output_sha256 只覆盖已捕获部分，不是全量输出哈希。\n",
            "Tool output exceeded the 200000-byte capture cap and was truncated: output_sha256 covers only the captured part, not the full output.\n",
        ));
    }
    // 传了 --json 就必须验输出：工具输出垃圾/空却 exit 0 时门禁
    // 不能只信退出码（错位/垫片工具会假通过并污染证据账本）。
    let stdout_text = String::from_utf8_lossy(&cap.stdout);
    let json_ok = cap.truncated
        || (!stdout_text.trim().is_empty() && parse_json_strict(stdout_text.trim()).is_some());
    if !json_ok && cap.code == 0 {
        text.push_str(lang.t(
            "工具 --json 输出不是可解析的 JSON，未按通过处理。\n",
            "Tool --json output is not parseable JSON; not treated as pass.\n",
        ));
    }
    text.push_str(&stdout_text);
    if !cap.stderr.is_empty() {
        text.push_str(&String::from_utf8_lossy(&cap.stderr));
    }
    (
        cap.code,
        text,
        cap.pipe_held && !cap.timed_out,
        cap.truncated,
        json_ok,
    )
}

fn verdict(entries: &[Entry], policy: Policy) -> (bool, i32) {
    let bad = entries
        .iter()
        .any(|e| matches!(e.status, "findings" | "error"));
    let incomplete = entries
        .iter()
        .any(|e| matches!(e.status, "missing" | "skipped"));
    match policy {
        Policy::ReportOnly => (!bad && !incomplete, 0),
        Policy::Standard => (!bad && !incomplete, if bad || incomplete { 1 } else { 0 }),
        // strict 额外要求：每条都有被审文件全量哈希（证据可复核），
        // 哈希缺失（文件读不了）算不完整、不通过。
        Policy::Strict => {
            // strict 是证据级门禁：输出被截断时 output_sha256 不是
            // 全量哈希，证据不完整，与文件哈希缺失同等不通过。
            let no_hash = entries
                .iter()
                .any(|e| e.file_sha256.is_none() || e.output_truncated);
            (
                !bad && !incomplete && !no_hash,
                if bad || incomplete || no_hash { 1 } else { 0 },
            )
        }
    }
}

// ---------------------------------------------------------------- 证据账本
//
// 哈希链防的是「中间篡改」：改任何一条已有记录都会断链。它不防截断
// （删尾条后剩下的链仍自洽）也不防整本替换——要防这两样，把最新一条
// 的 hash（head）锚定到账本之外（提交进 git、发到别处存证）再比对。

fn evidence_line(prev: &str, body: &str) -> (String, String) {
    let hash = sha256_hex(format!("{}\n{}", prev, body).as_bytes());
    (
        format!(
            "{{\"format\":\"guardvet-evidence/1\",\"prev\":\"{}\",\"hash\":\"{}\",\"record\":{}}}",
            prev, hash, body
        ),
        hash,
    )
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// 对象字段集合恰为预期（不多不少；重复键已在严格解析层拒绝）。
fn exact_keys<'a>(v: &'a Json, expected: &[&str]) -> Option<&'a [(String, Json)]> {
    let Json::Obj(pairs) = v else { return None };
    if pairs.len() != expected.len()
        || !expected.iter().all(|k| pairs.iter().any(|(pk, _)| pk == k))
    {
        return None;
    }
    Some(pairs)
}

fn is_hash_or_null(v: &Json) -> bool {
    match v {
        Json::Null => true,
        Json::Str(s) => is_hex64(s),
        _ => false,
    }
}

/// record 的字段集合与类型严格校验（与 execute 生成的报告体同构）。
fn valid_record(v: &Json) -> bool {
    if exact_keys(
        v,
        &["tool", "version", "command", "policy", "pass", "entries"],
    )
    .is_none()
    {
        return false;
    }
    if v.get("tool").and_then(|x| x.as_str()) != Some("guardvet")
        || v.get("command").and_then(|x| x.as_str()) != Some("audit")
        || !matches!(
            v.get("policy").and_then(|x| x.as_str()),
            Some("strict" | "standard" | "report-only")
        )
        || !matches!(v.get("version"), Some(Json::Str(s)) if !s.is_empty())
        || !matches!(v.get("pass"), Some(Json::Bool(_)))
    {
        return false;
    }
    let Some(Json::Arr(entries)) = v.get("entries") else {
        return false;
    };
    if entries.is_empty() {
        return false;
    }
    entries.iter().all(|e| {
        // output_truncated 是后加字段：旧账本（无此字段）仍可复核，
        // 新账本带此字段且必须是布尔；其它字段集合一律拒绝。
        (exact_keys(
            e,
            &[
                "file",
                "tool",
                "status",
                "exit",
                "file_sha256",
                "output_sha256",
            ],
        )
        .is_some()
            || (exact_keys(
                e,
                &[
                    "file",
                    "tool",
                    "status",
                    "exit",
                    "file_sha256",
                    "output_sha256",
                    "output_truncated",
                ],
            )
            .is_some()
                && matches!(e.get("output_truncated"), Some(Json::Bool(_)))))
            && matches!(e.get("file"), Some(Json::Str(_)))
            && match e.get("tool") {
                Some(Json::Null) => true,
                Some(Json::Str(t)) => {
                    matches!(t.as_str(), "unpackvet" | "sendvet" | "svgvet" | "mojivet")
                }
                _ => false,
            }
            && matches!(
                e.get("status").and_then(|x| x.as_str()),
                Some("pass" | "findings" | "error" | "missing" | "skipped")
            )
            && match e.get("exit") {
                Some(Json::Null) => true,
                Some(Json::Num(n)) => {
                    n.bytes().all(|b| b.is_ascii_digit() || b == b'-') && n.parse::<i64>().is_ok()
                }
                _ => false,
            }
            && e.get("file_sha256").map(is_hash_or_null).unwrap_or(false)
            && e.get("output_sha256").map(is_hash_or_null).unwrap_or(false)
    })
}

/// 逐行真 JSON 严格解析复核整本账本。Ok((条数, head hash))；
/// Err((说明, 退出码))。空账本（0 条）是失败不是成功：无证据可复核。
/// 合法 JSON 加空格/换行缩进不影响判定——哈希按 record 的规范
/// 序列化（Json::dump）重算，空白不进哈希。
fn verify_text(text: &str, lang: Lang) -> Result<(usize, String), (String, i32)> {
    let bad = |n: usize| {
        (
            format!(
                "{} #{}",
                lang.t(
                    "账本格式坏（非严格 JSON/字段集合或类型不对）",
                    "bad ledger line (not strict JSON / wrong fields or types)"
                ),
                n
            ),
            1,
        )
    };
    let mut prev = "0".repeat(64);
    let mut n = 0usize;
    for line in text.lines() {
        n += 1;
        if line.trim().is_empty() {
            return Err(bad(n));
        }
        let Some(v) = parse_json_strict(line) else {
            return Err(bad(n));
        };
        if exact_keys(&v, &["format", "prev", "hash", "record"]).is_none()
            || v.get("format").and_then(|x| x.as_str()) != Some("guardvet-evidence/1")
        {
            return Err(bad(n));
        }
        let (Some(p), Some(h), Some(record)) = (
            v.get("prev").and_then(|x| x.as_str()),
            v.get("hash").and_then(|x| x.as_str()),
            v.get("record"),
        ) else {
            return Err(bad(n));
        };
        if !is_hex64(p) || !is_hex64(h) || !valid_record(record) {
            return Err(bad(n));
        }
        if p != prev || sha256_hex(format!("{}\n{}", p, record.dump()).as_bytes()) != h {
            return Err((
                format!(
                    "{} #{}",
                    lang.t(
                        "证据链断裂（记录被改过）",
                        "evidence chain broken (record altered)"
                    ),
                    n
                ),
                1,
            ));
        }
        prev = h.to_string();
    }
    if n == 0 {
        return Err((
            lang.t(
                "证据账本为空：0 条（尚无证据，链无从复核，不算通过）",
                "evidence ledger is empty: 0 records (no evidence to verify; not a pass)",
            )
            .to_string(),
            1,
        ));
    }
    Ok((n, prev))
}

/// 读账本全文。Windows 上排他文件锁会挡住其他进程的读（锁冲突
/// os error 33 / 共享冲突 32），并发追加时预检/复核读不到不等于账本
/// 坏了：等持锁进程写完再读，最多等 30 秒；其他错误立即返回。
fn read_ledger_text(path: &str) -> std::io::Result<String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match std::fs::read_to_string(path) {
            Ok(t) => return Ok(t),
            Err(e)
                if matches!(e.raw_os_error(), Some(32) | Some(33))
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
pub(crate) fn verify_evidence(path: &str, lang: Lang) -> (String, i32) {
    verify_evidence_expect(path, lang, None)
}

/// 复核账本；expect_head 是用户锚定在账本之外的 head。哈希链本身
/// 防中间篡改、不防截断/整本替换（删尾条后剩下的链仍自洽），只有
/// 与外部锚定的 head 比对才能检出截断——不一致即失败退出 1。
fn verify_evidence_expect(path: &str, lang: Lang, expect_head: Option<&str>) -> (String, i32) {
    // 先查类型再打开：FIFO//dev/zero 直接读会挂死，/dev/null 读出空账本。
    match std::fs::metadata(path) {
        Ok(m) if !m.is_file() => {
            return (
                format!(
                    "{}: {}",
                    lang.t(
                        "证据账本非普通文件，拒绝复核",
                        "evidence ledger is not a regular file; refusing to verify"
                    ),
                    path
                ),
                2,
            );
        }
        Ok(_) => {}
        Err(_) => {
            return (
                lang.t("证据账本读不了", "cannot read evidence ledger")
                    .to_string(),
                2,
            );
        }
    }
    let Ok(text) = read_ledger_text(path) else {
        return (
            lang.t("证据账本读不了", "cannot read evidence ledger")
                .to_string(),
            2,
        );
    };
    match verify_text(&text, lang) {
        Ok((n, head)) => {
            if let Some(expected) = expect_head {
                if expected != head {
                    return (
                        format!(
                            "{}: head {} != --expect-head {}（{}）",
                            lang.t(
                                "证据链与外部锚定不一致，账本可能被截断/删尾条或整本替换",
                                "evidence chain does not match the externally anchored head; the ledger may have been truncated or replaced"
                            ),
                            head,
                            expected,
                            lang.t(
                                "链本身自洽不等于没被截断",
                                "a self-consistent chain does not prove nothing was cut"
                            )
                        ),
                        1,
                    );
                }
            }
            (
                format!(
                    "{}: {} {}, head {}",
                    lang.t("证据链完整", "evidence chain intact"),
                    n,
                    lang.t("条", "records"),
                    head
                ),
                0,
            )
        }
        Err(e) => e,
    }
}

/// 账本路径与被审文件是否同一文件（canonicalize 比较；unix 再比
/// dev+ino 抓硬链接；账本尚不存在时比绝对路径）。
fn same_file(ledger: &Path, file: &str) -> bool {
    let f = Path::new(file);
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(ledger), std::fs::canonicalize(f)) {
        if a == b {
            return true;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (std::fs::metadata(ledger), std::fs::metadata(f)) {
            if a.dev() == b.dev() && a.ino() == b.ino() {
                return true;
            }
        }
    }
    match (std::path::absolute(ledger), std::path::absolute(f)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// 预检时账本的状态。追加时与之对账：检查期间账本被删/截断/
/// 整本替换，绝不静默起新链报通过（此前工具在检查期间 rm 掉
/// 账本，strict 照样 exit 0，历史无声消失）。并发合法追加只会
/// 延长链，预检 head 仍在链中，放行。
enum LedgerState {
    Absent,
    Empty,
    Head(String),
}

/// 追加前预检（跑工具之前）：非普通文件、账本=被审文件、strict 空账本、
/// 已有账本断链，一律拒绝且不跑检查。Ok = 预检状态（追加时对账），
/// Err((说明, 退出码)) = 拒绝。锁内还会再复核一次。
fn ledger_precheck(
    path: &str,
    files: &[String],
    policy: Policy,
    lang: Lang,
) -> Result<LedgerState, (String, i32)> {
    for f in files {
        if same_file(Path::new(path), f) {
            return Err((
                format!(
                    "{}: {}",
                    lang.t(
                        "证据账本与被审文件是同一文件，拒绝（检查后改被审文件等于毁证）",
                        "evidence ledger is the same file as an audited file; refusing"
                    ),
                    path
                ),
                2,
            ));
        }
    }
    if std::fs::symlink_metadata(path).is_err() {
        return Ok(LedgerState::Absent); // 不存在 = 新链，追加时创建
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => {
            return Err((
                format!(
                    "{}: {}",
                    lang.t(
                        "证据账本读不了，拒绝追加，门禁不通过",
                        "cannot read evidence ledger; refusing to append, gate fails"
                    ),
                    path
                ),
                3,
            ));
        }
    };
    if !meta.is_file() {
        return Err((
            format!(
                "{}: {}",
                lang.t(
                    "证据账本非普通文件，拒绝追加（/dev/null/FIFO/目录都不能当账本）",
                    "evidence ledger is not a regular file; refusing to append"
                ),
                path
            ),
            2,
        ));
    }
    if meta.len() == 0 {
        // 已存在但为空：可能是被清空/截断的旧账本。strict 不得静默起
        // 新链冒充连续证据；只有账本文件不存在才是新链。
        if policy == Policy::Strict {
            return Err((
                format!(
                    "{}: {}",
                    lang.t(
                        "证据账本已存在但为空，strict 拒绝在此起新链（可能被清空/截断；确认无误请删掉空文件再跑）",
                        "evidence ledger exists but is empty; strict refuses to start a new chain on it (it may have been cleared/truncated; delete the empty file to start fresh)"
                    ),
                    path
                ),
                1,
            ));
        }
        return Ok(LedgerState::Empty);
    }
    let text = match read_ledger_text(path) {
        Ok(t) => t,
        Err(_) => {
            return Err((
                format!(
                    "{}: {}",
                    lang.t(
                        "证据账本读不了，拒绝追加，门禁不通过",
                        "cannot read evidence ledger; refusing to append, gate fails"
                    ),
                    path
                ),
                3,
            ));
        }
    };
    match verify_text(&text, lang) {
        Ok((_, head)) => Ok(LedgerState::Head(head)),
        Err((msg, _)) => Err((
            format!(
                "{}: {}（{}）",
                lang.t(
                    "已有证据账本不可信，拒绝追加，门禁不通过",
                    "existing evidence ledger is not trustworthy; refusing to append, gate fails"
                ),
                msg,
                path
            ),
            1,
        )),
    }
}

/// 锁内追加：排他文件锁覆盖「读全本复核 → 取 head 作 prev → 算哈希 →
/// 整行一次写完 → sync」临界区。并发进程串行进锁，不会同 prev、不会
/// 粘行。锁拿不到（超时/出错）就报错退出，绝不无锁硬写。
fn append_evidence(
    path: &str,
    body: &str,
    policy: Policy,
    expected: &LedgerState,
    lang: Lang,
) -> Result<String, (String, i32)> {
    let fail = |zh: &str, en: &str, code: i32| (lang.t(zh, en).to_string(), code);
    // 预检时有账本、追加时没了：检查期间被删。绝不重建新链冒充
    // 连续证据，门禁不通过（也不把文件建回来掩盖删除痕迹）。
    if matches!(expected, LedgerState::Head(_)) && std::fs::symlink_metadata(path).is_err() {
        return Err(fail(
            "证据账本在检查期间被删除，拒绝起新链，门禁不通过",
            "evidence ledger was deleted during the check; refusing to start a new chain, gate fails",
            1,
        ));
    }
    let existed = std::fs::symlink_metadata(path).is_ok();
    if existed {
        match std::fs::metadata(path) {
            Ok(m) if m.is_file() => {}
            Ok(_) => {
                return Err(fail(
                    "证据账本非普通文件，拒绝追加（/dev/null/FIFO/目录都不能当账本）",
                    "evidence ledger is not a regular file; refusing to append",
                    2,
                ));
            }
            Err(_) => {
                return Err(fail(
                    "证据账本读不了，拒绝追加，门禁不通过",
                    "cannot read evidence ledger; refusing to append, gate fails",
                    3,
                ));
            }
        }
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)
        .map_err(|_| {
            fail(
                "证据账本写不进去，门禁不通过",
                "cannot append evidence ledger; gate fails",
                3,
            )
        })?;
    if !f.metadata().map(|m| m.is_file()).unwrap_or(false) {
        return Err(fail(
            "证据账本非普通文件，拒绝追加（/dev/null/FIFO/目录都不能当账本）",
            "evidence ledger is not a regular file; refusing to append",
            2,
        ));
    }
    // 排他锁：try_lock 轮询带超时（File::lock 无超时，挂死的持锁进程
    // 不能让审计无限等；超时明确报错，不无锁写）。
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match f.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) => {
                if std::time::Instant::now() >= deadline {
                    return Err(fail(
                        "证据账本锁等待超时（30 秒），未追加，门禁不通过",
                        "timed out waiting for the evidence ledger lock (30s); nothing appended, gate fails",
                        3,
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(_) => {
                return Err(fail(
                    "证据账本加锁失败，未追加，门禁不通过",
                    "cannot lock evidence ledger; nothing appended, gate fails",
                    3,
                ));
            }
        }
    }
    let result = (|| -> Result<String, (String, i32)> {
        f.seek(SeekFrom::Start(0)).map_err(|_| {
            fail(
                "证据账本读不了，拒绝追加，门禁不通过",
                "cannot read evidence ledger; refusing to append, gate fails",
                3,
            )
        })?;
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).map_err(|_| {
            fail(
                "证据账本读不了，拒绝追加，门禁不通过",
                "cannot read evidence ledger; refusing to append, gate fails",
                3,
            )
        })?;
        let text = String::from_utf8(bytes).map_err(|_| {
            fail(
                "已有证据账本不可信，拒绝追加，门禁不通过",
                "existing evidence ledger is not trustworthy; refusing to append, gate fails",
                1,
            )
        })?;
        let prev = if text.is_empty() {
            if matches!(expected, LedgerState::Head(_)) {
                return Err(fail(
                    "证据账本在检查期间被清空/截断，拒绝起新链，门禁不通过",
                    "evidence ledger was cleared/truncated during the check; refusing to start a new chain, gate fails",
                    1,
                ));
            }
            if existed && policy == Policy::Strict {
                return Err(fail(
                    "证据账本已存在但为空，strict 拒绝在此起新链（可能被清空/截断；确认无误请删掉空文件再跑）",
                    "evidence ledger exists but is empty; strict refuses to start a new chain on it (it may have been cleared/truncated; delete the empty file to start fresh)",
                    1,
                ));
            }
            "0".repeat(64)
        } else {
            // 锁内复核全本：预检之后被并发改坏/截断的账本在这里拦下。
            match verify_text(&text, lang) {
                Ok((_, head)) => {
                    // 对账预检 head：当前链必须包含它（并发追加只
                    // 延长链，head 仍在；截断到更早/整本替换则不在）。
                    if let LedgerState::Head(want) = expected {
                        let contains = text.lines().any(|line| {
                            parse_json_strict(line)
                                .and_then(|v| {
                                    v.get("hash")
                                        .and_then(|h| h.as_str())
                                        .map(|h| h == want.as_str())
                                })
                                .unwrap_or(false)
                        });
                        if !contains {
                            return Err(fail(
                                "证据账本在检查期间被截断或替换（预检 head 不在当前链中），拒绝追加，门禁不通过",
                                "evidence ledger was truncated or replaced during the check (precheck head not in current chain); refusing to append, gate fails",
                                1,
                            ));
                        }
                    }
                    head
                }
                Err((msg, _)) => {
                    return Err((
                        format!(
                            "{}: {}（{}）",
                            lang.t(
                                "已有证据账本不可信，拒绝追加，门禁不通过",
                                "existing evidence ledger is not trustworthy; refusing to append, gate fails"
                            ),
                            msg,
                            path
                        ),
                        1,
                    ));
                }
            }
        };
        let (line, head) = evidence_line(&prev, body);
        // 已有账本末尾可能没有换行：补分隔符与新记录同一次 write_all，
        // 不粘行、不留半行窗口给并发读者。
        let mut out = String::new();
        if !text.is_empty() && !text.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&line);
        out.push('\n');
        f.write_all(out.as_bytes()).map_err(|_| {
            fail(
                "证据账本写不进去，门禁不通过",
                "cannot append evidence ledger; gate fails",
                3,
            )
        })?;
        f.sync_all().map_err(|_| {
            fail(
                "证据账本写不进去，门禁不通过",
                "cannot append evidence ledger; gate fails",
                3,
            )
        })?;
        Ok(head)
    })();
    let _ = f.unlock();
    result
}

// ---------------------------------------------------------------- 入口

pub(crate) fn execute(args: &[String], lang: Lang) -> (String, i32) {
    let mut policy = Policy::Standard;
    let mut policy_seen = false;
    let mut json = false;
    let mut evidence: Option<String> = None;
    let mut verify: Option<String> = None;
    let mut expect_head: Option<String> = None;
    let mut files: Vec<String> = Vec::new();
    // 重复选项一律报错：后者覆盖前者会让 --policy strict 被尾随的
    // report-only 静默降级、--evidence 被换账本，门禁形同虚设。
    let dup = |flag: &str| {
        (
            lang.t(
                &format!("参数 {flag} 重复给出，拒绝执行（后者覆盖前者会静默降级/换账本）"),
                &format!("argument {flag} given twice; refusing (a later value must not silently override)"),
            )
            .to_string(),
            2,
        )
    };
    // 带值的选项不许把下一个开关当值吞掉：`--evidence --json`
    // 此前真建出名为 `--json` 的账本文件、--json 还被吞没；
    // `--verify-evidence --expect-head <h>` 同理错位。账本文件名
    // 真以 `-` 开头时写成 `./-名字` 即可。
    let bad_value = |flag: &str| {
        (
            lang.t(
                &format!("参数 {flag} 缺少值或值以 `-` 开头（下一个开关不会被当路径吞掉；文件名真以 `-` 开头请写 `./-名字`）；未执行任何检查"),
                &format!("argument {flag} is missing its value or the value starts with `-` (the next flag is never swallowed as a path; write `./-name` for a file really starting with `-`); nothing was checked"),
            )
            .to_string(),
            2,
        )
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json = true,
            "--policy" => {
                if policy_seen {
                    return dup("--policy");
                }
                policy_seen = true;
                i += 1;
                policy = match args.get(i).map(|s| s.as_str()) {
                    Some("strict") => Policy::Strict,
                    Some("standard") => Policy::Standard,
                    Some("report-only") => Policy::ReportOnly,
                    _ => return (usage(lang), 2),
                };
            }
            "--evidence" => {
                if evidence.is_some() {
                    return dup("--evidence");
                }
                i += 1;
                match args.get(i) {
                    Some(p) if !p.starts_with('-') => evidence = Some(p.clone()),
                    _ => return bad_value("--evidence"),
                }
            }
            "--verify-evidence" => {
                if verify.is_some() {
                    return dup("--verify-evidence");
                }
                i += 1;
                match args.get(i) {
                    Some(p) if !p.starts_with('-') => verify = Some(p.clone()),
                    _ => return bad_value("--verify-evidence"),
                }
            }
            "--expect-head" => {
                if expect_head.is_some() {
                    return dup("--expect-head");
                }
                i += 1;
                match args.get(i) {
                    Some(h) if is_hex64(h) => expect_head = Some(h.clone()),
                    _ => {
                        return (
                            lang.t(
                                "--expect-head 需要 64 位小写十六进制 head（复核输出/追加报告里的 head 原样粘贴）；未执行任何检查",
                                "--expect-head needs the 64-char lowercase hex head (paste it verbatim from verify/append output); nothing was checked",
                            )
                            .to_string(),
                            2,
                        );
                    }
                }
            }
            "--" => {
                files.extend(args[i + 1..].iter().cloned());
                break;
            }
            a if a.starts_with('-') => return (usage(lang), 2),
            a => files.push(a.to_string()),
        }
        i += 1;
    }
    if let Some(path) = &verify {
        // 复核是独立模式：与文件/策略/账本/--json 同给时旧版静默忽略
        // 其余参数，看似审了文件其实只复核了账本。混用一律报错。
        if !files.is_empty() || policy_seen || evidence.is_some() || json {
            return (
                lang.t(
                    "--verify-evidence 是独立模式，不能与文件/--policy/--evidence/--json 同给；未执行任何检查",
                    "--verify-evidence is a standalone mode and cannot be combined with files/--policy/--evidence/--json; nothing was checked",
                )
                .to_string(),
                2,
            );
        }
        return verify_evidence_expect(path, lang, expect_head.as_deref());
    }
    if expect_head.is_some() {
        return (
            lang.t(
                "--expect-head 只能与 --verify-evidence 同给（它是复核时比对外部锚定 head 用的）；未执行任何检查",
                "--expect-head only works with --verify-evidence (it compares the externally anchored head at verify time); nothing was checked",
            )
            .to_string(),
            2,
        );
    }
    if files.is_empty() {
        return (usage(lang), 2);
    }
    if policy == Policy::Strict && evidence.is_none() {
        return (
            lang.t(
                "strict 策略必须带 --evidence <账本文件>（无证据不算严格门禁）",
                "strict policy requires --evidence <ledger> (no evidence, no strict gate)",
            )
            .to_string(),
            2,
        );
    }
    // 追加前预检（非普通文件/账本=被审文件/strict 空账本/已有断链）：
    // 拒绝时不跑检查、不写账本。锁内还会再复核一次。
    let ledger_state = match &evidence {
        Some(path) => match ledger_precheck(path, &files, policy, lang) {
            Ok(state) => state,
            Err(err) => return err,
        },
        None => LedgerState::Absent,
    };
    let mut entries = Vec::new();
    for file in &files {
        if std::fs::metadata(file).is_err() {
            entries.push(Entry {
                file: file.clone(),
                tool: None,
                status: "error",
                exit: None,
                file_sha256: None,
                output_sha256: None,
                output_truncated: false,
                detail: lang
                    .t(
                        "文件不存在或读不了，未检查",
                        "file does not exist or is unreadable, not checked",
                    )
                    .to_string(),
            });
            continue;
        }
        if std::fs::metadata(file)
            .map(|m| !m.is_file())
            .unwrap_or(false)
        {
            entries.push(Entry {
                file: file.clone(),
                tool: None,
                status: "error",
                exit: None,
                file_sha256: None,
                output_sha256: None,
                output_truncated: false,
                detail: lang
                    .t(
                        "非普通文件，未检查（FIFO/设备/目录不读）",
                        "not a regular file, not checked (FIFO/device/directory)",
                    )
                    .to_string(),
            });
            continue;
        }
        let file_sha256 = sha256_file(Path::new(file));
        match dispatch(file) {
            None => entries.push(Entry {
                file: file.clone(),
                tool: None,
                status: "skipped",
                exit: None,
                file_sha256,
                output_sha256: None,
                output_truncated: false,
                detail: lang
                    .t(
                        "不支持的扩展名，未检查",
                        "unsupported extension, not checked",
                    )
                    .to_string(),
            }),
            Some((bin, prefix)) => {
                if locate(bin).is_none() {
                    entries.push(Entry {
                        file: file.clone(),
                        tool: Some(bin),
                        status: "missing",
                        exit: Some(127),
                        file_sha256,
                        output_sha256: None,
                        output_truncated: false,
                        // 与路由子命令同规矩：缺工具给中文一键安装命令，
                        // 不能只报 missing 让用户自己找装法。
                        detail: install_hint(tool(bin), lang),
                    });
                } else {
                    let (code, out, incomplete, truncated, json_ok) =
                        run_tool(bin, prefix, file, lang);
                    // 检查后复算哈希：哈希在检查前算、工具跑完不
                    // 复核的话，检查期间换文件能把 pass 绑到没被
                    // 检查过的字节上（TOCTOU）。变了就记 error，
                    // 证据不为任何一版背书。
                    let changed = sha256_file(Path::new(file)) != file_sha256;
                    let status = if changed || (!json_ok && code == 0) || file_sha256.is_none() {
                        "error"
                    } else {
                        match (code, incomplete) {
                            (0, false) => "pass",
                            (1, false) => "findings",
                            _ => "error",
                        }
                    };
                    let detail = if changed {
                        format!(
                            "{}\n{}",
                            lang.t(
                                "文件在检查期间被修改（检查前后哈希不一致），本次结果作废",
                                "file changed during the check (hash mismatch before/after); result void"
                            ),
                            out.chars().take(300).collect::<String>()
                        )
                    } else {
                        out.chars().take(400).collect()
                    };
                    entries.push(Entry {
                        file: file.clone(),
                        tool: Some(bin),
                        status,
                        exit: Some(code),
                        file_sha256,
                        output_sha256: Some(sha256_hex(out.as_bytes())),
                        output_truncated: truncated,
                        detail,
                    });
                }
            }
        }
    }
    let (pass, code) = verdict(&entries, policy);
    // 统一报告体（JSON 形态同时作为证据记录体，保证账本里就是报告本身）
    let mut body = format!(
        "{{\"tool\":\"guardvet\",\"version\":\"{}\",\"command\":\"audit\",\"policy\":\"{}\",\"pass\":{},\"entries\":[",
        VERSION,
        policy.name(),
        pass
    );
    for (idx, e) in entries.iter().enumerate() {
        if idx > 0 {
            body.push(',');
        }
        body.push_str(&format!(
            "{{\"file\":\"{}\",\"tool\":{},\"status\":\"{}\",\"exit\":{},\"file_sha256\":{},\"output_sha256\":{},\"output_truncated\":{}}}",
            json_escape(&e.file),
            e.tool
                .map(|t| format!("\"{}\"", t))
                .unwrap_or_else(|| "null".into()),
            e.status,
            e.exit.map(|c| c.to_string()).unwrap_or_else(|| "null".into()),
            e.file_sha256
                .as_ref()
                .map(|h| format!("\"{}\"", h))
                .unwrap_or_else(|| "null".into()),
            e.output_sha256
                .as_ref()
                .map(|h| format!("\"{}\"", h))
                .unwrap_or_else(|| "null".into()),
            e.output_truncated,
        ));
    }
    body.push_str("]}");
    let mut evidence_head: Option<String> = None;
    if let Some(path) = &evidence {
        match append_evidence(path, &body, policy, &ledger_state, lang) {
            Ok(head) => evidence_head = Some(head),
            Err(err) => return err,
        }
    }
    if json {
        return (body, code);
    }
    let mut s = format!(
        "guardvet audit · {} · {}\n",
        policy.name(),
        if pass {
            lang.t("全部通过", "all pass")
        } else {
            lang.t("未全部通过（见下）", "not all pass (see below)")
        }
    );
    for e in &entries {
        s.push_str(&format!(
            "  [{:<8}] {} {}\n",
            e.status,
            e.file,
            e.tool.unwrap_or("-")
        ));
        if e.status != "pass" && !e.detail.trim().is_empty() {
            if e.status == "missing" {
                // 安装命令是多行的，只印首行等于没给。
                for line in e.detail.trim().lines() {
                    s.push_str(&format!("      {line}\n"));
                }
            } else {
                s.push_str(&format!(
                    "      {}\n",
                    e.detail.trim().lines().next().unwrap_or("")
                ));
            }
        }
    }
    if let Some(p) = &evidence {
        s.push_str(&format!(
            "{}: {}",
            lang.t("证据已追加", "evidence appended"),
            p
        ));
        if let Some(head) = &evidence_head {
            s.push_str(&format!(
                ", head {head}（{}）",
                lang.t(
                    "把 head 锚定到账本之外，复核时 --expect-head 比对可检出截断",
                    "anchor this head outside the ledger; --expect-head at verify time detects truncation"
                )
            ));
        }
        s.push('\n');
    }
    (s.trim_end().to_string(), code)
}

fn usage(lang: Lang) -> String {
    lang.t(
        "用法: guardvet audit [--policy strict|standard|report-only] [--json] [--evidence <账本>] <文件...>\n      guardvet audit --verify-evidence <账本> [--expect-head <64位head>]\n按扩展名分发: zip/tar/gz/tgz/bz2/tbz2→unpackvet, docx/xlsx/pptx→sendvet, svg→svgvet, csv→mojivet；其余如实 skipped。strict 必须带 --evidence。",
        "Usage: guardvet audit [--policy strict|standard|report-only] [--json] [--evidence <ledger>] <files...>\n       guardvet audit --verify-evidence <ledger> [--expect-head <64-char head>]\nDispatch by extension: zip/tar/gz/tgz/bz2/tbz2->unpackvet, docx/xlsx/pptx->sendvet, svg->svgvet, csv->mojivet; others are honestly skipped. strict requires --evidence.",
    )
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn dispatch_and_skipped() {
        assert_eq!(dispatch("a.ZIP").unwrap().0, "unpackvet");
        assert_eq!(dispatch("a.tar.bz2").unwrap().0, "unpackvet");
        assert_eq!(dispatch("a.TBZ2").unwrap().0, "unpackvet");
        assert_eq!(dispatch("a.bz2").unwrap().0, "unpackvet");
        assert_eq!(dispatch("a.xlsx").unwrap().0, "sendvet");
        assert!(dispatch("a.rar").is_none());
        // 无点文件名/纯隐藏名没有扩展名，不按名字本身误分发；
        // 目录名里的点也不算扩展名。
        assert!(dispatch("zip").is_none());
        assert!(dispatch("csv").is_none());
        assert!(dispatch(".zip").is_none());
        assert!(dispatch("a.zip/b").is_none());
        assert_eq!(dispatch("dir/a.csv").unwrap().0, "mojivet");
        let rar = std::env::temp_dir().join(format!("gv-x-{}.rar", std::process::id()));
        std::fs::write(&rar, b"x").unwrap();
        let rar = rar.display().to_string();
        let (out, code) = execute(std::slice::from_ref(&rar), Lang::Zh);
        assert_eq!(code, 1); // skipped 不算通过
        assert!(out.contains("skipped"));
        let (_, code) = execute(
            &["--policy".into(), "report-only".into(), rar.clone()],
            Lang::Zh,
        );
        assert_eq!(code, 0);
    }

    #[test]
    fn evidence_chain_detects_tamper() {
        let dir = std::env::temp_dir().join(format!("gv-audit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ledger = dir.join("e.jsonl");
        let rar = dir.join("x.rar");
        std::fs::write(&rar, b"x").unwrap();
        let rar = rar.display().to_string();
        let _ = std::fs::remove_file(&ledger);
        for _ in 0..2 {
            let (_, _) = execute(
                &[
                    "--policy".into(),
                    "report-only".into(),
                    "--evidence".into(),
                    ledger.display().to_string(),
                    rar.clone(),
                ],
                Lang::Zh,
            );
        }
        let (_, code) = verify_evidence(&ledger.display().to_string(), Lang::Zh);
        assert_eq!(code, 0);
        let text = std::fs::read_to_string(&ledger).unwrap();
        std::fs::write(&ledger, text.replacen("skipped", "pass", 1)).unwrap();
        let (_, code) = verify_evidence(&ledger.display().to_string(), Lang::Zh);
        assert_eq!(code, 1);
        // 断链账本拒绝追加：不报通过、不落新记录（issue #1）
        let before = std::fs::read_to_string(&ledger).unwrap();
        let (out, code) = execute(
            &[
                "--policy".into(),
                "report-only".into(),
                "--evidence".into(),
                ledger.display().to_string(),
                rar.clone(),
            ],
            Lang::Zh,
        );
        assert_eq!(code, 1);
        assert!(out.contains("拒绝追加"));
        assert_eq!(std::fs::read_to_string(&ledger).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_streaming_matches_oneshot() {
        // 跨块边界（55/56/64/65 字节与大块分片喂入）与一次性结果一致
        for len in [0usize, 1, 55, 56, 57, 63, 64, 65, 119, 120, 128, 1000] {
            let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let mut h = Sha256::new();
            for chunk in data.chunks(7) {
                h.update(chunk);
            }
            assert_eq!(h.finalize(), sha256_hex(&data), "len={}", len);
        }
    }

    #[test]
    fn empty_ledger_is_explicit() {
        let dir = std::env::temp_dir().join(format!("gv-audit-empty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ledger = dir.join("e.jsonl");
        let rar = dir.join("x.rar");
        std::fs::write(&rar, b"x").unwrap();
        let rar = rar.display().to_string();
        std::fs::write(&ledger, "").unwrap();
        let (out, code) = verify_evidence(&ledger.display().to_string(), Lang::Zh);
        assert_eq!(code, 1); // 空账本 verify 非零（issue #4）
        assert!(out.contains("为空"));
        // strict 不得在已存在空账本上起新链，且不写入
        let (out, code) = execute(
            &[
                "--policy".into(),
                "strict".into(),
                "--evidence".into(),
                ledger.display().to_string(),
                rar.clone(),
            ],
            Lang::Zh,
        );
        assert_eq!(code, 1);
        assert!(out.contains("空"));
        assert_eq!(std::fs::read_to_string(&ledger).unwrap(), "");
        // 非 strict 空账本可正常起新链
        let (_, code) = execute(
            &[
                "--policy".into(),
                "report-only".into(),
                "--evidence".into(),
                ledger.display().to_string(),
                rar.clone(),
            ],
            Lang::Zh,
        );
        assert_eq!(code, 0);
        let (_, code) = verify_evidence(&ledger.display().to_string(), Lang::Zh);
        assert_eq!(code, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn evidence_append_after_missing_trailing_newline() {
        // 账本末尾无换行（合法 JSONL）时追加不能把两条粘成一行：
        // 此前追加报通过、随后自检断链且后续追加全被拒绝，账本砖化。
        let dir = std::env::temp_dir().join(format!("gv-audit-nonl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ledger = dir.join("e.jsonl");
        let rar = dir.join("x.rar");
        std::fs::write(&rar, b"x").unwrap();
        let rar = rar.display().to_string();
        let _ = std::fs::remove_file(&ledger);
        let args = |ledger: &std::path::Path| {
            vec![
                "--policy".to_string(),
                "report-only".to_string(),
                "--evidence".to_string(),
                ledger.display().to_string(),
                rar.clone(),
            ]
        };
        let (_, code) = execute(&args(&ledger), Lang::Zh);
        assert_eq!(code, 0);
        let text = std::fs::read_to_string(&ledger).unwrap();
        std::fs::write(&ledger, text.trim_end_matches('\n')).unwrap();
        let (_, code) = verify_evidence(&ledger.display().to_string(), Lang::Zh);
        assert_eq!(code, 0);
        let (_, code) = execute(&args(&ledger), Lang::Zh);
        assert_eq!(code, 0);
        let text = std::fs::read_to_string(&ledger).unwrap();
        assert!(text.ends_with('\n'));
        assert_eq!(text.lines().filter(|l| !l.trim().is_empty()).count(), 2);
        let (_, code) = verify_evidence(&ledger.display().to_string(), Lang::Zh);
        assert_eq!(code, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn strict_requires_evidence() {
        let (_, code) = execute(
            &["--policy".into(), "strict".into(), "x.zip".into()],
            Lang::Zh,
        );
        assert_eq!(code, 2);
    }
}
