# 守验 vetkit — agent 安全检查工具箱

![守验 vetkit](assets/vetkit-wordmark-dark.svg)

**动手之前，先检查一下。** 三旗舰守三道门：[pipefit](https://github.com/xiaoyuzhou21/pipefit) 查 Claude Code / Codex 技能包、[unpackvet](https://github.com/xiaoyuzhou21/unpackvet) 查压缩包（解压前体检）、[ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub) 治上下文污染；其余工具都收在 vetkit 一个入口里——一个二进制、一个 MCP 服务器、一个路由 Skill。中文默认，英文可选。检查通过不等于绝对安全，没查的范围各工具会明说。

> 本项目是 xiaoyuzhou21 的开源工具箱，与 vetkit.dev 无关。

> 让 AI 帮你装，一句话：`帮我安装 vetkit：curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/vetkit/main/install.sh | sh，装完跑 vetkit doctor 看还缺哪些工具`

vetkit 是**聚合层**，不是把所有工具塞进一个二进制：子命令转发给已安装的独立工具、原样透传参数和退出码；工具没装时给出中文一键安装命令，绝不假装能跑。每个工具仍可独立安装、独立使用，vetkit 只是统一入口。

## 子命令

| 子命令 | 转发到 | 做什么 |
|---|---|---|
| `vetkit check archive <文件>` | unpackvet | 解压前体检 ZIP/TAR/gzip：穿越、链接逃逸、压缩炸弹、乱码 |
| `vetkit check office <文件>` | sendvet | 发 Office 文件前查隐藏表/修订/批注等泄漏 |
| `vetkit check svg <文件>` | svgvet | AI 生成 SVG 入库前安全+质量双轴审查 |
| `vetkit check csv <文件>` | mojivet | 中文 CSV 乱码/长数字/公式注入检查（`--fix --out 新文件` 修复） |
| `vetkit audit allow [路径]` | allowvet | 审计 agent 放行白名单，找静默放行 |
| `vetkit ingest pack\|verify\|...` | ingestvet | 文件喂 agent 前确定性打包 + 回执对账 |
| `vetkit receipt seal\|verify\|...` | receiptvet | 确定性回执账本 receipt/1 + 污点授权 taint/1 |
| `vetkit probe run\|batch\|doctor` | probevet | 有界并行跑外部命令 |
| `vetkit ctx assert\|query\|scan\|...` | ctxscrub | 上下文治理：打标、闸门、可撤销账本 |
| `vetkit course stoploss\|gate\|...` | coursevet | 航向体检 Skill 脚本（止损/交付闸门） |
| `vetkit make diorama` | dioramafit | 种子生成微缩岛屿 GLB + 预览 |
| `vetkit make poster <文件.gpx>` | routeposter | GPX 竖屏动画 SVG 海报 |
| `vetkit image meta\|batch` | metamop / dragpic-studio | 图像网页工具入口（无 CLI，给获取地址） |
| `vetkit doctor [--json]` | — | 查全部工具安装状态，缺失给安装命令 |
| `vetkit mcp` | — | 单 MCP 服务器（stdio），全部子命令聚合为工具 |

参数除 `--lang zh|en`（任意位置，默认中文）外原样转发；各工具自己的 `--help` 看完整参数与退出码。退出码透传目标工具；工具未安装为 127，用法错误为 2，`doctor` 有缺失为 1。

旗舰独立仓：[pipefit](https://github.com/xiaoyuzhou21/pipefit)（all-in 主线，descfit 已合并为 pipefit describe）、[unpackvet](https://github.com/xiaoyuzhou21/unpackvet)、[ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub)——也可经 vetkit 子命令调用。enclofit 是硬件玩具，与本品牌切割，仅挂链接。sendvet / allowvet 为维护模式，照常可用。

## 安装

macOS / Linux 一键（下载 Release 预编译包、校验 SHA256、装到 `~/.local/bin`，无 sudo、无遥测）：

```sh
curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/vetkit/main/install.sh | sh
```

Windows PowerShell：

```powershell
irm https://raw.githubusercontent.com/xiaoyuzhou21/vetkit/main/install.ps1 | iex
```

有 Rust 工具链也可以：

```sh
cargo install vetkit
```

或到 [Releases](https://github.com/xiaoyuzhou21/vetkit/releases) 手动下载对应平台的包，用 `SHA256SUMS.txt` 核对后把 `vetkit` 放进 PATH。

装完先跑：

```sh
vetkit doctor        # 看哪些工具已装、缺的给一键安装命令
```

## MCP（给 agent 用）

一个服务器聚合全部工具，不用再逐个配 MCP：

```json
{
  "mcpServers": {
    "vetkit": { "command": "vetkit", "args": ["mcp"] }
  }
}
```

工具名与子命令对应：`check_archive`、`check_office`、`check_svg`、`check_csv`、`audit_allow`、`ingest`、`receipt`、`probe`、`ctx`、`course`、`make_diorama`、`make_poster`、`doctor`、`image_guide`。check 类工具传 `file` 路径；其余传 `args` 数组（原样转发）。底层工具没装时返回错误并附安装命令，不会假装检查过。

MCP Registry name: `mcp-name: io.github.xiaoyuzhou21/vetkit`（运行 / run: `vetkit mcp`）

## Skill（给 agent 的路由规程）

仓内 [`skills/vetkit/SKILL.md`](skills/vetkit/SKILL.md) 是一份路由规程：什么场景跑哪个子命令、怎么读退出码、缺工具怎么办。把它放进 agent 的 skills 目录即可。

## 规范套件

vet 系工具的契约都是公开、版本化的规范页（编号稳定、字段只增
不改名）：[docs/specs.md](docs/specs.md) 是总览，
[docs/vetkit-manifest-1.md](docs/vetkit-manifest-1.md) 是
vetkit 自己的 manifest/1（`doctor --json` 清单 + 路由/退出码
契约）。pipefit 的 skill-lint/1 还带分数徽章规范（静态 SVG /
shields 端点 JSON），贴一行进 README 即可。

## 徽章

跑过守验检查的项目可以贴（只表示跑过检查，不是安全认证）：

```markdown
[![vetkit checked](https://raw.githubusercontent.com/xiaoyuzhou21/vetkit/main/assets/badge-vetkit-checked.svg)](https://github.com/xiaoyuzhou21/vetkit)
```

中文版 `assets/badge-vetkit-checked-zh.svg`；pipefit 分数徽章模板 `assets/badge-pipefit-score.svg`（分数须可复现，禁止手填）。

## 诚实边界

- vetkit 不内嵌任何检查逻辑，检查质量取决于各独立工具；vetkit 只保证路由、退出码透传和缺失提示。
- `image` 组是网页工具（本地处理、不上传），没有 CLI，vetkit 只给入口地址。
- `course` 是 Skill 脚本（需 Python 3.9+），vetkit 自动在常见 skills 目录里找它。
- 零依赖、单文件 Rust、`#![forbid(unsafe_code)]`。

## CI 模板包 / pre-commit

把技能包 lint、压缩包预检、上下文扫描放进你自己的流水线：[examples/ci/](examples/ci/) 有 GitHub Actions 与 GitLab CI 模板（单项 + 三合一），复制改路径即可，不用先装 vetkit。本地 pre-commit 钩子在各工具仓：[pipefit](https://github.com/xiaoyuzhou21/pipefit/blob/main/docs/pre-commit.md) · [unpackvet](https://github.com/xiaoyuzhou21/unpackvet/blob/main/docs/pre-commit.md) · [ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub/blob/main/docs/pre-commit.md)。

## English

**vetkit — a safety-check toolbox for agents. Check before you act.** Flagships: pipefit (skill-pack lint), unpackvet (archive vetting), ctxscrub (context governance). One binary, one MCP server, one routing Skill. Chinese by default, `--lang en` for English. Not affiliated with vetkit.dev.

vetkit is an aggregation layer: subcommands forward to the independently installed tools and pass through arguments and exit codes verbatim. If a tool is missing, vetkit prints a one-line install command instead of pretending to run. It embeds no checking logic of its own.

Subcommands: `check archive|office|svg|csv` (unpackvet / sendvet / svgvet / mojivet), `audit allow` (allowvet), `ingest` (ingestvet), `receipt` (receiptvet), `probe` (probevet), `ctx` (ctxscrub), `course` (coursevet Skill script), `make diorama|poster` (dioramafit / routeposter), `image meta|batch` (web tools metamop / dragpic-studio, no CLI), `doctor` (installation status of every tool), `mcp` (single MCP server over stdio aggregating all of the above as tools).

Install: `curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/vetkit/main/install.sh | sh` (macOS/Linux), `irm https://raw.githubusercontent.com/xiaoyuzhou21/vetkit/main/install.ps1 | iex` (Windows), `cargo install vetkit`, or a prebuilt binary from [Releases](https://github.com/xiaoyuzhou21/vetkit/releases) verified against `SHA256SUMS.txt`. Then run `vetkit doctor`.

Flagships keep their own repos: pipefit (descfit merged into pipefit describe), unpackvet, ctxscrub. enclofit is a hardware toy, cut off from this brand. sendvet / allowvet are in maintenance mode.

Full English README: [README.en.md](README.en.md). License: MIT.
