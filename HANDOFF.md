# 测试机（`pc-a`）接手与执行手册（轻量免安装版 `v1.0.1-rc.1`）

更新时间：2026-11-30（北京时间）

本文件是备用测试机（`pc-a`）的**唯一执行入口**。读完本文件后请直接按下方「分步执行流程」逐项执行并回传脱敏报告。

---

## 一、固定本轮待测候选

| 项目 | 固定值 |
|---|---|
| 新主仓库（Public，可直接克隆） | https://github.com/ChengFlow798/susuantoken-connect-lite |
| 双向通讯与回传仓库（Public） | https://github.com/ChengFlow798/soloapi-connect |
| 候选程序版本号 | `1.0.1`（界面右上角显示 `v1.0.1`） |
| 候选程序源码提交 | `3500690637d6c85138737dee71acc8ebf0926f42` |
| GitHub 预发布标签 | [`v1.0.1-rc.1`](https://github.com/ChengFlow798/susuantoken-connect-lite/releases/tag/v1.0.1-rc.1) |
| 单文件程序名 | `SusuanToken-Connect.exe` |
| 文件大小 / Windows 签名 | `1,435,136` 字节 / 未做 Authenticode 代码签名（软件内更新采用独立 Ed25519 签名清单） |
| **文件 SHA256（必核）** | `667cfadaaf0cf469e3ab1a495f4b8db927f777b59f8e0e59b560b356e87e9c6c` |
| 随附更新清单样本 | `latest.json`（同 Release 附件，供核对签名格式；官网静态目录 `/downloads/connect-lite/` 待本轮实机验收通过后由主电脑上线） |

> 后续纯文档提交不改变上方 `SusuanToken-Connect.exe` 的哈希；若测试过程中修改了 `src/`、`resources/`、`Cargo.toml` 等源码并重编，必须使用新版本号并在报告中区分原候选与自编包。

---

## 二、执行前四条红线（必读）

1. **严禁终止承载当前会话的宿主客户端**：
   - 本工具在目标软件运行中点击「一键配置 Codex」（或「一键配置 Claude 桌面版」）并在确认弹窗点「关闭并继续」后，会调用 `taskkill` 结束 `ChatGPT.exe` / `Codex.exe`（或 `Claude.exe`）进程树。
   - **如果你的 agent 会话正运行在本机的 Codex 内，绝不要在会话内点击关闭宿主 Codex！** 请先完整测完无需关闭宿主的所有项目（启动、官网登录、分组筛选、Claude Code 完整闭环、Claude 桌面版完整闭环），涉及关闭宿主 Codex 的那一步请暂停交由用户在普通桌面点击完成，随后你再核对磁盘配置文件、备份与恢复结果。
2. **从宿主外普通环境运行被测单文件**：
   - 请将下载的 `SusuanToken-Connect.exe` 放到仓库外的普通测试目录（如 `test-results\bin\` 或桌面测试目录），通过宿主外方式启动（避免 MSIX 容器虚拟化 `%LOCALAPPDATA%`）。
3. **测试前先做独立宿主外文件快照**：
   - 点击任何「一键配置」或「恢复原配置」之前，先把本机现有的目标客户端配置文件备份到仓库外忽略目录（如 `.local-test-backup\20261130-before-lite-101\`），并记录原始文件 SHA256：
     - Codex：`%USERPROFILE%\.codex\config.toml`、`auth.json`、`loongport-model-catalog.json`、`susuan-model-catalog.json`（存在则备份）
     - Claude Code：`%USERPROFILE%\.claude\settings.json`（存在则备份）
     - Claude 桌面版：`%LOCALAPPDATA%\Claude\claude_desktop_config.json`、`%LOCALAPPDATA%\Claude-3p\claude_desktop_config.json`、`%LOCALAPPDATA%\Claude-3p\configLibrary\_meta.json` 及 `7bbf6154-6b71-4baa-9394-1ce05936948c.json`（存在则备份）
   - 不改动生产服务器，不删除旧版速算通助手（`~/.loongport`、`%LOCALAPPDATA%\cc.soloapi.connect`）已有数据。
4. **公开仓库严格脱敏**：
   - 当前 `soloapi-connect` 与 `susuantoken-connect-lite` **均为 Public 公开仓库**！
   - 提交的任何 Markdown 报告、JSON 证据、代码补丁中**严禁包含**：真实账号邮箱/用户名、API Key（`sk-...`）、JWT、Cookie、完整配置文件原文、含真实个人用户名的敏感路径（统一脱敏为 `%USERPROFILE%` / `%LOCALAPPDATA%`）或任何站点凭据。

---

## 三、测试机分步执行流程

### 第 1 步：克隆新仓、下载 `v1.0.1-rc.1` 并核对哈希

```powershell
git clone https://github.com/ChengFlow798/susuantoken-connect-lite.git
Set-Location .\susuantoken-connect-lite

New-Item -ItemType Directory -Force .\test-results\bin | Out-Null
curl.exe -L -o .\test-results\bin\SusuanToken-Connect.exe https://github.com/ChengFlow798/susuantoken-connect-lite/releases/download/v1.0.1-rc.1/SusuanToken-Connect.exe
curl.exe -L -o .\test-results\bin\latest.json https://github.com/ChengFlow798/susuantoken-connect-lite/releases/download/v1.0.1-rc.1/latest.json

Get-Item .\test-results\bin\SusuanToken-Connect.exe | Select-Object Name,Length
(Get-FileHash .\test-results\bin\SusuanToken-Connect.exe -Algorithm SHA256).Hash.ToLower()
# 必须严格等于：667cfadaaf0cf469e3ab1a495f4b8db927f777b59f8e0e59b560b356e87e9c6c
```

- 如本机已安装 Rust 工具链，可执行 `cargo test` 记录 15 项单元测试结果；若本机未装 MinGW/Rust，无需阻塞，直接实测上方固定候选 `SusuanToken-Connect.exe`，并在报告中如实注明。

### 第 2 步：空目录单文件启动与本机软件识别核验

1. 将 `SusuanToken-Connect.exe` 单独复制到不含任何其他 DLL 的空白子目录并从宿主外启动。
2. 确认窗口「速算通 一键接入」正常打开、无缺 `WebView2Loader.dll` 报错，右上角显示 `v1.0.1`。
3. 依次点击 `Codex`、`Claude Code`、`Claude`（桌面版）三个软件按钮，核对状态栏显示的「已安装 / 未安装」「正在运行」「已接入速算通」是否与本机真实进程和磁盘文件一致。
   - 如使用 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<端口>` 通过 CDP 驱动真实界面点击，不得替换或模拟原生 IPC；全部测试结束后必须清除该环境变量、关闭调试端口并以普通模式重开核验一次。

### 第 3 步：速算通官网真实登录与分组筛选核验

1. 新工具使用独立目录 `%LOCALAPPDATA%\SusuanTokenConnect\webview`，首次启动应显示「未登录」及「登录 / 注册」按钮。
2. 点击「登录 / 注册」，确认弹出 `https://susuantoken.com/login`（展示速算通页面）。
3. **由用户在弹出的速算通窗口完成登录**（若尚未登录，请提示用户登录一次后继续；不向用户索取密码或 Token）。
4. 登录成功后核对：
   - 官网登录窗口自动隐藏收起，主窗口账号栏变为已登录状态并展示余额，无额外新建或删除远端 Key。
   - **Codex 标签**：分组下拉框默认选中推荐的「⭐GPT-企业级pro⭐【推荐】」（第一项带 `⭐ 推荐`），纯 Claude 分组和生图分组不排在前面或被过滤。
   - **Claude Code / Claude 桌面版标签**：仅展示开放了 Messages 协议的可用分组（按用户授权，直接使用测试账号内可用的 Claude 分组测试，报告中如实记录所选分组名与默认模型）。

### 第 4 步：三客户端配置、真实首条回复与恢复闭环

按**从最安全到需关闭客户端**的顺序执行：

#### 4A. Claude Code（辅助项 · 无需关闭进程）
1. 切到 `Claude Code`，选定可用 Claude 分组，点「一键配置 Claude Code」。
2. 核对五步进度全部变绿（复用已有同名 `LoongPort/a<id>/<platform>/<group>` Key 或幂等创建 → `/v1/messages` 线路测试通过 → 检查状态 → 备份并写入 → 完成）。
3. 核对磁盘文件 `%USERPROFILE%\.claude\settings.json`：
   - 原有非托管字段保留；
   - `env.ANTHROPIC_BASE_URL` = `"https://api.soloapi.cc"`，存在 `env.ANTHROPIC_AUTH_TOKEN` 且不存在冲突的 `ANTHROPIC_API_KEY`；
   - `env.ANTHROPIC_MODEL` 及 `OPUS`/`SONNET`/`HAIKU` 角色默认模型合理，`modelPicker.options` 含该组可用文本模型。
4. 新开终端启动 `claude`（或点界面「现在打开」），核对模型菜单，**发送真实首条对话并验证一次简单文件读取工具调用**（不以工具内线路测试代替真实客户端回复）。
5. 点击工具底部「恢复原配置」，确认恢复成功后 `~/.claude/settings.json` 与第 0 步首次接入前快照哈希完全一致。

#### 4B. Claude 桌面版（辅助项 · 确认当前会话不在 Claude 桌面版内）
1. 切到 `Claude`（桌面版），选定可用 Claude 分组（需含 `claude-opus-*` / `claude-sonnet-*` / `claude-haiku-*` / `claude-fable-*` 模型），点「一键配置 Claude 桌面版」。
2. 若 Claude 桌面版正在运行，确认弹出「需要关闭 Claude 桌面版」提示；点「关闭并继续」，观察自动关闭 → 备份并写入 4 个文件 → 自动重新打开 Claude 桌面版。
3. 核对磁盘 4 个文件：
   - `%LOCALAPPDATA%\Claude\claude_desktop_config.json` 与 `%LOCALAPPDATA%\Claude-3p\claude_desktop_config.json` 的 `deploymentMode` 均为 `"3p"`；
   - `%LOCALAPPDATA%\Claude-3p\configLibrary\7bbf6154-6b71-4baa-9394-1ce05936948c.json` 存在，`inferenceModels[0]` 为默认模型且全部模型符合 Desktop 角色规范；
   - `_meta.json` 的 `appliedId` 指向该固定 ID。
4. 在自动打开的 Claude 桌面版中新建对话，验证**真实首条回复**。
5. 点击工具底部「恢复原配置」，验证自动关闭、还原 4 个文件（与首次接入前一致）并重开。

#### 4C. Codex / ChatGPT 桌面版（主打核心项）
1. **先检查当前 agent 宿主**：
   - 若当前 agent **不在** Codex 内运行：切到 `Codex`，选「⭐GPT-企业级pro⭐【推荐】」，点「一键配置 Codex」→ 确认弹窗自动关闭 Codex → 备份并合并写入 `config.toml` + `susuan-model-catalog.json` → 自动重新打开 Codex → 在 Codex 新建对话验证**模型菜单、真实首条回复及一次文件读写工具调用** → 再测底部「恢复原配置」核对 `config.toml` 与首次接入前快照哈希一致。
   - 若当前 agent **正运行在本机 Codex 内**：请测到弹出「需要关闭 Codex」确认框处点「取消」（验证点取消不会改动任何文件），然后提示用户在桌面手动完成一次「关闭 Codex → 点一键配置 Codex → 自动重开 Codex 发一条真实消息」，待重开后核对：
     - `%USERPROFILE%\.codex\auth.json` **字节与哈希完全未变**（官方登录态未受损）；
     - `config.toml` 原有用户键（如 `mcp_servers`、`windows`、`plugins` 等）完整保留，`model_provider = "custom"`，`model_catalog_json = "susuan-model-catalog.json"`，`[model_providers.custom]` 为 `base_url = "https://api.soloapi.cc/v1"`、`wire_api = "responses"`；
     - `susuan-model-catalog.json` 模型列表完整可读。

### 第 5 步：更新器离线与静默行为核验

- 当前官网 `/downloads/connect-lite/latest.json` 尚未上传（404）：确认启动时不会报错弹窗阻塞主界面；点击右上角 `v1.0.1` 显示 `v1.0.1 · 检查失败` 且主功能正常可用。
- 核对 Release 随附 `latest.json` 内 `version` 为 `"1.0.1"`、`sha256` 与实际 `SusuanToken-Connect.exe` 一致。

---

## 四、测试报告与回传方式（在旧仓回传）

全部未验证项必须写 `NOT_RUN` 或 `BLOCKED`，严禁将「配置写入成功」或「工具内线路测试 200」冒充为「真实客户端首条回复 PASS」。

1. 收尾检查：确保本机原有客户端配置已恢复到用户期望状态，清除测试用 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`，关闭调试端口。
2. 进入测试机已有的旧仓 `soloapi-connect` 目录，拉取最新分支并创建独立回传分支：
   ```powershell
   Set-Location <soloapi-connect本地目录>
   git fetch origin
   git switch -c codex/test-pc-lite-20261130 origin/codex/online-catalog-20261102
   ```
3. 按下方结构新建脱敏报告 `docs/test-reports/2026-11-30-test-pc-a-lite-1.0.1.md`（及可选脱敏证据 `docs/test-reports/evidence/2026-11-30-pc-a-lite-1.0.1.json`）：
   - 固定版本与环境表（测试源码提交、实际运行 `SusuanToken-Connect.exe` 的大小与 SHA256、操作系统版本、宿主隔离方式）；
   - 逐项结果表（空目录单文件启动、速算通登录与分组筛选、Claude Code 闭环与恢复、Claude 桌面版闭环与恢复、Codex 闭环与恢复、备份与 `auth.json` 完整性、更新器未上线静默表现——分别标注 `PASS / FAIL / BLOCKED / NOT_RUN`）；
   - 发现的问题、复现步骤与修复建议（若在本地改了新仓源码验证修复，可将脱敏 `patch` 放在 `docs/test-reports/evidence/` 或同步推到新仓分支并在报告注明）。
4. 在旧仓 `HANDOFF.md` 顶部新增一小节回执（写明回传分支名、提交 SHA、测试包 SHA256 与一句话结论）。
5. **提交前最后脱敏自检**：运行 `git diff --cached` 检查确认无任何邮箱、Key、Token、未脱敏路径后，推送分支：
   ```powershell
   git add docs/test-reports/2026-11-30-test-pc-a-lite-1.0.1.md HANDOFF.md
   git commit -m "test: report pc-a acceptance for connect-lite v1.0.1-rc.1"
   git push -u origin codex/test-pc-lite-20261130
   ```
