//! Claude Code (`~/.claude/settings.json`) and Claude Desktop (third-party
//! gateway profile) configuration.
use crate::backup::atomic_write;
use crate::models::claude_roles;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const DESKTOP_PROFILE_ID: &str = "7bbf6154-6b71-4baa-9394-1ce05936948c";
const DESKTOP_PROFILE_NAME: &str = "速算通";

fn read_json(path: &Path) -> Result<Value, String> {
    match std::fs::read(path) {
        Ok(bytes) if !bytes.iter().all(u8::is_ascii_whitespace) => serde_json::from_slice(&bytes)
            .map_err(|_| format!("{} 格式有误，未修改", path.display())),
        _ => Ok(json!({})),
    }
}

fn write_json(path: &Path, v: &Value) -> Result<(), String> {
    atomic_write(path, &serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?)
}

fn obj(v: &mut Value) -> &mut Map<String, Value> {
    if !v.is_object() {
        *v = json!({});
    }
    v.as_object_mut().unwrap()
}

// ---------------- Claude Code ----------------

pub fn code_dir() -> PathBuf {
    if let Some(dir) = crate::codex::user_env("CLAUDE_CONFIG_DIR") {
        let p = PathBuf::from(dir);
        if p.is_absolute() {
            return p;
        }
    }
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".claude")
}

pub fn code_files() -> Vec<PathBuf> {
    vec![code_dir().join("settings.json")]
}

pub fn merge_code_settings(mut root: Value, root_url: &str, key: &str, model: &str, models: &[String]) -> Value {
    let (opus, sonnet, haiku) = claude_roles(models, model);
    let o = obj(&mut root);
    let env = o.entry("env").or_insert_with(|| json!({}));
    let env = obj(env);
    // Two credentials at once make Claude Code prefer the wrong one.
    env.remove("ANTHROPIC_API_KEY");
    env.insert("ANTHROPIC_BASE_URL".into(), json!(root_url));
    env.insert("ANTHROPIC_AUTH_TOKEN".into(), json!(key));
    env.insert("ANTHROPIC_MODEL".into(), json!(model));
    env.insert("ANTHROPIC_DEFAULT_OPUS_MODEL".into(), json!(opus));
    env.insert("ANTHROPIC_DEFAULT_SONNET_MODEL".into(), json!(sonnet));
    env.insert("ANTHROPIC_DEFAULT_HAIKU_MODEL".into(), json!(haiku));
    env.insert("CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY".into(), json!("1"));
    o.remove("model");
    o.insert(
        "modelPicker".into(),
        json!({
            "options": models.iter().map(|m| json!({"model": m})).collect::<Vec<_>>(),
            "replaceBuiltInOptions": true
        }),
    );
    root
}

pub fn apply_code(root_url: &str, key: &str, model: &str, models: &[String]) -> Result<PathBuf, String> {
    let path = code_dir().join("settings.json");
    let merged = merge_code_settings(read_json(&path)?, root_url, key, model, models);
    write_json(&path, &merged)?;
    let back = read_json(&path)?;
    if back["env"]["ANTHROPIC_BASE_URL"] != json!(root_url) || back["env"]["ANTHROPIC_MODEL"] != json!(model) {
        return Err("写入后回读校验失败".into());
    }
    Ok(path)
}

// ---------------- Claude Desktop ----------------

pub struct DesktopPaths {
    pub normal: PathBuf,
    pub threep: PathBuf,
    pub profile: PathBuf,
    pub meta: PathBuf,
}

pub fn desktop_paths() -> DesktopPaths {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let normal_dir = base.join("Claude");
    let threep_dir = base.join("Claude-3p");
    let library = threep_dir.join("configLibrary");
    DesktopPaths {
        normal: normal_dir.join("claude_desktop_config.json"),
        threep: threep_dir.join("claude_desktop_config.json"),
        profile: library.join(format!("{DESKTOP_PROFILE_ID}.json")),
        meta: library.join("_meta.json"),
    }
}

pub fn desktop_files() -> Vec<PathBuf> {
    let p = desktop_paths();
    vec![p.normal, p.threep, p.profile, p.meta]
}

/// Administrator policies take precedence over user files; do not fight them.
pub fn desktop_managed_by_policy() -> bool {
    ["HKLM\\SOFTWARE\\Policies\\Claude", "HKCU\\SOFTWARE\\Policies\\Claude"]
        .iter()
        .any(|k| {
            std::process::Command::new("reg")
                .args(["query", k])
                .output()
                .map(|o| {
                    let t = String::from_utf8_lossy(&o.stdout);
                    o.status.success() && (t.contains("inferenceProvider") || t.contains("bootstrapUrl"))
                })
                .unwrap_or(false)
        })
}

fn set_mode(path: &Path, mode: &str) -> Result<(), String> {
    let mut v = read_json(path)?;
    obj(&mut v).insert("deploymentMode".into(), json!(mode));
    write_json(path, &v)
}

pub fn desktop_profile(root_url: &str, key: &str, model: &str, models: &[String]) -> Value {
    // The first inference model is Desktop's default.
    let mut ordered = vec![model.to_string()];
    ordered.extend(models.iter().filter(|m| *m != model).cloned());
    json!({
        "coworkEgressAllowedHosts": ["*"],
        "disableDeploymentModeChooser": true,
        "inferenceGatewayApiKey": key,
        "inferenceGatewayAuthScheme": "bearer",
        "inferenceGatewayBaseUrl": root_url,
        "inferenceProvider": "gateway",
        "inferenceModels": ordered,
    })
}

pub fn merge_meta(mut meta: Value) -> Value {
    let o = obj(&mut meta);
    let mut entries: Vec<Value> = o
        .get("entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    entries.retain(|e| e.get("id").and_then(Value::as_str) != Some(DESKTOP_PROFILE_ID));
    entries.push(json!({"id": DESKTOP_PROFILE_ID, "name": DESKTOP_PROFILE_NAME}));
    o.insert("entries".into(), Value::Array(entries));
    o.insert("appliedId".into(), json!(DESKTOP_PROFILE_ID));
    meta
}

pub fn apply_desktop(root_url: &str, key: &str, model: &str, models: &[String]) -> Result<PathBuf, String> {
    if desktop_managed_by_policy() {
        return Err("这台电脑的 Claude Desktop 由管理员策略管理，无法自动配置".into());
    }
    let p = desktop_paths();
    // Validate every file before touching any of them.
    let meta = read_json(&p.meta)?;
    read_json(&p.normal)?;
    read_json(&p.threep)?;
    write_json(&p.profile, &desktop_profile(root_url, key, model, models))?;
    write_json(&p.meta, &merge_meta(meta))?;
    set_mode(&p.normal, "3p")?;
    set_mode(&p.threep, "3p")?;
    let back = read_json(&p.profile)?;
    if back["inferenceModels"][0] != json!(model) || back["inferenceGatewayBaseUrl"] != json!(root_url) {
        return Err("写入后回读校验失败".into());
    }
    Ok(p.profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_settings_keep_user_keys_and_drop_conflicting_credential() {
        let existing = json!({"permissions":{"allow":["Bash"]},"env":{"ANTHROPIC_API_KEY":"old","FOO":"1"},"model":"x"});
        let models = vec!["claude-opus-5".to_string(), "claude-sonnet-4-6".to_string()];
        let out = merge_code_settings(existing, "https://api.soloapi.cc", "sk", "claude-opus-5", &models);
        assert_eq!(out["permissions"]["allow"][0], "Bash");
        assert_eq!(out["env"]["FOO"], "1");
        assert!(out["env"].get("ANTHROPIC_API_KEY").is_none());
        assert_eq!(out["env"]["ANTHROPIC_AUTH_TOKEN"], "sk");
        assert_eq!(out["env"]["ANTHROPIC_DEFAULT_SONNET_MODEL"], "claude-sonnet-4-6");
        assert!(out.get("model").is_none());
        assert_eq!(out["modelPicker"]["options"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn desktop_profile_puts_selected_model_first() {
        let models = vec!["claude-sonnet-4-6".to_string(), "claude-opus-5".to_string()];
        let p = desktop_profile("https://api.soloapi.cc", "sk", "claude-opus-5", &models);
        assert_eq!(p["inferenceModels"], json!(["claude-opus-5", "claude-sonnet-4-6"]));
        let meta = merge_meta(json!({"entries":[{"id":"other","name":"x"}],"appliedId":"other"}));
        assert_eq!(meta["appliedId"], DESKTOP_PROFILE_ID);
        assert_eq!(meta["entries"].as_array().unwrap().len(), 2);
    }
}
