# 测试机（`pc-a`）接手与执行手册（轻量免安装版 `v1.0.2-rc.1`）

更新时间：2026-12-01（北京时间）

本文件是备用测试机（`pc-a`）的执行入口。主电脑已审阅 `pc-a` 回传的 `v1.0.1-rc.1` 报告及「Codex 拉不到推理等级」反馈，全部修复为 **`v1.0.2-rc.1`**。请重点复测下方 3 项修复与 Codex 闭环，并将报告**推送到旧仓 `ChengFlow798/soloapi-connect`**（⚠️ 测试机对本新仓无推送权限，切勿只写在本新仓本地 `README.md` 而不推送到旧仓，否则主电脑在远端看不到）。

---

## 一、固定本轮待测候选（`v1.0.2-rc.1`）

| 项目 | 固定值 |
|---|---|
| 新主仓库（Public，只读拉取） | https://github.com/ChengFlow798/susuantoken-connect-lite |
| **双向通讯与唯一回传仓库（Public）** | https://github.com/ChengFlow798/soloapi-connect |
| 候选程序版本号 | `1.0.2`（界面右上角显示 `v1.0.2`） |
| 候选程序源码提交 | `56e6d4eb40b8c89cc1b99be2e98a39e244419ade` |
| GitHub 预发布标签 | [`v1.0.2-rc.1`](https://github.com/ChengFlow798/susuantoken-connect-lite/releases/tag/v1.0.2-rc.1) |
| 单文件程序名 | `SusuanToken-Connect.exe` |
| 文件大小 / Windows 签名 | `1,451,520` 字节 / 未做 Authenticode 代码签名（软件内更新采用独立 Ed25519 签名清单） |
| **文件 SHA256（必核）** | `958cc72ab39e5b54bc2e81e966fbd58b5c6b8c983d80060dbcaffd92d4051b57` |
| 随附更新清单样本 | `latest.json`（同 Release 附件） |

### 本版相对 `v1.0.1-rc.1` 的 3 项修复

1. **修复 Codex 拉不到推理等级（核心修复）**：
   - 旧版 `official_models()` 只读 `~/.codex/models_cache.json`，且无缓存回退仅匹配 `gpt-5*`，导致无官方登录缓存的机器上 `gpt-6.2-sol`、`gpt-6-astra` 等全部落入空 `supported_reasoning_levels: []`。
   - `1.0.2` 依次合并：① 本机商店版 `OpenAI.Codex`（`InstallLocation\app\resources\codex.exe`）/ 插件 / CLI 的 `codex debug models --bundled` 官方内置目录；② `~/.codex/models_cache.json`；③ `gpt-6*` / `gpt-5.6*`（`low, medium, high, xhigh, max, ultra`）与 `gpt-5*` / `o3*` / `o4*`（`low, medium, high, xhigh`）家族模板及第三方精选推理表 `codex_curated_reasoning_levels.json`。同时在 `config.toml` 自动保留用户已选合法推理档位或设为 `"high"`。
2. **修复 `LITE101-01`（Codex 下拉框混入生图/视频组）**：旧接口未返回模型列表时，自动过滤名称含 `image`、`生图`、`绘图`、`绘画`、`seedance`、`sora`、`video`、`视频`、`banana`、`flux`、`midjourney`、`tts`、`语音` 等媒体专用分组；分组副标题明确提示「点击一键配置时自动读取可用模型」。
3. **修复 `LITE101-02`（Claude 桌面版成功提示文案）**：修正为「Claude 桌面版已接入速算通（已导入 N 个模型，推荐 `<model>`，可在对话模型菜单中切换）」，不再误称已覆盖客户端历史选中偏好。

---

## 二、执行前四条红线（必读）

1. **严禁终止承载当前会话的宿主客户端**：若当前 agent 运行在 Codex 内，绝不要在 agent 会话里对运行中的宿主 Codex 点击「关闭并继续」；关闭宿主 Codex → 点击「一键配置 Codex」→ 自动重开并发首条消息这一步交由用户在普通桌面点击，随后由 agent 核对文件、推理等级菜单与恢复结果。
2. **宿主外普通环境运行被测单文件**：将 `SusuanToken-Connect.exe` 放到仓库外空白目录启动，避免 MSIX 虚拟化 `%LOCALAPPDATA%`。
3. **保留已有本地改动与独立快照**：若本机 `susuantoken-connect-lite` 工作区有未提交笔记，先另存保留，不强制重置；修改客户端配置前确认仓库外原始快照完好。
4. **公开仓库严格脱敏 + 推送到旧仓**：`soloapi-connect` 与 `susuantoken-connect-lite` 均为 Public 公开仓库，严禁提交任何邮箱、API Key、JWT、完整配置原文或个人隐私路径；**所有测试报告与通讯内容一律提交并 `git push` 到旧仓 `ChengFlow798/soloapi-connect` 的 `codex/test-pc-lite-*` 分支**。

---

## 三、`v1.0.2-rc.1` 复测与收尾流程

### 第 1 步：下载 `v1.0.2-rc.1` 并核对哈希

```powershell
New-Item -ItemType Directory -Force .\test-results\bin-102 | Out-Null
curl.exe -L -o .\test-results\bin-102\SusuanToken-Connect.exe https://github.com/ChengFlow798/susuantoken-connect-lite/releases/download/v1.0.2-rc.1/SusuanToken-Connect.exe
curl.exe -L -o .\test-results\bin-102\latest.json https://github.com/ChengFlow798/susuantoken-connect-lite/releases/download/v1.0.2-rc.1/latest.json

Get-Item .\test-results\bin-102\SusuanToken-Connect.exe | Select-Object Name,Length
(Get-FileHash .\test-results\bin-102\SusuanToken-Connect.exe -Algorithm SHA256).Hash.ToLower()
# 必须严格等于：958cc72ab39e5b54bc2e81e966fbd58b5c6b8c983d80060dbcaffd92d4051b57
```

### 第 2 步：核验两项 P2 修复（无需关闭宿主即可直接核验）

1. 从宿主外启动 `test-results\bin-102\SusuanToken-Connect.exe`，确认右上角显示 `v1.0.2`，且直接继承 `%LOCALAPPDATA%\SusuanTokenConnect\webview` 中的已登录状态。
2. **`LITE101-01` 复测**：在 `Codex` 标签展开分组下拉框，确认 `GPT Image`、`Seedance`、`Nano Banana` 等 5 个媒体组已被剔除，「⭐GPT-企业级pro⭐【推荐】」仍为首项默认推荐，副标题显示「点击一键配置时自动读取可用模型」。
3. **`LITE101-02` 复测**：在 `Claude`（桌面版）执行一次配置并恢复，确认完成提示已改为「已导入 N 个模型，推荐 …，可在对话模型菜单中切换」。

### 第 3 步：核验 Codex 一键配置、**推理等级菜单**、真实首条回复与恢复

1. 由用户在普通桌面关闭承载会话的 Codex（若 agent 不在 Codex 内则直接确认弹窗自动关闭），在 `v1.0.2` 点击「一键配置 Codex」（选「⭐GPT-企业级pro⭐【推荐】」），等待自动重开 Codex。
2. **重点核验推理等级（Reasoning Effort）**：
   - 核对磁盘 `%USERPROFILE%\.codex\susuan-model-catalog.json` 中 `gpt-6.2-sol` / `gpt-6-astra` 等条目的 `supported_reasoning_levels` 非空（含 `low, medium, high, xhigh, max, ultra`）；
   - 核对本机商店版 `& "<OpenAI.Codex InstallLocation>\app\resources\codex.exe" debug models` 解析无报错且输出完整推理等级；
   - 在重新打开的 Codex 界面确认**模型菜单与推理强度（Low / Medium / High / Extra high 等）正常可见可选**，发送**真实首条对话**并验证一次基础文件工具调用；
   - 核对 `%USERPROFILE%\.codex\auth.json` 哈希未变，`config.toml` 非托管键完整保留。
3. 测试点击底部「恢复原配置」，核对 Codex 配置精确还原到首次接入前基线。

### 第 4 步：在旧仓 `soloapi-connect` 推送脱敏报告

```powershell
Set-Location <soloapi-connect本地目录>
git fetch origin
git switch -c codex/test-pc-lite-20261201 origin/codex/online-catalog-20261102
# 新增 docs/test-reports/2026-12-01-test-pc-a-lite-1.0.2.md 并更新 HANDOFF.md 顶部回执
# git diff --cached 确认无任何邮箱、Key、JWT、完整配置或个人路径后：
git push -u origin codex/test-pc-lite-20261201
```
