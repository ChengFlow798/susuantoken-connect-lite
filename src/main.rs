#![windows_subsystem = "windows"]
//! 速算通 一键接入 — portable one-click configurator for Codex and Claude.

mod backup;
mod claude;
mod codex;
mod loader;
mod models;
mod procs;
mod update;

use models::{RawGroup, Target};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Window, WindowBuilder},
};
use wry::{http::Request, http::Response, WebContext, WebView, WebViewBuilder};

/// User-facing website (速算通 branding, login, recharge and same-origin API proxy).
pub const WEBSITE: &str = "https://susuantoken.com";
/// Model gateway base URL written into Codex / Claude configurations.
pub const SITE: &str = "https://api.soloapi.cc";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const UI_HTML: &str = include_str!("ui.html");
const SITE_BRIDGE: &str = include_str!("site_bridge.js");
const WEBVIEW_MISSING: &str = "这台电脑缺少 Microsoft Edge WebView2 运行时。\n请在浏览器打开 https://go.microsoft.com/fwlink/p/?LinkId=2124703 下载安装后，再运行本工具。";

enum UserEvent {
    ToMain(String),
    ToSite(String),
    ShowSite(String),
    HideSite,
    Restart(PathBuf),
}

#[derive(Default)]
struct Shared {
    site_ready: bool,
    queued: Vec<String>,
    /// site request id -> UI request id
    pending: HashMap<u64, u64>,
    launchers: HashMap<&'static str, String>,
    update: Option<update::Manifest>,
    logged_in: bool,
    login_window_open: bool,
}

type State = Arc<Mutex<Shared>>;

fn reply_js(id: u64, result: Result<Value, String>) -> String {
    let msg = match result {
        Ok(data) => json!({"id": id, "ok": true, "data": data}),
        Err(error) => json!({"id": id, "ok": false, "error": error}),
    };
    format!("window.__native({msg})")
}

fn event_js(event: &str, data: Value) -> String {
    format!("window.__native({})", json!({"event": event, "data": data}))
}

fn target_arg(args: &Value) -> Result<Target, String> {
    args["target"]
        .as_str()
        .and_then(Target::parse)
        .ok_or_else(|| "未知的软件类型".to_string())
}

fn target_key(t: Target) -> &'static str {
    match t {
        Target::Codex => "codex",
        Target::ClaudeCode => "claude-code",
        Target::ClaudeDesktop => "claude-desktop",
    }
}

fn files_for(t: Target) -> Vec<PathBuf> {
    match t {
        Target::Codex => codex::files(),
        Target::ClaudeCode => claude::code_files(),
        Target::ClaudeDesktop => claude::desktop_files(),
    }
}

fn official_base(u: &str) -> bool {
    u.starts_with(SITE) || u.starts_with(WEBSITE)
}

fn configured(t: Target) -> bool {
    match t {
        Target::Codex => std::fs::read_to_string(codex::config_dir().join("config.toml"))
            .ok()
            .and_then(|s| s.parse::<toml_edit::DocumentMut>().ok())
            .is_some_and(|d| {
                d["model_provider"].as_str() == Some(codex::PROVIDER_ID)
                    && d["model_providers"][codex::PROVIDER_ID]["base_url"]
                        .as_str()
                        .is_some_and(official_base)
            }),
        Target::ClaudeCode => std::fs::read(claude::code_dir().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .is_some_and(|v| v["env"]["ANTHROPIC_BASE_URL"].as_str().is_some_and(official_base)),
        Target::ClaudeDesktop => std::fs::read(claude::desktop_paths().profile)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .is_some_and(|v| v["inferenceGatewayBaseUrl"].as_str().is_some_and(official_base)),
    }
}

fn detect(t: Target) -> Value {
    let running = procs::running(t);
    let installed = match t {
        Target::ClaudeCode => !running.is_empty() || procs::claude_code_installed(),
        _ => !running.is_empty() || procs::find_launcher(t, &[]).is_some(),
    };
    let dir = match t {
        Target::Codex => codex::config_dir(),
        Target::ClaudeCode => claude::code_dir(),
        Target::ClaudeDesktop => claude::desktop_paths().threep,
    };
    json!({
        "installed": installed,
        "running": !running.is_empty(),
        "configured": configured(t),
        "configDir": dir.display().to_string(),
        "hasBackup": backup::has_backup(target_key(t)),
    })
}

/// Commands that may block (process / file / network work) run off the UI thread.
fn blocking(cmd: &str, args: &Value, state: &State) -> Result<Value, String> {
    match cmd {
        "detect" => Ok(detect(target_arg(args)?)),
        "close" => {
            let t = target_arg(args)?;
            let running = procs::running(t);
            if let Some(l) = procs::find_launcher(t, &running) {
                state.lock().unwrap().launchers.insert(target_key(t), l);
            }
            procs::close(t)?;
            Ok(json!({}))
        }
        "launch" => {
            let t = target_arg(args)?;
            let known = state.lock().unwrap().launchers.get(target_key(t)).cloned();
            let launcher = known
                .or_else(|| procs::find_launcher(t, &[]))
                .ok_or("找不到启动方式，请手动打开软件")?;
            procs::launch(&launcher)?;
            Ok(json!({}))
        }
        "apply" => {
            let t = target_arg(args)?;
            let key = args["key"].as_str().filter(|k| !k.is_empty()).ok_or("缺少密钥")?;
            let model = args["model"].as_str().filter(|m| !m.is_empty()).ok_or("缺少模型")?;
            let models: Vec<String> = serde_json::from_value(args["models"].clone()).map_err(|_| "模型列表无效")?;
            if !models.iter().any(|m| m == model) {
                return Err("所选模型不在分组授权列表中".into());
            }
            if t != Target::ClaudeCode && !procs::running(t).is_empty() {
                return Err("软件仍在运行，请关闭后重试；配置没有修改".into());
            }
            let dir = backup::backup(target_key(t), &files_for(t))?;
            let written = match t {
                Target::Codex => codex::apply(&format!("{SITE}/v1"), key, model, &models)
                    .map(|a| a.config_dir.join("config.toml")),
                Target::ClaudeCode => claude::apply_code(SITE, key, model, &models),
                Target::ClaudeDesktop => claude::apply_desktop(SITE, key, model, &models),
            };
            match written {
                Ok(path) => Ok(json!({"path": path.display().to_string(), "backup": dir.display().to_string()})),
                Err(e) => {
                    // Put back exactly what was there before this attempt.
                    let _ = backup::restore_latest(target_key(t));
                    Err(format!("{e}（已自动还原）"))
                }
            }
        }
        "restore" => {
            let t = target_arg(args)?;
            let running = procs::running(t);
            let relaunch = t != Target::ClaudeCode && !running.is_empty();
            let launcher = procs::find_launcher(t, &running);
            if relaunch {
                procs::close(t)?;
            }
            let done = backup::restore_original(target_key(t))?;
            if relaunch {
                if let Some(l) = launcher {
                    let _ = procs::launch(&l);
                }
            }
            Ok(json!(done))
        }
        "check_update" => {
            let m = update::check(VERSION)?;
            state.lock().unwrap().update = m.clone();
            Ok(serde_json::to_value(m).unwrap_or(Value::Null))
        }
        "open_claude_code" => procs::open_claude_code().map(|_| json!({})),
        _ => Err(format!("未知命令 {cmd}")),
    }
}

fn handle_main_ipc(body: &str, state: &State, proxy: &EventLoopProxy<UserEvent>, seq: &Arc<AtomicU64>) {
    let Ok(msg) = serde_json::from_str::<Value>(body) else { return };
    let id = msg["id"].as_u64().unwrap_or(0);
    let cmd = msg["cmd"].as_str().unwrap_or_default().to_string();
    let args = msg["args"].clone();
    let send = |r: Result<Value, String>| {
        let _ = proxy.send_event(UserEvent::ToMain(reply_js(id, r)));
    };
    match cmd.as_str() {
        "init" => {
            send(Ok(json!({"version": VERSION})));
            let (p, st) = (proxy.clone(), state.clone());
            std::thread::spawn(move || {
                if let Ok(Some(m)) = update::check(VERSION) {
                    st.lock().unwrap().update = Some(m.clone());
                    let _ = p.send_event(UserEvent::ToMain(event_js(
                        "update",
                        serde_json::to_value(m).unwrap_or(Value::Null),
                    )));
                }
            });
            // Replay the last known login state for a freshly loaded UI.
            let s = state.lock().unwrap();
            if s.site_ready {
                let _ = proxy.send_event(UserEvent::ToSite("window.__susuan && window.__susuan.reauth()".into()));
            }
        }
        "site" => {
            let op = args["op"].as_str().unwrap_or_default();
            if !matches!(op, "profile" | "catalog" | "prepare" | "test" | "logout") {
                return send(Err("不支持的操作".into()));
            }
            let sid = seq.fetch_add(1, Ordering::SeqCst);
            let js = format!(
                "window.__susuan && window.__susuan.run({sid}, {}, {})",
                json!(op),
                args["args"]
            );
            let mut s = state.lock().unwrap();
            s.pending.insert(sid, id);
            if s.site_ready {
                let _ = proxy.send_event(UserEvent::ToSite(js));
            } else {
                s.queued.push(js);
            }
            drop(s);
            let (proxy, state) = (proxy.clone(), state.clone());
            let timeout = if op == "prepare" || op == "test" { 90 } else { 45 };
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(timeout));
                if let Some(ui) = state.lock().unwrap().pending.remove(&sid) {
                    let _ = proxy.send_event(UserEvent::ToMain(reply_js(
                        ui,
                        Err("连接官网超时，请检查网络后重试".into()),
                    )));
                }
            });
        }
        "filter_groups" => {
            let r = (|| {
                let t = target_arg(&args)?;
                let groups: Vec<RawGroup> = serde_json::from_value(args["catalog"]["groups"].clone())
                    .map_err(|_| "分组目录格式无效".to_string())?;
                Ok(serde_json::to_value(models::groups_for(t, &groups)).unwrap())
            })();
            send(r);
        }
        "pick_model" => {
            let r = (|| {
                let t = target_arg(&args)?;
                let raw: Vec<String> = serde_json::from_value(args["models"].clone()).unwrap_or_default();
                let group = RawGroup {
                    id: 0,
                    name: String::new(),
                    platform: String::new(),
                    rate: 0.0,
                    allow_messages: None,
                    models: raw,
                    model_targets: None,
                    recommended: Default::default(),
                };
                let list = models::models_for(t, &group);
                let preferred = args["preferred"].as_str().filter(|p| !p.is_empty());
                let model = models::recommend_model(t, &list, preferred).unwrap_or_default();
                Ok(json!({"models": list, "model": model}))
            })();
            send(r);
        }
        "show_site" => {
            let path = args["path"].as_str().unwrap_or("/");
            let path = if path.starts_with('/') { path } else { "/" };
            state.lock().unwrap().login_window_open = path == "/login";
            let _ = proxy.send_event(UserEvent::ShowSite(format!("{WEBSITE}{path}")));
            send(Ok(json!({})));
        }
        "open_url" => {
            if let Some(u) = args["url"].as_str() {
                procs::open_url(u);
            }
            send(Ok(json!({})));
        }
        "update_now" => {
            let (proxy, state) = (proxy.clone(), state.clone());
            std::thread::spawn(move || {
                let m = state.lock().unwrap().update.clone();
                let r = match m {
                    Some(m) => update::install(&m),
                    None => Err("没有可用的更新".into()),
                };
                match r {
                    Ok(exe) => {
                        let _ = proxy.send_event(UserEvent::ToMain(reply_js(id, Ok(json!({})))));
                        let _ = proxy.send_event(UserEvent::Restart(exe));
                    }
                    Err(e) => {
                        let _ = proxy.send_event(UserEvent::ToMain(reply_js(id, Err(e))));
                    }
                }
            });
        }
        _ => {
            let (proxy, state) = (proxy.clone(), state.clone());
            std::thread::spawn(move || {
                let r = blocking(&cmd, &args, &state);
                let _ = proxy.send_event(UserEvent::ToMain(reply_js(id, r)));
            });
        }
    }
}

fn handle_site_ipc(req: &Request<String>, state: &State, proxy: &EventLoopProxy<UserEvent>) {
    // Only the official website origin may talk to the native side.
    let uri = req.uri().to_string();
    if !(uri == WEBSITE || uri.starts_with(&format!("{WEBSITE}/"))) {
        return;
    }
    let Ok(msg) = serde_json::from_str::<Value>(req.body()) else { return };
    match msg["kind"].as_str() {
        Some("ready") => {
            let mut s = state.lock().unwrap();
            s.site_ready = true;
            for js in s.queued.drain(..) {
                let _ = proxy.send_event(UserEvent::ToSite(js));
            }
        }
        Some("auth") => {
            let logged_in = msg["state"] == "in";
            let mut s = state.lock().unwrap();
            let hide = logged_in && !s.logged_in && s.login_window_open;
            s.logged_in = logged_in;
            if hide {
                s.login_window_open = false;
                let _ = proxy.send_event(UserEvent::HideSite);
            }
            drop(s);
            let _ = proxy.send_event(UserEvent::ToMain(event_js(
                "auth",
                json!({"state": msg["state"], "user": msg["user"]}),
            )));
        }
        Some("result") => {
            let sid = msg["id"].as_u64().unwrap_or(u64::MAX);
            if let Some(ui) = state.lock().unwrap().pending.remove(&sid) {
                let r = if msg["ok"] == true {
                    Ok(msg["data"].clone())
                } else {
                    Err(msg["error"].as_str().unwrap_or("操作失败").to_string())
                };
                let _ = proxy.send_event(UserEvent::ToMain(reply_js(ui, r)));
            }
        }
        _ => {}
    }
}

fn main_origin_ok(uri: &str) -> bool {
    uri.starts_with("http://lite.localhost") || uri.starts_with("lite://")
}

fn main() {
    update::cleanup_old();
    if let Err(e) = loader::preload() {
        loader::fatal(&format!("启动组件加载失败：{e}"));
    }
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let state: State = Arc::new(Mutex::new(Shared::default()));
    let seq = Arc::new(AtomicU64::new(1));

    let data_dir = backup::data_dir().join("webview");
    let mut context = WebContext::new(Some(data_dir));

    let main_window = WindowBuilder::new()
        .with_title("速算通 一键接入")
        .with_inner_size(LogicalSize::new(500.0, 800.0))
        .with_min_inner_size(LogicalSize::new(420.0, 600.0))
        .build(&event_loop)
        .expect("window");
    let site_window = WindowBuilder::new()
        .with_title("速算通 官网")
        .with_inner_size(LogicalSize::new(1100.0, 780.0))
        .with_visible(false)
        .build(&event_loop)
        .expect("window");

    let (p1, s1, q1) = (proxy.clone(), state.clone(), seq.clone());
    let main_view = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("lite".into(), |_id, _req| {
            Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                .body(Cow::Borrowed(UI_HTML.as_bytes()))
                .unwrap()
        })
        .with_url("lite://localhost/")
        .with_ipc_handler(move |req: Request<String>| {
            if main_origin_ok(&req.uri().to_string()) {
                handle_main_ipc(req.body(), &s1, &p1, &q1);
            }
        })
        .with_navigation_handler(|url| {
            if main_origin_ok(&url) {
                true
            } else {
                procs::open_url(&url);
                false
            }
        })
        .with_devtools(cfg!(debug_assertions))
        .build(&main_window)
        .unwrap_or_else(|_| loader::fatal(WEBVIEW_MISSING));

    let (p2, s2) = (proxy.clone(), state.clone());
    let site_view = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(format!("{WEBSITE}/dashboard"))
        .with_initialization_script(SITE_BRIDGE)
        .with_ipc_handler(move |req: Request<String>| handle_site_ipc(&req, &s2, &p2))
        .with_new_window_req_handler(|url, _features| {
            procs::open_url(&url);
            wry::NewWindowResponse::Deny
        })
        .with_devtools(cfg!(debug_assertions))
        .build(&site_window)
        .unwrap_or_else(|_| loader::fatal(WEBVIEW_MISSING));

    let views: (WebView, WebView, Window, Window) = (main_view, site_view, main_window, site_window);
    let state_loop = state.clone();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let (main_view, site_view, main_window, site_window) = &views;
        match event {
            Event::UserEvent(UserEvent::ToMain(js)) => {
                let _ = main_view.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::ToSite(js)) => {
                let _ = site_view.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::ShowSite(url)) => {
                state_loop.lock().unwrap().site_ready = false;
                let _ = site_view.load_url(&url);
                site_window.set_visible(true);
                site_window.set_focus();
            }
            Event::UserEvent(UserEvent::HideSite) => {
                site_window.set_visible(false);
                main_window.set_focus();
            }
            Event::UserEvent(UserEvent::Restart(exe)) => {
                let _ = std::process::Command::new(exe).spawn();
                std::process::exit(0);
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
                if window_id == site_window.id() {
                    site_window.set_visible(false);
                    state_loop.lock().unwrap().login_window_open = false;
                } else {
                    std::process::exit(0);
                }
            }
            _ => {}
        }
    });
}
