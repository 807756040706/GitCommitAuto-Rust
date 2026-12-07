//! Project preferences for the standalone settings dialog. Credentials stay in host secrets.
use crate::domain::{BACKENDS, Config, hash, validate_endpoint};
use openidea_plugin::{Error, host};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const VIEW: &str = "settings-dialog";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Profile {
    pub endpoint: String,
    pub model: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    pub version: u32,
    pub language: String,
    pub codex_model: String,
    pub auto_generate: bool,
    pub auto_copy: bool,
    pub use_custom_prompt: bool,
    pub custom_prompt: String,
    pub profiles: BTreeMap<String, Profile>,
}

impl Preferences {
    pub fn legacy() -> Self {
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
            version: 1,
            language: host::setting_string("language").unwrap_or_else(|| "zh".into()),
            codex_model: host::setting_string("codexModel").unwrap_or_default(),
            auto_generate: host::setting_bool("autoGenerate").unwrap_or(false),
            auto_copy: host::setting_bool("autoCopy").unwrap_or(false),
            use_custom_prompt: host::setting_bool("useCustomPrompt").unwrap_or(false),
            custom_prompt: host::setting_string("customPrompt").unwrap_or_default(),
            profiles,
        }
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.version != 1
            || !["zh", "en"].contains(&self.language.as_str())
            || self.codex_model.len() > 256
            || self.custom_prompt.len() > 32768
            || self.profiles.len() != 4
        {
            return Err("设置格式或长度无效，原设置未修改".into());
        }
        for id in &BACKENDS[1..] {
            let profile = self.profiles.get(*id).ok_or("API 配置不完整")?;
            if profile.model.len() > 256 || profile.endpoint.len() > 2048 {
                return Err("API 地址或模型名称过长".into());
            }
            if !profile.endpoint.is_empty() {
                validate_endpoint(&profile.endpoint)?;
            }
        }
        Ok(())
    }

    pub fn config(&self, backend: &str) -> Result<Config, Error> {
        let (model, endpoint) = if backend == "codex" {
            (self.codex_model.clone(), String::new())
        } else {
            let p = self.profiles.get(backend).ok_or("未知 API 配置")?;
            (p.model.clone(), p.endpoint.clone())
        };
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
        })
    }

    pub fn revision(&self) -> Result<String, Error> {
        Ok(hash(
            &serde_json::to_string(self).map_err(|_| Error::Invalid("无法编码设置".into()))?,
        ))
    }
}

pub fn load(key: &str) -> Result<Preferences, Error> {
    let preferences = match host::storage::get(&format!("preferences-{key}"))? {
        Some(raw) => serde_json::from_str::<Preferences>(&raw)
            .map_err(|_| Error::Invalid("项目设置无法识别，已保留原数据".into()))?,
        None => return Ok(Preferences::legacy()),
    };
    preferences.validate()?;
    Ok(preferences)
}

pub fn save(key: &str, revision: &str, preferences: &Preferences) -> Result<(), Error> {
    preferences.validate()?;
    if load(key)?.revision()? != revision {
        return Err("设置已在其他窗口改变，请重新载入后再保存".into());
    }
    let raw =
        serde_json::to_string(preferences).map_err(|_| Error::Invalid("无法编码设置".into()))?;
    host::storage::set(&format!("preferences-{key}"), &raw)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub id: u64,
    pub client: String,
    pub project: Option<String>,
    pub event: SettingsEvent,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum SettingsEvent {
    Ready,
    Save {
        revision: String,
        preferences: Preferences,
    },
    Secret {
        backend: String,
        value: String,
    },
    DeleteSecret {
        backend: String,
    },
    Test {
        backend: String,
    },
    CancelTest,
    Permissions,
}

pub fn parse(text: &str) -> Result<Request, Error> {
    if text.len() > 256 * 1024 {
        return Err("设置请求过长".into());
    }
    let r: Request =
        serde_json::from_str(text).map_err(|_| Error::Invalid("无效设置请求".into()))?;
    if r.client.is_empty() || r.client.len() > 128 {
        return Err("无效界面会话".into());
    }
    Ok(r)
}

pub fn secret_name(backend: &str) -> Result<String, Error> {
    if !BACKENDS[1..].contains(&backend) {
        return Err("未知 API 配置".into());
    }
    Ok(format!("api-{backend}"))
}
