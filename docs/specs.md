# vet 规范套件总览 / Vet Spec Suite Index

同作者的一组 agent 治理小工具，各自把契约写成公开、版本化的
规范页：编号稳定、字段只增不改名、破坏性变更升大版本并保留
旧文。规范是占位也是承诺——实现与规范不一致时，提 issue 对齐，
不悄悄改口径。

A family of small agent-governance tools by one author, each with
its contract published as a versioned spec page: stable codes,
additive-only fields, breaking changes bump the major version and
keep the old text. If an implementation and its spec disagree,
open an issue — the spec is not quietly rewritten.

| 规范 Spec | 版本 Version | 管什么 Scope | 入口 Entry |
|---|---|---|---|
| [skill-lint/1](https://github.com/xiaoyuzhou21/pipefit/blob/main/docs/skill-lint-rules.md) | skill-lint/1（pipefit v0.2.17 起） | Claude Code / Codex 技能包 lint 规则注册表（`PF-SKILL-*`）、分数徽章（静态 SVG / shields 端点 JSON） | `pipefit skill validate` · `pipefit badge` |
| [archive-check/1](https://github.com/xiaoyuzhou21/unpackvet/blob/main/docs/archive-check-1.md) | archive-check/1（unpackvet v0.1.x） | 解压前体检 finding 编号、严重级、JSON 报告与退出码 | `unpackvet check` · `guardvet check archive` |
| [ctxscrub/1](https://github.com/xiaoyuzhou21/ctxscrub/blob/main/docs/ctxscrub-1.md) | ctxscrub/1 | 上下文条目 provenance schema、写入闸门、哈希链账本、六规则扫描 | `ctxscrub` · `guardvet ctx` |
| [receipt/1](https://github.com/xiaoyuzhou21/receiptvet/blob/main/docs/receipt-1.md) + [taint/1](https://github.com/xiaoyuzhou21/receiptvet/blob/main/docs/taint-1.md) | receipt/1 · taint/1 | 确定性回执账本（状态推导、`uncovered` 必填、机读 claims）与执行前来源授权 | `receiptvet` · `guardvet receipt` |
| [manifest/1](guardvet-manifest-1.md) | manifest/1（guardvet v0.1.0 起） | 统一入口工具清单（`doctor --json`）与路由/退出码契约 | `guardvet doctor` · `guardvet mcp` |

## 它们怎么咬合 / How they fit together

```text
技能包进门      pipefit skill validate   （skill-lint/1：结构/引用/安全 lint）
压缩包进门      unpackvet check          （archive-check/1：只读体检，ok ≠ 安全）
上下文进模型    ctxscrub 写入闸门         （ctxscrub/1：类型/来源/时效/作用域打标）
工具执行前      receiptvet authorize     （taint/1：来源决定参数能否执行）
做完之后        receiptvet seal/verify   （receipt/1：覆盖与未覆盖都入账）
统一入口        guardvet 子命令/MCP         （manifest/1：路由透传，缺失明说）
```

每一环只证明自己那一段：lint 过不等于安全，体检 ok 不等于
无毒，回执证明一致性不证明真理。规范页里都写了诚实边界，
请连边界一起引用。

Each stage proves only its own slice: lint-clean is not "safe",
archive-ok is not "malware-free", a receipt proves consistency,
not truth. Every spec page states its honest limits — cite them
together.

## 版本化通则 / Shared versioning rules

1. 编号（`PF-SKILL-*`、finding code、规则名）一经发布永不
   复用、永不改义；新增用新编号，废弃保留标注。
2. JSON 字段只增不改名；枚举只增不删（消费方须容忍未知值）。
3. 破坏性变更升规范大版本（`/2`），旧版页面保留可查。
4. 退出码语义是契约的一部分，变更按破坏性变更处理。

1. Codes are never reused or redefined once shipped.
2. JSON fields and enums are additive only.
3. Breaking changes bump the spec major version; old pages stay.
4. Exit-code semantics are part of the contract.
