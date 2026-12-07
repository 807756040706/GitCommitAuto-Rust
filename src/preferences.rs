//! Read the host-native settings. Credentials stay in host secrets.
use crate::domain::{Config, validate_endpoint};
use openidea_plugin::{Error, host};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedProfile {
    pub id: String,
    pub name: String,
    pub endpoint: String,
    pub model: String,
    pub secret: String,
}

pub fn named_profiles() -> Result<Vec<NamedProfile>, Error> {
    let raw = host::setting("apiProfiles").unwrap_or_else(|| "[]".into());
    if raw.len() > 256 * 1024 {
        return Err("API 配置过大".into());
    }
    let profiles: Vec<NamedProfile> = serde_json::from_str(&raw)
        .map_err(|_| Error::Invalid("API 配置无法识别，原数据未修改".into()))?;
    if profiles.len() > 128 {
        return Err("最多保存 128 个 API 配置".into());
    }
    let mut ids = std::collections::HashSet::new();
    for p in &profiles {
        if p.id.is_empty()
            || p.id.len() > 64
            || !p.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !ids.insert(&p.id)
            || p.name.trim().is_empty()
            || p.name.chars().count() > 100
            || p.name.chars().any(char::is_control)
            || p.endpoint.len() > 2048
            || p.model.len() > 256
            || !(matches!(
                p.secret.as_str(),
                "api-openai" | "api-deepseek" | "api-qwen" | "api-custom"
            ) || p.secret == format!("api-profile-{}", p.id))
        {
            return Err("API 配置格式无效，原数据未修改".into());
        }
    }
    Ok(profiles)
}

pub fn selected_profile() -> Result<NamedProfile, Error> {
    let id = host::setting_string("selectedApiProfile").unwrap_or_default();
    named_profiles()?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| Error::Invalid("请先在设置中选择或新增 API 配置".into()))
}

pub struct Profile {
    pub endpoint: String,
    pub model: String,
}

pub struct Preferences {
    pub language: String,
    pub codex_model: String,
    pub auto_copy: bool,
    pub use_custom_prompt: bool,
    pub custom_prompt: String,
    pub profiles: BTreeMap<String, Profile>,
}

impl Preferences {
    fn native() -> Self {
        let profiles = [
            (
                "openai",
                "https://api.openai.com/v1/chat/completions",
                "gpt-4o-mini",
            ),
            (
                "deepseek",
                "https://api.deepseek.com/v1/chat/completions",
                "deepseek-chat",
            ),
            (
                "qwen",
                "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions",
                "qwen-plus",
            ),
            ("custom", "", ""),
        ]
        .into_iter()
        .map(|(id, endpoint, model)| {
            (
                id.into(),
                Profile {
                    endpoint: host::setting_string(&format!("{id}Endpoint"))
                        .unwrap_or_else(|| endpoint.into()),
                    model: host::setting_string(&format!("{id}Model"))
                        .unwrap_or_else(|| model.into()),
                },
            )
        })
        .collect();
        Self {
            language: host::setting_string("language").unwrap_or_else(|| "zh".into()),
            codex_model: host::setting_string("codexModel").unwrap_or_default(),
            auto_copy: host::setting_bool("autoCopy").unwrap_or(false),
            use_custom_prompt: host::setting_bool("useCustomPrompt").unwrap_or(false),
            custom_prompt: host::setting_string("customPrompt").unwrap_or_default(),
            profiles,
        }
    }

    pub fn config(&self, backend: &str) -> Result<Config, Error> {
        let mut secret = String::new();
        let (model, endpoint) = if backend == "api" {
            let p = selected_profile()?;
            secret = p.secret;
            (p.model, complete_endpoint(&p.endpoint)?)
        } else if backend == "codex" {
            (self.codex_model.clone(), String::new())
        } else {
            let p = self.profiles.get(backend).ok_or("未知 API 配置")?;
            (p.model.clone(), p.endpoint.clone())
        };
        if !["zh", "en"].contains(&self.language.as_str())
            || model.len() > 256
            || endpoint.len() > 2048
            || (self.use_custom_prompt && self.custom_prompt.len() > 32768)
        {
            return Err("当前配置格式或长度无效，请在系统设置中修改".into());
        }
        if backend != "codex" {
            validate_endpoint(&endpoint)?;
        }
        Ok(Config {
            language: self.language.clone(),
            model,
            endpoint,
            prompt: if self.use_custom_prompt {
                self.custom_prompt.clone()
            } else {
                String::new()
            },
            auto_copy: self.auto_copy,
            secret,
        })
    }
}

pub fn load() -> Result<Preferences, Error> {
    Ok(Preferences::native())
}

/// Accept the base URL used by the IDEA plugin as well as a complete endpoint.
pub fn complete_endpoint(raw: &str) -> Result<String, Error> {
    let raw = raw.trim().trim_end_matches('/');
    validate_endpoint(raw)?;
    let url = if raw.ends_with("/chat/completions") {
        raw.to_owned()
    } else {
        format!("{raw}/chat/completions")
    };
    validate_endpoint(&url)?;
    Ok(url)
}
