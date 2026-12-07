//! Read the host-native settings. Credentials stay in host secrets.
use crate::domain::{Config, validate_endpoint};
use openidea_plugin::{Error, host};
use std::collections::BTreeMap;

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
        let (model, endpoint) = if backend == "codex" {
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
        })
    }
}

pub fn load() -> Result<Preferences, Error> {
    Ok(Preferences::native())
}
