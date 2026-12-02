# Freebird HF — CI 与发布流水线

> 配套：[`DESIGN.md`](DESIGN.md) §8.9 · [`ROADMAP.md`](ROADMAP.md) M0.5
> 平台：GitHub Actions · 远程：`github.com/hamfreebird/freebird-HF`

## 0. 原则

1. **每次提交都推送**：`git push origin main`，并确认本次运行的 `ci-success` 为绿。
2. **CI 是门禁**：本地能过不算过，CI 过才算；分支保护只认 `ci-success`。
3. **仓库无版权素材**：CI 的 `repo-guard` 会拒绝媒体文件、大文件和本机路径。
4. **可复现**：工具链固定（`rust-toolchain.toml` = 1.99.1），依赖锁定（`Cargo.lock`），Windows x64 构建。

## 1. 触发

| 事件 | 工作流 | 行为 |
|---|---|---|
| push `main` | CI | 全量检查 + release 构建（不发布） |
| pull_request | CI | 全量检查 |
| 手动 `workflow_dispatch` | CI | 全量检查 |
| push tag `v*` | Release | 校验 tag 与 `Cargo.toml` 版本一致 → 测试 → 打包 → GitHub Release |
| 每周一 03:00（Dependabot） | Dependabot | 提依赖更新 PR，走 CI |

## 2. CI 作业图

```
fmt ─────────┐
clippy ──────┤
test ────────┼──► build (windows x64) ──┐
audit ───────┤                          ├──► ci-success（唯一必需检查）
repo-guard ──┘                          ┘
```

| 作业 | Runner | 内容 | 失败意味着 |
|---|---|---|---|
| `fmt` | ubuntu | `cargo fmt --all -- --check` | 代码格式不一致 |
| `clippy` | windows | `cargo clippy --all-targets --all-features --locked -- -D warnings` | 有警告/潜在 bug |
| `test` | windows | `cargo test --all-features --all-targets --locked` | 单元/集成测试失败 |
| `build` | windows | `cargo build --release --locked`，校验产物 `freebird-hf.exe`，上传 artifact | 发布构建失败 |
| `audit` | ubuntu | `cargo audit` + `cargo deny check`（advisories/licenses/bans/sources） | 安全公告/许可证/来源不合规 |
| `repo-guard` | ubuntu | `compileall tools` + `check_repo_assets.py --strict` + `check_docs_links.py` | 版权素材/大文件/本机路径/坏链接 |
| `ci-success` | ubuntu | 汇总所有必需作业 | 任一失败/取消 |

> 为什么 Windows：目标平台是 Windows；Bevy 在 Windows 上的链接、音频、字体与 Linux 不同，必须用真实目标编译。
> 为什么没有 GPU 测试：GitHub runner 无显示设备；渲染/音频在本地探针验证（见 `docs/TOOLS.md`），CI 后续加 headless 逻辑测试。

## 3. 关键文件

| 文件 | 作用 |
|---|---|
| `.github/workflows/ci.yml` | 主流水线 |
| `.github/workflows/release.yml` | tag 发布流水线 |
| `.github/dependabot.yml` | 依赖与 Actions 每周更新 |
| `rust-toolchain.toml` | 固定 Rust 1.99.1 + fmt/clippy |
| `Cargo.lock` | 锁定依赖（必须入库） |
| `deny.toml` | 许可证白名单、禁用 wildcard、仅 crates.io |
| `tools/check_repo_assets.py` | 版权/大文件/本机路径守卫 |
| `tools/check_docs_links.py` | 相对链接与本机路径检查 |

## 4. 本地复现

```powershell
# 与 CI 完全一致
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features --all-targets --locked
cargo build --release --locked

# 需要一次安装
cargo install cargo-audit --locked
cargo install cargo-deny --locked
cargo audit
cargo deny check

# 仓库守卫
python tools/check_repo_assets.py --strict
python tools/check_docs_links.py
```

> Windows 上 `cargo test` 若涉及窗口/音频，应加 `--no-default-features` 或 feature gate；CI 后续用 headless 测试，不弹窗。

## 5. 分支保护（仓库设置）

目标：`main` 只能通过 PR 合并，且必须过 `ci-success`。

在 GitHub → Settings → Branches → Add branch protection rule：

- Branch name pattern: `main`
- ✅ Require a pull request before merging（至少 1 个 approve，可自审除外）
- ✅ Require status checks to pass before merging → 选择 **`ci-success`**
- ✅ Require branches to be up to date before merging
- ✅ Do not allow bypassing the above settings
- ✅ Require linear history（可选，推荐）
- ✅ Restrict force pushes / deletions

> 私有仓库的 branch protection 依 GitHub 套餐而定；若不可用，至少保证 push 前本地跑完 CI 同款命令。
> 单人开发可允许直接 push `main`，但仍必须看到 `ci-success` 绿。

## 6. 发布流程

```powershell
# 1. 确认版本
#    Cargo.toml version = "0.1.0"

# 2. 更新 CHANGELOG（若存在）与 docs/STATUS.md

# 3. 提交并推送
git add -A
git commit -m "release: v0.1.0"
git push origin main

# 4. 打 tag 并推送（触发 Release 工作流）
git tag v0.1.0
git push origin v0.1.0
```

Release 工作流会：

1. 校验 `v0.1.0` 与 `Cargo.toml` 的 `version` 一致；
2. 跑 fmt/clippy/test；
3. 构建 `freebird-hf.exe`；
4. 只打包公开层（README、LICENSE、`assets/data|art|sfx`），并在打包阶段**硬检查**无 `.mp3/.wav/...`；
5. 生成 `freebird-hf-v0.1.0-windows-x64.zip` 与 `SHA256SUMS.txt`；
6. 创建 GitHub Release（含自动 release notes）。

**发布前检查清单**

- [x] `LICENSE` 已确定（Apache-2.0），`Cargo.toml` 的 `license` 已填。
- [ ] `python tools/check_repo_assets.py --strict` 通过。
- [ ] `docs/STATUS.md`、`CHANGELOG.md` 更新。
- [ ] 发行包解压抽查：无 `musics/`、`audio/`、`local_assets/`。
- [ ] 全新机器（无本地素材）可启动、可听程序合成内容。
- [ ] 代码签名（可选）：配置 `WINDOWS_CERT_*` secrets 后启用；未配置时 release notes 标注"未签名"。

## 7. Secrets

| Secret | 必需 | 用途 |
|---|---|---|
| `GITHUB_TOKEN` | 自动 | checkout、上传 artifact、创建 Release |
| `WINDOWS_CERT_PFX_BASE64` | 否 | 代码签名证书（公开发行前） |
| `WINDOWS_CERT_PASSWORD` | 否 | 证书密码 |
| `STEAM_*` / `ITCH_*` | 否 | 后续自动上传商店 |

> 当前 CI 不需要任何自定义 secret；`permissions: contents: write` 仅在 Release 工作流启用。

## 8. 依赖与许可证策略

- `Cargo.lock` 入库；CI 使用 `--locked`，依赖变更必须走 PR。
- `cargo-deny` 只允许白名单许可证（MIT/Apache-2.0/BSD/ISC/Zlib/MPL-2.0/CC0/Unicode-3.0 等）。
- 新增依赖若许可证不在白名单：先在 `deny.toml` 评估，不允许"先合并再说"。
- 本项目 **Apache-2.0**（`Cargo.toml` + `LICENSE`）；`cargo-deny` 同样检查本 crate。
- 第三方素材（美术/字体/音效）必须登记到 `assets/ATTRIBUTION.md`（M3.5 建立）。

## 9. 常见失败与处理

| 现象 | 原因 | 处理 |
|---|---|---|
| `cargo fmt --check` 失败 | 本地未格式化 | `cargo fmt --all` 后提交 |
| clippy `-D warnings` 失败 | 新增警告（含 deprecated API） | 修代码或显式 `#[allow]` 并注释原因 |
| `cargo test` 找不到显示设备 | 测试弹窗 | 用 headless/feature gate，测试不依赖窗口 |
| `cargo audit` 有公告 | 依赖漏洞 | 升级/替换；确无修复时在 `deny.toml` 记录 ignore + 理由 |
| `cargo deny` 许可证失败 | 新依赖许可证不在白名单 | 评估后加白名单或换依赖 |
| `repo-guard` 失败 | 提交了媒体/大文件/本机路径 | `git rm --cached`，加入 `.gitignore`，改文档路径 |
| `docs-links` 失败 | 相对链接指向不存在的文件 | 修正链接或补文件 |
| Release tag 校验失败 | tag 与 `Cargo.toml` 版本不一致 | 改版本或重打 tag |
| Windows 构建找不到 `link.exe` | 缺 MSVC 工具链 | runner 自带；本地装 VS Build Tools |

## 10. 提交/推送纪律

> 并发提示：`ci.yml` 使用 `concurrency: ci-${{ github.ref }}`，同一分支的新运行会取消旧运行。不要在工作流排队时手动 `gh workflow run`，否则会把 push 触发的运行取消掉。

1. 小步提交：一个提交一件事，信息用 `type: summary`（`feat:`/`fix:`/`docs:`/`ci:`/`chore:`）。
2. 提交前本地跑 fmt + clippy + test（至少 fmt/clippy）。
3. **提交后立即推送**；推送后看 Actions，若红则立刻修，不叠加新提交。
4. 不 force push `main`；不提交生成物（`target/`、`local_assets/`）。
5. 每次里程碑更新 `docs/STATUS.md`。

## 11. SHA-256 仓库注意事项（重要）

本仓库的 GitHub 远程是 **SHA-256 对象格式**（`git ls-remote` 会显示 `object-format=sha256`，提交哈希为 64 位十六进制）。这是 2026 年 GitHub 新仓库的可选/默认格式。

踩坑与结论：

- 本地仓库必须用 `git init --object-format=sha256` 初始化；SHA-1 本地仓库推送会报 `the receiving end does not support this repository's hash algorithm`。
- `actions/checkout@v4` **不支持** SHA-256：会报 `couldn't find remote ref <64位sha>`，导致所有 job 在 checkout 阶段失败。
- **必须使用 `actions/checkout@v6`**（v6.0.3 起修复 SHA-256 初始化/拉取）。本仓库所有工作流已固定 v6。
- 其余 action（rust-cache、upload-artifact、setup-python、gh-release）只处理文件/API，不受影响。
- 新增 action 时，先确认它不直接操作 git 对象；如需要，优先用 `run: git ...` 并检查 runner 的 git 版本（hosted runner 已支持 SHA-256）。
- 复现验证：

```bash
git ls-remote origin | head          # 看 object-format
git rev-parse --show-object-format   # 本地必须是 sha256
```

> 如果未来 GitHub 改变默认格式，新克隆的仓库仍以远程为准；不要在 SHA-1/SHA-256 之间混用。



## 12. 首次 M1 构建耗时（2026-12-03）

首次带 Bevy 的 CI 运行（run 46954920177，Windows runner，冷缓存）：

| 作业 | 耗时 |
|---|---|
| fmt | 13 s |
| audit | 25 s |
| repo-guard | 13 s |
| clippy | 7 min 56 s |
| test | 21 min 12 s |
| build (release) | 20 min 35 s |
| ci-success | 3 s |
| **总计** | **约 42 分钟** |

- 主要成本是 610 个依赖在 2 核 Windows runner 上的编译；release 构建单独占 20 分钟。
- `Swatinem/rust-cache` 会缓存依赖与 target：Cargo.lock 不变时后续运行明显加快，但首次/换 lock 仍慢。
- 若后续觉得太慢，可考虑：把 clippy/test/build 合并到一个 Windows job（减少重复依赖编译）、或仅在 tag 上跑 release 构建。目前保持"每次 push 全量构建"，确保发布物始终可生成。
- 私有仓库 Actions 分钟数：约 42 分钟/次 push，2000 分钟/月约可支持 47 次全量运行。
