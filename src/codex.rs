//! Codex (ChatGPT desktop app) configuration: `config.toml` + model catalog.
use crate::backup::atomic_write;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use toml_edit::{value, DocumentMut, Item, Table};

pub const PROVIDER_ID: &str = "custom";
pub const CATALOG_FILE: &str = "susuan-model-catalog.json";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const NATIVE_TEMPLATE: &str = include_str!("../resources/codex_native_responses_template.json");
const GPT_TEMPLATE: &str = include_str!("../resources/gpt5_5_template.json");
const CURATED_REASONING: &str = include_str!("../resources/codex_curated_reasoning_levels.json");

pub(crate) fn user_env(name: &str) -> Option<String> {
    if let Some(v) = std::env::var_os(name).filter(|v| !v.is_empty()) {
        return Some(v.to_string_lossy().to_string());
    }
    // A GUI started before a `setx` won't see it in its own env: read the registry.
    let out = Command::new("reg")
        .args(["query", "HKCU\\Environment", "/v", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find(|l| l.trim_start().starts_with(name))
        .and_then(|l| l.split("REG_").nth(1))
        .and_then(|rest| rest.split_once(' '))
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub fn config_dir() -> PathBuf {
    if let Some(home) = user_env("CODEX_HOME") {
        let p = PathBuf::from(home);
        if p.is_absolute() {
            return p;
        }
    }
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".codex")
}

pub fn files() -> Vec<PathBuf> {
    let dir = config_dir();
    vec![dir.join("config.toml"), dir.join(CATALOG_FILE)]
}

fn effort_description(effort: &str) -> &'static str {
    match effort {
        "none" => "Disable reasoning",
        "minimal" => "Minimal reasoning for fastest responses",
        "low" => "Fast responses with lighter reasoning",
        "medium" => "Balances speed and reasoning depth for everyday tasks",
        "high" => "Greater reasoning depth for complex problems",
        "xhigh" => "Extra high reasoning depth for complex problems",
        "max" => "Maximum reasoning depth for the hardest problems",
        "ultra" => "Maximum reasoning with automatic task delegation",
        _ => "Reasoning effort",
    }
}

fn levels_json(efforts: &[&str]) -> Value {
    Value::Array(
        efforts
            .iter()
            .map(|e| json!({ "effort": *e, "description": effort_description(e) }))
            .collect(),
    )
}

fn curated_levels(bare_model: &str) -> Option<(Vec<String>, String)> {
    let doc: Value = serde_json::from_str(CURATED_REASONING).ok()?;
    let rows = doc.get("models")?.as_array()?;
    let found = rows
        .iter()
        .find(|r| {
            r.get("model")
                .and_then(Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case(bare_model))
        })
        .or_else(|| {
            rows.iter().find(|r| {
                r.get("model")
                    .and_then(Value::as_str)
                    .and_then(|s| s.rsplit('/').next())
                    .is_some_and(|s| s.eq_ignore_ascii_case(bare_model))
            })
        })?;
    let levels: Vec<String> = found
        .get("reasoningLevels")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    if levels.is_empty() {
        return None;
    }
    let default = if levels.iter().any(|l| l == "high") {
        "high".to_string()
    } else {
        levels.last().cloned().unwrap_or_else(|| "high".to_string())
    };
    Some((levels, default))
}

fn codex_binary_candidates(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |p: PathBuf| {
        if p.is_file() {
            let key = p.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                out.push(p);
            }
        }
    };

    // 1. Microsoft Store OpenAI.Codex package (`app\resources\codex.exe` is the real CLI/engine).
    if let Ok(ps) = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-AppxPackage OpenAI.Codex | ForEach-Object { $_.InstallLocation }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        for line in String::from_utf8_lossy(&ps.stdout).lines() {
            let loc = line.trim();
            if !loc.is_empty() {
                push(PathBuf::from(loc).join("app\\resources\\codex.exe"));
            }
        }
    }

    // 2. Plugin app-server inside CODEX_HOME / ~/.codex.
    push(dir.join("plugins\\.plugin-appserver\\codex.exe"));
    if let Ok(home) = std::env::var("USERPROFILE") {
        push(PathBuf::from(&home).join(".codex\\plugins\\.plugin-appserver\\codex.exe"));
        push(PathBuf::from(&home).join(".local\\bin\\codex.exe"));
    }

    // 3. npm global shim and PATH entries.
    if let Ok(appdata) = std::env::var("APPDATA") {
        let npm = PathBuf::from(appdata).join("npm");
        push(npm.join("codex.exe"));
        push(npm.join("codex.cmd"));
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&paths) {
            push(p.join("codex.exe"));
            push(p.join("codex.cmd"));
        }
    }
    out
}

fn bundled_official_models(dir: &Path) -> Vec<Value> {
    for bin in codex_binary_candidates(dir) {
        let Ok(out) = Command::new(&bin)
            .args(["debug", "models", "--bundled"])
            .stdin(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        if let Some(models) = serde_json::from_slice::<Value>(&out.stdout)
            .ok()
            .and_then(|v| v.get("models").and_then(Value::as_array).cloned())
            .filter(|m| !m.is_empty())
        {
            return models;
        }
    }
    Vec::new()
}

/// Official per-model entries merged from the installed Codex binary's bundled
/// catalog and `~/.codex/models_cache.json` (so clean PCs without an official
/// OpenAI login still get full reasoning levels for every official model).
fn official_models(dir: &Path) -> Vec<Value> {
    let mut merged = bundled_official_models(dir);
    let cached = std::fs::read(dir.join("models_cache.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.get("models").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    for entry in cached {
        let Some(slug) = entry.get("slug").and_then(Value::as_str) else {
            continue;
        };
        if let Some(existing) = merged.iter_mut().find(|e| {
            e.get("slug")
                .and_then(Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case(slug))
        }) {
            *existing = entry;
        } else {
            merged.push(entry);
        }
    }
    merged
}

fn catalog_entry(model: &str, priority: usize, official: &[Value]) -> Value {
    let bare = model
        .strip_prefix("openai/")
        .or_else(|| model.strip_prefix("OPENAI/"))
        .unwrap_or(model);
    let lower = bare.to_ascii_lowercase();
    let matched = official.iter().find(|e| {
        e.get("slug")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case(model) || s.eq_ignore_ascii_case(bare))
    });
    let mut entry = if let Some(found) = matched {
        // Exact official entry (from bundled binary or cache): full GPT harness, tools and reasoning levels.
        found.clone()
    } else if lower.starts_with("gpt-6")
        || lower.starts_with("gpt-5.6")
        || lower.starts_with("gpt-daybreak")
    {
        let mut t: Value = serde_json::from_str(GPT_TEMPLATE).unwrap_or_else(|_| json!({}));
        if let Some(o) = t.as_object_mut() {
            o.insert(
                "supported_reasoning_levels".into(),
                levels_json(&["low", "medium", "high", "xhigh", "max", "ultra"]),
            );
            o.insert("default_reasoning_level".into(), json!("high"));
            o.insert("context_window".into(), json!(272_000));
            o.insert("max_context_window".into(), json!(872_000));
        }
        t
    } else if lower.starts_with("gpt-5")
        || lower.starts_with("codex-")
        || lower.starts_with("o3")
        || lower.starts_with("o4")
    {
        serde_json::from_str(GPT_TEMPLATE).unwrap_or_else(|_| json!({}))
    } else if let Some((levels, default)) = curated_levels(bare) {
        let mut t: Value = serde_json::from_str(NATIVE_TEMPLATE).unwrap_or_else(|_| json!({}));
        if let Some(o) = t.as_object_mut() {
            let refs: Vec<&str> = levels.iter().map(String::as_str).collect();
            o.insert("supported_reasoning_levels".into(), levels_json(&refs));
            o.insert("default_reasoning_level".into(), json!(default));
        }
        t
    } else {
        let mut t: Value = serde_json::from_str(NATIVE_TEMPLATE).unwrap_or_else(|_| json!({}));
        if let Some(o) = t.as_object_mut() {
            o.insert("supported_reasoning_levels".into(), json!([]));
            o.insert("default_reasoning_level".into(), Value::Null);
        }
        t
    };
    if let Some(o) = entry.as_object_mut() {
        o.insert("slug".into(), json!(model));
        if matched.is_none() {
            o.insert("display_name".into(), json!(model));
            o.insert("description".into(), json!(model));
        }
        o.insert("priority".into(), json!(1000 + priority));
        o.insert("visibility".into(), json!("list"));
        o.insert("supported_in_api".into(), json!(true));
        o.insert("additional_speed_tiers".into(), json!([]));
        o.insert("service_tiers".into(), json!([]));
        o.insert("availability_nux".into(), Value::Null);
        o.insert("upgrade".into(), Value::Null);
    }
    entry
}

pub fn build_catalog(models: &[String], official: &[Value]) -> Value {
    json!({
        "models": models
            .iter()
            .enumerate()
            .map(|(i, m)| catalog_entry(m, i, official))
            .collect::<Vec<_>>()
    })
}

fn pick_reasoning_effort(existing_effort: Option<&str>, model: &str, catalog: &Value) -> Option<String> {
    let entry = catalog["models"]
        .as_array()?
        .iter()
        .find(|e| e["slug"].as_str() == Some(model))?;
    let levels: Vec<&str> = entry["supported_reasoning_levels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["effort"].as_str())
        .collect();
    if levels.is_empty() {
        return None;
    }
    if let Some(cur) = existing_effort.filter(|cur| levels.contains(cur)) {
        return Some(cur.to_string());
    }
    if levels.contains(&"high") {
        return Some("high".to_string());
    }
    entry["default_reasoning_level"]
        .as_str()
        .filter(|d| levels.contains(d))
        .or_else(|| levels.first().copied())
        .map(str::to_string)
}

/// Merge our provider into an existing config.toml, keeping everything else.
pub fn merge_config(
    existing: &str,
    base_url: &str,
    key: &str,
    model: &str,
    catalog: &Value,
) -> Result<String, String> {
    let mut doc: DocumentMut = if existing.trim().is_empty() {
        DocumentMut::new()
    } else {
        existing
            .parse()
            .map_err(|e| format!("现有 config.toml 格式有误，未修改（{e}）"))?
    };
    let existing_effort = doc
        .get("model_reasoning_effort")
        .and_then(Item::as_str)
        .map(str::to_string);
    // An active profile could override the provider we set at top level.
    doc.as_table_mut().remove("profile");
    // Legacy top-level overrides left by other tools would change our protocol.
    for k in ["base_url", "wire_api", "experimental_bearer_token"] {
        doc.as_table_mut().remove(k);
    }
    doc["model_provider"] = value(PROVIDER_ID);
    doc["model"] = value(model);
    match pick_reasoning_effort(existing_effort.as_deref(), model, catalog) {
        Some(effort) => doc["model_reasoning_effort"] = value(effort),
        None => {
            doc.as_table_mut().remove("model_reasoning_effort");
        }
    }
    doc["model_catalog_json"] = value(CATALOG_FILE);
    doc["disable_response_storage"] = value(true);

    let mut provider = Table::new();
    provider["name"] = value("速算通");
    provider["base_url"] = value(base_url);
    provider["wire_api"] = value("responses");
    provider["experimental_bearer_token"] = value(key);
    if !doc.contains_key("model_providers") || !doc["model_providers"].is_table() {
        let mut t = Table::new();
        t.set_implicit(true);
        doc["model_providers"] = Item::Table(t);
    }
    doc["model_providers"][PROVIDER_ID] = Item::Table(provider);
    Ok(doc.to_string())
}

pub struct Applied {
    pub config_dir: PathBuf,
}

pub fn apply(base_url: &str, key: &str, model: &str, models: &[String]) -> Result<Applied, String> {
    let dir = config_dir();
    let config_path = dir.join("config.toml");
    let existing = std::fs::read_to_string(&config_path).unwrap_or_default();
    let catalog = build_catalog(models, &official_models(&dir));
    let merged = merge_config(&existing, base_url, key, model, &catalog)?;
    let catalog_bytes = serde_json::to_vec_pretty(&catalog).map_err(|e| e.to_string())?;
    atomic_write(&dir.join(CATALOG_FILE), &catalog_bytes)?;
    atomic_write(&config_path, merged.as_bytes())?;
    verify(&dir, base_url, model, models)?;
    Ok(Applied { config_dir: dir })
}

fn verify(dir: &Path, base_url: &str, model: &str, models: &[String]) -> Result<(), String> {
    let text = std::fs::read_to_string(dir.join("config.toml")).map_err(|e| e.to_string())?;
    let doc: DocumentMut = text.parse().map_err(|_| "写入后的 config.toml 无法解析")?;
    let s = |item: &Item| item.as_str().map(str::to_string);
    let ok = s(&doc["model_provider"]).as_deref() == Some(PROVIDER_ID)
        && s(&doc["model"]).as_deref() == Some(model)
        && s(&doc["model_providers"][PROVIDER_ID]["base_url"]).as_deref() == Some(base_url)
        && doc["model_providers"][PROVIDER_ID]["experimental_bearer_token"].is_str();
    if !ok {
        return Err("写入后回读校验失败，请用「恢复原配置」后重试".into());
    }
    let catalog: Value = serde_json::from_slice(
        &std::fs::read(dir.join(CATALOG_FILE)).map_err(|e| e.to_string())?,
    )
    .map_err(|_| "模型目录回读失败")?;
    let slugs: Vec<&str> = catalog["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["slug"].as_str())
        .collect();
    if slugs.len() != models.len() || models.iter().any(|m| !slugs.contains(&m.as_str())) {
        return Err("模型目录回读不完整".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_user_settings_and_sets_reasoning_effort() {
        let existing = r#"# my comment
model = "old"
approval_policy = "never"
profile = "work"
base_url = "https://old"

[model_providers.custom]
name = "old"
base_url = "https://old/v1"
env_key = "OLD_KEY"

[model_providers.other]
name = "keep me"

[mcp_servers.fs]
command = "npx"
"#;
        let cat = build_catalog(&["gpt-6.2-sol".into()], &[]);
        let out = merge_config(existing, "https://api.soloapi.cc/v1", "sk-test", "gpt-6.2-sol", &cat).unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["model"].as_str(), Some("gpt-6.2-sol"));
        assert_eq!(doc["model_reasoning_effort"].as_str(), Some("high"));
        assert_eq!(doc["model_provider"].as_str(), Some("custom"));
        assert_eq!(doc["approval_policy"].as_str(), Some("never"));
        assert!(doc.get("profile").is_none());
        assert!(doc.get("base_url").is_none());
        assert_eq!(doc["model_providers"]["custom"]["base_url"].as_str(), Some("https://api.soloapi.cc/v1"));
        assert_eq!(doc["model_providers"]["custom"]["wire_api"].as_str(), Some("responses"));
        assert!(doc["model_providers"]["custom"].get("env_key").is_none());
        assert_eq!(doc["model_providers"]["other"]["name"].as_str(), Some("keep me"));
        assert_eq!(doc["mcp_servers"]["fs"]["command"].as_str(), Some("npx"));
        assert!(out.contains("# my comment"));
    }

    #[test]
    fn merge_preserves_valid_existing_reasoning_effort() {
        let cat = build_catalog(&["gpt-6.2-sol".into()], &[]);
        let out = merge_config("model_reasoning_effort = \"xhigh\"\n", "https://api.soloapi.cc/v1", "sk", "gpt-6.2-sol", &cat).unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["model_reasoning_effort"].as_str(), Some("xhigh"));
    }

    #[test]
    fn merge_into_empty_config() {
        let cat = build_catalog(&["gpt-5.5".into()], &[]);
        let out = merge_config("", "https://api.soloapi.cc/v1", "sk", "gpt-5.5", &cat).unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["model_providers"]["custom"]["experimental_bearer_token"].as_str(), Some("sk"));
        assert_eq!(doc["model_catalog_json"].as_str(), Some(CATALOG_FILE));
        assert_eq!(doc["model_reasoning_effort"].as_str(), Some("high"));
    }

    #[test]
    fn broken_config_is_not_overwritten() {
        let cat = build_catalog(&["gpt-5.5".into()], &[]);
        assert!(merge_config("model = [", "u", "k", "gpt-5.5", &cat).is_err());
    }

    #[test]
    fn gpt6_and_curated_models_keep_reasoning_levels_even_without_official_cache() {
        let cat = build_catalog(
            &["gpt-6.2-sol".into(), "gpt-5.5".into(), "deepseek-v4-pro".into(), "unknown-custom".into()],
            &[],
        );
        let rows = cat["models"].as_array().unwrap();
        let efforts = |i: usize| -> Vec<String> {
            rows[i]["supported_reasoning_levels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["effort"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(efforts(0), vec!["low", "medium", "high", "xhigh", "max", "ultra"]);
        assert_eq!(efforts(1), vec!["low", "medium", "high", "xhigh"]);
        assert_eq!(efforts(2), vec!["none", "low", "high", "max"]);
        assert!(efforts(3).is_empty());
    }

    #[test]
    fn catalog_uses_official_entry_when_available() {
        let official = vec![json!({
            "slug": "gpt-6.2-sol",
            "display_name": "GPT-6.2 Sol",
            "apply_patch_tool_type": "freeform",
            "default_reasoning_level": "low",
            "supported_reasoning_levels": [{"effort": "low", "description": "Fast"}, {"effort": "high", "description": "Deep"}]
        })];
        let cat = build_catalog(&["gpt-6.2-sol".into(), "my-model".into()], &official);
        let rows = cat["models"].as_array().unwrap();
        assert_eq!(rows[0]["display_name"], "GPT-6.2 Sol");
        assert_eq!(rows[0]["apply_patch_tool_type"], "freeform");
        assert_eq!(rows[0]["supported_reasoning_levels"].as_array().unwrap().len(), 2);
        assert_eq!(rows[1]["slug"], "my-model");
        assert_eq!(rows[1]["shell_type"], "shell_command");
        assert!(rows[1]["base_instructions"].is_string());
    }
}
