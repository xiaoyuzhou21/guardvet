# guardvet MCP — 一键接入 / One-server setup

守验 guardvet 的主 MCP 服务器：`guardvet mcp`（stdio）把全部子命令聚合
为 **15 个工具**，不用再逐个给每个 vet 工具配 MCP。中文默认，
配置里加 `--lang en` 切英文。guardvet 是聚合层，不内嵌检查逻辑：
工具调用转发给已安装的独立工具；底层工具没装时返回错误并附
安装命令，绝不假装检查过。

The guardvet main MCP server: `guardvet mcp` (stdio) aggregates every
subcommand as **15 tools**, so you configure one server instead of
one per vet tool. Chinese by default; add `--lang en` for English.
guardvet is an aggregation layer with no checking logic of its own:
calls forward to the independently installed tools, and a missing
tool returns an error with its install command — never a fake pass.

## 0. 前置：装 guardvet 本体 / Prerequisite: install guardvet

MCP 配置只负责启动 `guardvet mcp`，二进制要先在 PATH 上：

```sh
cargo install guardvet
# 或到 https://github.com/xiaoyuzhou21/guardvet/releases 下载预编译包，
# 对照 SHA256SUMS.txt 校验后把 guardvet 放进 PATH
guardvet --version
guardvet doctor   # 哪些底层工具已装、缺的给安装命令；有缺失退出码 1
```

The MCP config only launches `guardvet mcp`; the binary must be on
PATH first (`cargo install guardvet`, or a verified Release download).
Then run `guardvet doctor` to see which underlying tools are present.

> 图形界面启动的客户端（Cursor 等）可能拿不到终端的 PATH。
> 找不到 `guardvet` 时，把下面配置里的 `"command": "guardvet"` 换成
> 绝对路径（如 `/Users/you/.cargo/bin/guardvet` 或
> `C:\\Users\\you\\.cargo\\bin\\guardvet.exe`）。
>
> GUI-launched clients may not inherit your shell PATH. If `guardvet`
> is not found, replace the command with its absolute path.

## 1. Claude Code

一条命令（用户级，所有项目可用）：

```sh
claude mcp add --transport stdio --scope user guardvet -- guardvet mcp
```

项目级共享（写进仓根 `.mcp.json`，可提交进 git；团队成员首次
使用时 Claude Code 会请他们批准）：

```json
{
  "mcpServers": {
    "guardvet": {
      "type": "stdio",
      "command": "guardvet",
      "args": ["mcp"]
    }
  }
}
```

英文输出把 `args` 改为 `["mcp", "--lang", "en"]`。
验证：`claude mcp list` 应列出 guardvet；会话里让 agent 调
`doctor` 工具，应返回各工具安装状态。

One command for user scope, or commit the `.mcp.json` above for
project scope. Verify with `claude mcp list` and a `doctor` call.

## 2. Codex

一条命令：

```sh
codex mcp add guardvet -- guardvet mcp
```

或手写配置（个人 `~/.codex/config.toml`；项目级
`.codex/config.toml` 只在受信任项目里加载）：

```toml
[mcp_servers.guardvet]
command = "guardvet"
args = ["mcp"]
# 英文 / English: args = ["mcp", "--lang", "en"]
```

验证：`codex mcp list` 应列出 guardvet；会话里调 `doctor` 复查。

One command, or the TOML table above in `~/.codex/config.toml`
(project `.codex/config.toml` loads only for trusted projects).
Verify with `codex mcp list` and a `doctor` call.

## 3. Cursor

项目级 `.cursor/mcp.json`，或全局 `~/.cursor/mcp.json`：

```json
{
  "mcpServers": {
    "guardvet": {
      "command": "guardvet",
      "args": ["mcp"]
    }
  }
}
```

英文输出把 `args` 改为 `["mcp", "--lang", "en"]`。
验证：Cursor 设置的 MCP 页应显示 guardvet 已连接、15 个工具；
让 agent 调 `doctor` 复查底层工具。

Project `.cursor/mcp.json` or global `~/.cursor/mcp.json` with the
JSON above. Verify in Cursor's MCP settings (guardvet connected,
15 tools) and with a `doctor` call.

## 4. 工具表 / Tool table（15 个）

check 类传 `file` 路径（可再用 `args` 追加参数）；其余传 `args`
数组原样转发。未知/重复参数键直接报错不执行（拼错参数名不会被
静默忽略）；`params` 层未知/重复键同样回 `-32602` 不执行
（`_meta` 放行），无 `id` 的通知永不执行、永不回复，未知工具
回 `-32602`。返回文本末尾统一有 `[exit N]`（全部 15 个工具一致，含 `doctor`/`image_guide`/`audit_files` 与工具缺失路径；N 与对应 CLI 退出码一致：doctor 缺工具 1、参数错 2、工具缺失 127、audit 与转发工具原样透传）；`isError=true` 先读
文本——真发现和工具未装都会是 error，靠文本区分。跑工具默认
300 秒超时（环境变量 `GUARDVET_TOOL_TIMEOUT_SECS` 可调，1–86400）：
超时杀掉直接子进程并报 `[exit 124]`（后代进程可能仍在运行），
挂死的工具不再拖死服务器；工具已退出但后代仍占输出管道时，
返回已捕获输出并明示可能不完整（`isError=true`）。

Check tools take a `file` path (plus optional `args`); the rest take
an `args` array passed through verbatim. Unknown or duplicate
argument keys are rejected without running anything; the same holds
for unknown/duplicate `params` keys (`-32602`, `_meta` allowed),
notifications without an `id` are never executed or answered, and
unknown tools return `-32602`. Replies uniformly end with `[exit N]` (all 15 tools, including
`doctor`/`image_guide`/`audit_files` and missing-tool paths; N matches
the CLI exit code: doctor missing tools 1, bad args 2, missing tool
127, audit/forwarded tools verbatim); on `isError=true` read the text — findings and missing
tools both surface as errors. Tool runs time out after 300s by
default (`GUARDVET_TOOL_TIMEOUT_SECS`, 1–86400): the direct child
is killed and `[exit 124]` reported (descendants may still run),
so a hung tool cannot hang the server; if a descendant still holds
the output pipe after the tool exits, captured output is returned
and marked possibly incomplete (`isError=true`).

| MCP 工具 Tool | 底层 Underlying | 做什么 What | 参数 Args 示例 |
|---|---|---|---|
| `check_archive` | unpackvet | 解压前体检 ZIP/TAR/gzip：穿越、链接逃逸、压缩炸弹、乱码（只报不解压）/ Vet archives before extraction | `file`，或 `args: ["--json"]` |
| `check_office` | sendvet | 发 Office 前查隐藏表/修订/批注等泄漏（只报不改）/ Office leak check before sending | `file`，或 `args: ["--json"]` |
| `check_svg` | svgvet | AI 生成 SVG 安全+质量双轴审查 / SVG security + quality vetting | `file`，或 `args: ["--json"]` |
| `check_csv` | mojivet | 中文 CSV 乱码/长数字/公式注入；修复写新文件 / Chinese CSV check & fix | `file`；修复 `args: ["--fix", "--out", "fixed.csv"]` |
| `audit_allow` | allowvet | 审计 agent 放行白名单、找静默放行 / Allowlist audit | `args: ["--json"]` 或 `["corpus"]` |
| `audit_files` | guardvet 自有编排 | 跨工具统一体检+策略门禁+哈希链证据账本 / Unified audit + policy gate + hash-chain evidence | `args: ["--policy","strict","--evidence","e.jsonl","a.zip"]` |
| `ingest` | ingestvet | 喂 agent 前确定性打包 + 回执对账 / Deterministic pack + receipt | `args: ["pack", "in.xlsx", "--out", "bundle"]` |
| `receipt` | receiptvet | 回执账本 receipt/1 + 污点授权 taint/1 / Receipt ledger + taint authorization | `args: ["verify", "receipt.json"]` |
| `probe` | probevet | 有界并行跑外部命令（超时/输出上限/预算）/ Bounded parallel runner | `args: ["run", "--", "git", "--version"]` |
| `ctx` | ctxscrub | 上下文治理：打标、写入闸门、可撤销账本 / Context governance ledger | `args: ["scan"]` / `["query", "--json"]` |
| `course` | coursevet（Skill 脚本） | 航向体检：止损/交付闸门/污染扫描 / Course check: stoploss & gates | `args: ["stoploss", "..."]` |
| `make_diorama` | dioramafit | 种子生成微缩岛屿 GLB + 预览 / Seeded miniature island | `args: ["--seed", "7", "--json"]` |
| `make_poster` | routeposter | GPX 竖屏动画 SVG 海报 / GPX vertical animated poster | `args: ["track.gpx", "--json"]` |
| `doctor` | — | 全部工具安装状态，缺失给安装命令 / Installation status of every tool | 可选 `args: ["--json"]`（与 CLI `doctor --json` 同结构）；未知参数报错 / optional `args: ["--json"]`, unknown args are an error |
| `image_guide` | metamop / dragpic-studio（网页工具） | 照片元数据与批量图片的网页工具入口（无 CLI）/ Image web-tool guide, no CLI | 可选 `args: ["meta"]` 或 `["batch"]`（只回对应一段）；未知子命令报错 / unknown subcommand is an error |

退出码语义与 CLI 一致：`0` 可继续 · `1` 有发现（停下读报告）·
`2` 用法错误 · `127` 工具未装；细码（receipt 4、probe 124/125、
ctx 3/4 等）以各工具 `--help` 为准。干净报告 =「未发现已知问题
模式」，不是安全保证。

Exit codes match the CLI: `0` proceed · `1` findings, stop and read
the report · `2` usage error · `127` tool not installed. A clean
report means "no known problem patterns found", not a guarantee.

## 5. 与主 Skill 的关系 / Relation to the main Skill

MCP 给 agent 工具，主 Skill 给 agent 规程（何时调哪个、怎么读
退出码、缺工具怎么办）。推荐两个都装：

```sh
npx skills add xiaoyuzhou21/guardvet   # 主 Skill（仓内 skills/guardvet/SKILL.md）
```

`vetkit-skills` 仓是单工具技能集合（8 个），适合只想要某一个
工具的深度规程；默认装主 Skill 即可，不要两个仓整包重复装。
descfit 已合并为 `pipefit describe`；pipefit 是独立主线，
不在 guardvet 子命令/MCP 里。

MCP gives the agent tools; the main Skill gives it the playbook
(when to call which, how to read exit codes, missing-tool handling).
Install both. The `vetkit-skills` repo is the per-tool collection —
prefer the main Skill and avoid installing both packs wholesale.
descfit merged into `pipefit describe`; pipefit stays independent
and is not a guardvet subcommand or MCP tool.

## 6. 提交备料清单：MCP Registry + Glama / Submission checklist

仓内备料已就绪：根目录 `server.json`（Registry 元数据，
`io.github.xiaoyuzhou21/guardvet`，版本 0.5.19，中英描述，
cargo 包 + `mcp` 参数）、`glama.json`（maintainers +
同步的版本与中英描述）、本页与 README 的 MCP 段、
README 里可见的 `mcp-name: io.github.xiaoyuzhou21/guardvet`
所有权标记行。

Prepared in-repo: `server.json` (registry metadata, version
0.5.19, bilingual description, cargo package with the `mcp`
argument), `glama.json` (maintainers plus synced version and
bilingual descriptions), this page, and the visible
`mcp-name: io.github.xiaoyuzhou21/guardvet` ownership marker in the
README (Cargo packages need it as visible text; crates.io strips
HTML comments).

### 提交前必须先对齐（不登录也能做）/ Align before submitting

- [ ] guardvet 本体升到 **0.5.19** 并发布：Cargo 版本、crates.io
      包、GitHub Release 三处与 `server.json` 的 `version` /
      `packages[0].version` 一致。Registry 校验包版本与
      所有权标记，版本对不上或包未发布都会被拒；
      已发布版本不可改，错了只能发新版。
- [ ] crates.io 上的 0.5.19 包 README 里带可见的
      `mcp-name: io.github.xiaoyuzhou21/guardvet` 行
      （与 `server.json` 的 `name` 逐字一致）。
- [ ] 本地验证：`server.json` / `glama.json` JSON 合法；
      `description` ≤ 100 字符（Registry 硬上限）；
      有 `mcp-publisher` 时先跑 `mcp-publisher validate`。
- [ ] Glama 侧注意：`glama.json` 官方 schema 只定义
      `maintainers`（认领依据）；本仓额外同步的
      `version` / 中英描述是给人看的备料，Glama 页面上的
      名称与描述要在认领后在 Admin → Listing 里改，
      或等 Registry 同步后核对。

### 需要 Alejandro 本人登录的步骤 / Steps needing Alejandro's login

Registry（官方 MCP Registry，仍为 preview，发布前复核其文档）：

1. 安装 `mcp-publisher`（如 `brew install mcp-publisher`，
   或从 Registry 仓 Releases 下载）。
2. 在仓根运行 `mcp-publisher login github`，按提示打开
   GitHub 设备授权页、输入代码并授权——这一步证明
   `io.github.xiaoyuzhou21/*` 命名空间归本人所有，
   只能本人登录完成。
3. 运行 `mcp-publisher publish` 提交 `server.json`。
4. 发布后到 Registry 核对条目（名称、0.5.19、cargo 包、
   中英描述），并把条目链接补回 README / 本页。

Glama：

1. 打开 Glama 的 MCP servers 页，用 **Add MCP Server** 提交
   公开仓 `https://github.com/xiaoyuzhou21/guardvet`，
   填显示名「守验 guardvet」与中英短描述（可直接用
   `glama.json` 里的 `descriptionZh` / `descriptionEn`）。
   若已先发布到官方 Registry，也可能被同步收录；
   两种情况都要认领。
2. 用 GitHub 账号 `xiaoyuzhou21` 登录 Glama 认领
   （仓根 `glama.json` 的 `maintainers` 已写明该账号；
   本人仓通常登录即认领）。
3. 认领后在 Admin → Listing 核对/修改名称、描述（中英）、
   分类；检查构建与工具列表是否正确识别 15 个工具，
   有问题先修仓内 README / 本页再等重新同步。

以上登录、授权与提交动作都涉及本人账号，未经 Alejandro
确认不要代行；备料与校验可以先做完等他点头。

The login, authorization and submission steps above involve
Alejandro's own accounts and must not be done on his behalf
without his confirmation; preparation and validation can be
finished beforehand.
