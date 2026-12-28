# guardvet 桌面版（Tauri v2）

给不用命令行的人准备的 guardvet：双击打开，把文件拖进窗口（或者点按钮
选文件），它按扩展名自动分发给对应的 vet 系工具做只读体检，报告以
退出码徽章 + 结构化 JSON + 原始输出的形式展示。界面中文默认，右上角
可切英文。底部有 doctor 面板，随时看各工具装没装。

| 拖进来的东西 | 分发到 | 查什么 |
|---|---|---|
| `.zip` `.tar` `.gz`（含 `.tar.gz`/`.tgz`） | `guardvet check archive`（unpackvet） | 解压前体检压缩包 |
| `.docx` `.xlsx` `.pptx`（含宏变体 `.docm/.xlsm/.pptm`） | `guardvet check office`（sendvet） | 发文件前查隐藏表/修订/批注等泄漏 |
| `.svg` | `guardvet check svg`（svgvet） | AI 生成 SVG 安全+质量双轴审查 |
| `.csv` `.tsv` | `guardvet check csv`（mojivet） | 中文乱码/长数字/公式注入 |
| 技能包目录 / `SKILL.md` | **不在 guardvet 内** | 见下 |
| 其他类型 | 不分发 | 如实说明没检查 |

桌面版没有自己实现任何检查逻辑，只是一个壳：路径交给打包在 App 里的
guardvet CLI（sidecar）跑 `guardvet check <类型> <文件> --json --lang zh|en`
（工具若不接受 `--json` 会自动改普通文本模式重跑并在界面注明），
界面展示 CLI 的退出码、stdout/stderr 和解析后的 JSON。所以：

- **只读**：不会修改你的原文件；在本机运行，不上传；
- **聚合入口，不内嵌工具**：guardvet 只负责分发。对应工具没装时 guardvet
  退出码 127 并给出安装命令，界面原样展示并明说「没有检查」，
  绝不假装查过。doctor 面板同理，缺失项展开就是 guardvet 给的安装命令；
- **技能包归 pipefit**：pipefit 是独立旗舰主线，guardvet 故意不并入。
  拖目录或 `SKILL.md` 进来，界面会诚实说明并给出命令
  `pipefit skill validate <目录>`（可一键复制），不会代跑、不会假装；
- 检查范围、退出码含义与各工具 CLI 完全一致，guardvet 原样透传。

> 状态说明（诚实版）：本地只做过前端 JS 语法、JSON 配置合法性校验
> （以及环境允许时的 `cargo check`）；三平台打包靠
> `.github/workflows/app.yml` 在 GitHub Actions 上验证，第一次跑 CI
> 请盯日志，尤其是图标、sidecar 命名和各平台 bundler 的小脾气。
> 图标由 `assets/guardvet-icon.svg` 的几何重绘生成（盾牌+对勾），
> 如需像素级还原可用 `tauri icon assets/guardvet-icon.svg` 重新生成。

## 未签名，先说清楚（首次打开步骤）

这个 App **没有买代码签名证书**，所以第一次打开大概率被系统拦一下：

- **macOS**（`.dmg`）：只做了 ad-hoc 签名（`signingIdentity: "-"`），
  不是 Developer ID 签名，也没有公证。打开方法：
  **右键（或按住 Control 点）App 图标 → 打开 → 弹窗里再点「打开」**；
  还不行就去「系统设置 → 隐私与安全性」，在底部找到被拦提示，
  点「仍要打开」。只需要做一次。
- **Windows**（`.msi` / `-setup.exe`）：没有 Authenticode 签名，
  SmartScreen 会弹「Windows 已保护你的电脑」。
  点 **「更多信息」→「仍要运行」**。
- **Linux**：`.AppImage` 下载后先加执行权限
  `chmod +x guardvet*.AppImage` 再运行；`.deb` 用系统包管理器安装，
  依赖系统里的 `libwebkit2gtk-4.1-0`。

被系统拦不等于有毒，但也请只从你信任的来源（比如本仓库的构建产物）
下载。将来买了证书，把 `tauri.conf.json` 的 `signingIdentity` 换成
Developer ID、给 Windows 配置签名即可，代码不用改。

## 目录结构

```
app/
├── README.md                  # 你正在看的（中英）
├── ui/                        # 前端：纯 HTML/CSS/JS，无构建工具
│   ├── index.html
│   ├── style.css
│   └── main.js                # 中英切换/分发报告/doctor 面板
└── src-tauri/                 # Tauri v2 工程（独立 crate，不影响根 CLI）
    ├── Cargo.toml             # 包名 guardvet-app；[workspace] 与根 crate 隔离
    ├── build.rs
    ├── tauri.conf.json        # productName=guardvet，identifier=com.xiaoyuzhou21.guardvet，版本与根 Cargo.toml / Release tag 一致
    ├── capabilities/default.json
    ├── icons/                 # 由 assets/guardvet-icon.svg 重绘生成
    ├── binaries/              # 构建时放入 sidecar（二进制不提交）
    └── src/main.rs            # check_path / doctor / pick_file / pick_dir + 拖拽转发
```

两个容易踩的坑：主程序和 sidecar 不能同名，所以 GUI 二进制叫
`guardvet-app`（`Cargo.toml` 的 `[[bin]]` + `tauri.conf.json` 的
`mainBinaryName`），显示名仍是 `guardvet`；版本号在
`src-tauri/Cargo.toml` 与 `tauri.conf.json` 两处保持一致，且与根 Cargo.toml / Release tag 一致（发版 workflow 校验，不一致即失败）。

## 自己构建

前置：Rust stable、Node（只为装 Tauri CLI；前端不需要构建），以及各
平台系统依赖（Linux 需要 webkit2gtk 4.1 等，清单见
`.github/workflows/app.yml` 的 apt 步骤或 Tauri v2 官方 prerequisites）。

```bash
# 1. 仓库根目录构建 CLI（成为 App 里的 sidecar）
cargo build --release

# 2. 复制成 Tauri 要求的 sidecar 命名 guardvet-<target-triple>[.exe]
#    triple 看 `rustc -vV` 的 host 行，如 aarch64-apple-darwin /
#    x86_64-pc-windows-msvc（带 .exe）/ x86_64-unknown-linux-gnu
mkdir -p app/src-tauri/binaries
cp target/release/guardvet \
   "app/src-tauri/binaries/guardvet-$(rustc -vV | sed -n 's/^host: //p')"
chmod +x app/src-tauri/binaries/guardvet-*

# 3. 装 Tauri CLI v2 并打包
npm install --global "@tauri-apps/cli@^2"
cd app && tauri build        # 或只打一种：tauri build --bundles dmg
```

产物在 `app/src-tauri/target/release/bundle/`。开发调试 `cd app &&
tauri dev`；sidecar 没复制到位时 Rust 侧会回退找仓库根
`target/release/guardvet`（或 `target/debug/guardvet`），也可用环境变量
`GUARDVET_BIN=/path/to/guardvet` 指定。

## CI

发版闸门：推 `v*` tag 时 `.github/workflows/release.yml` 同时构建 CLI
五平台压缩包与 App 三平台安装包（macos-15 Apple Silicon 打 app+dmg、
windows-latest 打 msi+nsis、ubuntu-22.04 打 appimage+deb），**同 Release
同页**发布，一份 `SHA256SUMS.txt` 覆盖全部资产；资产不齐 workflow 直接
失败，不发布半成品，也不再有单独的 `app-v*` 页。
`.github/workflows/app.yml` 只做手动构建测试（产出 workflow artifact），
不发 Release。已知缺口：Intel Mac 未覆盖。

## 安全说明

- 调用 CLI 用 argv 数组（`Command::new(...).arg(...)`），不拼 shell，
  文件名带空格、引号、`$(...)` 都只是普通参数；
- 前端权限只开 `core:default` 和 `dialog:default`，没有 shell /
  文件系统 / 网络权限；对话框扩展名过滤只是方便，不是安全边界；
- 界面展示的动态文本（文件名、报告字段、安装命令）全部 HTML 转义；
- App 不联网、不收集数据、不自动更新。

---

# guardvet Desktop (Tauri v2) — English

guardvet for people who don't use a terminal: open the app, drop a file
in (or pick one), and it is routed by extension to the matching vet
tool for a read-only check. Reports show an exit-code badge, the
structured JSON, and the raw output. Chinese by default, EN toggle in
the top-right; a doctor panel at the bottom shows which tools are
installed.

| You drop | Routed to | Checks |
|---|---|---|
| `.zip` `.tar` `.gz` (incl. `.tar.gz`/`.tgz`) | `guardvet check archive` (unpackvet) | Archive preflight before extracting |
| `.docx` `.xlsx` `.pptx` (incl. `.docm/.xlsm/.pptm`) | `guardvet check office` (sendvet) | Hidden sheets/revisions/comments leaks |
| `.svg` | `guardvet check svg` (svgvet) | Safety + quality review of AI-generated SVG |
| `.csv` `.tsv` | `guardvet check csv` (mojivet) | Mojibake / long numbers / formula injection |
| Skill folder / `SKILL.md` | **Not in guardvet** | See below |
| Anything else | Not routed | The UI says nothing was checked |

The desktop app implements no checking logic itself. It is a shell:
the path goes to the bundled guardvet CLI sidecar
(`guardvet check <kind> <file> --json --lang zh|en`; if a tool rejects
`--json` it re-runs in plain-text mode and the UI notes that), and the
UI displays the exit code, stdout/stderr, and parsed JSON. Therefore:

- **Read-only**: your file is never modified; everything runs locally,
  nothing is uploaded;
- **Aggregator, no embedded tools**: guardvet only routes. If the target
  tool is missing, guardvet exits 127 with install commands; the UI
  shows them verbatim and states plainly that nothing was checked.
  The doctor panel works the same way;
- **Skill packs belong to pipefit**: pipefit is an independent
  flagship that guardvet deliberately does not merge. Dropping a folder
  or `SKILL.md` shows an honest explanation plus the command
  `pipefit skill validate <folder>` (one-click copy) — it does not
  run it for you or pretend to;
- Coverage and exit-code meanings match each tool's CLI exactly;
  guardvet passes them through unchanged.

> Honest status: locally validated are the frontend JS syntax and JSON
> config validity (plus `cargo check` where the environment allows).
> Three-platform packaging is verified by `.github/workflows/app.yml`
> on GitHub Actions — watch the first CI run, especially icons,
> sidecar naming, and per-platform bundler quirks. Icons were redrawn
> from the geometry of `assets/guardvet-icon.svg` (shield + check);
> regenerate pixel-exact with `tauri icon assets/guardvet-icon.svg`.

## Unsigned — first-open steps

This app has **no purchased code-signing certificate**, so your OS
will likely warn on first launch:

- **macOS** (`.dmg`): ad-hoc signed only (`signingIdentity: "-"`),
  not Developer ID, not notarized. **Right-click (or Control-click)
  the app → Open → Open** in the dialog; if still blocked, go to
  System Settings → Privacy & Security and click "Open Anyway".
  Once only.
- **Windows** (`.msi` / `-setup.exe`): no Authenticode signature, so
  SmartScreen shows "Windows protected your PC". Click
  **More info → Run anyway**.
- **Linux**: `chmod +x guardvet*.AppImage` before running the
  AppImage; install the `.deb` with your package manager (it needs
  system `libwebkit2gtk-4.1-0`).

Being blocked does not mean malware, but only download from sources
you trust (e.g. this repo's build artifacts). If certificates are
bought later, swap `signingIdentity` for a Developer ID and configure
Windows signing — no code changes needed.

## Build it yourself / CI / Security

Same layout and steps as the Chinese section above: build the CLI at
the repo root, copy it to `app/src-tauri/binaries/guardvet-<target-triple>`,
then `cd app && tauri build` (GUI binary is `guardvet-app` so it never
collides with the `guardvet` sidecar; version matching the root Cargo.toml / release tag in both
`src-tauri/Cargo.toml` and `tauri.conf.json`; identifier
`com.xiaoyuzhou21.guardvet`). Dev fallback finds `target/release/guardvet`
(or `target/debug/guardvet`), or set `GUARDVET_BIN`.

Release gate: a `v*` tag builds CLI archives and app installers
(macOS Apple Silicon dmg, Windows msi/nsis, Ubuntu deb/AppImage) and
publishes them on ONE Release page with a single SHA256SUMS.txt
covering all assets; missing assets fail the workflow. `app.yml` is
manual build-test only and never publishes a separate app page.
Intel Macs are not covered yet.

Security: CLI invoked via argv array, never a shell; frontend
permissions are only `core:default` + `dialog:default` (no shell /
filesystem / network); all dynamic text is HTML-escaped; the app
makes no network requests, collects nothing, and does not auto-update.
