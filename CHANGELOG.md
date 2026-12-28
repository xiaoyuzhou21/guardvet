# 更新日志 Changelog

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
