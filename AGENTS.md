# 本 fork 的分支与合并规则

本文件是本 fork 本地维护的约定，上游没有对应文件，正常合并不会冲突；合并上游时保留本文件，不要删除。

## 1. 远端与分支

| 名称 | 地址 | 用途 |
| --- | --- | --- |
| `origin` | `git@github.com:mecoren/Winc.git` | 本 fork，可推送 |
| `upstream` | `https://github.com/DEEIX-AI/Winc.git` | 上游原始仓库，只读（push URL 已禁用） |

- `dev`：**只作为上游镜像**，内容与 `upstream/dev` 一致。不接受本地提交、不作为开发或合并目标，只允许 `git merge --ff-only upstream/dev` 向前移动。
- `wait`：**本 fork 的主开发分支**。所有本地提交落在这里；`feat/*`、`fix/*` 从这里拉出、合回这里；向本 fork 提 PR 时基线选 `wait`。
- `main`：上游发布线的镜像，本 fork 不使用、不提交，也不合并进 `wait`。上游 `main` 只有 `dev` 的合并提交与发版 tag，没有独有代码。
- `nightly`、`cla-signatures`：上游的机器人与流程分支，不镜像、不合并。

分支关系是单向的：`upstream/dev` → `origin/dev`（镜像）→ `wait`（开发）。

## 2. 同步上游流程

1. `git fetch upstream --prune`。`remote.upstream.tagOpt` 设为 `--no-tags`，不把上游的 `v*` tag 拉进本地 `refs/tags`。
2. `git switch dev && git merge --ff-only upstream/dev && git push origin dev`。完成后 `git rev-parse dev upstream/dev` 必须输出同一个 sha；这一步不跑测试、不做任何本地改动。
3. `git switch wait && git merge dev`（等价于 `git merge upstream/dev`，二选一，不要两条都执行）。合并方向是上游 → 本 fork：`--ours` = `wait`，`--theirs` = 上游。
4. 无冲突：验证后直接完成合并提交，不额外改写上游代码。有冲突：按第 3 节逐块处理，并在提交正文列出冲突文件与每处取舍结论。

禁止事项：

- 对 `wait` / `dev` 使用 `git rebase`（已推送）或 `git push --force`。
- 向 `upstream` 推送任何内容。
- 用 GitHub 网页的 “Sync fork” 代替上面的命令行流程。

合并频率尽量高、单次规模尽量小，不要攒大量上游改动一次合并。

## 3. 冲突处理原则

「以 `wait` 为准」指的是逻辑、接口与界面结构以 `wait` 为准，不是把上游改动整块丢掉。

- 上游的缺陷修复、安全修复、崩溃修复、性能修复必须逐块手工叠加，不得丢弃。
- 上游新增、本 fork 未碰过的文件：直接采用上游版本。
- 上游删除或重构、而本 fork 仍在用的文件：保留本 fork 版本，必要时迁到本地独立模块。
- 双方都改过的文件：逐块合并；判断不了或语义冲突时停下来问用户，不擅自放弃一侧。
- 双方新增同名文件或模块：保留本 fork 实现；上游实现确有价值时改为独立模块接入，不平铺直搬。
- 上游有、本 fork 无、且直接合并会冲突的功能：按本 fork 的写法重写，不整段复制；提交正文写明来源，例如 `port upstream@1a2b3c4: ...`。
- `VERSION`：单行文件，合并后保留本 fork 自己的版本后缀（见第 5 节）。
- `.github/workflows/*`：保留本 fork 的触发分支与门禁改动，叠加上游的构建修复。
- `crates/winc-i18n` 的 Fluent 语言包：按 key 合并，上游新增的 key 直接加入，本 fork 的文案保留。
- `Cargo.toml` / `Cargo.lock`：以上游为基线，重新叠加本 fork 的依赖，再跑 `cargo check` 重写锁文件。

每个冲突文件解决完，用 `git diff --staged <file>` 复核一次，确认没有把上游整段回退，也没有留下冲突标记。若发现上游把本 fork 的某个改动做成了官方实现，记录到提交正文，后续可删除本地重复实现。

## 4. 提交与校验

- 提交标题沿用上游规范：`type: subject`。`type` 取 `build`、`chore`、`ci`、`docs`、`feat`、`fix`、`perf`、`refactor`、`revert`、`style`、`test` 之一，不带 scope，`subject` 为纯 ASCII。上游的 “Commit messages” 检查（`.github/workflows/pull-request-checks.yml`）在本 fork 同样生效。
- 合并上游：`merge: sync upstream/dev <起..止 sha>`，正文列出冲突文件与每处取舍结论。
- 本地改动：`feat: ...`、`fix: ...` 等；移植上游功能时写 `port upstream@<sha>: <功能>`。
- 合并后本地校验。上游 `ci.yml` 只对 `dev` 的 push 与 PR 运行，`wait` 默认没有 CI：

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo xtask test --all
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

## 5. 发版

- 发版方式：**tag 发版**——在 `wait` 上改 `VERSION`、打 `v<VERSION>` tag 触发 `release.yml`。不沿用上游「合入 `main` 生成草稿、发布时才建 tag」的模式，因为本 fork 的 `dev` 只做镜像。
- tag 必须等于 `v<VERSION>`（`release/common/publish.mjs` 校验），且要与上游将来的 `v<version>` 区分：使用带后缀的版本，例如 `0.4.1-wait.1`。`-` 后缀走 beta 频道，`+` 后缀仍是 stable，但上游的 Arch 签名 workflow 会跳过带 `+` 的 tag。
- 发版链路尚未在本 fork 配置。完成前不要从 `wait` 发版，待替换的耦合点：
  - 各 workflow 的仓库门禁 `github.repository == 'DEEIX-AI/Winc'`。
  - 向 `DEEIX-AI/Winc.si` 发送的 dispatch（`sync-site.yml`、`release.yml`、`release-finalize.yml`、`release-arch-repo.yml`）。
  - `release` / `nightly` environment、审批与签名密钥（含必需的 `WINC_UPDATE_PRIVATE_KEY`）。
  - `release/common/config.mjs` 的更新频道地址、遥测地址（标识已改为 `cn.wait.winc`）；Windows MSI 的 `UpgradeCode`；`crates/winc-app` 中指向 `winc.si` 的更新日志与下载地址。
  - `release-tag.yml`（`main` 推送触发）与 `nightly.yml`（从 `dev` 打 nightly tag）：放开仓库门禁前必须先禁用或改到 `wait`。
- 许可证：本项目为 GPL-3.0-or-later，分发修改后的二进制时必须同时提供对应源码，并保留 `LICENSE` 与 `NOTICE`。

## 6. 开发/测试环境与数据隔离

- 应用标识默认 `cn.wait.winc`（与 qraft 的 `cn.wait.qraft` 同用 `cn.wait` 前缀）。配置、状态、缓存目录的末级目录名（Windows：`%APPDATA%\cn.wait.winc`、`%LOCALAPPDATA%\cn.wait.winc`、`%LOCALAPPDATA%\cn.wait.winc\cache`；macOS：`~/Library/Application Support/cn.wait.winc`、`~/Library/Caches/cn.wait.winc`；Linux：`$XDG_CONFIG_HOME/cn.wait.winc`、`$XDG_STATE_HOME/cn.wait.winc`、`$XDG_CACHE_HOME/cn.wait.winc`），以及单实例锁/套接字/命名管道和 Windows `AppUserModelID` 都跟随它。便携版（`winc.exe` 旁的 `data/`）使用自身目录，不受标识影响。
- 环境变量 `WINC_APP_IDENTIFIER` 覆盖应用标识：开发启动设 `cn.wait.winc.dev`，测试/性能设 `cn.wait.winc.test` / `cn.wait.winc.perf`。默认开发与自动化验证使用隔离标识，避免读写生产目录；未设置时使用生产标识。需要验证 release 构建或安装版时可以直接启动，不禁止启动生产版本。
- 测试/性能脚本清理数据时只删除明确的隔离目录（如 `cn.wait.winc.test`、`cn.wait.winc.perf`、`%TEMP%` 下专用目录），严禁删除生产路径（`%APPDATA%\cn.wait.winc`、`%LOCALAPPDATA%\cn.wait.winc` 等）或使用 `cn.wait.winc*` 通配符；删除前必须断言目标路径匹配预期的隔离前缀，断言不通过立即中止。
