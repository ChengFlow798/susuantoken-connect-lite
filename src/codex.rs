//! Codex (ChatGPT desktop app) configuration: `config.toml` + model catalog.
use crate::backup::atomic_write;
use serde_json::{json, Value};
use std::path::PathBuf;
use toml_edit::{value, DocumentMut, Item, Table};

pub const PROVIDER_ID: &str = "custom";
pub const CATALOG_FILE: &str = "susuan-model-catalog.json";
const NATIVE_TEMPLATE: &str = include_str!("../resources/codex_native_responses_template.json");
const GPT_TEMPLATE: &str = include_str!("../resources/gpt5_5_template.json");

pub(crate) fn user_env(name: &str) -> Option<String> {
    if let Some(v) = std::env::var_os(name).filter(|v| !v.is_empty()) {
        return Some(v.to_string_lossy().to_string());
    }
    // A GUI started before a `setx` won't see it in its own env: read the registry.
    let out = std::process::Command::new("reg")
        .args(["query", "HKCU\\Environment", "/v", name])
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

/// Official per-model entries Codex cached from OpenAI, if any.
fn official_models(dir: &std::path::Path) -> Vec<Value> {
    std::fs::read(dir.join("models_cache.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.get("models").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

fn catalog_entry(model: &str, priority: usize, official: &[Value]) -> Value {
    let matched = official.iter().find(|e| {
        e.get("slug")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case(model))
    });
    let mut entry = if let Some(found) = matched {
        // Same entry Codex uses with an official login: full GPT harness and tools.
        found.clone()
    } else if model.to_ascii_lowercase().starts_with("gpt-5") {
        serde_json::from_str(GPT_TEMPLATE).unwrap_or_else(|_| json!({}))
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

/// Merge our provider into an existing config.toml, keeping everything else.
pub fn merge_config(existing: &str, base_url: &str, key: &str, model: &str) -> Result<String, String> {
    let mut doc: DocumentMut = if existing.trim().is_empty() {
        DocumentMut::new()
    } else {
        existing
            .parse()
            .map_err(|e| format!("现有 config.toml 格式有误，未修改（{e}）"))?
    };
    // An active profile could override the provider we set at top level.
    doc.as_table_mut().remove("profile");
    // Legacy top-level overrides left by other tools would change our protocol.
    for k in ["base_url", "wire_api", "experimental_bearer_token"] {
        doc.as_table_mut().remove(k);
    }
    doc["model_provider"] = value(PROVIDER_ID);
    doc["model"] = value(model);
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
    let merged = merge_config(&existing, base_url, key, model)?;
    let catalog = build_catalog(models, &official_models(&dir));
    let catalog_bytes = serde_json::to_vec_pretty(&catalog).map_err(|e| e.to_string())?;
    atomic_write(&dir.join(CATALOG_FILE), &catalog_bytes)?;
    atomic_write(&config_path, merged.as_bytes())?;
    verify(&dir, base_url, model, models)?;
    Ok(Applied { config_dir: dir })
}

fn verify(dir: &std::path::Path, base_url: &str, model: &str, models: &[String]) -> Result<(), String> {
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
    fn merge_keeps_user_settings_and_replaces_provider() {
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
        let out = merge_config(existing, "https://api.soloapi.cc/v1", "sk-test", "gpt-5.5").unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["model"].as_str(), Some("gpt-5.5"));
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
    fn merge_into_empty_config() {
        let out = merge_config("", "https://api.soloapi.cc/v1", "sk", "gpt-5.5").unwrap();
        let doc: DocumentMut = out.parse().unwrap();
        assert_eq!(doc["model_providers"]["custom"]["experimental_bearer_token"].as_str(), Some("sk"));
        assert_eq!(doc["model_catalog_json"].as_str(), Some(CATALOG_FILE));
    }

    #[test]
    fn broken_config_is_not_overwritten() {
        assert!(merge_config("model = [", "u", "k", "m").is_err());
    }

    #[test]
    fn catalog_uses_official_entry_when_available() {
        let official = vec![json!({"slug":"gpt-5.5","display_name":"GPT-5.5","apply_patch_tool_type":"freeform"})];
        let cat = build_catalog(&["gpt-5.5".into(), "my-model".into()], &official);
        let rows = cat["models"].as_array().unwrap();
        assert_eq!(rows[0]["display_name"], "GPT-5.5");
        assert_eq!(rows[0]["apply_patch_tool_type"], "freeform");
        assert_eq!(rows[1]["slug"], "my-model");
        assert_eq!(rows[1]["shell_type"], "shell_command");
        assert!(rows[1]["base_instructions"].is_string());
    }
}
