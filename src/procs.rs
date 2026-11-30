//! Detect, close and launch the target desktop clients.
use crate::models::Target;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
    pub exe: Option<PathBuf>,
}

fn snapshot() -> Vec<Proc> {
    let Ok(mut sys) = System::new() else { return vec![] };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
    );
    sys.processes()
        .iter()
        .map(|(pid, p)| Proc {
            pid: pid.as_u32(),
            name: p.name().to_string_lossy().to_string(),
            exe: p.exe().map(|e| e.to_path_buf()),
        })
        .collect()
}

fn exe_lower(p: &Proc) -> String {
    p.exe
        .as_ref()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_claude_desktop(p: &Proc) -> bool {
    let exe = exe_lower(p);
    p.name.eq_ignore_ascii_case("claude.exe")
        && (exe.contains("\\windowsapps\\claude_")
            || exe.contains("\\anthropicclaude\\")
            || exe.contains("\\programs\\claude\\"))
}

/// Main processes of the target client (the ones we close and relaunch).
pub fn running(target: Target) -> Vec<Proc> {
    snapshot()
        .into_iter()
        .filter(|p| match target {
            Target::Codex => {
                p.name.eq_ignore_ascii_case("ChatGPT.exe") || p.name.eq_ignore_ascii_case("Codex.exe")
            }
            Target::ClaudeDesktop => is_claude_desktop(p),
            Target::ClaudeCode => {
                p.name.eq_ignore_ascii_case("claude.exe") && !is_claude_desktop(p)
            }
        })
        .collect()
}

/// Ask the client to close (WM_CLOSE), then force-terminate whatever remains.
pub fn close(target: Target) -> Result<(), String> {
    let image = match target {
        Target::Codex => vec!["ChatGPT.exe", "Codex.exe"],
        Target::ClaudeDesktop => vec!["claude.exe"],
        Target::ClaudeCode => return Ok(()),
    };
    let pids = |t| running(t).into_iter().map(|p| p.pid).collect::<Vec<_>>();
    let graceful = |pid: u32| {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    };
    for pid in pids(target) {
        graceful(pid);
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline && !pids(target).is_empty() {
        std::thread::sleep(Duration::from_millis(400));
    }
    for pid in pids(target) {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline && !pids(target).is_empty() {
        std::thread::sleep(Duration::from_millis(300));
    }
    if pids(target).is_empty() {
        Ok(())
    } else {
        Err(format!("{} 没能完全关闭，请手动关闭后再试", image.join(" / ")))
    }
}

/// AppUserModelID derived from a packaged (MSIX) executable path, e.g.
/// `...\WindowsApps\OpenAI.Codex_26.1_x64__2p2nqsd0c76g0\app\ChatGPT.exe`
/// -> `OpenAI.Codex_2p2nqsd0c76g0!App`.
fn aumid_from_exe(exe: &str, app_id: &str) -> Option<String> {
    let lower = exe.to_ascii_lowercase();
    let idx = lower.find("\\windowsapps\\")? + "\\windowsapps\\".len();
    let folder = exe[idx..].split('\\').next()?;
    let (name, rest) = folder.split_once('_')?;
    let publisher = rest.rsplit("__").next()?;
    if publisher.is_empty() || publisher == rest {
        return None;
    }
    Some(format!("{name}_{publisher}!{app_id}"))
}

fn start_apps() -> Vec<(String, String)> {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ForEach-Object { $_.Name + \"`t\" + $_.AppID }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let Ok(out) = out else { return vec![] };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(n, a)| (n.trim().to_string(), a.trim().to_string()))
        .collect()
}

/// Find how to launch the client: an AppUserModelID or an exe path.
pub fn find_launcher(target: Target, running_now: &[Proc]) -> Option<String> {
    for p in running_now {
        if let Some(exe) = &p.exe {
            let app = if target == Target::Codex { "App" } else { "Claude" };
            if let Some(id) = aumid_from_exe(&exe.to_string_lossy(), app) {
                return Some(format!("aumid:{id}"));
            }
            return Some(format!("exe:{}", exe.display()));
        }
    }
    let apps = start_apps();
    let pick = |pred: &dyn Fn(&str, &str) -> bool| {
        apps.iter().find(|(n, a)| pred(n, a)).map(|(_, a)| format!("aumid:{a}"))
    };
    match target {
        Target::Codex => pick(&|_, a| a.starts_with("OpenAI.Codex_"))
            .or_else(|| pick(&|_, a| a.eq_ignore_ascii_case("com.openai.codex")))
            .or_else(|| pick(&|n, _| n.eq_ignore_ascii_case("Codex"))),
        Target::ClaudeDesktop => pick(&|_, a| a.to_ascii_lowercase().starts_with("claude_"))
            .or_else(|| pick(&|n, _| n.eq_ignore_ascii_case("Claude")))
            .or_else(|| {
                let local = std::env::var("LOCALAPPDATA").ok()?;
                [
                    format!("{local}\\AnthropicClaude\\claude.exe"),
                    format!("{local}\\Programs\\Claude\\Claude.exe"),
                ]
                .into_iter()
                .find(|p| std::path::Path::new(p).is_file())
                .map(|p| format!("exe:{p}"))
            }),
        Target::ClaudeCode => None,
    }
}

pub fn launch(launcher: &str) -> Result<(), String> {
    let result = if let Some(id) = launcher.strip_prefix("aumid:") {
        Command::new("explorer.exe")
            .arg(format!("shell:AppsFolder\\{id}"))
            .spawn()
    } else if let Some(exe) = launcher.strip_prefix("exe:") {
        Command::new(exe).spawn()
    } else {
        return Err("无法识别启动方式".into());
    };
    result.map(|_| ()).map_err(|e| format!("启动失败：{e}"))
}

/// Open a URL in the default browser.
pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        let _ = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
}

/// Open a new terminal running Claude Code.
pub fn open_claude_code() -> Result<(), String> {
    Command::new("cmd")
        .args(["/C", "start", "Claude Code", "powershell", "-NoExit", "-Command", "claude"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开 Claude Code 失败：{e}"))
}

pub fn claude_code_installed() -> bool {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let candidates = [
        format!("{home}\\.local\\bin\\claude.exe"),
        format!("{home}\\AppData\\Roaming\\npm\\claude.cmd"),
    ];
    if candidates.iter().any(|p| std::path::Path::new(p).is_file()) {
        return true;
    }
    Command::new("where")
        .arg("claude")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aumid_is_derived_from_windowsapps_path() {
        let exe = r"C:\Program Files\WindowsApps\OpenAI.Codex_26.1120.6357.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe";
        assert_eq!(aumid_from_exe(exe, "App").as_deref(), Some("OpenAI.Codex_2p2nqsd0c76g0!App"));
        assert_eq!(aumid_from_exe(r"C:\Users\a\AppData\Local\x\ChatGPT.exe", "App"), None);
    }
}
