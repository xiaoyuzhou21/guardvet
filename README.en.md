# guardvet — a safety-check toolbox for agents

![守验 guardvet](assets/guardvet-wordmark-dark.svg)

**Check before you act.** Three flagships guard three gates: [pipefit](https://github.com/xiaoyuzhou21/pipefit) lints Claude Code / Codex skill packs, [unpackvet](https://github.com/xiaoyuzhou21/unpackvet) vets archives before extraction, and [ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub) governs context pollution. Everything else lives behind one entry point — one binary, one MCP server, one routing Skill. Chinese by default, `--lang en` for English. Passing a check is not a safety guarantee; each tool states what it did not check.

> Formerly named vetkit, renamed to guardvet on 2026-12-28 (old GitHub links redirect; the old crates.io vetkit package is no longer updated — use `cargo install guardvet`). Not affiliated with vetkit.dev.

## Get guardvet · four ways in, pick one

1. **Visual app (no terminal)** — drag a file, click a button, get the check; it also auto-detects skills/MCP servers installed in your local agent apps for tick-and-check audits with fix suggestions (read-only local scan, MCP listed by name only, secrets never shown). Go to the [Releases page](https://github.com/xiaoyuzhou21/guardvet/releases) and pick the file for your system from the latest release (installers and CLI packages share one page). **The app is unsigned / not notarized**, so your OS may block the first launch (see the table below) — only download it from this repo's Releases.
2. **Main Skill (routing playbook for agents)** — teaches an agent which check to run when and how to read exit codes: `npx skills add xiaoyuzhou21/guardvet`. The Skill is only the playbook; the checks themselves run through the CLI and the individual tools.
3. **Main MCP (tool interface for agents)** — install the CLI below first, then paste this JSON into your MCP config; one server aggregates every tool: `{"mcpServers":{"guardvet":{"command":"guardvet","args":["mcp"]}}}`
4. **CLI (terminal / scripts / CI)** — one-line script or cargo, then run `guardvet doctor` to see which tools are still missing:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.sh | sh   # macOS / Linux
   cargo install guardvet                                                                    # with a Rust toolchain
   ```

   Windows PowerShell: `irm https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.ps1 | iex`

### Download table: what each file is for

File names are whatever the latest release on the [Releases page](https://github.com/xiaoyuzhou21/guardvet/releases) actually lists:

| File | Platform | What it is / how to use it |
|---|---|---|
| `*.dmg` | macOS | Visual app disk image: open it and drag the app into Applications. Unsigned/not notarized — if the first launch is blocked, right-click the app in Finder → Open |
| `*-setup.exe` | Windows | Visual app installer: double-click and follow the wizard. Unsigned — if SmartScreen blocks it, choose "More info" → "Run anyway" |
| `*.deb` | Debian / Ubuntu | Visual app system package: `sudo apt install ./<file>.deb` |
| `*.AppImage` | Other Linux | Visual app portable bundle: `chmod +x <file>.AppImage`, then run it — no install needed |
| CLI platform archive (`guardvet-*`) | macOS / Linux / Windows | Prebuilt command-line binary: extract it and put `guardvet` on PATH; this is what the one-line script installs |
| `SHA256SUMS.txt` | All | Checksum file: verify downloads were not altered or corrupted with `sha256sum -c SHA256SUMS.txt` (`shasum -a 256 -c` on macOS) |

> Let your AI install it, one sentence: `Install guardvet for me: curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.sh | sh, then run guardvet doctor to see which tools are still missing`

guardvet is an **aggregation layer**, not a bundle: subcommands forward to the independently installed tools, passing arguments and exit codes through verbatim. When a tool is missing, guardvet prints a one-line install command instead of pretending to run. Every tool still installs and works on its own; guardvet is just the unified entry.

## Subcommands

| Subcommand | Forwards to | What it does |
|---|---|---|
| `guardvet check archive <file>` | unpackvet | Vet ZIP/TAR/gzip before extraction |
| `guardvet check office <file>` | sendvet | Check Office files for hidden-data leaks before sending |
| `guardvet check svg <file>` | svgvet | Security + quality vetting for AI-generated SVG |
| `guardvet check csv <file>` | mojivet | Chinese CSV mojibake / long-number / formula-injection check (`--fix --out <new>` to fix) |
| `guardvet audit allow [path]` | allowvet | Audit agent allowlists for silent allows |
| `guardvet audit [--policy strict\|standard\|report-only] [--evidence <ledger>] <files...>` | **guardvet-native** | Unified cross-tool audit: dispatch a batch by extension (archives include .tar.bz2/.tbz2/.bz2), one report, policy gate, hash-chain evidence ledger (`--verify-evidence`; altering any record breaks the chain); missing/skipped never pass, strict requires evidence; the existing ledger is verified before appending (a broken chain refuses the append), and file hashes are full streaming SHA-256 with no size cap; appends hold an exclusive file lock (concurrent runs cannot corrupt the chain), verification is strict JSON parsing (extra/duplicate keys, a changed format, or non-JSON lines are rejected, while legal JSON with added whitespace passes), an empty ledger fails verification and strict will not start a new chain on an existing empty ledger, and non-regular ledgers (/dev/null, FIFO, directory) and ledger == audited file are refused; duplicate `--policy`/`--evidence` are refused (a later value cannot silently downgrade strict or swap the ledger), `--verify-evidence` is a standalone mode that cannot be combined with files, and a missing tool in the report carries its one-line install command. **The hash chain detects tampering in the middle; it does not prevent truncation or whole-ledger replacement** — anchor the latest record's hash (head, printed by both append and `--verify-evidence`) outside the ledger (commit it to git or store it elsewhere), then compare at verify time with `guardvet audit --verify-evidence <ledger> --expect-head <head>`; a mismatch (truncation, tail deletion, whole-ledger replacement) exits non-zero, and a malformed `--expect-head`, one given without `--verify-evidence`, or a duplicate is refused with exit 2; a `--evidence`/`--verify-evidence` value starting with `-` is refused (the next flag is never swallowed as a path — write `./-name` for a file really starting with `-`), a dotless filename (literally named `zip`) has no extension and is honestly skipped, not dispatched, and tool output truncated at the 200000-byte capture cap is marked `output_truncated:true` in the report/ledger (`output_sha256` then covers only the captured part), which fails the strict gate as incomplete evidence; old ledgers without the field still verify |
| `guardvet ingest pack\|verify\|...` | ingestvet | Deterministic pack + receipt before feeding files to an agent |
| `guardvet receipt seal\|verify\|...` | receiptvet | Deterministic receipt ledger (receipt/1) + taint authorization (taint/1) |
| `guardvet probe run\|batch\|bench\|doctor` | probevet | Bounded parallel command runner |
| `guardvet ctx assert\|query\|scan\|...` | ctxscrub | Context governance ledger |
| `guardvet course stoploss\|gate\|...` | coursevet | Course-check Skill script |
| `guardvet make diorama` | dioramafit | Seeded miniature island GLB + preview |
| `guardvet make poster <file.gpx>` | routeposter | GPX vertical animated SVG poster |
| `guardvet image meta\|batch` | metamop / dragpic-studio | Image web tools (no CLI; prints where to get them) |
| `guardvet doctor [--json]` | — | Installation status of every tool; a present-but-broken tool (`--version` exits non-zero / cannot start / prints nothing / hangs, or the coursevet script lacks python3) is reported `[bad!]` with a non-zero exit and `broken`/`broken_reason` in JSON — never fake-ready |
| `guardvet install --list` | — | detect local agent apps (Claude Code/Codex/Cursor/Windsurf/Gemini) |
| `guardvet install <agent> [--yes]` | — | one-click install Skill+MCP into an agent (preview/backup/uninstall); config merges are strictly checked: duplicate JSON keys and malformed/duplicate Codex TOML table headers or dotted-key guardvet definitions are refused untouched, and header literals inside comments/strings are never mistaken for the real table |
| `guardvet uninstall <agent> [--skill-only|--mcp-only] [--dry-run] [--yes]` | — | remove guardvet from an agent (rollback) |
| `guardvet mcp` | — | Single MCP server over stdio, all subcommands as tools |

All arguments except `--lang zh|en` (any position before `--`, default Chinese; the language is forwarded to every CLI tool, coursevet Skill excepted) pass through verbatim, and everything after `--` is passed to the underlying tool untouched; see each tool's own `--help` for its flags and exit codes. Exit codes are the target tool's own; 127 = tool not installed, 2 = usage error, `doctor` exits 1 when something is missing or broken. Closing the output pipe early (e.g. `guardvet doctor | head -1`) no longer crashes; the exit code stays the command's own. Non-UTF-8 arguments (e.g. GBK-byte filenames) no longer crash the process: forwarding subcommands pass the original bytes to the underlying tool verbatim, while internal commands (`audit`/`install`/`uninstall`) refuse a non-UTF-8 argument with exit 2 instead of pretending to run. Extra arguments after `--help`/`--version` are likewise refused with exit 2, not silently ignored.

Flagships keep their own repos: [pipefit](https://github.com/xiaoyuzhou21/pipefit) (all-in mainline; descfit merged into pipefit describe), [unpackvet](https://github.com/xiaoyuzhou21/unpackvet), [ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub) — also reachable via guardvet subcommands. enclofit is a hardware toy, cut off from this brand. sendvet / allowvet are in maintenance mode, still usable.

## Install

macOS / Linux (downloads the Release binary, verifies SHA256, installs to `~/.local/bin`, no sudo, no telemetry):

```sh
curl -fsSL https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.sh | sh
```

Windows PowerShell:

```powershell
irm https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/install.ps1 | iex
```

With a Rust toolchain: `cargo install guardvet`. Or grab a prebuilt binary from [Releases](https://github.com/xiaoyuzhou21/guardvet/releases), verify `SHA256SUMS.txt`, and put `guardvet` on PATH.

Then run `guardvet doctor`.

## MCP

```json
{
  "mcpServers": {
    "guardvet": { "command": "guardvet", "args": ["mcp"] }
  }
}
```

Tools mirror the subcommands: `check_archive`, `check_office`, `check_svg`, `check_csv`, `audit_allow`, `audit_files`, `ingest`, `receipt`, `probe`, `ctx`, `course`, `make_diorama`, `make_poster`, `doctor`, `image_guide`. Check tools take a `file` path; others take an `args` array passed through verbatim. A missing underlying tool returns an error with its install command — never a fake pass. Tools run via MCP or `audit` have a 300s timeout (`GUARDVET_TOOL_TIMEOUT_SECS`, 1–86400): on timeout the direct child is killed and `[exit 124]` is reported (audit records an error), so a hung tool cannot hang the server or the gate; if a descendant still holds the output pipe after the tool exits, the captured output is returned and marked possibly incomplete. Direct subcommand forwarding has no timeout and passes arguments and exit codes through verbatim.

## Skill

[`skills/guardvet/SKILL.md`](skills/guardvet/SKILL.md) is the routing playbook for agents: which subcommand for which situation, how to read exit codes, what to do when a tool is missing. Install it with `npx skills add xiaoyuzhou21/guardvet`, or drop it into your agent's skills directory by hand.

## Badge

Projects checked with guardvet may show (it means a check was run, not a safety certification):

```markdown
[![guardvet checked](https://raw.githubusercontent.com/xiaoyuzhou21/guardvet/main/assets/badge-guardvet-checked.svg)](https://github.com/xiaoyuzhou21/guardvet)
```

## Honest limits

- guardvet embeds no checking logic; check quality is each tool's own. guardvet guarantees routing, exit-code pass-through, and missing-tool guidance.
- The `image` group is web tools (local-only); guardvet only points to them.
- `course` is a Skill script (Python 3.9+); guardvet finds it in common skills directories.
- Zero dependencies, single-file Rust, `#![forbid(unsafe_code)]`.

License: MIT. 中文说明见 [README.md](README.md)。

## Spec suite

Every vet tool publishes its contract as a versioned spec page
(stable codes, additive-only fields): [docs/specs.md](docs/specs.md)
is the index, [docs/guardvet-manifest-1.md](docs/guardvet-manifest-1.md)
is guardvet's own manifest/1 (`doctor --json` inventory plus the
routing/exit-code contract). pipefit's skill-lint/1 also specs
the score badge (static SVG / shields endpoint JSON) — one line
in your README.

## CI templates / pre-commit

Skill lint, archive preflight and context scan in your own pipeline: [examples/ci/](examples/ci/) has GitHub Actions and GitLab CI templates (single gates + all-in-one); copy and adjust paths, no guardvet install needed. Local pre-commit hooks live in each tool repo: [pipefit](https://github.com/xiaoyuzhou21/pipefit/blob/main/docs/pre-commit.md), [unpackvet](https://github.com/xiaoyuzhou21/unpackvet/blob/main/docs/pre-commit.md), [ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub/blob/main/docs/pre-commit.md).
