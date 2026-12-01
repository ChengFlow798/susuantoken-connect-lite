//! Group / model filtering and recommendation. Pure logic, unit tested.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    Codex,
    ClaudeCode,
    ClaudeDesktop,
}

impl Target {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "codex" => Some(Self::Codex),
            "claude-code" => Some(Self::ClaudeCode),
            "claude-desktop" => Some(Self::ClaudeDesktop),
            _ => None,
        }
    }
    /// Target names used by the server-side online catalog.
    fn catalog_name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::ClaudeCode => "claude",
            Self::ClaudeDesktop => "claude-desktop",
        }
    }
}

/// Group as normalized by the site bridge (both online catalog and legacy APIs).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawGroup {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub rate: f64,
    #[serde(default)]
    pub allow_messages: Option<bool>,
    #[serde(default)]
    pub models: Vec<String>,
    /// Online catalog only: model id -> accepted client targets.
    #[serde(default)]
    pub model_targets: Option<BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    pub recommended: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GroupView {
    pub id: i64,
    pub name: String,
    pub platform: String,
    pub rate: f64,
    pub models: Vec<String>,
    pub recommended: bool,
    pub recommended_model: Option<String>,
}

pub fn text_model(model: &str) -> bool {
    let n = model.trim().to_ascii_lowercase();
    !n.is_empty()
        && n.len() <= 256
        && !n.chars().any(char::is_control)
        && !n.contains("image")
        && !n.contains("dall-e")
        && !n.contains("embedding")
        && !n.contains("imagine-video")
        && !n.contains("sora")
        && !n.starts_with("seedance")
        && !n.starts_with("tts-")
        && !n.starts_with("whisper-")
        && !n.contains("-tts")
        && !n.contains("realtime")
        && !n.contains("transcribe")
}

/// Claude Desktop third-party mode rejects the whole model list if one id is
/// outside its accepted role families.
pub fn claude_desktop_safe(model: &str) -> bool {
    let n = model.trim().to_ascii_lowercase();
    if n.contains("[1m]") {
        return false;
    }
    let Some(tail) = n
        .strip_prefix("anthropic/claude-")
        .or_else(|| n.strip_prefix("claude-"))
    else {
        return false;
    };
    ["sonnet-", "opus-", "haiku-", "fable-"]
        .iter()
        .any(|p| tail.strip_prefix(p).is_some_and(|rest| !rest.is_empty()))
}

fn is_claude(model: &str) -> bool {
    let n = model.to_ascii_lowercase();
    n.starts_with("claude-") || n.starts_with("anthropic/claude-")
}

fn is_gpt(model: &str) -> bool {
    let n = model.to_ascii_lowercase();
    n.starts_with("gpt-") || n.starts_with("openai/gpt-") || n.starts_with("codex-")
}

fn platform_ok(target: Target, g: &RawGroup) -> bool {
    let p = g.platform.as_str();
    let base = matches!(
        p,
        "openai" | "anthropic" | "composite" | "grok" | "deepseek" | "kimi" | "zhipu" | "minimax"
    );
    match target {
        Target::Codex => base,
        Target::ClaudeCode | Target::ClaudeDesktop => {
            if matches!(p, "openai" | "composite") {
                g.allow_messages == Some(true)
            } else {
                base || p == "gemini" && target == Target::ClaudeCode
            }
        }
    }
}

/// Models of a group usable by the target.
pub fn models_for(target: Target, g: &RawGroup) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    g.models
        .iter()
        .map(|m| m.trim().to_string())
        .filter(|m| text_model(m))
        .filter(|m| match &g.model_targets {
            Some(map) => map
                .get(m)
                .is_some_and(|t| t.iter().any(|x| x == target.catalog_name())),
            None => true,
        })
        .filter(|m| target != Target::ClaudeDesktop || claude_desktop_safe(m))
        .filter(|m| seen.insert(m.clone()))
        .collect()
}

fn version_of(model: &str, prefix: &str) -> Option<f64> {
    let rest = model.to_ascii_lowercase();
    let rest = rest.strip_prefix(prefix)?.to_string();
    let num: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect::<String>()
        .replace('-', ".");
    let mut parts = num.split('.').filter(|s| !s.is_empty());
    let major: f64 = parts.next()?.parse().ok()?;
    let minor: f64 = parts
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|m| *m < 100.0)
        .unwrap_or(0.0);
    Some(major + minor / 100.0)
}

/// Pick a sensible default model for a target from an authorized list.
pub fn recommend_model(target: Target, models: &[String], server_pick: Option<&str>) -> Option<String> {
    if let Some(pick) = server_pick.filter(|p| models.iter().any(|m| m == p)) {
        return Some(pick.to_string());
    }
    let weak = |m: &str| {
        let n = m.to_ascii_lowercase();
        ["mini", "nano", "audio", "search", "chat-latest", "preview", "oss", "spark"]
            .iter()
            .any(|w| n.contains(w))
    };
    let best = |prefix: &str, extra: &dyn Fn(&str) -> bool| -> Option<String> {
        models
            .iter()
            .filter(|m| extra(m) && !weak(m))
            .filter_map(|m| version_of(m, prefix).map(|v| (v, m)))
            // Highest version; for equal versions prefer the shortest (plain) id.
            .max_by(|a, b| {
                a.0.partial_cmp(&b.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(b.1.len().cmp(&a.1.len()))
            })
            .map(|(_, m)| m.clone())
    };
    let pick = match target {
        Target::Codex => best("gpt-", &|_| true),
        Target::ClaudeCode | Target::ClaudeDesktop => best("claude-opus-", &|_| true)
            .or_else(|| best("claude-sonnet-", &|_| true))
            .or_else(|| models.iter().find(|m| is_claude(m)).cloned()),
    };
    pick.or_else(|| models.first().cloned())
}

fn group_score(target: Target, g: &RawGroup, models: &[String]) -> i32 {
    let name = g.name.to_ascii_lowercase();
    let mut s = 0;
    match target {
        Target::Codex => {
            if name.contains("gpt") {
                s += 40;
            }
            if name.contains("企业级") && name.contains("pro") {
                s += 50;
            }
            if name.contains("推荐") {
                s += 20;
            }
            if models.iter().any(|m| is_gpt(m)) {
                s += 30;
            }
            if !models.is_empty() && models.iter().all(|m| is_claude(m)) {
                s -= 60;
            }
        }
        _ => {
            if name.contains("claude") {
                s += 40;
            }
            if name.contains("企业级") {
                s += 20;
            }
            if models.iter().any(|m| is_claude(m)) {
                s += 30;
            }
        }
    }
    if g.platform == "image" || name.contains("生图") {
        s -= 100;
    }
    s
}

fn is_media_only_group_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "image",
        "生图",
        "绘图",
        "绘画",
        "seedance",
        "sora",
        "video",
        "视频",
        "banana",
        "flux",
        "midjourney",
        "tts",
        "语音",
        "whisper",
        "embedding",
    ]
    .iter()
    .any(|kw| n.contains(kw))
}

/// Groups usable for the target, best first. Groups whose model list is known
/// but contains nothing usable by the target (or explicitly media-only groups
/// when the legacy API omits model lists) are dropped.
pub fn groups_for(target: Target, groups: &[RawGroup]) -> Vec<GroupView> {
    let mut rows: Vec<(i32, GroupView)> = groups
        .iter()
        .filter(|g| g.rate < 10.0 && platform_ok(target, g))
        .filter_map(|g| {
            let models = models_for(target, g);
            let known = !g.models.is_empty();
            if known && models.is_empty() {
                return None;
            }
            if !known && is_media_only_group_name(&g.name) {
                return None;
            }
            if target == Target::ClaudeDesktop && !known {
                // Desktop needs Claude role ids; unknown groups are shown only if Claude-ish.
                if !g.name.to_ascii_lowercase().contains("claude") && g.platform != "anthropic" {
                    return None;
                }
            }
            let score = group_score(target, g, &models);
            let server = g.recommended.get(target.catalog_name()).map(String::as_str);
            let recommended_model = if models.is_empty() {
                None
            } else {
                recommend_model(target, &models, server)
            };
            Some((
                score,
                GroupView {
                    id: g.id,
                    name: g.name.clone(),
                    platform: g.platform.clone(),
                    rate: g.rate,
                    models,
                    recommended: false,
                    recommended_model,
                },
            ))
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.rate.partial_cmp(&b.1.rate).unwrap_or(std::cmp::Ordering::Equal)));
    let mut out: Vec<GroupView> = rows.into_iter().map(|r| r.1).collect();
    if let Some(first) = out.first_mut() {
        first.recommended = true;
    }
    out
}

/// Claude role models (opus / sonnet / haiku) chosen from the group's list.
pub fn claude_roles(models: &[String], main: &str) -> (String, String, String) {
    let pick = |family: &str| {
        recommend_model(
            Target::ClaudeCode,
            &models
                .iter()
                .filter(|m| m.to_ascii_lowercase().contains(family))
                .cloned()
                .collect::<Vec<_>>(),
            None,
        )
        .unwrap_or_else(|| main.to_string())
    };
    (pick("opus"), pick("sonnet"), pick("haiku"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(id: i64, name: &str, platform: &str, models: &[&str]) -> RawGroup {
        RawGroup {
            id,
            name: name.into(),
            platform: platform.into(),
            rate: 1.0,
            allow_messages: None,
            models: models.iter().map(|s| s.to_string()).collect(),
            model_targets: None,
            recommended: BTreeMap::new(),
        }
    }

    #[test]
    fn codex_prefers_enterprise_gpt_group_and_latest_plain_gpt() {
        let groups = vec![
            g(1, "Claude 分组", "anthropic", &["claude-opus-5", "claude-sonnet-4-6"]),
            g(2, "⭐GPT-企业级pro⭐【推荐】", "openai", &["gpt-5.4", "gpt-5.5", "gpt-5.5-mini", "gpt-image-2"]),
            g(3, "GPT 普通", "openai", &["gpt-5.4"]),
        ];
        let rows = groups_for(Target::Codex, &groups);
        assert_eq!(rows[0].id, 2);
        assert!(rows[0].recommended);
        assert_eq!(rows[0].recommended_model.as_deref(), Some("gpt-5.5"));
        assert!(!rows[0].models.iter().any(|m| m.contains("image")));
    }

    #[test]
    fn claude_code_requires_messages_permission_on_openai_groups() {
        let mut gpt = g(2, "GPT", "openai", &["gpt-5.5"]);
        let rows = groups_for(Target::ClaudeCode, std::slice::from_ref(&gpt));
        assert!(rows.is_empty());
        gpt.allow_messages = Some(true);
        assert_eq!(groups_for(Target::ClaudeCode, &[gpt]).len(), 1);
    }

    #[test]
    fn desktop_only_accepts_claude_role_ids() {
        let grp = g(1, "Claude", "anthropic", &["claude-opus-5", "claude-3-x", "claude-sonnet-4-6[1m]", "gpt-5.5"]);
        assert_eq!(models_for(Target::ClaudeDesktop, &grp), vec!["claude-opus-5".to_string()]);
    }

    #[test]
    fn online_targets_are_respected() {
        let mut grp = g(1, "Mixed", "composite", &["gpt-5.5", "claude-opus-5"]);
        let mut map = BTreeMap::new();
        map.insert("gpt-5.5".into(), vec!["codex".into()]);
        map.insert("claude-opus-5".into(), vec!["claude".into()]);
        grp.model_targets = Some(map);
        assert_eq!(models_for(Target::Codex, &grp), vec!["gpt-5.5".to_string()]);
    }

    #[test]
    fn server_recommendation_wins_when_authorized() {
        let models = vec!["gpt-5.4".to_string(), "gpt-5.5".to_string()];
        assert_eq!(recommend_model(Target::Codex, &models, Some("gpt-5.4")).as_deref(), Some("gpt-5.4"));
        assert_eq!(recommend_model(Target::Codex, &models, Some("nope")).as_deref(), Some("gpt-5.5"));
    }

    #[test]
    fn claude_roles_pick_each_family() {
        let models: Vec<String> = ["claude-opus-5", "claude-opus-4-8", "claude-sonnet-4-6", "claude-haiku-4-5"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (o, s, h) = claude_roles(&models, "claude-opus-5");
        assert_eq!((o.as_str(), s.as_str(), h.as_str()), ("claude-opus-5", "claude-sonnet-4-6", "claude-haiku-4-5"));
    }

    #[test]
    fn legacy_unknown_media_groups_are_excluded_from_text_targets() {
        let groups = vec![
            g(1, "⭐GPT-企业级pro⭐【推荐】", "openai", &[]),
            g(2, "GPT Image 1.5 生图", "openai", &[]),
            g(3, "Seedance 视频组", "composite", &[]),
            g(4, "Nano Banana 生图组", "openai", &[]),
        ];
        let rows = groups_for(Target::Codex, &groups);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, 1);
    }
}
