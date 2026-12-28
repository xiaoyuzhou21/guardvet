# guardvet manifest/1 统一清单规范 / Unified Manifest Specification

> 状态 / Status：**manifest/1**，随 guardvet v0.1.0 发布，本页为
> 公开契约。字段只增不改名；破坏性变更升大版本（manifest/2），
> 旧版说明保留在本页。
>
> **manifest/1**, shipped with guardvet v0.1.0. Fields are additive
> only; breaking changes bump the major version and the old text
> stays on this page.

guardvet 是 vet 系工具的**聚合层**：一个二进制、一个 MCP 服务器、
一个路由 Skill。子命令转发给已安装的独立工具，原样透传参数与
退出码；工具没装时给出安装命令，绝不假装能跑。manifest/1 定义
三件事：工具清单长什么样、路由怎么走、退出码怎么读。

guardvet is the aggregation layer for the vet tool family: one
binary, one MCP server, one routing Skill. Subcommands forward to
the independently installed tools, passing arguments and exit
codes through verbatim; a missing tool yields an install command,
never a fake run. manifest/1 defines the tool inventory shape,
the routing contract, and exit-code semantics.

## 工具清单 / Tool inventory (`guardvet doctor --json`)

`guardvet doctor --json` 输出机器可读清单，是 manifest/1 的
规范形态：

```json
{
  "tool": "guardvet",
  "version": "0.1.0",
  "tools": [
    {"name": "unpackvet", "kind": "cli", "found": true,
     "path": "/home/you/.local/bin/unpackvet",
     "version": "unpackvet 0.1.5", "install_hint": null},
    {"name": "receiptvet", "kind": "cli", "found": false,
     "path": null, "version": null,
     "install_hint": "curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/receiptvet/main/install.sh | sh"}
  ],
  "missing": 1
}
```

字段契约 / Field contract：

| 字段 Field | 含义 Meaning |
|---|---|
| `tool` / `version` | 恒为 `guardvet` 与其版本 / always `guardvet` and its version |
| `tools[].name` | 工具名（独立二进制名或 Skill 名）/ tool name |
| `tools[].kind` | `cli`（独立二进制）· `skill`（Skill 脚本）· `web`（网页工具，无 CLI，只给入口） |
| `tools[].found` | 本机是否找到；`web` 类恒为 `true`（入口地址即交付物）/ found locally; `web` is always `true` |
| `tools[].path` | 找到时的路径，`web` 类为入口 URL，未找到为 `null` |
| `tools[].version` | `--version` 首行原文，探不到为 `null`，不编造 / first `--version` line verbatim, `null` if unknown — never invented |
| `tools[].install_hint` | 未找到时的一键安装命令，找到时 `null` |
| `missing` | `found:false` 的数量 / count of missing tools |

清单成员（manifest/1）：`unpackvet`、`sendvet`、`svgvet`、
`mojivet`、`allowvet`、`ingestvet`、`receiptvet`、`probevet`、
`ctxscrub`、`coursevet`（skill）、`dioramafit`、`routeposter`、
`metamop` / `dragpic-studio`（web）。新增成员是小版本变更；
移除或改名是破坏性变更。**不并入**：pipefit（独立主线）。

Members may be added in minor versions; removal or renaming is
breaking. pipefit stays independent by design.

## 路由契约 / Routing contract

| guardvet 子命令 | 转发到 Forwards to | 规范 Spec |
|---|---|---|
| `guardvet check archive` | unpackvet | archive-check/1 |
| `guardvet check office` | sendvet | — |
| `guardvet check svg` | svgvet | — |
| `guardvet check csv` | mojivet | — |
| `guardvet audit allow` | allowvet | — |
| `guardvet ingest …` | ingestvet | receipt/1（回执对账） |
| `guardvet receipt …` | receiptvet | receipt/1 + taint/1 |
| `guardvet probe …` | probevet | — |
| `guardvet ctx …` | ctxscrub | ctxscrub/1 |
| `guardvet course …` | coursevet（Skill 脚本） | — |
| `guardvet make diorama` | dioramafit | — |
| `guardvet make poster` | routeposter | — |
| `guardvet image …` | metamop / dragpic-studio（web） | — |
| `guardvet doctor [--json]` | 内置清单体检 | 本页 manifest/1 |
| `guardvet mcp` | 内置 MCP 服务器（stdio） | 工具名与子命令对应 |

契约条款 / Terms：

1. **参数透传**：除 `--lang zh|en`（任意位置，默认中文）外，
   参数原样转发；guardvet 不解释、不吞改目标工具的参数。
2. **退出码透传**：目标工具的退出码就是 guardvet 的退出码。
   guardvet 自有码：`127` 工具未安装（附安装命令）、`2` 用法
   错误、`doctor` 有缺失为 `1`、全就绪为 `0`。
3. **不假装**：工具没装、网页工具无 CLI、Skill 脚本找不到，
   都明说并给出下一步，绝不返回伪造的检查结果。
4. **不内嵌逻辑**：检查质量属于各独立工具及其规范；guardvet
   只保证路由、透传与缺失提示。MCP 工具与子命令一一对应，
   底层缺失时返回错误并附安装命令。

1. Arguments pass through verbatim except `--lang zh|en`.
2. Exit codes pass through; guardvet's own are `127` (tool not
   installed), `2` (usage), `doctor` `1`/`0` (missing / ready).
3. Missing tools are reported with install commands — never a
   fabricated result.
4. No checking logic is embedded; quality belongs to each tool
   and its spec.

## 规范套件 / The vet spec suite

| 规范 Spec | 管什么 Scope | 链接 |
|---|---|---|
| pipefit skill-lint/1 | 技能包 lint 规则与分数徽章 | https://github.com/xiaoyuzhou21/pipefit/blob/main/docs/skill-lint-rules.md |
| unpackvet archive-check/1 | 解压前体检 finding 编号与退出码 | https://github.com/xiaoyuzhou21/unpackvet/blob/main/docs/archive-check-1.md |
| ctxscrub/1 | 上下文条目 provenance schema 与写入闸门 | https://github.com/xiaoyuzhou21/ctxscrub/blob/main/docs/ctxscrub-1.md |
| receipt/1 + taint/1 | 确定性回执账本与来源授权 | https://github.com/xiaoyuzhou21/receiptvet/blob/main/docs/receipt-1.md |
| guardvet manifest/1（本页） | 统一入口工具清单与路由契约 | 本页 |
| 套件总览 Suite index | 全部规范的版本与状态 | [specs.md](specs.md) |
