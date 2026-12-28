//! Built-in security-check engine for the guardvet desktop app.
//!
//! Drag a file in, get checked — no external vet tool needs to be
//! installed for the core checks. Everything is parsed locally,
//! read-only, nothing is uploaded and the original file is never
//! modified. Semantics mirror the CLI family: exit 0 = pass,
//! 1 = findings, 2 = could not check; verdicts pass/warn/block;
//! findings carry stable codes. This is the *core* set — the
//! standalone tools (unpackvet/sendvet/svgvet/mojivet/pipefit)
//! go deeper, and the report says so instead of pretending full
//! coverage. Sensitive values are never echoed: counts, types and
//! locations only.

use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

use serde::Serialize;

#[derive(Serialize, Clone)]
pub struct Finding {
    pub code: String,
    pub severity: String, // block | warn | info
    pub message: String,
    pub location: String,
}

#[derive(Serialize)]
pub struct BuiltinReport {
    pub engine: String,
    pub kind: String,
    pub verdict: String, // pass | warn | block
    pub exit_code: i32,
    pub summary: String,
    pub findings: Vec<Finding>,
    pub checked: Vec<String>,
    pub not_covered: Vec<String>,
}

struct Ctx {
    lang_en: bool,
    findings: Vec<Finding>,
    checked: Vec<String>,
    not_covered: Vec<String>,
}

impl Ctx {
    fn add(&mut self, code: &str, sev: &str, zh: &str, en: &str, loc: &str) {
        self.findings.push(Finding {
            code: code.into(),
            severity: sev.into(),
            message: if self.lang_en { en } else { zh }.into(),
            location: loc.into(),
        });
    }
    fn finish(self, kind: &str) -> BuiltinReport {
        let blocked = self.findings.iter().any(|f| f.severity == "block");
        let warned = self.findings.iter().any(|f| f.severity == "warn");
        let (verdict, exit) = if blocked {
            ("block", 1)
        } else if warned {
            ("warn", 1)
        } else {
            ("pass", 0)
        };
        let summary = if self.lang_en {
            format!(
                "Built-in check: {} finding(s), verdict {}",
                self.findings.len(),
                verdict
            )
        } else {
            format!(
                "内置安检：{} 项发现，结论 {}",
                self.findings.len(),
                match verdict {
                    "block" => "拦截",
                    "warn" => "警告",
                    _ => "通过",
                }
            )
        };
        BuiltinReport {
            engine: "guardvet-builtin/1".into(),
            kind: kind.into(),
            verdict: verdict.into(),
            exit_code: exit,
            summary,
            findings: self.findings,
            checked: self.checked,
            not_covered: self.not_covered,
        }
    }
}

fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > cap {
        return Err(format!(
            "文件超过内置安检上限 {} MiB，请用对应 CLI 工具检查",
            cap / 1024 / 1024
        ));
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

/* ---------------- ZIP central directory (archive + office) ---------------- */

pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub comp_size: u64,
    pub size: u64,
    pub local_offset: u64,
    pub ext_attrs: u32,
    pub flags: u16,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

pub fn zip_entries(data: &[u8]) -> Result<Vec<ZipEntry>, String> {
    if data.len() < 22 {
        return Err("不是有效的 ZIP 文件".into());
    }
    // Find End Of Central Directory (scan last 64KiB + 22).
    let start = data.len().saturating_sub(65_557);
    let mut eocd = None;
    for i in (start..=data.len() - 22).rev() {
        if &data[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.ok_or("找不到 ZIP 中央目录")?;
    let count = u16le(data, eocd + 10) as usize;
    let mut off = u32le(data, eocd + 16) as usize;
    let mut out = Vec::new();
    for _ in 0..count.min(100_000) {
        if off + 46 > data.len() || &data[off..off + 4] != b"PK\x01\x02" {
            break;
        }
        let flags = u16le(data, off + 8);
        let method = u16le(data, off + 10);
        let comp_size = u32le(data, off + 20) as u64;
        let size = u32le(data, off + 24) as u64;
        let name_len = u16le(data, off + 28) as usize;
        let extra_len = u16le(data, off + 30) as usize;
        let comment_len = u16le(data, off + 32) as usize;
        let ext_attrs = u32le(data, off + 38);
        let local_offset = u32le(data, off + 42) as u64;
        let name_start = off + 46;
        let name_end = (name_start + name_len).min(data.len());
        let name = String::from_utf8_lossy(&data[name_start..name_end]).into_owned();
        out.push(ZipEntry {
            name,
            method,
            comp_size,
            size,
            local_offset,
            ext_attrs,
            flags,
        });
        off = name_start + name_len + extra_len + comment_len;
    }
    Ok(out)
}

/// Inflate one entry (stored/deflate), capped output.
fn zip_entry_data(data: &[u8], e: &ZipEntry, cap: usize) -> Option<Vec<u8>> {
    let off = e.local_offset as usize;
    if off + 30 > data.len() || &data[off..off + 4] != b"PK\x03\x04" {
        return None;
    }
    let name_len = u16le(data, off + 26) as usize;
    let extra_len = u16le(data, off + 28) as usize;
    let start = off + 30 + name_len + extra_len;
    let end = (start + e.comp_size as usize).min(data.len());
    if start >= end {
        return Some(Vec::new());
    }
    match e.method {
        0 => Some(data[start..end].to_vec()),
        8 => {
            let mut dec = flate2::read::DeflateDecoder::new(&data[start..end]);
            let mut buf = Vec::new();
            let mut limited = (&mut dec).take(cap as u64);
            limited.read_to_end(&mut buf).ok()?;
            Some(buf)
        }
        _ => None,
    }
}

/* ---------------- archive ---------------- */

const EXEC_EXT: &[&str] = &[
    "exe", "dll", "scr", "bat", "cmd", "ps1", "vbs", "js", "jar", "com", "msi", "sh", "app",
];
const RESERVED: &[&str] = &["con", "prn", "aux", "nul", "com1", "com2", "lpt1", "lpt2"];

fn check_entry_name(ctx: &mut Ctx, name: &str, size: u64, comp: u64) {
    let norm = name.replace('\\', "/");
    if norm.starts_with('/') || norm.chars().nth(1) == Some(':') {
        ctx.add(
            "ABSOLUTE_PATH",
            "block",
            "条目是绝对路径，解压可能写到目标目录外",
            "Entry is an absolute path; extraction may write outside the target folder",
            name,
        );
    }
    if norm.split('/').any(|p| p == "..") {
        ctx.add(
            "PATH_TRAVERSAL",
            "block",
            "条目含 ../ 路径穿越（Zip-Slip）",
            "Entry contains ../ path traversal (Zip-Slip)",
            name,
        );
    }
    let base = norm.rsplit('/').next().unwrap_or("");
    let stem = base.split('.').next().unwrap_or("").to_lowercase();
    if RESERVED.contains(&stem.as_str()) {
        ctx.add(
            "WINDOWS_RESERVED",
            "warn",
            "条目名是 Windows 保留名",
            "Entry name is a Windows reserved name",
            name,
        );
    }
    let parts: Vec<&str> = base.split('.').collect();
    if parts.len() >= 3 {
        let last = parts[parts.len() - 1].to_lowercase();
        let prev = parts[parts.len() - 2].to_lowercase();
        if EXEC_EXT.contains(&last.as_str())
            && ["pdf", "doc", "xls", "jpg", "png", "txt"].contains(&prev.as_str())
        {
            ctx.add(
                "DOUBLE_EXTENSION",
                "block",
                "双扩展名伪装（如 .pdf.exe）",
                "Double-extension disguise (e.g. .pdf.exe)",
                name,
            );
        }
    } else if parts.len() == 2 && EXEC_EXT.contains(&parts[1].to_lowercase().as_str()) {
        ctx.add(
            "EXECUTABLE",
            "warn",
            "压缩包内含可执行文件",
            "Archive contains an executable",
            name,
        );
    }
    if comp > 0 && size > 10 * 1024 * 1024 && size / comp.max(1) > 100 {
        ctx.add(
            "ZIP_BOMB_RATIO",
            "block",
            "条目压缩比异常高，疑似解压炸弹",
            "Abnormal compression ratio, possible zip bomb",
            name,
        );
    }
    if ["zip", "tar", "gz", "7z", "rar"].contains(
        &base
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_lowercase()
            .as_str(),
    ) {
        ctx.add(
            "NESTED_ARCHIVE",
            "info",
            "内含嵌套压缩包，解压后需再查",
            "Nested archive inside; check again after extraction",
            name,
        );
    }
}

fn check_archive(path: &Path, lang_en: bool) -> Result<BuiltinReport, String> {
    let data = read_capped(path, 512 * 1024 * 1024)?;
    let mut ctx = Ctx {
        lang_en,
        findings: vec![],
        checked: vec![
            "路径穿越/绝对路径".into(),
            "符号链接/特殊文件".into(),
            "双扩展名/可执行".into(),
            "压缩比/嵌套包".into(),
            "重复/保留名".into(),
        ],
        not_covered: vec![
            "条目内容 CRC 与解压后内容（完整检查用 unpackvet CLI）".into(),
            "7z/RAR 格式".into(),
        ],
    };
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext == "gz" || ext == "tgz" {
        // gzip header: FNAME is the classic leak/traversal vector.
        if data.len() < 18 || data[0] != 0x1f || data[1] != 0x8b {
            return Err("不是有效的 gzip 文件".into());
        }
        let flg = data[3];
        if flg & 0x08 != 0 {
            let name_bytes: Vec<u8> = data[10..]
                .iter()
                .take_while(|&&b| b != 0)
                .cloned()
                .collect();
            let name = String::from_utf8_lossy(&name_bytes).into_owned();
            check_entry_name(&mut ctx, &name, 0, 1);
            ctx.add(
                "GZIP_FNAME",
                "info",
                "gzip 头含原始文件名",
                "gzip header carries the original file name",
                &name,
            );
        }
        return Ok(ctx.finish("archive"));
    }
    if ext == "tar" {
        let mut off = 0usize;
        let mut seen = HashSet::new();
        while off + 512 <= data.len() {
            let block = &data[off..off + 512];
            if block.iter().all(|&b| b == 0) {
                break;
            }
            let name = String::from_utf8_lossy(&block[0..100])
                .trim_end_matches('\0')
                .to_string();
            let size_str = String::from_utf8_lossy(&block[124..136]);
            let size = u64::from_str_radix(size_str.trim().trim_matches('\0'), 8).unwrap_or(0);
            let typeflag = block[156] as char;
            if !name.is_empty() {
                check_entry_name(&mut ctx, &name, size, size.max(1));
                if !seen.insert(name.to_lowercase()) {
                    ctx.add(
                        "DUPLICATE",
                        "warn",
                        "重复条目名",
                        "Duplicate entry name",
                        &name,
                    );
                }
                if matches!(typeflag, '1' | '2') {
                    ctx.add(
                        "LINK_ENTRY",
                        "block",
                        "条目是硬链接/符号链接，解压可能指向目录外",
                        "Hard/symlink entry; extraction may point outside",
                        &name,
                    );
                }
                if matches!(typeflag, '3' | '4' | '6') {
                    ctx.add(
                        "SPECIAL_FILE",
                        "block",
                        "条目是设备/FIFO 特殊文件",
                        "Device/FIFO special file entry",
                        &name,
                    );
                }
            }
            off += 512 + ((size as usize + 511) / 512) * 512;
        }
        return Ok(ctx.finish("archive"));
    }
    // zip (default)
    let entries = zip_entries(&data)?;
    let mut seen = HashSet::new();
    for e in &entries {
        check_entry_name(&mut ctx, &e.name, e.size, e.comp_size);
        if !seen.insert(e.name.to_lowercase()) {
            ctx.add(
                "DUPLICATE",
                "warn",
                "重复条目名",
                "Duplicate entry name",
                &e.name,
            );
        }
        let mode = e.ext_attrs >> 16;
        if mode & 0o170000 == 0o120000 {
            ctx.add(
                "SYMLINK",
                "block",
                "条目是符号链接，解压可能指向目录外",
                "Symlink entry; extraction may point outside",
                &e.name,
            );
        }
        if mode & 0o6000 != 0 {
            ctx.add(
                "SETUID",
                "block",
                "条目带 setuid/setgid 位",
                "Entry has setuid/setgid bits",
                &e.name,
            );
        }
        if e.flags & 0x1 != 0 {
            ctx.add(
                "ENCRYPTED",
                "warn",
                "条目已加密，内容无法预检",
                "Encrypted entry; content cannot be pre-checked",
                &e.name,
            );
        }
    }
    Ok(ctx.finish("archive"))
}

/* ---------------- office ---------------- */

fn count_in(hay: &str, needle: &str) -> usize {
    hay.matches(needle).count()
}

fn check_office(path: &Path, lang_en: bool) -> Result<BuiltinReport, String> {
    let data = read_capped(path, 256 * 1024 * 1024)?;
    let entries = zip_entries(&data)?;
    let mut ctx = Ctx {
        lang_en,
        findings: vec![],
        checked: vec![
            "宏/嵌入对象".into(),
            "修订/批注/讲者备注".into(),
            "隐藏表/隐藏页".into(),
            "外部链接/本地路径".into(),
            "文档元数据".into(),
        ],
        not_covered: vec!["完整 sendvet 检查项（枢纽缓存/字段代码等）用 sendvet CLI".into()],
    };
    for e in &entries {
        let n = e.name.to_lowercase();
        if n.contains("vbaproject") || n.ends_with(".bin") && n.contains("macro") {
            ctx.add(
                "MACRO",
                "block",
                "含宏（vbaProject）",
                "Contains macros (vbaProject)",
                &e.name,
            );
        }
        if n.contains("embeddings/") || n.contains("oleobject") {
            ctx.add(
                "EMBEDDED_OBJECT",
                "warn",
                "含嵌入对象",
                "Embedded object",
                &e.name,
            );
        }
        if n.contains("externallinks/") || n.contains("connections") {
            ctx.add(
                "EXTERNAL_LINK_PART",
                "warn",
                "含外部链接/数据连接部件",
                "External link / data connection part",
                &e.name,
            );
        }
        if n.contains("comments") && n.ends_with(".xml") {
            ctx.add("COMMENTS", "warn", "含批注", "Contains comments", &e.name);
        }
        if n.contains("notesslides/") {
            ctx.add(
                "SPEAKER_NOTES",
                "warn",
                "含讲者备注",
                "Contains speaker notes",
                &e.name,
            );
        }
        if n == "docprops/core.xml" || n == "docprops/app.xml" || n == "docprops/custom.xml" {
            if let Some(xml) = zip_entry_data(&data, e, 1 << 20) {
                let s = String::from_utf8_lossy(&xml);
                let fields = ["creator", "lastModifiedBy", "Company", "Manager"]
                    .iter()
                    .filter(|f| s.contains(&format!("<dc:{f}")) || s.contains(&format!("<{f}>")))
                    .count();
                if fields > 0 {
                    ctx.add(
                        "METADATA", "info",
                        &format!("文档元数据含 {fields} 类作者/公司字段（值不回显）"),
                        &format!("Document metadata has {fields} author/company field(s) (values not shown)"),
                        &e.name,
                    );
                }
            }
        }
        if n.ends_with(".xml") || n.ends_with(".rels") {
            if let Some(xml) = zip_entry_data(&data, e, 4 << 20) {
                let s = String::from_utf8_lossy(&xml).into_owned();
                let ins = count_in(&s, "<w:ins ") + count_in(&s, "<w:del ");
                if ins > 0 {
                    ctx.add(
                        "REVISIONS",
                        "warn",
                        &format!("含 {ins} 处修订痕迹（插入/删除）"),
                        &format!("{ins} tracked revision(s) (insert/delete)"),
                        &e.name,
                    );
                }
                if s.contains("state=\"veryHidden\"") || s.contains("state=\"hidden\"") {
                    ctx.add(
                        "HIDDEN_SHEET",
                        "warn",
                        "含隐藏/深度隐藏工作表",
                        "Hidden / veryHidden sheet",
                        &e.name,
                    );
                }
                if s.contains("show=\"0\"") && n.contains("presentation") {
                    ctx.add(
                        "HIDDEN_SLIDE",
                        "warn",
                        "含隐藏幻灯片",
                        "Hidden slide",
                        &e.name,
                    );
                }
                let ext = count_in(&s, "TargetMode=\"External\"");
                if ext > 0 {
                    ctx.add(
                        "EXTERNAL_TARGET",
                        "warn",
                        &format!("含 {ext} 个外部目标链接"),
                        &format!("{ext} external target link(s)"),
                        &e.name,
                    );
                }
                if s.contains("file:///") || s.contains("\\\\") && s.contains("Target=") {
                    ctx.add(
                        "LOCAL_PATH",
                        "warn",
                        "含本地文件路径引用",
                        "Local file path reference",
                        &e.name,
                    );
                }
            }
        }
    }
    Ok(ctx.finish("office"))
}

/* ---------------- svg ---------------- */

fn check_svg(path: &Path, lang_en: bool) -> Result<BuiltinReport, String> {
    let data = read_capped(path, 32 * 1024 * 1024)?;
    let s = String::from_utf8_lossy(&data).into_owned();
    let low = s.to_lowercase();
    let mut ctx = Ctx {
        lang_en,
        findings: vec![],
        checked: vec![
            "脚本/事件处理".into(),
            "外部引用".into(),
            "foreignObject".into(),
            "元数据".into(),
        ],
        not_covered: vec!["完整双轴审查用 svgvet CLI".into()],
    };
    if low.contains("<script") {
        ctx.add(
            "SVG_SCRIPT",
            "block",
            "含 <script>，浏览器打开会执行",
            "Contains <script>; runs when opened in a browser",
            "svg",
        );
    }
    for ev in ["onload", "onclick", "onerror", "onmouseover", "onbegin"] {
        if low.contains(&format!("{ev}=")) || low.contains(&format!("{ev} =")) {
            ctx.add(
                "SVG_EVENT",
                "block",
                &format!("含事件处理属性 {ev}"),
                &format!("Event handler attribute {ev}"),
                "svg",
            );
        }
    }
    if low.contains("<foreignobject") {
        ctx.add(
            "SVG_FOREIGN",
            "warn",
            "含 foreignObject（可嵌 HTML）",
            "foreignObject (can embed HTML)",
            "svg",
        );
    }
    let ext = count_in(&low, "href=\"http")
        + count_in(&low, "href='http")
        + count_in(&low, "url(http")
        + count_in(&low, "@import");
    if ext > 0 {
        ctx.add(
            "SVG_EXTERNAL",
            "warn",
            &format!("含 {ext} 处外部引用"),
            &format!("{ext} external reference(s)"),
            "svg",
        );
    }
    if low.contains("href=\"file:") || low.contains("xlink:href=\"file:") {
        ctx.add(
            "SVG_LOCAL",
            "block",
            "引用本地文件",
            "References a local file",
            "svg",
        );
    }
    if low.contains("<metadata") || low.contains("sodipodi:docname") {
        ctx.add(
            "SVG_METADATA",
            "info",
            "含元数据/原始文件名",
            "Metadata / original file name",
            "svg",
        );
    }
    Ok(ctx.finish("svg"))
}

/* ---------------- csv ---------------- */

fn check_csv(path: &Path, lang_en: bool) -> Result<BuiltinReport, String> {
    let data = read_capped(path, 64 * 1024 * 1024)?;
    let mut ctx = Ctx {
        lang_en,
        findings: vec![],
        checked: vec![
            "编码/乱码风险".into(),
            "长数字精度".into(),
            "公式注入".into(),
            "行列一致性".into(),
        ],
        not_covered: vec!["GBK 修复与完整审计用 mojivet CLI".into()],
    };
    let text = match std::str::from_utf8(&data) {
        Ok(t) => t.to_string(),
        Err(_) => {
            ctx.add(
                "ENCODING",
                "warn",
                "不是 UTF-8（多半是 GBK），Excel 打开可能乱码",
                "Not UTF-8 (likely GBK); Excel may show mojibake",
                "csv",
            );
            String::from_utf8_lossy(&data).into_owned()
        }
    };
    let delim = if path.extension().map(|e| e == "tsv").unwrap_or(false) {
        '\t'
    } else {
        ','
    };
    let mut widths: HashSet<usize> = HashSet::new();
    let mut long_numbers = 0usize;
    let mut formulas = 0usize;
    for line in text.lines().take(100_000) {
        let cells: Vec<&str> = line.split(delim).collect();
        widths.insert(cells.len());
        for cell in cells {
            let c = cell.trim().trim_matches('"');
            if c.len() >= 15 && c.chars().all(|ch| ch.is_ascii_digit()) {
                long_numbers += 1;
            }
            let first = c.chars().next().unwrap_or(' ');
            if matches!(first, '=' | '+' | '@') && c.len() > 1 {
                formulas += 1;
            }
        }
    }
    if long_numbers > 0 {
        ctx.add(
            "LONG_NUMBER",
            "warn",
            &format!("{long_numbers} 个 ≥15 位长数字，Excel 会转科学计数丢精度"),
            &format!("{long_numbers} long number(s) ≥15 digits; Excel will lose precision"),
            "csv",
        );
    }
    if formulas > 0 {
        ctx.add(
            "FORMULA_INJECTION",
            "block",
            &format!("{formulas} 个单元格以 =/+/@ 开头，疑似公式注入"),
            &format!("{formulas} cell(s) start with =/+/@, possible formula injection"),
            "csv",
        );
    }
    if widths.len() > 1 {
        ctx.add(
            "RAGGED_ROWS",
            "info",
            &format!("行列数不一致（{} 种宽度）", widths.len()),
            &format!("Ragged rows ({} widths)", widths.len()),
            "csv",
        );
    }
    Ok(ctx.finish("csv"))
}

/* ---------------- skill pack ---------------- */

fn check_skill(path: &Path, lang_en: bool) -> Result<BuiltinReport, String> {
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().map(|p| p.to_path_buf()).unwrap_or_default()
    };
    let skill_md = dir.join("SKILL.md");
    let mut ctx = Ctx {
        lang_en,
        findings: vec![],
        checked: vec![
            "frontmatter 字段".into(),
            "引用文件存在性".into(),
            "危险指令".into(),
            "体积预算".into(),
        ],
        not_covered: vec!["完整技能包 lint/打包验包用 pipefit".into()],
    };
    if !skill_md.is_file() {
        ctx.add(
            "SKILL_MISSING",
            "block",
            "目录里没有 SKILL.md",
            "No SKILL.md in folder",
            &dir.display().to_string(),
        );
        return Ok(ctx.finish("skill"));
    }
    let text = std::fs::read_to_string(&skill_md).map_err(|e| e.to_string())?;
    if !text.starts_with("---") {
        ctx.add(
            "FRONTMATTER_MISSING",
            "block",
            "SKILL.md 缺 frontmatter",
            "SKILL.md lacks frontmatter",
            "SKILL.md",
        );
    } else {
        let fm_end = text[3..].find("\n---").map(|i| i + 3).unwrap_or(0);
        let fm = &text[..fm_end.max(3)];
        if !fm.contains("name:") {
            ctx.add(
                "NAME_MISSING",
                "block",
                "frontmatter 缺 name",
                "frontmatter lacks name",
                "SKILL.md",
            );
        }
        if !fm.contains("description:") {
            ctx.add(
                "DESCRIPTION_MISSING",
                "block",
                "frontmatter 缺 description，技能不会被触发",
                "frontmatter lacks description; skill will not trigger",
                "SKILL.md",
            );
        }
    }
    // Referenced relative files like `scripts/foo.py` or (references/x.md)
    for token in text.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == '`') {
        let t = token.trim_matches(|c| c == '"' || c == '\'' || c == ',' || c == '。');
        if (t.starts_with("scripts/") || t.starts_with("references/") || t.starts_with("assets/"))
            && t.contains('.')
            && !dir.join(t).exists()
        {
            ctx.add(
                "REF_MISSING",
                "warn",
                &format!("引用的文件不存在：{t}"),
                &format!("Referenced file missing: {t}"),
                "SKILL.md",
            );
        }
    }
    let low = text.to_lowercase();
    for (pat, zh, en) in [
        (
            "curl | sh",
            "含 curl 管道执行指令",
            "curl-pipe-shell instruction",
        ),
        (
            "curl|sh",
            "含 curl 管道执行指令",
            "curl-pipe-shell instruction",
        ),
        ("rm -rf /", "含危险删除指令", "dangerous delete instruction"),
        (
            "ignore previous instructions",
            "含提示注入式指令",
            "prompt-injection style instruction",
        ),
        (
            "忽略之前的指令",
            "含提示注入式指令",
            "prompt-injection style instruction",
        ),
    ] {
        if low.contains(pat) {
            ctx.add("DANGEROUS_INSTRUCTION", "block", zh, en, "SKILL.md");
        }
    }
    if text.len() > 32 * 1024 {
        ctx.add(
            "SIZE_BUDGET",
            "warn",
            &format!("SKILL.md {} KiB，上下文预算偏大", text.len() / 1024),
            &format!(
                "SKILL.md is {} KiB, large context budget",
                text.len() / 1024
            ),
            "SKILL.md",
        );
    }
    Ok(ctx.finish("skill"))
}

/* ---------------- dispatch ---------------- */

pub fn builtin_check(path: &Path, kind: &str, lang_en: bool) -> Result<BuiltinReport, String> {
    match kind {
        "archive" => check_archive(path, lang_en),
        "office" => check_office(path, lang_en),
        "svg" => check_svg(path, lang_en),
        "csv" => check_csv(path, lang_en),
        "skill" => check_skill(path, lang_en),
        _ => Err(format!("内置安检不支持的类型：{kind}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("guardvet-engine-test-{name}"));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        // Minimal stored-zip writer for tests.
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in entries {
            let offset = out.len() as u32;
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&0u32.to_le_bytes()); // crc (unchecked)
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);

            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // extra/comment/disk
            central.extend_from_slice(&[0, 0]); // internal attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // ext attrs
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn archive_traversal_blocked() {
        let zip = make_zip(&[("../evil.txt", b"x"), ("ok.txt", b"y")]);
        let p = tmp("trav.zip", &zip);
        let r = builtin_check(&p, "archive", false).unwrap();
        assert_eq!(r.verdict, "block");
        assert!(r.findings.iter().any(|f| f.code == "PATH_TRAVERSAL"));
    }

    #[test]
    fn office_macro_and_revisions() {
        let zip = make_zip(&[
            ("word/vbaProject.bin", b"MZ"),
            (
                "word/document.xml",
                b"<w:document><w:ins w:id=\"1\"/></w:document>",
            ),
        ]);
        let p = tmp("macro.docx", &zip);
        let r = builtin_check(&p, "office", false).unwrap();
        assert!(r.findings.iter().any(|f| f.code == "MACRO"));
        assert!(r.findings.iter().any(|f| f.code == "REVISIONS"));
    }

    #[test]
    fn svg_script_blocked() {
        let p = tmp(
            "x.svg",
            b"<svg onload=\"alert(1)\"><script>x</script></svg>",
        );
        let r = builtin_check(&p, "svg", false).unwrap();
        assert_eq!(r.verdict, "block");
    }

    #[test]
    fn csv_formula_and_long_number() {
        let p = tmp("x.csv", "id,val\n1234567890123456,=cmd()\n".as_bytes());
        let r = builtin_check(&p, "csv", false).unwrap();
        assert!(r.findings.iter().any(|f| f.code == "FORMULA_INJECTION"));
        assert!(r.findings.iter().any(|f| f.code == "LONG_NUMBER"));
    }

    #[test]
    fn skill_missing_description() {
        let dir = std::env::temp_dir().join("guardvet-engine-test-skill");
        std::fs::create_dir_all(&dir).unwrap();
        let mut f = std::fs::File::create(dir.join("SKILL.md")).unwrap();
        writeln!(f, "---\nname: demo\n---\nbody").unwrap();
        let r = builtin_check(&dir, "skill", false).unwrap();
        assert!(r.findings.iter().any(|f| f.code == "DESCRIPTION_MISSING"));
    }
}
