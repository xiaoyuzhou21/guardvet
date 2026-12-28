# CI 模板包 / CI template pack

中文在前，English below.

把 vet 系检查放进你自己的流水线：技能包 lint（pipefit）、
压缩包预检（unpackvet）、上下文扫描（ctxscrub）。复制模板、改路径即可，
不用先装 guardvet——每个模板装的都是对应的独立工具（官方 install.sh，
下载后校验 SHA256；技能包模板直接用 pipefit 的 GitHub Action）。

## GitHub Actions（`github-actions/`）

| 模板 | 干什么 | 复制到 |
|---|---|---|
| [`skill-lint.yml`](github-actions/skill-lint.yml) | 技能包变更时 lint，错误级诊断让流水线失败 | `.github/workflows/skill-lint.yml` |
| [`archive-preflight.yml`](github-actions/archive-preflight.yml) | 仓库里每个 zip/tar/gz 只读预检，高危失败 | `.github/workflows/archive-preflight.yml` |
| [`ctx-scan.yml`](github-actions/ctx-scan.yml) | 候选上下文扫描 + 账本哈希链校验 | `.github/workflows/ctx-scan.yml` |
| [`vet-gate.yml`](github-actions/vet-gate.yml) | 三合一：上面三道门禁一个 workflow | `.github/workflows/vet-gate.yml` |

## GitLab CI（`gitlab/`）

| 模板 | 干什么 | 用法 |
|---|---|---|
| [`skill-lint.gitlab-ci.yml`](gitlab/skill-lint.gitlab-ci.yml) | 技能包 lint | 合并进 `.gitlab-ci.yml` 或 `include:` |
| [`archive-preflight.gitlab-ci.yml`](gitlab/archive-preflight.gitlab-ci.yml) | 压缩包预检 | 同上 |
| [`ctx-scan.gitlab-ci.yml`](gitlab/ctx-scan.gitlab-ci.yml) | 上下文扫描 + 账本校验 | 同上 |
| [`vet-gate.gitlab-ci.yml`](gitlab/vet-gate.gitlab-ci.yml) | 三合一 | 同上 |

## 本地 pre-commit（提交前）

- 技能包：[pipefit 的 pre-commit 钩子](https://github.com/xiaoyuzhou21/pipefit/blob/main/docs/pre-commit.md)
- 压缩包：[unpackvet 的 pre-commit 钩子](https://github.com/xiaoyuzhou21/unpackvet/blob/main/docs/pre-commit.md)
- 上下文：[ctxscrub 的 pre-commit 钩子](https://github.com/xiaoyuzhou21/ctxscrub/blob/main/docs/pre-commit.md)

## 诚实边界

- 模板装的是各工具的最新 Release（install.sh 校验 SHA256 后装到
  `~/.local/bin`）；要钉版本就设对应的 `*_VERSION` 环境变量（见各仓 install.sh）。
- unpackvet 不支持 `.tar.gz`/`.tgz`（压缩 tar）与 RAR/7z：模板会跳过并
  在日志里明说「未体检」，不会假装查过。`ok` 是结构没问题，不等于内容安全。
- ctx-scan 模板默认扫 `candidates.jsonl` 并校验 `.ctxscrub/ledger.jsonl`；
  你的路径不同就改模板里的变量。没有账本的仓库删掉 verify 那一步。
- 这些门禁查的是结构与来源纪律，不替代代码审查与来源信任。

## English

Put the vet checks in your own pipeline: skill-pack lint (pipefit),
archive preflight (unpackvet), context scan (ctxscrub). Copy a
template and adjust paths; you do not need guardvet itself — each
template installs the standalone tool (official `install.sh`, SHA256
verified), except the skill template, which uses pipefit's GitHub
Action directly.

GitHub Actions templates live in `github-actions/` (copy into
`.github/workflows/`); GitLab templates live in `gitlab/` (merge into
`.gitlab-ci.yml` or `include:` them). `vet-gate` combines all three
gates in one file per platform.

Local pre-commit hooks: [pipefit](https://github.com/xiaoyuzhou21/pipefit/blob/main/docs/pre-commit.md),
[unpackvet](https://github.com/xiaoyuzhou21/unpackvet/blob/main/docs/pre-commit.md),
[ctxscrub](https://github.com/xiaoyuzhou21/ctxscrub/blob/main/docs/pre-commit.md).

Honest limits: templates install the latest Release of each tool
(pin with the `*_VERSION` env vars from each `install.sh`).
unpackvet does not support `.tar.gz`/`.tgz` or RAR/7z — templates
skip those with a loud "NOT checked" log line instead of faking a
pass, and `ok` means structurally clean, not content-safe. The
ctx-scan template defaults to `candidates.jsonl` plus
`.ctxscrub/ledger.jsonl`; adjust the variables, and drop the verify
step if you have no ledger. These gates check structure and
provenance discipline; they do not replace code review or trusting
your sources.
