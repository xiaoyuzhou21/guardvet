## v0.5.19 — 2027-01-03

- audit 不再只信退出码：被审文件不存在/读不了全策略记 error；工具 `--json` 输出不是可解析 JSON 记 error，不再假 pass、不把垃圾输出写成通过证据。
- doctor 探活校验版本行须含数字，打印错误行后慢失败的坏工具不再假就绪。
- MCP 信封顶层键白名单（拼错 `params` 不再静默执行）、id 只认字符串/整数、JSON 解析加节点上限防超大请求拖死服务器。
- PATH 空元素不再执行当前目录同名工具；`COURSEVET_SKILLS_DIR` 优先于 HOME 查找。
- `--lang` 不再吞带值选项（如 `--out`）的值，重复 `--lang` 报错。
- 文档修正：Skill doctor 退出码、免责域名、英文版下载说明。

## v0.5.18 — 2027-01-02

- 修复五处「假就绪/假成功」：① `guardvet doctor` 此前只看工具文件在不在、探版本只读首行不看退出码，工具全坏（共享库缺失 `--version` 退出 3、文件格式损坏无法启动）仍报 `[ok]`「全部工具就绪」退出 0，错误行还被当版本号，coursevet 脚本缺 python3 也报就绪。现在 `--version` 非零退出/被信号杀死/无法启动/无输出/挂死、或 coursevet 缺 python3，一律报 `[异常]` 并给重装命令，`doctor --json` 带 `broken`/`broken_reason` 与顶层 `broken` 计数，doctor 退出 1；MCP `doctor` 同口径。② `guardvet audit` 文件哈希此前只在检查前算，检查期间换文件能把 pass 绑到没被检查过的字节上（TOCTOU）；现在检查后复算哈希，不一致记 error、本次结果作废。③ 证据账本在检查期间被删/清空/截断/整本替换，此前 strict 会静默起新链报通过、历史无声消失；现在追加时与预检 head 对账（并发合法追加只延长链、照常放行），对不上拒绝追加、门禁不通过，也不把被删账本建回来掩盖痕迹。④ MCP 请求整行不是合法 UTF-8 时此前用 lossy 转换把字符串值内的 GBK 等字节静默换成 U+FFFD 后照常执行、会查错文件；现在回 parse error 不执行，服务器照常答后续请求；stdout 写失败（客户端已断开）时服务器退出，不再无人看守地执行后续带副作用调用。⑤ `install` 的 MCP 配置是断链符号链接（或目标非普通文件、父路径被普通文件挡路）时此前预览成「新建配置文件」，Skill 先写成功、MCP 再失败留半装；现在两处目标落盘前预检、整单拒绝且不动任何文件。`uninstall` 删 Skill 前先备份（与 MCP 配置同规矩），用户改过的 guardvet Skill 不再永久丢失。用法不变。
- Fix five fake-ready / fake-success bugs: (1) `guardvet doctor` only checked that tool files exist and read the first `--version` line without looking at the exit code, so completely broken tools (missing shared library exiting 3, corrupt file that cannot start) still reported `[ok]` "all tools ready" with exit 0, the error line posing as the version; a coursevet script without python3 also reported ready. Now a non-zero `--version` exit, death by signal, failure to start, no output, a hang, or coursevet without python3 is reported `[bad!]` with a reinstall command, `doctor --json` carries `broken`/`broken_reason` plus a top-level `broken` count, and doctor exits 1; MCP `doctor` matches. (2) `guardvet audit` hashed each file only before checking it, so swapping the file mid-check could bind a pass to bytes that were never checked (TOCTOU); the hash is now recomputed after the tool runs and a mismatch records `error` and voids the result. (3) If the evidence ledger was deleted/cleared/truncated/replaced during the check, strict previously started a new chain silently and reported pass, history vanishing without a trace; appending now reconciles against the precheck head (concurrent legitimate appends only extend the chain and still pass), refuses on mismatch with the gate failing, and does not recreate a deleted ledger to hide the deletion. (4) An MCP request line that is not valid UTF-8 was lossy-converted — GBK bytes inside a string value silently became U+FFFD — and then executed, checking the wrong file; it now returns a parse error without executing and the server keeps answering. If writing a response fails (client disconnected), the server exits instead of running further side-effecting calls unwatched. (5) When the MCP config target of `install` was a broken symlink (or not a regular file, or blocked by a regular file in its parent path), the preview called it a "new config file", the Skill was written first and the MCP write then failed, leaving a half-install; both targets are now prechecked before anything is written and the whole install is refused untouched. `uninstall` backs up the Skill before deleting it (same rule as the MCP config), so a user-edited guardvet Skill is no longer lost forever. Usage is unchanged.

## v0.5.17 — 2027-01-02

- 修复四处「静默吞/误认」：① `guardvet audit` 工具输出超过 200000 字节捕获上限时此前静默截断，报告与证据账本里的 `output_sha256` 只是已捕获部分的哈希却冒充全量输出哈希、无任何标记。现在条目带 `output_truncated:true/false` 明示，strict 门禁按证据不完整不通过；旧账本无此字段仍可 `--verify-evidence` 复核。② MCP 类型化 `file` 参数以 `-` 开头（如文件名就叫 `--help`/`-h`/`--fix`）此前被底层工具或 `check_csv` 的 `--fix` 路由当开关吞掉，文件没查却回 `[exit 0]`/`isError:false`；现在加 `./` 前缀按路径转发，`file:"-"` 明确报错退出 2。`guardvet audit -- -dash.zip` 分发同理加 `./`。③ 卸载 Skill 的身份判定只认 frontmatter 顶层 `name:`：此前嵌套 `metadata.name: guardvet`（或块标量里的同名行）会被误认，顶层名字明明是用户自己的 Skill 也被无备份删除；frontmatter 未闭合或顶层 name 重复时判不出身份、保留文件。④ Codex `config.toml` 引号键里的 `\uXXXX`/`\UXXXXXXXX` 转义此前不解码，`["mcp_servers"."\u0067uardvet"]`（等价于 `[mcp_servers.guardvet]`）认不出已有段，安装再追加一份重复表把整个配置写坏还报成功、卸载报无条目；现在真解码，非法转义拒绝且不动文件。用法不变。
- Fix four silent-swallow/misidentification bugs: (1) `guardvet audit` silently truncated tool output at the 200000-byte capture cap, so `output_sha256` in the report and evidence ledger hashed only the captured part while posing as a full-output hash, with no marker. Entries now carry `output_truncated:true/false`, and the strict gate fails on truncated output as incomplete evidence; old ledgers without the field still verify. (2) An MCP typed `file` argument starting with `-` (a file literally named `--help`/`-h`/`--fix`) was swallowed as a flag by the underlying tool or the `check_csv` `--fix` route, returning `[exit 0]`/`isError:false` without checking anything; it is now forwarded with a `./` prefix as a path, and `file:"-"` is refused with exit 2. `guardvet audit -- -dash.zip` dispatch gets the same `./` treatment. (3) Skill uninstall identity now reads only the top-level frontmatter `name:` — a nested `metadata.name: guardvet` (or the same line inside a block scalar) was previously mistaken for the skill name and the user's own `SKILL.md` deleted with no backup; unclosed frontmatter or a duplicate top-level name now means identity unknown and the file is kept. (4) `\uXXXX`/`\UXXXXXXXX` escapes in quoted Codex `config.toml` keys were not decoded, so `["mcp_servers"."\u0067uardvet"]` (equivalent to `[mcp_servers.guardvet]`) was not recognized: install appended a duplicate table, corrupting the whole config while reporting success, and uninstall reported no entry. Escapes are now decoded and invalid escapes refused with the file untouched. Usage is unchanged.

## v0.5.16 — 2027-01-02

- 修复 `guardvet audit` 带值选项吞开关：`--evidence --json <文件>` 此前把 `--json` 当账本路径、真在当前目录建出名为 `--json` 的账本文件，`--json` 本身还被吞没；`--verify-evidence --expect-head <head>` 同理错位。现在 `--evidence`/`--verify-evidence` 的值缺失或以 `-` 开头一律报错退出 2、不执行任何检查，账本文件名真以 `-` 开头时写 `./-名字`。顺带修扩展名分发：无点文件名（如就叫 `zip`/`csv`）和纯隐藏名（`.zip`）此前按名字本身被误分发给 unpackvet/mojivet，现在按标准扩展名语义如实标 `skipped`（skipped 不算通过），目录名里的点（`a.zip/b`）也不再冒充扩展名。用法不变：`guardvet audit --policy strict --evidence ledger.jsonl <文件...>`。
- Fix `guardvet audit` value options swallowing the next flag: `--evidence --json <file>` previously took `--json` as the ledger path, really creating a ledger file named `--json` in the current directory and swallowing the flag itself; `--verify-evidence --expect-head <head>` shifted the same way. A missing `--evidence`/`--verify-evidence` value or one starting with `-` is now refused with exit 2 and nothing is checked; write `./-name` for a ledger file really starting with `-`. Also fixed extension dispatch: a dotless filename (literally named `zip`/`csv`) or a pure dotfile (`.zip`) was dispatched to unpackvet/mojivet by its name alone; it is now honestly `skipped` (skipped never passes) under standard extension semantics, and a dot in a directory name (`a.zip/b`) no longer poses as an extension. Usage is unchanged: `guardvet audit --policy strict --evidence ledger.jsonl <files...>`.

## v0.5.15 — 2027-01-02

- 修复非 UTF-8 参数让进程崩溃：此前入口用 `env::args()`，参数里只要有非 UTF-8 字节（如 Linux 上 GBK 编码的旧文件名 `guardvet check archive <GBK名>.zip`）就 panic、本包 panic=abort 直接崩溃退出 134，检查根本没跑。现在参数全程按原始字节（OsString）处理：转发子命令（check/ingest/receipt/probe/ctx/make/audit allow/course）把非 UTF-8 参数原样交给底层工具、退出码照常透传；内部命令 `audit`/`install`/`uninstall` 收到非 UTF-8 参数时明确报错退出 2 并给出改法（单文件用 check 转发或先改名），不崩溃、不假装执行；未知非 UTF-8 子命令同样退出 2。顺带统一严格参数规矩：`--help`/`--version` 带多余参数（如 `guardvet --version bogus`）此前静默忽略还退出 0，现在与 doctor/mcp 一样报错退出 2。用法：`guardvet check archive <任意字节文件名>` 直接可用，无需改名。
- Fix a crash on non-UTF-8 arguments: the entry point used `env::args()`, so any non-UTF-8 byte in an argument (e.g. a GBK-encoded legacy filename, `guardvet check archive <GBK-name>.zip` on Linux) panicked and, with panic=abort, crashed with exit 134 before any check ran. Arguments are now handled as original bytes (OsString) end to end: forwarding subcommands (check/ingest/receipt/probe/ctx/make/audit allow/course) pass non-UTF-8 arguments to the underlying tool verbatim with exit codes unchanged; internal commands (`audit`/`install`/`uninstall`) refuse a non-UTF-8 argument with exit 2 and a remedy (forward a single file via check, or rename first) instead of crashing or pretending to run; an unknown non-UTF-8 subcommand also exits 2. Also unified strict-argument handling: extra arguments after `--help`/`--version` (e.g. `guardvet --version bogus`), previously silently ignored with exit 0, now error with exit 2 like doctor/mcp. Usage: `guardvet check archive <any-byte filename>` just works, no rename needed.

## v0.5.14 — 2027-01-01

- 修复 v0.5.13 新增的管道关闭回归测试在 Windows 上无法启动：4000 个文件参数超过 Windows 命令行长度上限，CI 三平台中的 Windows 红、GitHub Release 因此没发出来（crates.io 的 v0.5.13 已发布，功能代码无误）。测试改为 600 个长文件名，报告仍超过管道缓冲、参数总长在上限内。本版功能与 v0.5.13 相同，只修测试。
- Fix the pipe-close regression test added in v0.5.13 failing to even spawn on Windows: 4000 file arguments exceeded the Windows command-line length limit, turning Windows CI red and blocking the GitHub Release (crates.io v0.5.13 was already published; the shipped code was fine). The test now uses 600 long filenames — the report still exceeds the pipe buffer while total argument length stays within the limit. Functionally identical to v0.5.13; test-only fix.

## v0.5.13 — 2027-01-01

- 修复输出管道提前关闭时的崩溃：`guardvet doctor | head -1`、agent 只读首行就关掉 stdout 等场景下，此前 println! 写已关闭管道触发 panic、本包 panic=abort 直接崩溃退出 134 并打印 panic 信息。现在全部输出改走忽略写错误的宏：管道被关安静结束，退出码仍是命令本身的语义码（如 doctor 有缺失仍退出 1）。顺带修正 `guardvet check`/`guardvet make` 缺或写错二级子命令时误报「未知子命令 `check`」——现在直接给用法（check archive|office|svg|csv、make diorama|poster），退出码仍为 2。
- Fix a crash when the output pipe closes early: `guardvet doctor | head -1`, or an agent that reads the first line and closes stdout, previously made println! panic on the closed pipe and, with panic=abort, crash with exit 134 and a panic message. All output now goes through macros that ignore write errors: a closed pipe ends quietly and the exit code stays the command's own (e.g. doctor with missing tools still exits 1). Also, `guardvet check` / `guardvet make` with a missing or wrong second-level subcommand no longer misleadingly reports "unknown subcommand `check`"; it prints the usage line (check archive|office|svg|csv, make diorama|poster), still exit 2.

## v0.5.12 — 2027-01-01

- 路由表同步 unpackvet v0.5.10 的 bzip2 支持：`guardvet audit` 按扩展名分发新增 `bz2`/`tbz2`（含 `.tar.bz2`）→ unpackvet。此前这类文件在 audit 里被标 `skipped` 不检查（skipped 本就不算通过，但明明底层工具已能查却漏检）；现在与 zip/tar/gz/tgz 一样真正分发检查，工具缺失仍标 missing 并带安装命令。`guardvet check archive` 本就原样转发、不受影响。桌面 App 内置引擎仍不支持 bzip2，拖入 .bz2 仍如实显示未知类型，完整检查用 CLI。
- Routing table synced with unpackvet v0.5.10 bzip2 support: `guardvet audit` dispatch now routes `bz2`/`tbz2` (including `.tar.bz2`) to unpackvet. Previously such files were marked `skipped` in audit and never checked (skipped never counted as pass, but the underlying tool could already check them); now they are really dispatched like zip/tar/gz/tgz, and a missing tool still reports missing with install commands. `guardvet check archive` already forwarded verbatim and is unaffected. The desktop app's built-in engine still does not support bzip2 — dropping a .bz2 there still honestly shows unknown type; use the CLI for the full check.

## v0.5.11 — 2027-01-01

- 修复 #4 最后一项（截断/删尾条不可检出）：证据账本追加报告与 `--verify-evidence` 复核输出现在都带最新一条的 `head`，复核可加 `--expect-head <64位head>` 与锚定在账本之外的 head 比对——此前文档只说「把 head 锚定到账本之外再比对」，但工具既不输出 head、也没有比对入口，删尾条后剩下的链自洽、复核照样报完整。现在 head 不一致（截断/删尾条/整本替换）明确报错退出 1 并同时给出实际与期望 head；`--expect-head` 格式不对（非 64 位小写十六进制）、没配 `--verify-evidence`、重复给出都报错退出 2，不静默忽略。至此 #4 全部子项修完。注意：锚定仍需用户把 head 存到账本之外（提交进 git 或另处存证），工具不替用户保管锚点。
- Fix the last #4 item (truncation/tail deletion was undetectable): append reports and `--verify-evidence` output now print the latest record's `head`, and verification accepts `--expect-head <64-char head>` to compare against a head anchored outside the ledger. Previously the docs said to anchor the head externally and compare, but the tool neither printed the head nor offered a comparison entry point, so a truncated ledger still verified as intact. A mismatch (truncation, tail deletion, whole-ledger replacement) now fails with exit 1 showing both actual and expected heads; a malformed `--expect-head`, one given without `--verify-evidence`, or a duplicate is refused with exit 2 instead of being silently ignored. This completes all #4 items. Note: anchoring still means storing the head outside the ledger yourself (commit it to git or keep it elsewhere); the tool does not custody the anchor.

## v0.5.10 — 2026-12-31

- 修复 #2 剩余项（Codex TOML 子串匹配）：`install codex`/`uninstall codex` 合并 `~/.codex/config.toml` 改为按行识别表头。此前注释或字符串里出现 `[mcp_servers.guardvet]` 字面量会被当成真段替换/删除（删用户注释行还报完成），带空格/引号的表头 `[ mcp_servers . guardvet ]` 认不出会再追加一份重复表（坏 TOML），坏 TOML 也照样报成功。现在：注释/字符串/多行字符串/数组里的字面量不误认；带空格/引号表头认出并整段替换；子表 `[mcp_servers.guardvet.env]` 合并时保留、卸载时与主段一起删；重复表头、点式键/内联表定义 guardvet（`mcp_servers.guardvet = {...}`、`[mcp_servers]` 下 `guardvet.command = ...`、`mcp_servers = {...}` 内联表不可扩展）、表头残缺、无 `=` 的行、括号不平衡、字符串未闭合一律拒绝且不动任何文件，报错明说请手动处理。只校验结构骨架，不冒充完整 TOML 解析器。至此 #2 全部子项修完。
- Fix the remaining #2 item (Codex TOML substring matching): `install codex`/`uninstall codex` now merge `~/.codex/config.toml` by recognizing table headers line by line. Previously a `[mcp_servers.guardvet]` literal inside a comment or string was treated as the real table and replaced/deleted (deleting user comment lines while reporting success), a spaced/quoted header like `[ mcp_servers . guardvet ]` was not recognized so a duplicate table was appended (invalid TOML), and malformed TOML still reported success. Now literals in comments, strings, multiline strings and arrays are never mistaken for the table; spaced/quoted headers are recognized and replaced in place; subtables like `[mcp_servers.guardvet.env]` are kept on merge and removed together with the main table on uninstall; duplicate headers, dotted-key/inline-table guardvet definitions (`mcp_servers.guardvet = {...}`, `guardvet.command = ...` under `[mcp_servers]`, a non-extensible `mcp_servers = {...}` inline table), malformed headers, lines without `=`, unbalanced brackets and unterminated strings are all refused with the file untouched and an explicit message. Only the structural skeleton is validated; this is not a full TOML parser. This completes all #2 items.

## v0.5.9 — 2026-12-31

- 修复 #3 最后一项（MCP `[exit N]` 一致性）：全部 15 个 MCP 工具的结果文本现在统一以 `[exit N]` 结尾，此前只有转发外部工具的路径带，`doctor`/`image_guide`/`audit_files`、工具缺失、参数错误等路径不带，与 docs/mcp.md 宣称不符、agent 要两套解析。N 与对应 CLI 子命令退出码一致：doctor 缺工具 `[exit 1]`、参数错 `[exit 2]`、工具缺失（含 coursevet Skill/python 缺失）`[exit 127]`、audit 原样透传其退出码。`doctor --json`/`audit --json` 经 MCP 返回时 JSON 后同样跟 `[exit N]`（与转发工具 `--json` 既有行为一致），CLI 的 `--json` 输出不变、仍是纯 JSON。至此 #3 全部子项修完。
- Fix the last #3 item (MCP `[exit N]` consistency): every one of the 15 MCP tools now ends its result text with `[exit N]`. Previously only forwarded-tool paths carried it; `doctor`/`image_guide`/`audit_files`, missing-tool and bad-argument paths did not, contradicting docs/mcp.md and forcing agents to parse two ways. N matches the corresponding CLI exit code: doctor with missing tools `[exit 1]`, bad arguments `[exit 2]`, missing tool (including the coursevet Skill / python) `[exit 127]`, audit passes its code through verbatim. `doctor --json`/`audit --json` via MCP likewise carry `[exit N]` after the JSON (same as forwarded tools with `--json` already did); CLI `--json` output is unchanged pure JSON. This completes all #3 items.

## v0.5.8 — 2026-12-31

- 修复 #3 剩余子项（MCP/audit 子进程无超时）：MCP 工具调用与 `audit` 分发跑外部工具现在带 300 秒超时（环境变量 `GUARDVET_TOOL_TIMEOUT_SECS` 可调，1–86400 的整数，非法值回默认、不允许关掉超时）。此前工具挂死会让 MCP 服务器与 audit 门禁无限等。超时杀掉直接子进程：MCP 返回已捕获输出 + 超时说明 + `[exit 124]`、`isError=true`，后续请求照答；audit 记 `error`/`exit 124`，门禁不通过。只杀直接子进程、不杀进程组，后代可能仍在运行，说明里明示。工具已退出但孙进程仍占输出管道时，此前会无限等读线程；现在 2 秒宽限后返回已捕获输出并明示可能不完整（MCP `isError=true`，audit 退出码如实保留但状态记 `error` 不算 pass）。直接转发子命令不设超时，参数与退出码仍原样透传。#3 仍剩 doctor/image_guide/audit_files 与工具缺失路径的 `[exit N]` 文档一致性一项。
- Fix the remaining #3 item (no timeout on MCP/audit subprocesses): tool runs via MCP and `audit` dispatch now time out after 300s (`GUARDVET_TOOL_TIMEOUT_SECS`, an integer 1–86400; invalid values fall back to the default and the timeout cannot be disabled). Previously a hung tool hung the MCP server and the audit gate forever. On timeout the direct child is killed: MCP returns captured output plus a timeout note and `[exit 124]` with `isError=true`, and later requests are still answered; audit records `error`/`exit 124` and the gate fails. Only the direct child is killed, not the process group — descendants may still run, and the note says so. If a grandchild still holds the output pipe after the tool exits, guardvet now returns captured output after a 2s grace and marks it possibly incomplete (MCP `isError=true`; audit keeps the real exit code but records `error`, never pass) instead of waiting forever. Direct subcommand forwarding has no timeout and still passes arguments and exit codes through verbatim. One #3 item remains: `[exit N]` documentation consistency for doctor/image_guide/audit_files and missing-tool paths.

## v0.5.7 — 2026-12-31

- 修复 #4 剩余子项（audit 参数严格化）：重复 `--policy`/`--evidence`/`--verify-evidence` 一律报错退出 2——此前后者覆盖前者，`--policy strict --policy report-only` 能把严格门禁静默降级成只报告还退出 0，重复 `--evidence` 能中途换账本。`--verify-evidence` 改为独立模式：与文件/`--policy`/`--evidence`/`--json` 同给报错拒绝，此前文件被静默忽略、看似审了文件其实只复核了账本。audit 报告里工具缺失（missing）现在带与路由子命令相同的中文一键安装命令（curl/cargo/Release 三选一），此前只报「工具未安装」让用户自己找装法。#4 仅剩截断/删尾条不可检出一项，已文档明示需外部锚定 head。
- Fix the remaining #4 items (audit argument strictness): duplicate `--policy`/`--evidence`/`--verify-evidence` are now refused with exit 2 — previously the later value silently overrode the earlier one, so `--policy strict --policy report-only` downgraded the strict gate to report-only and still exited 0, and a repeated `--evidence` swapped the ledger mid-command. `--verify-evidence` is now a standalone mode: combining it with files/`--policy`/`--evidence`/`--json` is refused instead of silently ignoring the files. A missing tool in the audit report now carries the same one-line install commands as the routing subcommands instead of just "tool not installed". The only #4 item left is truncation/tail-deletion being undetectable, already documented as needing an externally anchored head.

## v0.5.6 — 2026-12-30

- 修复 #4 核心项（audit 证据账本）：追加证据现在持排他文件锁，锁内复核全本、取 head 作 prev、整行一次写完并 sync——此前 40 进程并发 strict 审计会写出同 prev 甚至粘行、账本整本断链，部分进程还报通过；锁等待 30 秒超时明确报错退出，绝不无锁硬写。`--verify-evidence` 改真 JSON 严格解析：逐行校验字段集合恰为预期、format 值、prev/hash 链连续与字段类型，额外/重复键、改 format、非 JSON 行一律拒绝，合法 JSON 加空格可过（此前靠子串提取，改 format/插键都能判完整、加空格反被拒）。空账本复核非 0 退出；strict 在已存在但为空的账本上拒绝起新链（可能被清空/截断，删掉空文件才算新链），账本文件不存在才是新链。`--evidence` 拒绝非普通文件（/dev/null、FIFO、目录，含符号链接指向非普通文件，此前 /dev/null 报「证据已追加」退出 0、FIFO 挂死），拒绝账本与被审文件为同一文件（含符号链接/硬链接，此前检查后改被审文件）；被审文件本身是非普通文件也不再打开哈希。文档明示：哈希链防中间篡改、不防截断/整本替换，建议把最新一条 hash（head）锚定到账本之外。因使用标准库文件锁，rust-version 升至 1.89。#4 其余子项（重复 --policy、--verify-evidence 与文件同给、工具缺失 audit 安装命令）仍在 #4 跟踪，本版未动。
- Fix the core of #4 (audit evidence ledger): appending evidence now holds an exclusive file lock; inside the lock the whole ledger is re-verified, the head becomes prev, and the record is written in one write plus sync — previously 40 concurrent strict audits produced duplicate prev values and glued lines, bricking the chain while some processes still reported success; lock waits time out after 30s with an explicit error, never an unlocked write. `--verify-evidence` is now strict JSON parsing: each line's exact field set, format value, prev/hash chain continuity and field types are checked; extra/duplicate keys, a changed format and non-JSON lines are rejected, while legal JSON with added whitespace passes (previously substring extraction let format changes and inserted keys pass and rejected spaced JSON). An empty ledger fails verification; strict refuses to start a new chain on an existing empty ledger (possibly cleared/truncated — delete the empty file to start fresh); only a nonexistent ledger is a new chain. `--evidence` refuses non-regular files (/dev/null, FIFO, directory, including symlinks to them — previously /dev/null reported "evidence appended" with exit 0 and a FIFO hung) and refuses a ledger that is the same file as an audited file (including via symlink/hardlink); non-regular audited files are no longer opened for hashing either. Docs now state plainly: the hash chain detects tampering in the middle, not truncation or whole-ledger replacement — anchor the latest hash (head) outside the ledger. rust-version rises to 1.89 for the standard-library file lock. The remaining #4 items (duplicate --policy, --verify-evidence combined with files, install commands for missing tools in audit) are still tracked in #4 and unchanged in this release.

## v0.5.5 — 2026-12-30

- 修复 #3（MCP 信封严格化）：无 `id` 的通知永不执行、永不回复——此前无 id 的 `tools/call` 会真跑工具并回 `id:null`，有副作用的调用可被通知触发。`params` 层未知/重复键（如把 `arguments` 拼成 `argument`）回协议错误 `-32602` 且不执行，`_meta` 正常放行；`tools/list` 收到伪造 `cursor` 回 `-32602`，不再假装第一页；未知工具回 `-32602`（工具真跑了但失败仍是 `isError`）。顶层非对象、重复键、`id` 不是字符串/数字、缺 `jsonrpc:"2.0"` 回 `-32600` 不执行；带 id 的 `notifications/*` 回 `-32601`，不再让客户端干等。
- 修复 #2 的 JSON 部分：数字改为原始词素逐字保存，大整数/高精度小数（如 `9007199254740993`）在 MCP `id` 回显与 `install`/`uninstall` 合并用户配置时都不再经 f64 被改写。`install`/`uninstall` 合并 JSON 配置时，任一层级含重复键的配置一律拒绝且不动任何文件（主流解析器取最后一个键，只改第一个会报完成却不生效）。非法 JSON 严格拒绝：`01`/`+2`/`.5`/`1.`、孤代理 `\ud800`、字符串内未转义控制字符都不再被当合法配置改写。Codex TOML 子串匹配问题仍在 #2 跟踪，本版未动。
- Fix #3 (MCP envelope): notifications without an `id` are never executed and never answered — previously an id-less `tools/call` really ran the tool and replied `id:null`. Unknown/duplicate `params` keys return `-32602` without running anything (`_meta` still allowed); a forged `tools/list` cursor returns `-32602`; unknown tools return `-32602` (a tool that ran and failed is still `isError`). Non-object top level, duplicate keys, a non-string/number `id`, or a missing `jsonrpc:"2.0"` return `-32600`; `notifications/*` with an id returns `-32601`.
- Fix the JSON part of #2: numbers are kept as their original literal, so big integers / high-precision decimals survive MCP id echo and install/uninstall config merges verbatim instead of being rewritten through f64. Configs containing duplicate keys at any level are refused untouched. Invalid JSON (`01`, `+2`, `.5`, `1.`, lone surrogates, raw control characters in strings) is rejected. The Codex TOML substring-matching part of #2 is still open and unchanged in this release.

## v0.5.4 — 2026-12-30

- 修复：`guardvet uninstall` 现在真正尊重 `--dry-run`/`--skill-only`/`--mcp-only`。此前这些开关被解析后丢弃：`uninstall claude --dry-run --yes` 以为在预览、实际把 Skill 和 MCP 条目都删了，`--skill-only` 也连 MCP 一起删。现在 `--dry-run` 只预览不删任何文件，`--skill-only` 只删 Skill、`--mcp-only` 只删 MCP 条目。`--skill-only` 与 `--mcp-only` 同给（install/uninstall 都）是用法错误退出 2，不再什么都不做却报「完成」；`uninstall --list` 与 `--list` 带目标/其它开关同样报用法错误，不静默吞参数。卸载 Skill 只删自己装的 `SKILL.md`（身份认 frontmatter 精确 `name: guardvet`，不认正文子串），用户放进 Skill 目录的其它文件保留并明示。备份文件同秒连装不再互相覆盖（已存在加序号后缀），原始配置备份不会被已合并配置顶掉。新增回归测试覆盖以上全部。
- Fix: `guardvet uninstall` now actually honors `--dry-run`/`--skill-only`/`--mcp-only`. Previously the flags were parsed then dropped: `uninstall claude --dry-run --yes` deleted the Skill and the MCP entry while the user believed it was a preview, and `--skill-only` removed the MCP entry too. Now `--dry-run` deletes nothing, `--skill-only` removes only the Skill and `--mcp-only` only the MCP entry. Giving both `--skill-only` and `--mcp-only` (install or uninstall) is a usage error (exit 2) instead of doing nothing and reporting success; `uninstall --list` and `--list` with a target or other flags are usage errors too. Uninstall removes only its own `SKILL.md` (identity is the exact frontmatter `name: guardvet`, not a body substring) and keeps other files the user put in the skill dir. Same-second reinstalls no longer overwrite the previous config backup (a numeric suffix is added).

## v0.5.3 — 2026-12-30

- 修复：MCP 的 `doctor` 与 `image_guide` 不再静默吞掉 `args`，与 CLI 同规矩。此前 `image_guide` 传 `["bogus"]` 也报成功、`["meta"]` 回两段链接，`doctor` 传 `["--jsoon"]` 悄悄退化成文本报告。现在 `image_guide` 的 `["meta"]`/`["batch"]` 只回对应一段、未知子命令或多余参数明确报错；`doctor` 只认无参数或 `["--json"]`（返回与 CLI `doctor --json` 相同的 JSON 结构，文本报告也带上各工具版本），未知参数报错不执行。CLI 与 MCP 共用同一份 image 说明与 doctor JSON 生成，文案不再两处漂移。新增 MCP 严格参数回归测试。
- Fix: the MCP `doctor` and `image_guide` tools no longer silently swallow `args`; they follow the same rules as the CLI. Previously `image_guide` with `["bogus"]` still reported success and `["meta"]` returned both sections, and `doctor` with `["--jsoon"]` quietly degraded to the text report. Now `["meta"]`/`["batch"]` return only that section and unknown/extra arguments are an explicit error; `doctor` accepts only no args or `["--json"]` (the same JSON structure as CLI `doctor --json`, and the text report now includes tool versions). CLI and MCP share one image-guide text and one doctor-JSON builder so they cannot drift apart.

## v0.5.2 — 2026-12-30

- 修复：`guardvet audit --evidence` 追加到末尾无换行符的已有账本（编辑器/拷贝产出的合法 JSONL）时，先补换行再写新记录。此前新记录直接粘在上一条同一行、账本当场写坏，本次运行却报「证据已追加/全部通过」，随后 `--verify-evidence` 报断链且后续追加全被拒绝，账本砖化。新增回归测试覆盖无末尾换行追加后链完整。文档同步：README（中英）/`docs/mcp.md`/`llms.txt`/路由 Skill 的 MCP 工具清单补齐第 15 个 `audit_files` 并把计数 14 改 15；`probe` 子命令表补 `bench`。
- Fix: `guardvet audit --evidence` now inserts the missing newline before appending to an existing ledger that does not end with one (valid JSONL from editors/copies). Previously the new record was glued onto the previous line, corrupting the ledger while the run still reported success; verification then reported a broken chain and all later appends were refused. Docs sync: the MCP tool lists in both READMEs, `docs/mcp.md`, `llms.txt` and the routing Skill now include the 15th tool `audit_files` (count 14 -> 15), and the `probe` row lists `bench`.

## v0.5.1 — 2026-12-30

- 修复 #1：`guardvet audit --evidence` 追加前先复核已有账本哈希链——链已断/格式坏/读不了时拒绝追加、门禁不通过（退出码 1/3），不再把新证据接到不可信的链上还报「全部通过」；账本不存在或为空按新链处理。文件哈希改为流式 SHA-256 去掉 64MiB 上限，证据里始终是被审文件全量哈希；strict 下哈希缺失（文件读不了）算不完整、不通过。空账本 `--verify-evidence` 明示「为空：0 条（尚无证据）」。路由 Skill 补 `guardvet audit` 行与 MCP `audit_files`。
- Fix #1: `guardvet audit --evidence` now verifies the existing ledger chain before appending — a broken/malformed/unreadable ledger refuses the append and fails the gate (exit 1/3) instead of chaining new evidence onto an untrusted ledger and reporting all-pass; a missing or empty ledger starts a new chain. File hashing is now streaming SHA-256 with no 64MiB cap, so evidence always carries the full file hash; under strict a missing hash (unreadable file) is incomplete and fails. `--verify-evidence` on an empty ledger says so explicitly. Routing Skill gains the `guardvet audit` row and MCP `audit_files`.

## v0.5.0 — 2026-12-29

- 新增 guardvet 自有编排 `guardvet audit`：按扩展名把一批文件分发给对应工具（zip/tar/gz/tgz→unpackvet、docx/xlsx/pptx→sendvet、svg→svgvet、csv→mojivet），汇总统一报告（人读/`--json`），策略门禁 `--policy strict|standard|report-only`；工具缺失标 missing、不支持格式标 skipped，都不算通过。`--evidence <账本>` 把每次运行追加进哈希链证据账本 guardvet-evidence/1（文件与工具输出 SHA-256 + 上条哈希），`--verify-evidence` 复核、改任何一条即断链；strict 必须带证据。MCP 新增第 15 个工具 `audit_files`。
- New guardvet-native `guardvet audit`: dispatch a batch of files by extension to the matching tools, one unified report (human/`--json`), policy gate `--policy strict|standard|report-only`; missing tools and unsupported formats are marked missing/skipped and never pass. `--evidence <ledger>` appends each run to a hash-chain evidence ledger (guardvet-evidence/1) verifiable with `--verify-evidence`; strict requires evidence. MCP gains a 15th tool, `audit_files`.

## v0.4.6 — 2026-12-29

- doctor 探版本首行即报：读线程见到版本首行立刻回传、其余输出继续排空丢弃，主线程拿到首行即结束探查。此前要等子进程退出后再等读线程排空完（500ms 宽限），慢机上调度不及时会把已探到的版本误报成未知（CI 时序 flake）；打印版本后挂住的工具也不再拖满 2 秒超时。真挂死（无输出）仍 2 秒超时报未知。
- Doctor's version probe now reports as soon as the first line arrives (the reader keeps draining the rest), instead of waiting for the child to exit plus a 500ms drain grace that slow machines could miss and report a probed version as unknown. A tool that hangs after printing its version no longer stalls doctor; a truly hung tool still times out at 2s with version unknown.

## v0.4.5 — 2026-12-29

- install/uninstall 不再静默冲掉读不了的原配置：MCP 配置文件存在但读不了（非 UTF-8/无权限）时拒绝覆盖、退出 1 且不动任何文件。此前读取失败被当成空文件，原配置被冲掉还宣称「其余配置原样保留」；卸载也在动 Skill 前先算好 MCP 结果，不删一半再报失败。
- MCP 输入严格化：未知/重复参数键明确报错不执行（参数名拼错不再被静默忽略后拿残缺参数跑），工具 schema 声明 `additionalProperties: false`；单条请求行上限 4MiB，超限整行排空回 parse error、后续请求照答，非 UTF-8 输入也不再让服务器退出。
- CLI 未知参数不静默忽略：`doctor --jsoon`/`image meta extra`/`mcp extra` 一律用法错误退出 2。JSON 溢出数字（如 1e999）拒绝解析，不再回写非法 JSON。
- install/uninstall refuse to overwrite an existing-but-unreadable MCP config (previously a read failure was treated as an empty file and the original config was silently replaced). MCP rejects unknown/duplicate argument keys, caps a single request line at 4MiB, and survives non-UTF-8 input. Unknown CLI arguments to doctor/image/mcp exit 2; overflowing JSON numbers are rejected.

## v0.4.4 — 2026-12-29

- MCP 输出有界捕获：工具 stdout/stderr 各保留最多 200KB、其余排空丢弃并明示截断，退出码照常透传。此前无界收集完才截断，工具喷大输出时内存先被撑爆、MCP 服务器跟着崩；只读一条流还会让另一条写满管道堵死子进程。
- doctor 探版本排空管道：`--version` 输出超过管道容量（约 64KB）的工具不再堵死被误判挂死，版本首行如实报出；真挂死的仍 2 秒超时杀掉报未知。
- Bounded MCP capture: stdout/stderr each keep at most 200KB with the rest drained and truncation noted, exit codes still passed through (previously output was collected unbounded before truncating). Doctor's version probe now drains the pipe, so a tool with a very long `--version` output is no longer mistaken for hung.

## v0.4.3 — 2026-12-29

- MCP 协议版本协商：`initialize` 只回真支持的版本（2025-11-25/2025-06-18/2025-03-26/2024-11-05，与 sendvet 同表），客户端报未知/未来版本时回最新支持版，不再原样回显假装支持。
- MCP 参数类型错误明确报错：`file` 非字符串、`args` 非字符串数组、`arguments` 非对象时返回 isError 且不执行任何工具，此前静默丢弃后会拿残缺参数跑（查错文件/漏参数还可能报成功）。
- JSON 解析深度上限 128：深嵌套 MCP 请求或 agent 配置不再靠递归栈溢出崩服务器/安装流程，超限按解析失败处理、后续请求照答。
- MCP protocol negotiation (unknown versions get the latest supported, not an echo), invalid argument types now error without running any tool instead of being silently dropped, and JSON parsing is depth-capped at 128 so deeply nested input cannot crash the server.

## v0.4.2 — 2026-12-29

- doctor 抗挂死：探工具版本加 2 秒超时，PATH 上有挂死/等输入的同名坏二进制时杀掉并报版本未知（工具仍算已装），doctor 与 MCP doctor 不再跟着无限挂。
- MCP 输出截断修崩溃：超长输出按字符边界截断，此前直接按字节切 200000，中文等多字节输出切点落字符中间会 panic 崩掉整个 MCP 服务器。
- doctor no longer hangs on a hung tool binary (2s version-probe timeout, version reported unknown). MCP long-output truncation now cuts on a char boundary instead of panicking on multibyte (e.g. Chinese) output.

## v0.4.1 — 2026-12-28

- 参数透传保真：`--` 之后的参数原样透传给底层工具，其中出现的 `--lang`/`--fix` 不再被 guardvet 吞掉或误判为自身开关；补发的 `--lang` 插到 `--` 之前，不会被底层工具当成文件名。子进程被信号杀死时按 shell 惯例透传 128+信号号（此前笼统报 1）。
- Verbatim passthrough after `--`: a `--lang`/`--fix` there is a positional argument, not a guardvet switch; the forwarded `--lang` is inserted before `--`. Signal-killed children now report 128+signal instead of a generic 1.

## v0.4.0 — 2026-12-28

- 改名：vetkit → guardvet（守验），因 vetkit.dev 已是成熟商业品牌。GitHub 仓库、二进制、crates.io 包、MCP server 名、主 Skill 目录、App 全部同步新名；旧 GitHub 链接自动跳转，crates.io 旧包 vetkit 保留但不再更新。`GUARDVET_HOME` 为新环境变量名，旧 `VETKIT_HOME` 仍兼容。
- Renamed vetkit → guardvet (vetkit.dev is an established commercial brand). Repo, binary, crate, MCP server name, Skill and App all use the new name; old GitHub links redirect and the old crates.io vetkit package stays but is no longer updated. `VETKIT_HOME` remains accepted as a fallback for `GUARDVET_HOME`.

## v0.3.2 — 2026-12-28

- 路由注册表同步：svgvet（>=0.1.1）/ mojivet（>=0.1.2）/ ingestvet（>=0.1.3）/ routeposter（>=0.1.4）已补齐 `--lang zh|en`，vetkit 现在把语言转发给全部 CLI 工具（此前这四个漏转发，`vetkit --lang zh check svg ...` 在英文 locale 下对它们无效）。MCP args 自带 `--lang` 时不重复补，避免对重复参数报错的工具被打挂。
- Registry sync: svgvet/mojivet/ingestvet/routeposter now support `--lang`, so vetkit forwards the language to every CLI tool; MCP calls no longer duplicate a caller-supplied `--lang`.

## v0.3.1 — 2026-12-28

- App 内置安检引擎：压缩包（穿越/链接/双扩展/压缩比）、Office（宏/修订/批注/隐藏表/外部链接/元数据）、SVG（脚本/事件/外链）、CSV（乱码/长数字/公式注入）、技能包（frontmatter/引用/危险指令）拖入即检，本地解析不上传，不装工具也能查核心项；中文报告可视化+一键导出 JSON 报告。完整深度检查仍归各独立工具，报告明示未覆盖范围。
- 一键将主 Skill+MCP 安装进用户指定的 agent app（预览/备份/回滚）。
- App 便捷功能包：自动识别本机 agent app 已装的 Skill/MCP（只读扫描、MCP 只列名称不展示密钥、本地不上传），勾选一键体检（技能包内置安检 + MCP 配置审计：shell 启动/自动下载/明文 http/env 计数），一键修复建议、报告导出、本地更新检查。

# 更新日志 / Changelog

## v0.3.1 — 2026-12-28

- 一键装进 agent app：`vetkit install --list` 探测本机 Claude Code / Codex / Cursor / Windsurf / Gemini CLI；`vetkit install <agent>` 把主 Skill + MCP 配置一键写入用户指定目标（写入前预览、原配置备份 `*.vetkit-bak-*`、非交互无 `--yes` 只预览、坏 JSON 拒绝覆盖、敏感值不回显）；`vetkit uninstall <agent>` 回滚。App 内新增同功能面板（选 agent → 预览 → 一键安装/卸载）。
- One-click install into agent apps: detect Claude Code / Codex / Cursor / Windsurf / Gemini CLI, preview, backup, install Skill + MCP, uninstall to roll back. Same panel in the desktop app.

## v0.2.0 — 2026-12-28

- 全形态入口：可视化 App（Tauri 拖放，中文默认+英文切换，自动识别压缩包/Office/SVG/CSV 分发体检，未签名诚实标注，dmg/setup.exe/deb/AppImage）、主 Skill（`npx skills add xiaoyuzhou21/vetkit`，一个 Skill 调全部工具）、主 MCP 一键接入文档（Claude Code/Codex/Cursor，14 工具，Registry/Glama 备料）、自助下载四入口（App/Skill/MCP/CLI）。
- descfit 已合并为 pipefit describe，表述同步。
- Full-form entry: visual Tauri app, main Skill, main MCP docs, four-way self-serve download.

## [Unreleased]

- 新增规范套件总览 `docs/specs.md` 与 vetkit manifest/1 规范页（`doctor --json` 清单 + 路由/退出码契约）；中英 README 加「规范套件」入口，并修复中文 README 标题粘连。仅文档。
  Spec-suite index + manifest/1 spec page; README (zh/en) gains a Spec suite section. Docs only.

## v0.1.0 — 2026-12-28

首个版本：vet 系工具统一入口。

- 单 Rust 二进制多子命令聚合层：`check archive|office|svg|csv`、
  `audit allow`、`ingest`、`receipt`、`probe`、`ctx`、`course`、
  `make diorama|poster`、`image meta|batch`、`doctor`、`mcp`。
  参数原样转发、退出码透传；工具缺失时给中文一键安装命令（退出码 127），
  诚实标注聚合层不内嵌各工具。
- `vetkit mcp` 单 MCP 服务器（stdio）聚合全部子命令为 14 个工具，
  缺失工具返回错误并附安装命令。
- `vetkit doctor [--json]` 查全部工具安装状态与版本。
- 路由 Skill：`skills/vetkit/SKILL.md`。
- 中文默认、`--lang en` 英文；零依赖、`#![forbid(unsafe_code)]`。
- pipefit 独立不并入，descfit 合并在途不并入，enclofit 硬件玩具分区。

First release: unified entry point for the vet tool family — one CLI,
one MCP server, one routing Skill. Aggregation only; underlying tools
stay independent and missing ones print install commands.
