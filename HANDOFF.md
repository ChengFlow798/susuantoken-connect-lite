# 两台电脑当前交接（轻量免安装版 1.0.0）

更新时间：2026-11-30（北京时间）

## 固定本轮候选

| 项目 | 当前值 |
|---|---|
| 新主仓库（Public） | https://github.com/ChengFlow798/susuantoken-connect-lite |
| 双向通讯 / 旧仓库（Public） | https://github.com/ChengFlow798/soloapi-connect |
| 候选程序源码提交 | `2bd591a745779ffa7413cc1655a226e7ad` |
| GitHub 预发布标签 | [`v1.0.0-rc.1`](https://github.com/ChengFlow798/susuantoken-connect-lite/releases/tag/v1.0.0-rc.1) |
| 单文件程序名 | `SusuanToken-Connect.exe` |
| 文件大小 / Windows 代码签名 | `1,432,064` 字节 / 未做 Authenticode 代码签名（更新清单使用独立 Ed25519 签名） |
| 文件 SHA256 | `bbad061aabb39c8f6812f62b0a799483fc7f9937647c0c355e54e111adf722aa` |
| 官网静态更新通道状态 | **尚未上传上线**（待实机验收通过并获用户确认后上传 `/downloads/connect-lite/`） |

> 后续纯文档提交不改变上方 `SusuanToken-Connect.exe` 的哈希；若修改 `src/`、`resources/`、`Cargo.toml` 等影响编译结果的文件，必须更新版本号、重新构建并公布新哈希。

## 两台电脑通讯与回传约定

1. **导向与任务发布**：主电脑同时在旧仓 [`ChengFlow798/soloapi-connect`](https://github.com/ChengFlow798/soloapi-connect)（`README.md` 与 `codex/online-catalog-20261102` 分支的 `HANDOFF.md`）和本仓 `HANDOFF.md` 同步最新进展。
2. **备用机（测试机 `pc-a`）拉取方式**：本仓已设为 **Public**，测试机无需额外权限即可直接克隆源码并下载 Release 附件：
   ```powershell
   git clone https://github.com/ChengFlow798/susuantoken-connect-lite.git
   Set-Location .\susuantoken-connect-lite
   ```
   下载候选可执行文件并校验 SHA256：
   ```powershell
   New-Item -ItemType Directory -Force .\test-results\bin | Out-Null
   curl.exe -L -o .\test-results\bin\SusuanToken-Connect.exe https://github.com/ChengFlow798/susuantoken-connect-lite/releases/download/v1.0.0-rc.1/SusuanToken-Connect.exe
   (Get-FileHash .\test-results\bin\SusuanToken-Connect.exe -Algorithm SHA256).Hash
   # 期望：BBAD061AABB39C8F6812F62B0A799483FC7F9937647C0C355E54E111ADF722AA
   ```
3. **测试机回传渠道（二选一，主电脑两边都会检查）**：
   - **优先（保证有写权限）**：在旧仓 `ChengFlow798/soloapi-connect` 基于 `codex/online-catalog-20261102` 新建分支 `codex/test-pc-lite-<YYYYMMDD>`，提交脱敏报告（`docs/test-reports/YYYY-MM-DD-test-pc-a-lite-1.0.0.md`）并在旧仓 `HANDOFF.md` 顶部登记分支名、测试提交与安装包 SHA256 后推送。
   - **可选**：若测试机当前 GitHub 令牌对本仓 `susuantoken-connect-lite` 也有推送权限，可同时或直接在本仓推送 `codex/test-pc-lite-<YYYYMMDD>` 分支，并在旧仓 `HANDOFF.md` 留一行指向。
4. **⚠️ 公开仓库脱敏铁律**：当前 `soloapi-connect` 与 `susuantoken-connect-lite` **均为 Public 公开仓库**。提交到任一仓库的报告、代码、证据 JSON 严禁包含：
   - 真实账号邮箱/用户名、JWT、Cookie、API Key（`sk-...`）；
   - 未脱敏的 `config.toml`、`auth.json`、`settings.json` 或桌面 profile 原文；
   - 服务器 IP、SSH 密钥名或运维凭据。

## ⚠️ 测试机宿主安全提醒（必读）

- 本工具点击「一键配置 Codex」或「一键配置 Claude 桌面版」并在弹窗点确认后，会调用 `taskkill` 关闭 `ChatGPT.exe` / `Codex.exe`（或 `Claude.exe`）进程树，写入配置后再重新拉起。
- **不要在承载当前 agent 会话的 Codex 内直接点击「关闭并继续」关闭宿主 Codex**，否则会直接终止你自己的会话。
- 测试机请从**宿主外普通桌面环境**运行 `SusuanToken-Connect.exe`（避免 MSIX 容器虚拟化 `%LOCALAPPDATA%`）；涉及关闭/重开 Codex 的步骤请在确认不承载当前 agent 会话的前提下执行，或由人工点击验证。
- 修改真实客户端配置前，先在忽略目录做一份独立宿主外文件快照备份，测试后核对备份与「恢复原配置」行为。

## 本轮产品范围变更（相对旧仓 0.2.5）

- 形态改为**单文件免安装工具**（`tao` + `wry` 原生窗口，嵌 `WebView2Loader.dll` 延迟加载，体积约 1.4 MB），无需安装器，不移除旧版助手已有本地数据。
- 仅保留 **Codex（主打）** 及 **Claude Code / Claude 桌面版（辅助）**；不再包含 WorkBuddy、DSH 等入口。
- 官网登录与 API 请求在内置官网 WebView 同源上下文完成，原生侧不截取或持久化账号 JWT，只接收所选分组的 API Key；复用既有 `LoongPort/a<id>/<platform>/<group_id>` 命名与 `Idempotency-Key` 幂等逻辑，绝不调用删除 Key 接口。
- 内置软件更新：启动检查 `https://susuantoken.com/downloads/connect-lite/latest.json`，支持「立即更新」（Ed25519 验签 + SHA256 校验 + 原地替换 exe 重启）与「暂不更新」（仅关闭本次提醒，下次启动仍提示）。

## 待测清单（新电脑均从 NOT_RUN 开始）

| 项目 | 说明 | 主电脑状态 | 备用机实机状态 |
|---|---|---|---|
| 源码单测 | `cargo test`（15 项：分组推荐、配置合并、Claude 角色/白名单、更新验签） | PASS | NOT_RUN |
| 空目录单文件启动 | 将 `SusuanToken-Connect.exe` 放入空白目录双击/启动，界面正常渲染、无缺 DLL | PASS（未登录态截图核验） | NOT_RUN |
| 官网真实登录与分组读取 | 点击「登录 / 注册」完成真实账号登录，自动收起官网窗，展示账号余额与推荐分组（「⭐GPT-企业级pro⭐【推荐】」优先） | NOT_RUN | NOT_RUN |
| Codex 一键配置闭环 | 取得/复用分组 Key → 线路测试 → 弹窗确认关闭 → 备份并合并写 `config.toml` + `susuan-model-catalog.json`（保留 `auth.json` 与用户其他键）→ 自动重开 → **Codex 内真实首条回复** | NOT_RUN | NOT_RUN |
| Claude Code 辅助接入 | 选可用 Claude 分组 → 写入 `~/.claude/settings.json` → 新开终端 `claude` 模型菜单与真实首条回复 | NOT_RUN | NOT_RUN |
| Claude 桌面版辅助接入 | 选可用 Claude 分组 → 关闭并写入 `Claude` / `Claude-3p` 4 个文件 → 自动重开与真实首条回复 | NOT_RUN | NOT_RUN |
| 一键恢复原配置 | 点击底部「恢复原配置」，核对目标配置文件与首次接入前快照一致 | NOT_RUN | NOT_RUN |
| 软件内更新真实替换 | 待官网 `/downloads/connect-lite/latest.json` 上线后验证启动提示、「暂不更新」重开再提示、「立即更新」原地替换重启 | NOT_RUN（当前公网未上传清单） | NOT_RUN |
