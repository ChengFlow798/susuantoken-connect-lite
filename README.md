# 速算通 一键接入（轻量版）

给小白用的免安装小工具：双击运行 → 登录速算通 → 点「一键配置」，自动把 **Codex（ChatGPT 桌面版）** 接入速算通。Claude Code、Claude 桌面版为辅助选项。

单个 exe，无需安装，不常驻后台，不要管理员权限。

- **两台电脑交接、测试机分步执行手册与双向通讯约定：** [HANDOFF.md](HANDOFF.md)（⚠️ 测试机回传报告请 `git push` 到旧仓 `ChengFlow798/soloapi-connect` 的 `codex/test-pc-lite-*` 分支，不要只改本仓本地未推送文件）
- **当前测试候选下载：** [`v1.0.2-rc.1` · `SusuanToken-Connect.exe`](https://github.com/ChengFlow798/susuantoken-connect-lite/releases/tag/v1.0.2-rc.1)（源码提交 `56e6d4eb40b8c89cc1b99be2e98a39e244419ade`，`1,451,520` 字节，SHA256：`958cc72ab39e5b54bc2e81e966fbd58b5c6b8c983d80060dbcaffd92d4051b57`）

## 用户流程

1. 官网下载 `SusuanToken-Connect.exe`，双击运行。没有代码签名证书时，Windows 可能提示「已保护你的电脑」，点「更多信息 → 仍要运行」。
2. 点「登录 / 注册」，在弹出的官网窗口登录。登录后窗口自动收起，登录状态保存在本机，下次打开无需重登。
3. 默认选中 Codex 和推荐分组（优先「GPT 企业级 Pro」），点「一键配置 Codex」：
   取得分组密钥 → 测试线路 → 关闭 Codex（先弹窗确认）→ 备份并写入配置 → 重新打开 Codex。
4. 出问题时点「恢复原配置」，会恢复到第一次用本工具接入之前的样子。

## 工作原理与安全

- **登录凭证不离开官网页面**：官网登录页在工具内置的浏览器窗口（WebView2）里打开。分组、密钥、模型等请求都在官网页面内用页面自己的登录发出，原生层只拿到所选分组的 API Key，不读取、不保存账号登录凭证。
- 原生层只接受官网 `https://susuantoken.com` 页面发来的消息；本地界面只接受内置页面的消息；写入客户端的网关地址保持 `https://api.soloapi.cc`。
- 密钥复用已有同名 Key（`LoongPort/a<账号>/<平台>/<分组>`，与旧版助手一致），没有时带 `Idempotency-Key` 新建，**从不删除 Key**。
- 写配置前把目标文件备份到 `%LOCALAPPDATA%\SusuanTokenConnect\backups\<软件>\<时间>\`；写入失败自动还原；写入用临时文件 + 原子替换，并拒绝符号链接。
- 只有在弹窗确认后才关闭 Codex / Claude 桌面版（先正常关闭，8 秒后仍在才强制结束）。

## 写了哪些文件

| 软件 | 文件 | 内容 |
|---|---|---|
| Codex | `%CODEX_HOME%` 或 `%USERPROFILE%\.codex\config.toml` | `model_provider="custom"`、`model`、`model_catalog_json`、`[model_providers.custom]`（`base_url=https://api.soloapi.cc/v1`，`wire_api="responses"`，`experimental_bearer_token`）。其他设置原样保留，不动 `auth.json` |
| Codex | 同目录 `susuan-model-catalog.json` | 分组模型目录（官方模型优先复用 `models_cache.json` 中的官方条目） |
| Claude Code | `%CLAUDE_CONFIG_DIR%` 或 `%USERPROFILE%\.claude\settings.json` | `env.ANTHROPIC_BASE_URL/AUTH_TOKEN/MODEL` 及角色模型、`modelPicker` |
| Claude 桌面版 | `%LOCALAPPDATA%\Claude*\…` 4 个文件 | 第三方网关 profile，`deploymentMode=3p` |

## 软件内更新

- 启动时读取 `https://susuantoken.com/downloads/connect-lite/latest.json`。有新版本时顶部显示「发现新版本」，可选「立即更新」或「暂不更新」（只关闭本次提醒，下次启动仍会提示）。点版本号可手动检查。
- 「立即更新」：下载 → 校验 SHA256 与 Ed25519 签名（公钥内置于 `resources/update_public_key.txt`，下载地址必须在官网域名下）→ 原地替换 exe → 自动重启。程序所在目录不可写时，提示到官网重新下载。
- 签名私钥只在发布机：`%USERPROFILE%\.susuan-connect-release\update.key`，**不进 Git，务必另行备份**。丢失后已发出去的版本将无法自动更新。

## 构建与发布

需要 Rust（`x86_64-pc-windows-gnu`）和 MinGW（`%LOCALAPPDATA%\mingw-winlibs\mingw64\bin`）。

```powershell
cargo test
.\scripts\release.ps1 -Notes "更新说明"
```

生成到 `dist\<版本>\`。上传到官网静态目录 `/downloads/connect-lite/`：先传 `releases\<版本>\`，再传 `SusuanToken-Connect.exe`（官网下载按钮用的固定地址），**最后**传 `latest.json`（设置 `Cache-Control: no-store`）。发新版时先改 `Cargo.toml` 的 `version`。

## 已知限制

- Codex 配置目录按 `CODEX_HOME`（进程或用户环境变量）和默认 `%USERPROFILE%\.codex` 确定，没有读取运行中进程的环境；多套 Codex 环境的特殊机器需人工确认。
- 未做 Windows 代码签名。
- 需要 WebView2（Windows 10/11 一般已自带）。

### 推理强度回归验收（v1.0.2-rc.1）

旧版在本机缺少 `models_cache.json` 时，为 `gpt-6.2-astra` 写入空的 `supported_reasoning_levels`，导致 Codex 中没有推理强度可选。候选版已更新模型目录生成逻辑，开发者可按以下步骤复验。

1. 在没有 `models_cache.json` 的临时 Codex 配置目录中，重新导入含 `gpt-6.2-astra` 的分组，检查生成的 `susuan-model-catalog.json` 中该模型的档位和默认值。
2. 打开 Codex，选择该模型，确认菜单与生成的目录一致。对照速算通实际支持的档位发起请求，记录所选值和接口结果。家族模板提供的候选值仍需由服务商能力或实测确认。
3. 回归检查本机已有同名模型缓存，以及依赖模板的 `gpt-5` 模型。更多实现细节见 [开发交接说明](HANDOFF.md)。

## 许可

本工具为 SoloAPI 自有代码；配置规则参考了 SoloAPI Connect（基于 MIT 许可的 cc-switch / LoongPort），见 `LICENSE-UPSTREAM-MIT.txt`。
