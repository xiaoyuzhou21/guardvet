# 贡献 Contributing

- 零依赖、单文件 `src/main.rs`、`#![forbid(unsafe_code)]` 是硬约束。
- 中文默认 + 英文（`--lang en`）；新增文案两种语言都要写。
- guardvet 只做聚合路由，不内嵌各工具的检查逻辑；新工具接入 =
  注册表加一行 + 路由加一条 + MCP 工具加一个 + 测试。
- 提交前跑：`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`。

Zero dependencies, single-file `src/main.rs`, `#![forbid(unsafe_code)]`.
Chinese by default with English via `--lang en`; new strings need both.
guardvet only routes — no embedded checking logic.
