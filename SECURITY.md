# 安全说明 Security

guardvet 是聚合层：它只定位并启动你已安装的 vet 系工具、转发参数与
退出码，自身不解析被检查的文件、不联网、无遥测、零依赖、
`#![forbid(unsafe_code)]`。

- 工具查找顺序：PATH → `~/.local/bin` → `~/.cargo/bin`。请确保这些
  目录里放的是你信任的二进制；guardvet 不校验底层工具的签名。
- MCP 模式（`guardvet mcp`）按工具名路由到同一批二进制，参数原样
  转发；不要把 guardvet MCP 暴露给不可信的调用方——它能启动
  probevet 等执行类工具。
- 检查类工具只报不改，报告干净不等于保证安全。

发现安全问题请到
[GitHub Issues](https://github.com/xiaoyuzhou21/guardvet/issues)
报告，不要附带真实敏感文件。

guardvet is an aggregation layer: it locates and launches the vet tools
you installed and forwards arguments/exit codes. It parses no checked
files itself, makes no network calls, has zero dependencies and
`#![forbid(unsafe_code)]`. Do not expose `guardvet mcp` to untrusted
callers — it can launch execution tools such as probevet.
