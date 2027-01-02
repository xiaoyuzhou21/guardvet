---
name: guardvet
description: "守验 guardvet 主 Skill：动手之前先检查。一个 Skill 路由全部 vet 工具——解压陌生压缩包、发送 Office 文件、AI 生成 SVG 入库、中文 CSV 乱码/长数字/公式注入、信任 agent 放行白名单、把文件喂给 agent、完成回执与污点授权、有界并行跑命令、上下文污染治理、航向止损与交付闸门、微缩岛屿、GPX 海报、照片元数据与批量图片处理；先跑 guardvet doctor，再按场景调用 guardvet 子命令或 guardvet mcp 的 15 个 MCP 工具。Use as the single entry point before extracting archives, sending Office files, inlining SVG, importing Chinese CSV, trusting allowlists, ingesting files, sealing receipts, running bounded commands, governing context, or making dioramas/posters."
license: MIT
compatibility: "需要 guardvet 二进制在 PATH 上（或用 MCP 配置指向其绝对路径）；各检查由已安装的独立 vet 工具执行，guardvet 本身不内嵌检查逻辑。Requires the guardvet binary on PATH; underlying vet tools install separately."
metadata:
  author: "xiaoyuzhou21"
  version: "0.5.19"
  homepage: "https://github.com/xiaoyuzhou21/guardvet"
---

# 守验 guardvet — 主 Skill（一个 Skill 调全部工具）

guardvet 是 vet 系工具的**推荐统一入口**：一个二进制、一个 MCP 服务器、
一个主 Skill。它是聚合层，不内嵌检查逻辑——子命令转发给已安装的
独立工具，参数与退出码原样透传；工具没装时给出安装命令，绝不
假装检查过。

**动手之前，先检查一下。** 解压、发送、入库、喂数据、信任配置
之前，先按下面路由跑对应检查，再决定要不要继续。

## 安装

装这个 Skill（一句话，skills CLI 会从仓内 `skills/guardvet/SKILL.md`
发现它；仓根没有 `SKILL.md`，不会遮蔽子目录技能）：

```sh
npx skills add xiaoyuzhou21/guardvet
```

只看清单不装：`npx skills add xiaoyuzhou21/guardvet --list`；
免交互只装主 Skill：`npx skills add xiaoyuzhou21/guardvet --skill guardvet -y`。

Skill 是规程，不含二进制。还需要 guardvet 本体，二选一：

```sh
cargo install guardvet
# 或到 https://github.com/xiaoyuzhou21/guardvet/releases 下载预编译包，
# 对照 SHA256SUMS.txt 校验后把 guardvet 放进 PATH
```

装完先体检工具链：

```sh
guardvet --version
guardvet doctor          # 哪些工具已装、缺的给一键安装命令；有缺失退出码 1
guardvet doctor --json   # 机器读清单（manifest/1）
```

## 工作流（每次都这样走）

1. **先 doctor**：确认目标工具已装。缺失/异常（doctor 退出码 1）≠ 检查通过；
   把安装命令给用户，或在用户已授权安装时执行，装完复跑 doctor。
2. **按场景路由**：用下表选子命令；机器读优先加 `--json`
   （支持的工具）。参数除 `--lang zh|en` 外原样转发，
   完整参数以目标工具自己的 `--help` 为准。
3. **按退出码分支**：`0` 可继续；`1` 有发现，停下读报告再决定；
   `2` 用法错误；`127` 工具未装。各工具的细码见下表与 `--help`。
4. **如实报告**：干净报告只能说「未发现已知问题模式」，
   不能说「保证安全」；工具刻意扣下的敏感值不要回显。

## 路由表（全部工具）

| 场景 | 命令 | 底层工具 | 退出码判读 |
|---|---|---|---|
| 解压陌生压缩包之前 | `guardvet check archive <文件> --json` | unpackvet | 非 0 = 有风险条目，先看报告再决定；只报不解压 |
| 发出 Office 文件之前 | `guardvet check office <文件> --json` | sendvet | 1 = 达到 `--fail-on` 阈值的隐藏表/修订/批注等泄漏 |
| AI 生成的 SVG 入库/内联之前 | `guardvet check svg <文件> --json` | svgvet | 1 = 安全或质量轴有发现 |
| 中文 CSV 进 Excel/入库之前 | `guardvet check csv <文件> --json` | mojivet | 1 = GBK 乱码/长数字截断/公式注入风险；修复用 `--fix --out <新文件>`，只写新文件 |
| 信任 agent 放行配置之前 | `guardvet audit allow [路径] --json` | allowvet | 看跨 agent 差异表与静默放行；`guardvet audit allow corpus` 看危险命令语料 |
| 把文件喂给 agent 之前 | `guardvet ingest pack <输入> --out <目录>`，事后 `guardvet ingest verify <目录>` | ingestvet | 确定性打包 + 回执对账；不一致非 0 |
| 需要可机读的完成回执/污点授权 | `guardvet receipt seal\|verify\|authorize ...` | receiptvet | 0 完整 · 1 先读回执 · 4 校验不通过 |
| 并行跑外部命令要有界 | `guardvet probe run -- <程序> [参数...]` / `guardvet probe batch <规格.jsonl>` | probevet | 透传子进程码；124 超时；125 洪泛/隔离不可用 |
| 上下文事实要打标/防污染 | `guardvet ctx assert\|query\|scan\|verify ...` | ctxscrub | 1 = 扫描有发现；3 = 写入闸门拒绝；4 = 账本被篡改 |
| 方向止损/交付闸门 | `guardvet course stoploss\|gate\|scan\|init ...` | coursevet（Skill 脚本，需 Python 3.9+） | 按红绿灯与清单判读；guardvet 自动在常见 skills 目录找脚本 |
| 生成微缩岛屿 | `guardvet make diorama --seed N` | dioramafit | 产物 GLB/预览/清单路径在输出里 |
| GPX 生成竖屏海报 | `guardvet make poster <文件.gpx>` | routeposter | 1080×1920 动画 SVG，产物路径在输出里 |
| 照片元数据/批量图片处理 | `guardvet image meta\|batch` | metamop / dragpic-studio（网页工具） | 无 CLI，只给获取地址；本地处理不上传，不要假装在终端跑过 |
| 一批文件统一体检+留证据 | `guardvet audit [--policy strict\|standard\|report-only] [--evidence <账本>] <文件...>`，复核 `guardvet audit --verify-evidence <账本>` | guardvet 自有编排（分发给 unpackvet/sendvet/svgvet/mojivet） | missing/skipped 不算通过；strict 必须带证据；账本已断链/为空（strict）/非普通文件/与被审文件相同时拒绝追加、非 0，不要绕过；空账本复核非 0；重复 --policy/--evidence 报错、--verify-evidence 不与文件混用；哈希链不防截断/整本替换：把追加/复核输出的 head 锚定到账本之外，复核带 `--expect-head <head>` 比对，不一致非 0；条目带 `output_truncated:true` 表示工具输出被截断、`output_sha256` 非全量，strict 不通过 |
| 查全部工具装没装 | `guardvet doctor [--json]` | — | 0 全就绪 · 1 有缺失或异常（文件在但跑不起来报 `[异常]`/`broken:true`，附安装命令，不要当就绪） |
| 给 agent 一个 MCP 服务器 | `guardvet mcp` | — | stdio，15 个工具聚合，见下节与 `docs/mcp.md` |

语言：默认中文，`--lang en` 切英文（任意位置；全部 CLI 工具
都会收到转发，coursevet Skill 除外）。

## MCP 用法（与 CLI 同一套工具）

只需配一个服务器：`guardvet mcp`（stdio）。15 个工具名与子命令对应：

`check_archive`、`check_office`、`check_svg`、`check_csv`、
`audit_allow`、`audit_files`、`ingest`、`receipt`、`probe`、`ctx`、`course`、
`make_diorama`、`make_poster`、`doctor`、`image_guide`。

- check 类（前四个）传 `file` 路径，可再用 `args` 数组追加参数
  （如 `["--json"]`；`check_csv` 修复时 args 里加 `"--fix"` 与
  `"--out", "<新文件>"`）。
- 其余工具传 `args` 数组，原样转发（如 `ingest` 传
  `["pack", "in.xlsx", "--out", "bundle"]`）。
- `doctor` 无参数；`image_guide` 可选 `args: ["meta"]` 或 `["batch"]`。
- 返回文本末尾有 `[exit N]`；`isError=true` 时先读文本——可能是
  真发现，也可能是底层工具未装（文本里有安装命令）。
- MCP/`audit` 跑工具默认 300 秒超时（`GUARDVET_TOOL_TIMEOUT_SECS`
  可调）：`[exit 124]` 是超时杀掉直接子进程、检查未完成，不要当
  通过；文本明示「输出可能不完整」时同样不要当完整结果。
- 英文输出：配置里写 `args: ["mcp", "--lang", "en"]`。
- Claude Code / Codex / Cursor 的一键配置片段见仓内
  [`docs/mcp.md`](https://github.com/xiaoyuzhou21/guardvet/blob/main/docs/mcp.md)。

选 CLI 还是 MCP：终端里一次性检查用 CLI 子命令；agent 长期
调用、希望工具列表自带说明时配 MCP。两者路由到同一批工具，
退出码语义一致，不要重复配每个工具的 MCP。

## 与 vetkit-skills 的收敛关系（不要重复装）

- **本主 Skill（`xiaoyuzhou21/guardvet`）是推荐入口**：一个 Skill
  覆盖全部工具与全部场景，跨工具/不确定用哪个时用它。
- [`vetkit-skills`](https://github.com/xiaoyuzhou21/vetkit-skills)
  是**单工具集合**：8 个技能（sendvet / unpackvet / ingestvet /
  mojivet / svgvet / allowvet / pipefit，以及 descfit 跳转技能），
  适合只想要某一个工具的深度规程、或只要 pipefit 的用户。
- 默认只装主 Skill，不要两个仓整包都装，避免同一场景双触发；
  已装单工具技能时，单工具深度问题走单工具技能，
  跨工具路由与 doctor/MCP 走本主 Skill。
- descfit 已合并进 pipefit（`pipefit describe`），原仓归档；
  vetkit-skills 里的 descfit 只是指向 `pipefit describe` 的跳转
  技能，不再单独安装 descfit 本体。

## 不在 guardvet 里的（别找错入口）

- **pipefit** 是独立主线（Claude Code / Codex 技能包 lint +
  `pipefit describe` 清单可见性），不并入 guardvet 子命令；
  技能包体检直接用 pipefit 自己的入口。
- **descfit 已合并为 `pipefit describe`**，不要再找 descfit
  独立工具或等它合并。
- **enclofit** 是硬件玩具，与本品牌切割，仅挂链接。
- sendvet / allowvet 为维护模式，照常可用。

## 纪律

- 检查类工具只报不改（mojivet `--fix` 除外，且只写新文件、
  从不覆盖原文件）；报告干净 ≠ 保证安全。
- 工具未安装（127）≠ 检查通过。先装工具，或明确告诉用户
  没查成；不要跳过检查直接解压/发送/入库。
- 有发现（1）先停下报告，让用户决定，不要自行放行；
  报告时不回显工具刻意扣下的敏感值。
- `image` 组是网页工具，没有 CLI；只给入口地址，
  不要声称已在终端检查过照片。
- 安装任何东西前先确认用户授权；装完用 `guardvet doctor`
  复查，并如实报版本与缺失项。

## English summary

guardvet is the recommended single entry point for the vet tool family:
one Skill, one CLI, one MCP server (`guardvet mcp`, 15 tools) routing to
the independently installed tools — unpackvet, sendvet, svgvet,
mojivet, allowvet, ingestvet, receiptvet, probevet, ctxscrub,
coursevet, dioramafit, routeposter, plus the metamop / dragpic-studio
web tools. Install this Skill with `npx skills add xiaoyuzhou21/guardvet`,
install the binary with `cargo install guardvet` or a verified Release
download, then run `guardvet doctor` first. A missing/broken tool (doctor exit 1) is
never a passed check, and a clean report means "no known problem
patterns found", not a safety guarantee. pipefit stays independent
(descfit merged into `pipefit describe`); vetkit-skills is the
per-tool skill collection — install this main Skill by default and
avoid installing both packs wholesale.
