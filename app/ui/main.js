"use strict";
/* guardvet desktop UI — plain JS, no build step.
 * Talks to Rust via Tauri commands: check_path / doctor / pick_file / pick_dir.
 * Chinese by default; EN toggle re-renders everything (including past
 * reports' badges — the CLI output itself stays in the language it ran in). */

const I18N = {
  zh: {
    tagline: "动手之前，先检查一下。",
    dropBig: "把文件拖到这个窗口里，自动分发体检",
    routeArchive: "解压前查压缩包",
    routeOffice: "发 Office 文件前查泄漏",
    routeSvg: "AI 生成 SVG 双轴审查",
    routeCsv: "中文 CSV 乱码 / 长数字 / 公式注入",
    routeDirCode: "技能包目录 / SKILL.md",
    routePipefit: "App 内置安检（完整 lint 用 pipefit）",
    pickFile: "或者点这里选文件",
    pickDir: "选技能包目录",
    dropNote: "只读检查，不会改你的原文件；在本机运行，不上传。核心安检已内置在 App 里，拖入即检、不装工具也能查；各独立工具做更深的完整检查。",
    doctorTitle: "工具安装状态（guardvet doctor）",
    doctorRefresh: "重新检查",
    doctorSub: "guardvet 只负责分发，真正干活的是下面这些独立工具。缺哪个，展开就能看到 guardvet 给的安装命令。",
    doctorLoading: "正在查询…",
    foot1: "guardvet 是体检入口，不是杀毒软件；检查通过不等于绝对安全，没查的范围各工具会在报告里明说。",
    footUnsigned: "当前构建未做代码签名（没有买证书），第一次打开可能被系统拦一下，这是未签名软件的正常待遇，打开方法见 app/README.md。",
    clear: "清空上面的报告",
    exportReport: "导出报告",
    checking: (n) => "正在体检 " + n + " …",
    checkFailed: "体检没跑起来：",
    kindArchive: "压缩包 · unpackvet",
    kindOffice: "Office · sendvet",
    kindSvg: "SVG · svgvet",
    kindCsv: "CSV · mojivet",
    kindPipefit: "技能包 · 内置安检",
    kindUnknown: "未识别类型",
    exitOk: "✓ 通过（退出码 0）",
    exit1: "⚠ 发现问题，先看报告（退出码 1）",
    exit2: "✗ 没查成（退出码 2）",
    exit127: "工具未安装，没检查（退出码 127）",
    exitOther: (c) => "退出码 " + c,
    exitNote: "退出码含义以各工具自己的说明为准；guardvet 原样透传。",
    ranCommand: "实际运行：",
    jsonFallback: "该工具不接受 --json，已自动改用普通文本模式重跑；下面是文本报告。",
    rawStdout: "原始输出（stdout）",
    rawStderr: "原始输出（stderr）",
    showRaw: "展开原始输出",
    copy: "复制",
    copied: "已复制",
    pipefitTitle: "这是技能包，归 pipefit 管，不在 guardvet 里。",
    pipefitBody: "pipefit 是独立旗舰主线，guardvet 故意不并入它，所以这里没有替你检查、也不会假装检查过。装好 pipefit 后，在终端运行下面这条命令即可体检这个技能包：",
    pipefitInstall: "还没装 pipefit 的话：cargo install pipefit，或到 https://github.com/xiaoyuzhou21/pipefit/releases 下载预编译包。",
    unknownTitle: "这个文件类型 guardvet 还不会分发，没有检查。",
    unknownBody: "目前能自动分发的是：压缩包（.zip/.tar/.gz）、Office（.docx/.xlsx/.pptx）、.svg、.csv/.tsv；技能包目录和 SKILL.md 请走 pipefit。换一个文件拖进来试试。",
    missingTitle: "对应的工具还没装，所以这次没有检查。",
    missingBody: "下面是 guardvet 给出的安装命令（原文）。装好后把文件再拖进来一次即可；也可以先看下方 doctor 面板确认状态。",
    doctorAllOk: "全部工具都装好了。",
    doctorMissing: (n, total) => "共 " + total + " 个工具，缺 " + n + " 个。缺失的展开可看安装命令。",
    doctorFailed: "doctor 没跑起来：",
    doctorRaw: "doctor 原始输出",
    installed: "已安装",
    notInstalled: "未安装",
    installHint: "查看 guardvet 给的安装命令",
    emptyArray: "（空）",
    items: (n) => n + " 项",
    installTitle: "一键装进你的 agent app",
    installSub: "选一个 agent app，把 guardvet 主 Skill + MCP 一键写进去。先预览将写什么，确认后才落盘；原配置先备份，可一键卸载回滚。只写你选的那个，不动其它。",
    installPreview: "预览将写什么",
    installDo: "一键安装",
    installUndo: "卸载回滚",
    installRunning: "正在处理…",
    installFailed: "没跑起来：",
    discoverTitle: "本机已装的 Skill / MCP",
    discoverScan: "自动识别",
    discoverSub: "自动识别本机 agent app 里装的 Skill 与 MCP，只读扫描、不上传，MCP 只列名称不展示密钥。勾选要查的，一键体检。",
    discoverAll: "全选",
    discoverCheck: "一键体检所选",
    updateCheck: "检查工具更新",
    discoverIdle: "点「自动识别」开始扫描本机。",
    discoverScanning: "正在识别本机安装…",
    discoverNone: "没识别到 Skill / MCP。装好 agent app 后再点自动识别。",
    discoverCount: (a, s, m) => "识别到 agent app " + a + " 个、Skill " + s + " 个、MCP " + m + " 个。勾选后点一键体检。",
    discoverPickFirst: "先勾选至少一项再体检。",
    discoverChecking: "正在体检所选…",
    fixTitle: "一键修复建议",
    updateNote: "本地更新检查（不联网）：下面是已装工具版本；要更新时运行 cargo install <工具名> 或各工具 install.sh。",
  },
  en: {
    tagline: "Check before you act.",
    dropBig: "Drop a file here — it is routed to the right checker",
    routeArchive: "Vet an archive before extracting",
    routeOffice: "Check Office files for leaks before sending",
    routeSvg: "Two-axis review of AI-generated SVG",
    routeCsv: "CSV mojibake / long numbers / formula injection",
    routeDirCode: "Skill folder / SKILL.md",
    routePipefit: "Built-in check (full lint via pipefit)",
    pickFile: "Or click to pick a file",
    pickDir: "Pick a skill folder",
    dropNote: "Read-only, local, nothing uploaded. Core checks are built into the app — drop and check without installing tools; standalone tools go deeper.",
    doctorTitle: "Tool installation status (guardvet doctor)",
    doctorRefresh: "Re-check",
    doctorSub: "guardvet only routes; the independent tools below do the work. Expand a missing one to see the install command guardvet suggests.",
    doctorLoading: "Querying…",
    foot1: "guardvet is a check-up entry point, not antivirus. Passing a check does not mean absolute safety; each tool states what it did not cover.",
    footUnsigned: "This build is not code-signed (no certificate purchased), so your OS may warn on first launch. That is normal for unsigned software; see app/README.md for how to open it.",
    clear: "Clear reports above",
    exportReport: "Export report",
    checking: (n) => "Checking " + n + " …",
    checkFailed: "The check did not run: ",
    kindArchive: "Archive · unpackvet",
    kindOffice: "Office · sendvet",
    kindSvg: "SVG · svgvet",
    kindCsv: "CSV · mojivet",
    kindPipefit: "Skill pack · built-in check",
    kindUnknown: "Unrecognized type",
    exitOk: "✓ Passed (exit 0)",
    exit1: "⚠ Findings — read the report (exit 1)",
    exit2: "✗ Could not check (exit 2)",
    exit127: "Tool not installed — nothing was checked (exit 127)",
    exitOther: (c) => "Exit code " + c,
    exitNote: "Exit-code meanings are defined by each tool; guardvet passes them through unchanged.",
    ranCommand: "Ran: ",
    jsonFallback: "This tool rejected --json, so it was re-run in plain-text mode; the text report is below.",
    rawStdout: "Raw output (stdout)",
    rawStderr: "Raw output (stderr)",
    showRaw: "Show raw output",
    copy: "Copy",
    copied: "Copied",
    pipefitTitle: "This is a skill pack — it belongs to pipefit, not guardvet.",
    pipefitBody: "pipefit is an independent flagship and guardvet deliberately does not merge it in, so nothing was checked here and we will not pretend otherwise. With pipefit installed, run this in a terminal to vet the skill pack:",
    pipefitInstall: "No pipefit yet? cargo install pipefit, or grab a prebuilt binary from https://github.com/xiaoyuzhou21/pipefit/releases",
    unknownTitle: "guardvet does not route this file type yet — nothing was checked.",
    unknownBody: "Routed today: archives (.zip/.tar/.gz), Office (.docx/.xlsx/.pptx), .svg, .csv/.tsv. Skill folders and SKILL.md go to pipefit. Try dropping a different file.",
    missingTitle: "The matching tool is not installed, so nothing was checked.",
    missingBody: "Below is guardvet's own install guidance, verbatim. Install it, then drop the file again; the doctor panel below shows current status.",
    doctorAllOk: "All tools are installed.",
    doctorMissing: (n, total) => n + " of " + total + " tools are missing. Expand one to see its install command.",
    doctorFailed: "doctor did not run: ",
    doctorRaw: "Raw doctor output",
    installed: "installed",
    notInstalled: "not installed",
    installHint: "Show the install command from guardvet",
    emptyArray: "(empty)",
    items: (n) => n + " items",
    installTitle: "One-click install into your agent app",
    installSub: "Pick an agent app and write the guardvet Skill + MCP config into it. Preview first, confirm to apply; your existing config is backed up and one click rolls back. Only the app you pick is touched.",
    installPreview: "Preview changes",
    installDo: "Install",
    installUndo: "Uninstall / roll back",
    installRunning: "Working…",
    installFailed: "Did not run: ",
    discoverTitle: "Skills / MCP installed on this machine",
    discoverScan: "Auto-detect",
    discoverSub: "Auto-detect skills and MCP servers in your local agent apps. Read-only, nothing uploaded; MCP entries are listed by name only, secrets never shown. Tick what to check, then run.",
    discoverAll: "Select all",
    discoverCheck: "Check selected",
    updateCheck: "Check tool updates",
    discoverIdle: "Click Auto-detect to scan this machine.",
    discoverScanning: "Detecting local installs…",
    discoverNone: "No skills / MCP found. Install an agent app, then auto-detect again.",
    discoverCount: (a, s, m) => "Found " + a + " agent app(s), " + s + " skill(s), " + m + " MCP server(s). Tick items and check.",
    discoverPickFirst: "Tick at least one item first.",
    discoverChecking: "Checking selected…",
    fixTitle: "Fix suggestions",
    updateNote: "Local update check (no network): installed tool versions below; update with cargo install <tool> or each tool's install.sh.",
  },
};

let lang = "zh";
try {
  const saved = window.localStorage.getItem("guardvet-lang");
  if (saved === "en" || saved === "zh") lang = saved;
} catch (e) { /* storage unavailable: stay zh */ }

const t = () => I18N[lang];
const results = [];       // past check results, newest first
let doctorData = null;    // last doctor result
let doctorError = null;

const $ = (id) => document.getElementById(id);
const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, fn) => window.__TAURI__.event.listen(ev, fn);

function esc(s) {
  return String(s == null ? "" : s)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

function baseName(p) {
  const parts = String(p).split(/[\\/]/).filter(Boolean);
  return parts.length ? parts[parts.length - 1] : String(p);
}

function setStatus(msg, isError) {
  const el = $("status");
  el.textContent = msg || "";
  el.classList.toggle("error", !!isError);
}

/* ---------------- language ---------------- */

function applyLang() {
  document.documentElement.lang = lang === "en" ? "en" : "zh-CN";
  document.querySelectorAll("[data-i18n]").forEach((el) => {
    const v = t()[el.getAttribute("data-i18n")];
    if (typeof v === "string") el.textContent = v;
  });
  $("langBtn").textContent = lang === "en" ? "中文" : "EN";
  renderReports();
  renderDoctor();
}

$("langBtn").addEventListener("click", () => {
  lang = lang === "en" ? "zh" : "en";
  try { window.localStorage.setItem("guardvet-lang", lang); } catch (e) { /* ignore */ }
  applyLang();
  runDoctor(); // install hints come from guardvet itself; re-fetch in new lang
});

/* ---------------- structured JSON rendering ---------------- */

const SEV_KEYS = ["severity", "verdict", "status", "level", "result", "grade"];

function sevClass(value) {
  const v = String(value).toLowerCase();
  if (["critical", "high", "block", "blocked", "fail", "failed", "error"].includes(v)) return "sev-" + v;
  if (["warn", "warning", "medium"].includes(v)) return "sev-" + v;
  if (["ok", "pass", "passed", "low", "info"].includes(v)) return "sev-" + v;
  return "";
}

function isScalar(v) {
  return v === null || ["string", "number", "boolean"].includes(typeof v);
}

function scalarText(v) {
  if (v === null) return "—";
  if (typeof v === "boolean") return v ? "true" : "false";
  return String(v);
}

/* Render any JSON value as readable HTML. Objects become key/value
 * rows, arrays of objects become finding cards, scalars inline.
 * Depth/item caps keep a huge report from freezing the window;
 * the raw JSON is always available in the collapsible below. */
function renderJson(value, depth) {
  if (isScalar(value)) return esc(scalarText(value));
  if (depth > 5) return esc(JSON.stringify(value));

  if (Array.isArray(value)) {
    if (!value.length) return '<span class="muted">' + esc(t().emptyArray) + "</span>";
    const shown = value.slice(0, 100);
    let html = shown.map((item) => {
      if (isScalar(item)) return "<div>" + esc(scalarText(item)) + "</div>";
      let cls = "finding";
      if (item && typeof item === "object") {
        for (const k of SEV_KEYS) {
          if (k in item) { cls += " " + sevClass(item[k]); break; }
        }
      }
      return '<div class="' + cls + '">' + renderJson(item, depth + 1) + "</div>";
    }).join("");
    if (value.length > shown.length) {
      html += '<p class="muted">… ' + esc(t().items(value.length)) + "</p>";
    }
    return html;
  }

  const entries = Object.entries(value);
  const scalars = entries.filter(([, v]) => isScalar(v));
  const complex = entries.filter(([, v]) => !isScalar(v));
  let html = "";
  if (depth === 0 && scalars.length) {
    html += '<div class="json-summary">' + scalars.map(([k, v]) => {
      const cls = SEV_KEYS.includes(k.toLowerCase()) ? " " + sevClass(v) : "";
      return '<span class="chip' + cls + '"><b>' + esc(k) + "</b>" + esc(scalarText(v)) + "</span>";
    }).join("") + "</div>";
  }
  const rows = (depth === 0 ? complex : entries).map(([k, v]) =>
    '<div class="kv-row"><div class="k">' + esc(k) + '</div><div class="v">' +
    renderJson(v, depth + 1) + "</div></div>"
  ).join("");
  if (rows) html += '<div class="kv">' + rows + "</div>";
  return html;
}

/* ---------------- report cards ---------------- */

function kindLabel(kind) {
  return {
    archive: t().kindArchive, office: t().kindOffice, svg: t().kindSvg,
    csv: t().kindCsv, pipefit: t().kindPipefit, skill: t().kindPipefit, unknown: t().kindUnknown,
  }[kind] || kind;
}

function exitBadge(code) {
  if (code === 0) return '<span class="badge ok">' + esc(t().exitOk) + "</span>";
  if (code === 1) return '<span class="badge warn">' + esc(t().exit1) + "</span>";
  if (code === 2) return '<span class="badge bad">' + esc(t().exit2) + "</span>";
  if (code === 127) return '<span class="badge missing">' + esc(t().exit127) + "</span>";
  if (code === null || code === undefined) return "";
  return '<span class="badge info">' + esc(t().exitOther(code)) + "</span>";
}

function cmdRow(cmd) {
  return '<div class="cmd-row"><code>' + esc(cmd) + '</code>' +
    '<button type="button" class="copy" data-copy="' + esc(cmd) + '">' +
    esc(t().copy) + "</button></div>";
}

function rawBlock(label, text) {
  if (!text || !text.trim()) return "";
  return '<div class="raw-label">' + esc(label) + "</div><pre>" + esc(text) + "</pre>";
}

function renderReport(r, idx) {
  let html = '<article class="report"><div class="report-head">' +
    '<span class="report-name">' + esc(baseName(r.path)) + "</span>" +
    '<span class="kind-tag">' + esc(kindLabel(r.kind)) + "</span>" +
    exitBadge(r.exit_code) +
    (r.report ? '<button type="button" class="copy" data-export="' + idx + '">' + esc(t().exportReport) + "</button>" : "") + "</div>" +
    '<div class="report-path">' + esc(r.path) + "</div>";

  if (r.kind === "pipefit") {
    html += '<div class="notice"><p><strong>' + esc(t().pipefitTitle) + "</strong></p>" +
      "<p>" + esc(t().pipefitBody) + "</p>" + cmdRow(r.command) +
      '<p class="muted">' + esc(t().pipefitInstall) + "</p></div>";
  } else if (r.kind === "unknown") {
    html += '<div class="notice unknown"><p><strong>' + esc(t().unknownTitle) +
      "</strong></p><p>" + esc(t().unknownBody) + "</p></div>";
  } else {
    if (r.exit_code === 127) {
      // Tool missing: guardvet's stderr carries the install commands.
      // Show them prominently and verbatim — never fake a result.
      html += '<div class="notice"><p><strong>' + esc(t().missingTitle) +
        "</strong></p><p>" + esc(t().missingBody) + "</p>" +
        rawBlock("", r.stderr || r.stdout) + "</div>";
    } else if (r.report) {
      html += '<div class="json">' + renderJson(r.report, 0) + "</div>";
    } else if (r.stdout && r.stdout.trim()) {
      html += rawBlock("", r.stdout);
    }
    if (r.json_fallback) {
      html += '<p class="fallback-note">' + esc(t().jsonFallback) + "</p>";
    }
    if (r.command) {
      html += '<p class="cmd-line">' + esc(t().ranCommand) + "<code>" +
        esc(r.command) + "</code> · " + esc(t().exitNote) + "</p>";
    }
    const raw = rawBlock(t().rawStdout, r.stdout) +
      (r.exit_code === 127 ? "" : rawBlock(t().rawStderr, r.stderr));
    if (raw) {
      html += '<details class="raw"><summary>' + esc(t().showRaw) +
        "</summary>" + raw + "</details>";
    }
  }
  return html + "</article>";
}

function renderReports() {
  $("reports").innerHTML = results.map((r, i) => renderReport(r, i)).join("");
  $("reports").querySelectorAll("[data-export]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const r = results[Number(btn.getAttribute("data-export"))];
      try { await invoke("export_report", { content: JSON.stringify(r.report, null, 2), suggested: "guardvet-report.json" }); }
      catch (e) { setStatus(t().checkFailed + e, true); }
    });
  });
  $("clearBtn").hidden = results.length === 0;
  bindCopyButtons($("reports"));
}

function bindCopyButtons(root) {
  root.querySelectorAll("[data-copy]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(btn.getAttribute("data-copy"));
        const old = btn.textContent;
        btn.textContent = t().copied;
        setTimeout(() => { btn.textContent = old; }, 1400);
      } catch (e) { /* clipboard unavailable: text stays selectable */ }
    });
  });
}

$("clearBtn").addEventListener("click", () => {
  results.length = 0;
  renderReports();
  setStatus("");
});

/* ---------------- checking ---------------- */

async function checkPaths(paths) {
  for (const path of paths) {
    setStatus(t().checking(baseName(path)));
    try {
      const r = await invoke("check_path", { path: path, lang: lang });
      results.unshift(r);
      renderReports();
      setStatus("");
    } catch (e) {
      setStatus(t().checkFailed + e, true);
    }
  }
}

$("pickBtn").addEventListener("click", async () => {
  try {
    const p = await invoke("pick_file", {});
    if (p) checkPaths([p]);
  } catch (e) { setStatus(t().checkFailed + e, true); }
});

$("pickDirBtn").addEventListener("click", async () => {
  try {
    const p = await invoke("pick_dir", {});
    if (p) checkPaths([p]);
  } catch (e) { setStatus(t().checkFailed + e, true); }
});

/* ---------------- doctor panel ---------------- */

async function runDoctor() {
  try {
    doctorData = await invoke("doctor", { lang: lang });
    doctorError = null;
  } catch (e) {
    doctorData = null;
    doctorError = String(e);
  }
  renderDoctor();
}

function renderDoctor() {
  const body = $("doctorBody");
  if (doctorError) {
    body.innerHTML = '<p class="status error">' + esc(t().doctorFailed + doctorError) + "</p>";
    return;
  }
  if (!doctorData) {
    body.innerHTML = '<p class="muted">' + esc(t().doctorLoading) + "</p>";
    return;
  }
  const rep = doctorData.report;
  if (!rep || !Array.isArray(rep.tools)) {
    // No structured report: show guardvet's raw words, don't invent state.
    body.innerHTML = rawBlock(t().doctorRaw, doctorData.stdout) +
      rawBlock(t().rawStderr, doctorData.stderr);
    return;
  }
  const missing = typeof rep.missing === "number"
    ? rep.missing
    : rep.tools.filter((x) => !x.found).length;
  let html = '<div class="tool-list">';
  for (const tool of rep.tools) {
    const detail = tool.found
      ? esc(tool.version || tool.path || t().installed)
      : esc(t().notInstalled);
    html += '<div class="tool"><span class="dot ' + (tool.found ? "on" : "off") +
      '" aria-hidden="true"></span>' +
      '<span class="tname">' + esc(tool.name) + "</span>" +
      '<span class="tkind">' + esc(tool.kind || "") + "</span>" +
      '<span class="tdetail">' + detail + "</span>";
    if (!tool.found && tool.install_hint) {
      html += "<details><summary>" + esc(t().installHint) + "</summary><pre>" +
        esc(tool.install_hint) + "</pre></details>";
    }
    html += "</div>";
  }
  html += "</div>";
  html += '<p class="doctor-summary">' +
    esc(missing === 0 ? t().doctorAllOk : t().doctorMissing(missing, rep.tools.length)) +
    "</p>";
  body.innerHTML = html;
}

$("doctorBtn").addEventListener("click", runDoctor);

/* ---------------- drag & drop (forwarded from Rust) ---------------- */

listen("guardvet://drag-state", (ev) => {
  $("dropZone").classList.toggle("dragging", !!ev.payload);
});
listen("guardvet://path-dropped", (ev) => {
  if (Array.isArray(ev.payload) && ev.payload.length) checkPaths(ev.payload);
});

/* ---------------- init ---------------- */

applyLang();
runDoctor();

async function runInstall(action) {
  const agent = $("agentSelect").value;
  const body = $("installBody");
  body.innerHTML = '<p class="muted">' + esc(t().installRunning) + "</p>";
  try {
    const r = await invoke("install_agent", { agent: agent, action: action, lang: lang });
    const text = [r.stdout, r.stderr].filter(Boolean).join("\n");
    body.innerHTML = "<pre>" + esc(text) + "</pre>";
  } catch (e) {
    body.innerHTML = '<p class="muted">' + esc(t().installFailed + e) + "</p>";
  }
}
$("installPreviewBtn").addEventListener("click", () => runInstall("preview"));
$("installBtn").addEventListener("click", () => runInstall("install"));
$("uninstallBtn").addEventListener("click", () => runInstall("uninstall"));

/* ---------------- local discovery: skills / MCP ---------------- */

let discoveredItems = [];
let selectedReports = [];

async function runDiscover() {
  const body = $("discoverBody");
  body.innerHTML = '<p class="muted">' + esc(t().discoverScanning) + "</p>";
  try {
    const d = await invoke("discover_local", { lang: lang });
    discoveredItems = d.items || [];
    const agents = discoveredItems.filter((i) => i.kind === "agent");
    const checkable = discoveredItems.filter((i) => i.kind !== "agent");
    if (!checkable.length) {
      body.innerHTML = '<p class="muted">' + esc(t().discoverNone) + "</p>" +
        '<p class="muted">' + esc(d.note || "") + "</p>";
      return;
    }
    let html = '<p class="doctor-summary">' + esc(t().discoverCount(
      agents.length,
      checkable.filter((i) => i.kind === "skill").length,
      checkable.filter((i) => i.kind === "mcp").length)) + "</p>";
    html += '<div class="tool-list">';
    checkable.forEach((item, idx) => {
      html += '<label class="tool"><input type="checkbox" class="discover-check" data-idx="' +
        discoveredItems.indexOf(item) + '" checked> ' +
        '<span class="tname">' + esc(item.name) + "</span>" +
        '<span class="tkind">' + esc(item.kind.toUpperCase()) + " · " + esc(item.detail || item.agent) + "</span>" +
        '<span class="tdetail">' + esc(item.path) + "</span></label>";
    });
    html += "</div><p class=\"muted\">" + esc(d.note || "") + "</p>";
    body.innerHTML = html;
  } catch (e) {
    body.innerHTML = '<p class="status error">' + esc(t().installFailed + e) + "</p>";
  }
}

async function runCheckSelected() {
  const picked = Array.from(document.querySelectorAll(".discover-check:checked"))
    .map((el) => discoveredItems[Number(el.getAttribute("data-idx"))])
    .filter(Boolean);
  const box = $("discoverReports");
  if (!picked.length) {
    box.innerHTML = '<p class="muted">' + esc(t().discoverPickFirst) + "</p>";
    return;
  }
  box.innerHTML = '<p class="muted">' + esc(t().discoverChecking) + "</p>";
  try {
    selectedReports = await invoke("check_selected", { items: picked, lang: lang });
    box.innerHTML = selectedReports.map((r) => {
      let html = '<article class="report"><div class="report-head">' +
        '<span class="report-name">' + esc(r.name) + "</span>" +
        '<span class="kind-tag">' + esc(r.kind.toUpperCase()) + " · " + esc(r.agent) + "</span>" +
        exitBadge(r.exit_code) + "</div><p>" + esc(r.summary) + "</p>";
      if (r.findings && r.findings.length) {
        html += r.findings.map((f) =>
          '<div class="finding ' + esc(sevClass(f.severity)) + '"><b>' + esc(f.code) +
          "</b> " + esc(f.message) + "</div>").join("");
      }
      if (r.fix_suggestions && r.fix_suggestions.length) {
        html += '<div class="notice"><p><strong>' + esc(t().fixTitle) + "</strong></p><ul>" +
          r.fix_suggestions.map((s) => "<li>" + esc(s) + "</li>").join("") + "</ul></div>";
      }
      return html + "</article>";
    }).join("");
  } catch (e) {
    box.innerHTML = '<p class="status error">' + esc(t().installFailed + e) + "</p>";
  }
}

$("discoverBtn").addEventListener("click", runDiscover);
$("discoverAllBtn").addEventListener("click", () => {
  document.querySelectorAll(".discover-check").forEach((el) => { el.checked = true; });
});
$("discoverCheckBtn").addEventListener("click", runCheckSelected);
$("discoverExportBtn").addEventListener("click", async () => {
  try {
    await invoke("export_report", {
      content: JSON.stringify({ discovered: discoveredItems, reports: selectedReports }, null, 2),
      suggested: "guardvet-local-check.json",
    });
  } catch (e) { setStatus(t().checkFailed + e, true); }
});
$("updateCheckBtn").addEventListener("click", async () => {
  setStatus(t().updateNote);
  await runDoctor();
  document.getElementById("doctorPanel").scrollIntoView({ behavior: "smooth" });
});
