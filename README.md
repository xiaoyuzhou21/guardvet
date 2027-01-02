# 守验 guardvet — agent 安全检查工具箱

![守验 guardvet](assets/guardvet-wordmark-dark.svg)

**动手之前，先检查一下。** 三旗舰守三道门：[pipefit](https://github.com/xiaoyuzhou21/pipefit) 查 Claude Code / Codex 技能包、[unpackvet](https://github.com/xiaoyuzhou21/unpackvet) 查压缩包（解压前体检）、[ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub) 治上下文污染；其余工具都收在 guardvet 一个入口里——一个二进制、一个 MCP 服务器、一个路由 Skill。中文默认，英文可选。检查通过不等于绝对安全，没查的范围各工具会明说。

> 本项目曾用名 vetkit，2026-12-28 改名为 guardvet（旧 GitHub 链接自动跳转，crates.io 旧包 vetkit 不再更新，请改用 `cargo install guardvet`）；与 vetkit.dev 无关。

## 自助下载 · 四个入口，挑一个就行

1. **可视化 App（不用敲命令）**——拖文件、点按钮就能查，还能自动识别本机 agent app 已装的 Skill/MCP，勾选一键体检+修复建议（只读本地扫描，MCP 只列名称不展示密钥）：去 [Releases 下载页](https://github.com/xiaoyuzhou21/guardvet/releases) 最新版同一页，找对应你系统的安装包（macOS 下 `.dmg`、Windows 下 `-setup.exe`/`.msi`、Linux 下 `.deb`/`.AppImage`；`tar.gz`/`zip` 是开发者命令行版）。**App 未做代码签名/公证**，系统可能拦截首次打开（见下表），请只从本仓库 Releases 下载。
2. **主 Skill（给 agent 的路由规程）**——教 agent 什么场景跑哪个检查、怎么读退出码：`npx skills add xiaoyuzhou21/guardvet`。Skill 只是规程，真正执行检查仍靠 CLI 与各独立工具。
3. **主 MCP（给 agent 的工具接口）**——先装下面的 CLI，再把这段 JSON 粘进你的 MCP 配置，一个服务器聚合全部工具：`{"mcpServers":{"guardvet":{"command":"guardvet","args":["mcp"]}}}`
4. **CLI（终端 / 脚本 / CI）**——一键脚本或 cargo 二选一，装完跑 `guardvet doctor` 看还缺哪些工具：

   ```sh
   curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.sh | sh   # macOS / Linux
   cargo install guardvet                                                                    # 有 Rust 工具链时
   ```

   Windows PowerShell：`irm https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.ps1 | iex`

### 下载表：每个文件是干嘛的

文件名以 [Releases 页](https://github.com/xiaoyuzhou21/guardvet/releases) 最新版同一页实际列出的为准（App 安装包与命令行包同页）：

| 文件 | 平台 | 干嘛的 / 怎么用 |
|---|---|---|
| `*.dmg` | macOS | 可视化 App 安装镜像：双击挂载，把 App 拖进「应用程序」。未签名/未公证，首次打开被拦时在 Finder 里右键 App →「打开」 |
| `*-setup.exe` | Windows | 可视化 App 安装程序：双击按向导装。未签名，SmartScreen 拦截时点「更多信息」→「仍要运行」 |
| `*.deb` | Debian / Ubuntu | 可视化 App 系统包：`sudo apt install ./文件名.deb` |
| `*.AppImage` | 其他 Linux | 可视化 App 便携包：`chmod +x 文件名.AppImage` 后直接运行，不用安装 |
| CLI 平台压缩包（`guardvet-*`） | macOS / Linux / Windows | 命令行版预编译包：解压后把 `guardvet` 放进 PATH；一键脚本装的就是这个 |
| `SHA256SUMS.txt` | 全部 | 校验文件：核对下载文件有没有被改动/损坏，`sha256sum -c SHA256SUMS.txt`（macOS 用 `shasum -a 256 -c`） |

> 让 AI 帮你装，一句话：`帮我安装 guardvet：curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.sh | sh，装完跑 guardvet doctor 看还缺哪些工具`

guardvet 是**聚合层**，不是把所有工具塞进一个二进制：子命令转发给已安装的独立工具、原样透传参数和退出码；工具没装时给出中文一键安装命令，绝不假装能跑。每个工具仍可独立安装、独立使用，guardvet 只是统一入口。

## 子命令

| 子命令 | 转发到 | 做什么 |
|---|---|---|
| `guardvet check archive <文件>` | unpackvet | 解压前体检 ZIP/TAR/gzip：穿越、链接逃逸、压缩炸弹、乱码 |
| `guardvet check office <文件>` | sendvet | 发 Office 文件前查隐藏表/修订/批注等泄漏 |
| `guardvet check svg <文件>` | svgvet | AI 生成 SVG 入库前安全+质量双轴审查 |
| `guardvet check csv <文件>` | mojivet | 中文 CSV 乱码/长数字/公式注入检查（`--fix --out 新文件` 修复） |
| `guardvet audit allow [路径]` | allowvet | 审计 agent 放行白名单，找静默放行 |
| `guardvet audit [--policy strict\|standard\|report-only] [--evidence <账本>] <文件...>` | **guardvet 自有** | 跨工具统一体检：按扩展名分发一批文件（压缩包含 .tar.bz2/.tbz2/.bz2）、统一报告、策略门禁、哈希链证据账本（`--verify-evidence` 复核，改一条就断链）；缺失/skipped 不算通过，strict 必须带证据；追加前先复核已有账本，断链拒绝追加不报通过，文件哈希流式全量无大小上限；追加持排他文件锁（并发不坏链），复核走真 JSON 严格解析（额外/重复键、改 format、非 JSON 行都拒绝，合法 JSON 加空格可过），空账本复核非 0 退出、strict 不在已存在空账本上起新链，账本拒绝非普通文件（/dev/null/FIFO/目录）与账本=被审文件；重复 `--policy`/`--evidence` 报错拒绝（后者不能静默降级 strict/换账本），`--verify-evidence` 是独立模式、与文件等混用报错，工具缺失时报告带一键安装命令。**哈希链防中间篡改、不防截断/整本替换**：删尾条或整本换掉后剩下的链仍自洽，要防请把最新一条的 hash（head，追加报告与 `--verify-evidence` 输出都带）锚定到账本之外（提交进 git 或另处存证），复核时 `guardvet audit --verify-evidence <账本> --expect-head <head>` 比对，不一致（截断/删尾条/整本替换）非 0 退出；`--expect-head` 格式不对/没配 `--verify-evidence`/重复给出都报错退出 2；`--evidence`/`--verify-evidence` 的值以 `-` 开头时报错拒绝（下一个开关不会被当路径吞掉，文件名真以 `-` 开头写 `./-名字`），无点文件名（如就叫 `zip`）没有扩展名、如实 skipped 不误分发；工具输出超 200000 字节被截断时报告/账本带 `output_truncated:true`（`output_sha256` 只覆盖已捕获部分），strict 门禁按证据不完整不通过，旧账本无此字段仍可复核；文件在检查期间被修改（检查前后哈希不一致）记 error 作废，账本在检查期间被删/清空/截断/替换时拒绝起新链、门禁不通过（并发合法追加只延长链、照常放行） |
| `guardvet ingest pack\|verify\|...` | ingestvet | 文件喂 agent 前确定性打包 + 回执对账 |
| `guardvet receipt seal\|verify\|...` | receiptvet | 确定性回执账本 receipt/1 + 污点授权 taint/1 |
| `guardvet probe run\|batch\|bench\|doctor` | probevet | 有界并行跑外部命令 |
| `guardvet ctx assert\|query\|scan\|...` | ctxscrub | 上下文治理：打标、闸门、可撤销账本 |
| `guardvet course stoploss\|gate\|...` | coursevet | 航向体检 Skill 脚本（止损/交付闸门） |
| `guardvet make diorama` | dioramafit | 种子生成微缩岛屿 GLB + 预览 |
| `guardvet make poster <文件.gpx>` | routeposter | GPX 竖屏动画 SVG 海报 |
| `guardvet image meta\|batch` | metamop / dragpic-studio | 图像网页工具入口（无 CLI，给获取地址） |
| `guardvet doctor [--json]` | — | 查全部工具安装状态，缺失给安装命令；文件在但跑不起来（`--version` 非零退出/无法启动/无输出/挂死，或 coursevet 脚本缺 python3）报 `[异常]` 并非 0 退出，JSON 带 `broken`/`broken_reason`，不假就绪 |
| `guardvet install --list` | — | 探测本机 agent app（Claude Code/Codex/Cursor/Windsurf/Gemini） |
| `guardvet install <agent> [--yes]` | — | 一键把主 Skill+MCP 装进指定 agent（预览/备份/可卸载）；合并配置严格校验：JSON 重复键、Codex TOML 表头残缺/重复表/点式键定义 guardvet 一律拒绝且不动文件，注释/字符串里的表头字面量不误认 |
| `guardvet uninstall <agent> [--skill-only|--mcp-only] [--dry-run] [--yes]` | — | 从指定 agent 卸载 guardvet（回滚） |
| `guardvet mcp` | — | 单 MCP 服务器（stdio），全部子命令聚合为工具 |

参数除 `--lang zh|en`（`--` 之前任意位置，默认中文；全部 CLI 工具都会收到语言转发，coursevet Skill 除外）外原样转发，`--` 之后的参数一律原样透传给底层工具；各工具自己的 `--help` 看完整参数与退出码。退出码透传目标工具；工具未安装为 127，用法错误为 2，`doctor` 有缺失或异常为 1。输出管道被提前关闭（如 `guardvet doctor | head -1`）不再崩溃，退出码仍是命令本身的语义码。非 UTF-8 参数（如 GBK 字节文件名）不再让进程崩溃：转发子命令把原始字节原样交给底层工具，`audit`/`install`/`uninstall` 等内部命令收到非 UTF-8 参数时明确报错退出 2、不假装执行。`--help`/`--version` 带多余参数同样报错退出 2，不静默忽略。

旗舰独立仓：[pipefit](https://github.com/xiaoyuzhou21/pipefit)（all-in 主线，descfit 已合并为 pipefit describe）、[unpackvet](https://github.com/xiaoyuzhou21/unpackvet)、[ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub)——也可经 guardvet 子命令调用。enclofit 是硬件玩具，与本品牌切割，仅挂链接。sendvet / allowvet 为维护模式，照常可用。

## 安装

macOS / Linux 一键（下载 Release 预编译包、校验 SHA256、装到 `~/.local/bin`，无 sudo、无遥测）：

```sh
curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.sh | sh
```

Windows PowerShell：

```powershell
irm https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.ps1 | iex
```

有 Rust 工具链也可以：

```sh
cargo install guardvet
```

或到 [Releases](https://github.com/xiaoyuzhou21/guardvet/releases) 手动下载对应平台的包，用 `SHA256SUMS.txt` 核对后把 `guardvet` 放进 PATH。

装完先跑：

```sh
guardvet doctor        # 看哪些工具已装、缺的给一键安装命令
```

## MCP（给 agent 用）

一个服务器聚合全部工具，不用再逐个配 MCP：

```json
{
  "mcpServers": {
    "guardvet": { "command": "guardvet", "args": ["mcp"] }
  }
}
```

工具名与子命令对应：`check_archive`、`check_office`、`check_svg`、`check_csv`、`audit_allow`、`audit_files`、`ingest`、`receipt`、`probe`、`ctx`、`course`、`make_diorama`、`make_poster`、`doctor`、`image_guide`。check 类工具传 `file` 路径；其余传 `args` 数组（原样转发）。底层工具没装时返回错误并附安装命令，不会假装检查过。MCP 与 `audit` 里跑工具带 300 秒超时（`GUARDVET_TOOL_TIMEOUT_SECS` 可调，1–86400）：超时杀掉直接子进程、报 `[exit 124]`（audit 记 error），工具挂死不再拖死服务器/门禁；工具已退出但其后代仍占输出管道时，返回已捕获输出并明示可能不完整。直接转发子命令不设超时，参数与退出码原样透传。

MCP Registry name: `mcp-name: io.github.xiaoyuzhou21/guardvet`（运行 / run: `guardvet mcp`）

## Skill（给 agent 的路由规程）

仓内 [`skills/guardvet/SKILL.md`](skills/guardvet/SKILL.md) 是一份路由规程：什么场景跑哪个子命令、怎么读退出码、缺工具怎么办。一键装：`npx skills add xiaoyuzhou21/guardvet`，或手动把它放进 agent 的 skills 目录。

## 规范套件

vet 系工具的契约都是公开、版本化的规范页（编号稳定、字段只增
不改名）：[docs/specs.md](docs/specs.md) 是总览，
[docs/guardvet-manifest-1.md](docs/guardvet-manifest-1.md) 是
guardvet 自己的 manifest/1（`doctor --json` 清单 + 路由/退出码
契约）。pipefit 的 skill-lint/1 还带分数徽章规范（静态 SVG /
shields 端点 JSON），贴一行进 README 即可。

## 徽章

跑过守验检查的项目可以贴（只表示跑过检查，不是安全认证）：

```markdown
[![guardvet checked](https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/assets/badge-guardvet-checked.svg)](https://github.com/xiaoyuzhou21/guardvet)
```

中文版 `assets/badge-guardvet-checked-zh.svg`；pipefit 分数徽章模板 `assets/badge-pipefit-score.svg`（分数须可复现，禁止手填）。

## 诚实边界

- guardvet 不内嵌任何检查逻辑，检查质量取决于各独立工具；guardvet 只保证路由、退出码透传和缺失提示。
- `image` 组是网页工具（本地处理、不上传），没有 CLI，guardvet 只给入口地址。
- `course` 是 Skill 脚本（需 Python 3.9+），guardvet 自动在常见 skills 目录里找它。
- 零依赖、单文件 Rust、`#![forbid(unsafe_code)]`。

## CI 模板包 / pre-commit

把技能包 lint、压缩包预检、上下文扫描放进你自己的流水线：[examples/ci/](examples/ci/) 有 GitHub Actions 与 GitLab CI 模板（单项 + 三合一），复制改路径即可，不用先装 guardvet。本地 pre-commit 钩子在各工具仓：[pipefit](https://github.com/xiaoyuzhou21/pipefit/blob/main/docs/pre-commit.md) · [unpackvet](https://github.com/xiaoyuzhou21/unpackvet/blob/main/docs/pre-commit.md) · [ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub/blob/main/docs/pre-commit.md)。

## English

**guardvet — a safety-check toolbox for agents. Check before you act.** Flagships: pipefit (skill-pack lint), unpackvet (archive vetting), ctxscrub (context governance). One binary, one MCP server, one routing Skill. Chinese by default, `--lang en` for English. Not affiliated with guardvet.dev.

guardvet is an aggregation layer: subcommands forward to the independently installed tools and pass through arguments and exit codes verbatim. If a tool is missing, guardvet prints a one-line install command instead of pretending to run. It embeds no checking logic of its own.

Subcommands: `check archive|office|svg|csv` (unpackvet / sendvet / svgvet / mojivet), `audit allow` (allowvet), `ingest` (ingestvet), `receipt` (receiptvet), `probe` (probevet), `ctx` (ctxscrub), `course` (coursevet Skill script), `make diorama|poster` (dioramafit / routeposter), `image meta|batch` (web tools metamop / dragpic-studio, no CLI), `doctor` (installation status of every tool), `mcp` (single MCP server over stdio aggregating all of the above as tools).

Install: `curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.sh | sh` (macOS/Linux), `irm https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.ps1 | iex` (Windows), `cargo install guardvet`, or a prebuilt binary from [Releases](https://github.com/xiaoyuzhou21/guardvet/releases) verified against `SHA256SUMS.txt`. Then run `guardvet doctor`.

Flagships keep their own repos: pipefit (descfit merged into pipefit describe), unpackvet, ctxscrub. enclofit is a hardware toy, cut off from this brand. sendvet / allowvet are in maintenance mode.

Full English README: [README.en.md](README.en.md). License: MIT.
