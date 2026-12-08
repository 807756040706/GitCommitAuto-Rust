//! Read the host-native settings. Credentials stay in host secrets.
use crate::domain::{Config, validate_endpoint};
use openidea_plugin::{Error, host};
use serde::{Deserialize, Serialize};

pub const MAX_PROFILES: usize = 8;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NamedProfile {
    pub id: String,
    pub name: String,
    pub endpoint: String,
    pub model: String,
    pub secret: String,
}

pub fn named_profiles() -> Result<Vec<NamedProfile>, Error> {
    let raw = crate::settings::setting("apiProfiles").unwrap_or_else(|| "[]".into());
    if raw.len() > 256 * 1024 {
        return Err("API 配置过大".into());
    }
    let profiles: Vec<NamedProfile> = serde_json::from_str(&raw)
        .map_err(|_| Error::Invalid("API 配置无法识别，原数据未修改".into()))?;
    if profiles.len() > MAX_PROFILES {
        return Err("最多保存 8 个 API 配置".into());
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
            ) || p.secret.strip_prefix("key-").is_some_and(|id| {
                !id.is_empty()
                    && id.len() <= 64
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            }))
        {
            return Err("API 配置格式无效，原数据未修改".into());
        }
    }
    Ok(profiles)
}

pub fn selected_profile() -> Result<NamedProfile, Error> {
    let selected = crate::settings::string("selectedApiProfile").unwrap_or_default();
    let legacy = crate::settings::string("configuration").unwrap_or_default();
    let version = crate::settings::setting("apiProfilesVersion")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    let named = named_profiles()?;
    let profiles = if version > 0 || !named.is_empty() {
        named
    } else {
        // Only migrate explicitly configured endpoints, never synthesize vendor presets.
        ["openai", "deepseek", "qwen", "custom"]
            .into_iter()
            .filter_map(|id| {
                let endpoint = crate::settings::string(&format!("{id}Endpoint"))?;
                let model = crate::settings::string(&format!("{id}Model"))?;
                Some(NamedProfile {
                    id: id.into(),
                    name: model.clone(),
                    endpoint,
                    model,
                    secret: format!("api-{id}"),
                })
            })
            .collect()
    };
    if version >= 2 {
        return profiles
            .into_iter()
            .find(|p| p.id == selected)
            .ok_or_else(|| Error::Invalid("请先在设置中选择 API 配置并校验保存".into()));
    }
    let profiles: Vec<_> = profiles
        .into_iter()
        .filter(|p| {
            let preset = match p.id.as_str() {
                "openai" => Some(("OpenAI", "https://api.openai.com/v1", "gpt-4o-mini")),
                "deepseek" => Some(("DeepSeek", "https://api.deepseek.com/v1", "deepseek-chat")),
                "qwen" => Some((
                    "通义千问",
                    "https://dashscope.aliyuncs.com/compatible-mode/v1",
                    "qwen-plus",
                )),
                _ => None,
            };
            let base = p
                .endpoint
                .trim_end_matches('/')
                .trim_end_matches("/chat/completions");
            let untouched = preset.is_some_and(|(name, endpoint, model)| {
                p.name == name && base == endpoint && p.model == model
            });
            !p.endpoint.trim().is_empty()
                && !p.model.trim().is_empty()
                && (!untouched || host::secret_is_set(&p.secret))
        })
        .collect();
    profiles
        .iter()
        .find(|p| p.id == selected)
        .or_else(|| profiles.iter().find(|p| p.id == legacy))
        .or_else(|| profiles.first())
        .cloned()
        .ok_or_else(|| Error::Invalid("请先在设置中新增 API 配置并校验保存".into()))
}

pub struct Preferences {
    pub language: String,
    pub auto_copy: bool,
    pub use_custom_prompt: bool,
    pub custom_prompt: String,
}

impl Preferences {
    fn native() -> Self {
        Self {
            language: crate::settings::string("language").unwrap_or_else(|| "zh".into()),
            auto_copy: crate::settings::boolean("autoCopy").unwrap_or(false),
            use_custom_prompt: crate::settings::boolean("useCustomPrompt").unwrap_or(false),
            custom_prompt: crate::settings::string("customPrompt").unwrap_or_default(),
        }
    }

    pub fn config(&self, backend: &str) -> Result<Config, Error> {
        if backend != "api" {
            return Err("仅支持自定义 API，请在设置中配置地址、密钥和模型".into());
        }
        let profile = selected_profile()?;
        let secret = profile.secret;
        let model = profile.model;
        let endpoint = complete_endpoint(&profile.endpoint)?;
        if !["zh", "en"].contains(&self.language.as_str())
            || model.len() > 256
            || endpoint.len() > 2048
            || (self.use_custom_prompt && self.custom_prompt.len() > 32768)
        {
            return Err("当前配置格式或长度无效，请在系统设置中修改".into());
        }
        validate_endpoint(&endpoint)?;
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
    crate::settings::read()?;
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
    if url.len() > 2048 {
        return Err("API 地址过长".into());
    }
    validate_endpoint(&url)?;
    Ok(url)
}
