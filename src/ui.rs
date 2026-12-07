//! The frame renders data only. Rust retains all project, credential and VCS access.
use openidea_plugin::Error;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub project: String,
    pub client: String,
    pub id: u64,
    pub event: Event,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Event {
    Ready,
    Action { action: String },
    Field { field: String, value: String },
    AddTag { value: String },
}

pub fn parse(text: &str) -> Result<Request, Error> {
    // JSON escaping can expand one body byte to six bytes.
    if text.len() > crate::domain::MAX_MESSAGE * 6 + 4096 {
        return Err("界面消息过长".into());
    }
    let request: Request =
        serde_json::from_str(text).map_err(|_| Error::Invalid("无效界面消息".into()))?;
    if request.client.is_empty() || request.client.len() > 128 {
        return Err("无效界面会话".into());
    }
    Ok(request)
}

pub fn document(project: &str) -> String {
    // Only a locally computed SHA-256 key and a bundled static SVG enter HTML.
    // Branch names, tags and generated text travel as JSON, never as markup.
    include_str!("../ui/panel.html")
        .replace("__PROJECT_KEY__", project)
        .replace(
            "__AI_ICON__",
            include_str!("../assets/icons/commit-tool-vector.svg"),
        )
}
