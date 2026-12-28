---
name: vetkit
description: vet 系工具统一入口的路由规程：解压/发送/入库/喂数据/信任配置之前先体检。Use vetkit as the single entry point to check archives, Office files, SVG, CSV, agent allowlists, ingest packs, receipts, bounded command runs and context ledgers before acting; one CLI (`vetkit <subcommand>`) and one MCP server (`vetkit mcp`) route to the installed vet tools.
---

# vetkit — 统一入口路由规程

vetkit 是聚合层：子命令转发给已安装的独立工具，参数与退出码原样透传。
它不内嵌检查逻辑。**先跑 `vetkit doctor`** 确认哪些工具已装；缺失时
vetkit 会给出中文一键安装命令——把命令给用户或按用户授权执行，
不要跳过检查直接动手，也不要把「工具没装」说成「检查通过」。

## 何时用哪个子命令

| 场景 | 命令 | 退出码判读 |
|---|---|---|
| 解压陌生压缩包之前 | `vetkit check archive <文件> --json` | 非 0 = 有风险条目，先看报告再决定 |
| 发出 Office 文件之前 | `vetkit check office <文件> --json` | 1 = 达到 --fail-on 阈值的泄漏 |
| AI 生成的 SVG 入库/内联之前 | `vetkit check svg <文件> --json` | 1 = 安全或质量轴有发现 |
| 中文 CSV 进 Excel/入库之前 | `vetkit check csv <文件> --json` | 1 = 乱码/长数字/公式注入风险；修复用 `--fix --out <新文件>` |
| 信任 agent 放行配置之前 | `vetkit audit allow --json` | 看跨 agent 差异表与静默放行 |
| 把文件喂给 agent 之前 | `vetkit ingest pack <输入> --out <目录>`，事后 `vetkit ingest verify <目录>` | 回执对账不一致非 0 |
| 需要可机读的完成回执/污点授权 | `vetkit receipt seal\|verify\|authorize ...` | 0 完整 · 1 先读回执 · 4 校验不通过 |
| 并行跑外部命令要有界 | `vetkit probe run -- <程序> [参数...]` / `vetkit probe batch <规格.jsonl>` | 透传子进程码；124 超时；125 洪泛/隔离不可用 |
| 上下文事实要打标/防污染 | `vetkit ctx assert\|query\|scan\|verify ...` | 1 = 扫描有发现；3 = 写入闸门拒绝；4 = 账本被篡改 |
| 方向止损/交付闸门 | `vetkit course stoploss\|gate ...` | 按红绿灯与清单判读 |
| 生成微缩岛屿 / GPX 海报 | `vetkit make diorama --seed N` / `vetkit make poster <文件.gpx>` | 产物路径与清单在输出里 |
| 照片元数据/批量图片处理 | `vetkit image meta\|batch` | 网页工具、无 CLI，按输出地址获取 |

各工具的完整参数与退出码以它自己的 `--help` 为准（参数除 `--lang`
外原样转发）。机器读优先加 `--json`（支持的工具）。

## MCP 用法

只需配一个服务器：`vetkit mcp`（stdio）。工具名与子命令对应：
`check_archive`、`check_office`、`check_svg`、`check_csv`、
`audit_allow`、`ingest`、`receipt`、`probe`、`ctx`、`course`、
`make_diorama`、`make_poster`、`doctor`、`image_guide`。
check 类传 `file` 路径；其余传 `args` 数组。返回文本末尾有
`[exit N]`；`isError=true` 时先读文本——可能是真发现，也可能是
底层工具未装（文本里有安装命令）。

## 纪律

- 检查类工具只报不改（mojivet `--fix` 除外，且只写新文件）；
  报告干净 ≠ 保证安全，只能说「未发现已知问题模式」。
- 工具未安装（退出码 127）≠ 检查通过。先装工具或明确告诉用户没查成。
- pipefit 不在 vetkit 里（独立主线）；descfit 合并在途；
  enclofit 是硬件玩具分区。需要时直接用它们自己的入口。
- 语言：默认中文，`--lang en` 切英文（任意位置）。
