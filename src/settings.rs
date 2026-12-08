//! Standard SDK dialog: global settings, write-only keychain, separate local save and connection validation.
use crate::{domain::Config, preferences, providers::Transport};
use openidea_plugin::{Error, Invocation, host};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

pub const VIEW: &str = "settings-dialog";
pub const STORE: &str = "global-settings-v1";

/// HTML messages cannot open net:ask in the standard host. A notification action
/// is a user-invoked command; its probe carries neither credentials nor project data.
pub fn authorize_endpoint(endpoint: &str) -> Result<(), Error> {
    crate::domain::validate_endpoint(endpoint)?;
    let url = url::Url::parse(endpoint).map_err(|_| Error::Invalid("API 地址无效".into()))?;
    let mut request =
        openidea_plugin::HttpRequest::get(&format!("{}/", url.origin().ascii_serialization()));
    request.method = "HEAD".into();
    request.timeout_ms = Some(10_000);
    let _task = host::begin_task(&crate::i18n::text("允许 API 连接"), true);
    let stream = host::fetch_stream(&request)?;
    drop(stream);
    host::notify(
        openidea_plugin::NotificationLevel::Info,
        "Git Commit Auto",
        &crate::i18n::text("权限请求已完成。若已选择始终允许，请返回设置重新校验并保存。"),
    );
    Ok(())
}

const SLOT_COUNT: usize = 16;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Options {
    pub language: String,
    pub auto_copy: bool,
    pub auto_generate: bool,
    pub panel_auto_generate: bool,
    pub commit_listener_merge_tag: bool,
    pub use_custom_prompt: bool,
    pub custom_prompt: String,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Action {
    Load,
    Locale,
    FinishSave {
        #[serde(rename = "requestId")]
        request_id: u64,
        key: String,
    },
    Save {
        base: String,
        profile: ProfileDraft,
        options: Options,
    },
    SaveProfile {
        base: String,
        profile: ProfileDraft,
        options: Options,
    },
    Select {
        base: String,
        selected: String,
    },
    Delete {
        base: String,
        selected: String,
    },
    SaveOptions {
        base: String,
        options: Options,
    },
    Cancel,
}

#[derive(Deserialize)]
struct Request {
    client: String,
    id: u64,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileDraft {
    id: String,
    name: String,
    endpoint: String,
    model: String,
    #[serde(default)]
    key: String,
}

struct Pending {
    client: String,
    id: u64,
    base: String,
    draft: ProfileDraft,
    options: Options,
    stream: Transport,
    task: host::Task,
    started: Instant,
    timer: String,
    validated: bool,
    key_digest: String,
}

#[derive(Default)]
pub struct Dialog {
    pending: HashMap<String, Pending>,
    clients: HashMap<String, String>,
    sequence: u64,
}

pub fn read() -> Result<Value, Error> {
    let Some(raw) = host::storage::get(STORE)? else {
        return Ok(
            json!({"version":1, "apiProfiles":[], "selectedApiProfile":"", "apiProfilesVersion":2,
            "language":"zh", "commitListenerMergeTag":true}),
        );
    };
    if raw.len() > 512 * 1024 {
        return Err("设置数据过大".into());
    }
    let value: Value = serde_json::from_str(&raw)
        .map_err(|_| Error::Invalid("设置数据损坏，原数据未修改".into()))?;
    if !value.is_object() || value["version"] != 1 {
        return Err("无法识别设置版本，原数据未修改".into());
    }
    Ok(value)
}

fn fingerprint() -> Result<String, Error> {
    Ok(crate::domain::hash(&read()?.to_string()))
}

pub fn setting(key: &str) -> Option<String> {
    read().ok()?.get(key).map(Value::to_string)
}
pub fn string(key: &str) -> Option<String> {
    read().ok()?.get(key)?.as_str().map(str::to_owned)
}
pub fn boolean(key: &str) -> Option<bool> {
    read().ok()?.get(key)?.as_bool()
}

fn check_base(base: &str) -> Result<Value, Error> {
    let value = read()?;
    if crate::domain::hash(&value.to_string()) != base {
        return Err("设置已在其他窗口更新，请重新加载后再保存".into());
    }
    Ok(value)
}

fn options(value: &mut Value, o: &Options) -> Result<(), Error> {
    if !["zh", "en"].contains(&o.language.as_str()) || o.custom_prompt.len() > 32768 {
        return Err("语言或提示词格式无效".into());
    }
    for (key, field) in serde_json::to_value(o)
        .map_err(|_| Error::Invalid("设置格式无效".into()))?
        .as_object()
        .unwrap()
    {
        value[key] = field.clone();
    }
    Ok(())
}

fn validate_size(value: &Value) -> Result<(), Error> {
    if value["apiProfiles"].to_string().len() > 256 * 1024 || value.to_string().len() > 512 * 1024 {
        return Err("设置数据过大".into());
    }
    Ok(())
}

fn persist(value: &Value) -> Result<(), Error> {
    validate_size(value)?;
    host::storage::set(STORE, &value.to_string())?;
    host::refresh_view(crate::VIEW);
    Ok(())
}

impl Dialog {
    fn cancel_client(&mut self, client: &str) {
        if let Some(p) = self.pending.remove(client) {
            p.stream.cancel();
            host::cancel_schedule(&p.timer);
            let _ = self.reply(
                client,
                p.id,
                Some(crate::i18n::text("连接测试已取消，配置未保存")),
            );
        }
    }
    pub fn cancel(&mut self, project: &str) {
        let clients: Vec<String> = self
            .clients
            .iter()
            .filter(|(_, p)| *p == project)
            .map(|(c, _)| c.clone())
            .collect();
        for client in clients {
            self.cancel_client(&client);
            self.clients.remove(&client);
        }
    }
    pub fn sweep(&mut self) {
        let expired: Vec<String> = self
            .pending
            .iter()
            .filter(|(_, p)| p.started.elapsed() > Duration::from_secs(60))
            .map(|(c, _)| c.clone())
            .collect();
        for client in expired {
            self.cancel_client(&client);
            self.clients.remove(&client);
        }
    }

    fn reply(&self, client: &str, id: u64, error: Option<String>) -> Result<(), Error> {
        let payload = (|| -> Result<Value, Error> {
            let value = read()?;
            let keys: HashMap<String, bool> = preferences::named_profiles()?
                .into_iter()
                .map(|p| (p.id, host::secret_is_set(&p.secret)))
                .collect();
            Ok(
                json!({"client":client,"id":id,"error":error,"state":value,"base":fingerprint()?,"keys":keys,
                "locale":host::locale(),"translations":crate::i18n::catalog()}),
            )
        })();
        let message = payload.unwrap_or_else(|e| {
            json!({"client":client,"id":id,"error":crate::i18n::text(&e.to_string()),
            "locale":host::locale(),"translations":crate::i18n::catalog()})
        });
        host::post_view_message(VIEW, &message.to_string())
    }

    pub fn handle(&mut self, text: &str, ctx: &Invocation) -> Result<(), Error> {
        if text.len() > 256 * 1024 {
            return Err("设置消息过长".into());
        }
        let req: Request =
            serde_json::from_str(text).map_err(|_| Error::Invalid("设置消息无效".into()))?;
        if req.client.is_empty() || req.client.len() > 128 {
            return Err("设置会话无效".into());
        }
        let project = crate::project_key(ctx)
            .map(|(_, key)| key)
            .unwrap_or_else(|_| "global-settings".into());
        let result = self.process(&req, &project, ctx);
        match result {
            Ok(true) => Ok(()),
            result => {
                let error = result.err().map(|e| crate::i18n::text(&e.to_string()));
                self.reply(&req.client, req.id, error)
            }
        }
    }

    fn process(&mut self, req: &Request, project: &str, ctx: &Invocation) -> Result<bool, Error> {
        self.sweep();
        if matches!(req.action, Action::Locale) {
            host::post_view_message(VIEW,&json!({"client":req.client,"locale":host::locale(),"translations":crate::i18n::catalog()}).to_string())?;
            return Ok(true);
        }
        if matches!(req.action, Action::Load) {
            self.cancel_client(&req.client);
            if self.clients.len() >= 64 {
                self.clients.retain(|c, _| self.pending.contains_key(c));
            }
            if self.clients.len() >= 64 {
                return Err("打开的设置会话过多，请关闭其他窗口".into());
            }
            self.clients.insert(req.client.clone(), project.into());
            return Ok(false);
        }
        if self.clients.get(&req.client).map(String::as_str) != Some(project) {
            return Err("设置会话已过期，请重新加载".into());
        }
        if matches!(req.action, Action::Cancel) {
            self.cancel_client(&req.client);
            self.clients.remove(&req.client);
            return Ok(false);
        }
        if let Action::FinishSave { request_id, key } = &req.action {
            let pending = self
                .pending
                .get(&req.client)
                .ok_or("设置会话已过期，请重新加载")?;
            if !pending.validated
                || pending.id != *request_id
                || crate::domain::hash(key) != pending.key_digest
            {
                return Err("校验参数无效".into());
            }
            let mut pending = self.pending.remove(&req.client).unwrap();
            host::cancel_schedule(&pending.timer);
            if pending.task.is_cancelled() || pending.started.elapsed() > Duration::from_secs(60) {
                return Err("连接测试已取消，配置未保存".into());
            }
            pending.draft.key = key.clone();
            self.commit(&pending.base, &pending.draft, &pending.options)?;
            return Ok(false);
        }
        if self.pending.contains_key(&req.client) {
            return Err("正在校验，请等待或取消".into());
        }
        match &req.action {
            Action::Save {
                base,
                profile,
                options: opts,
            }
            | Action::SaveProfile {
                base,
                profile,
                options: opts,
            } => {
                let mut value = check_base(base)?;
                options(&mut value, opts)?;
                if profile.name.trim().is_empty()
                    || profile.name.chars().count() > 100
                    || profile.name.chars().any(char::is_control)
                    || profile.model.trim().is_empty()
                    || profile.model.len() > 256
                    || profile.endpoint.len() > 2048
                {
                    return Err("请填写有效的配置名称、API 地址和模型名称".into());
                }
                let profiles = preferences::named_profiles()?;
                let existing = profiles.iter().find(|p| p.id == profile.id);
                if !profile.id.is_empty() && existing.is_none() {
                    return Err("配置不存在，请重新加载".into());
                }
                if existing.is_none() && profiles.len() >= preferences::MAX_PROFILES {
                    return Err("最多保存 8 个 API 配置".into());
                }
                if profile.key.is_empty() && existing.is_none() {
                    return Err("请输入 API 密钥".into());
                }
                let config = Config {
                    language: "en".into(),
                    model: profile.model.trim().into(),
                    endpoint: preferences::complete_endpoint(&profile.endpoint)?,
                    prompt: String::new(),
                    auto_copy: false,
                    secret: existing.map(|p| p.secret.clone()).unwrap_or_default(),
                };
                if !profile.key.is_empty() {
                    crate::domain::validate_api_key(&profile.key)?;
                }
                if matches!(req.action, Action::SaveProfile { .. }) {
                    self.commit(base, profile, opts)?;
                    return Ok(false);
                }
                if self.pending.len() >= 8 {
                    return Err("正在校验，请等待或取消".into());
                }
                let task = host::begin_task(&crate::i18n::text("Git Commit Auto：测试连接"), true);
                let stream = match Transport::start_with_key(
                    "api",
                    &config,
                    "Reply only OK.",
                    "Connection test. Reply OK.",
                    &ctx.project().ok_or("请先打开项目")?,
                    (!profile.key.is_empty()).then_some(profile.key.as_str()),
                ) {
                    Ok(stream) => stream,
                    Err(Error::Denied(capability)) if capability.starts_with("net:") => {
                        let message =
                            "请点击通知中的允许 API 连接，选择始终允许后重新校验；配置尚未保存。";
                        host::notify_with_actions(
                            openidea_plugin::NotificationLevel::Info,
                            "Git Commit Auto",
                            &crate::i18n::text(message),
                            &[openidea_plugin::NotificationAction::new(
                                crate::i18n::text("允许 API 连接"),
                                "authorize-api",
                            )
                            .argument(
                                url::Url::parse(&config.endpoint)
                                    .map_err(|_| Error::Invalid("API 地址无效".into()))?
                                    .origin()
                                    .ascii_serialization(),
                            )],
                        )?;
                        return Err(message.into());
                    }
                    Err(error) => return Err(error),
                };
                self.sequence += 1;
                let timer = format!("settings-save-{project}-{}", self.sequence);
                host::schedule(&timer, 250)?;
                self.pending.insert(
                    req.client.clone(),
                    Pending {
                        client: req.client.clone(),
                        id: req.id,
                        base: base.clone(),
                        draft: ProfileDraft {
                            id: profile.id.clone(),
                            name: profile.name.trim().into(),
                            endpoint: profile.endpoint.trim().into(),
                            model: profile.model.trim().into(),
                            key: String::new(),
                        },
                        options: opts.clone(),
                        stream,
                        task,
                        started: Instant::now(),
                        timer,
                        validated: false,
                        key_digest: crate::domain::hash(&profile.key),
                    },
                );
                Ok(true)
            }
            Action::Select { base, selected } | Action::Delete { base, selected } => {
                let mut value = check_base(base)?;
                let mut profiles = preferences::named_profiles()?;
                if !profiles.iter().any(|p| &p.id == selected) {
                    return Err("配置不存在，请重新加载".into());
                }
                if matches!(&req.action, Action::Delete { .. }) {
                    profiles.retain(|p| &p.id != selected);
                    if value["selectedApiProfile"] == *selected {
                        value["selectedApiProfile"] =
                            json!(profiles.first().map(|p| p.id.as_str()).unwrap_or(""));
                    }
                    value["apiProfiles"] = json!(profiles);
                } else {
                    value["selectedApiProfile"] = json!(selected);
                }
                persist(&value)?;
                Ok(false)
            }
            Action::SaveOptions {
                base,
                options: opts,
            } => {
                let mut value = check_base(base)?;
                options(&mut value, opts)?;
                persist(&value)?;
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    pub fn tick(&mut self, timer: &str) {
        let Some(project) = self
            .pending
            .iter()
            .find_map(|(k, p)| (p.timer == timer).then(|| k.clone()))
        else {
            return;
        };
        let mut pending = self.pending.remove(&project).unwrap();
        let result = if pending.task.is_cancelled() {
            Err("连接测试已取消，配置未保存".into())
        } else if pending.started.elapsed() > Duration::from_secs(60) {
            Err("连接测试超时，配置未保存".into())
        } else if pending.validated {
            Ok(None)
        } else {
            pending.stream.poll()
        };
        let result: Result<(), Error> = match result {
            Ok(None) => match host::schedule(timer, 250) {
                Ok(()) => {
                    self.pending.insert(project, pending);
                    return;
                }
                Err(e) => Err(e),
            },
            Ok(Some(_)) => {
                pending.stream.cancel();
                pending.validated = true;
                let message=json!({"client":pending.client,"id":pending.id,"validated":true,"locale":host::locale(),"translations":crate::i18n::catalog()}).to_string();
                if host::schedule(timer, 250).is_ok()
                    && host::post_view_message(VIEW, &message).is_ok()
                {
                    self.pending.insert(project, pending);
                    return;
                }
                Err("连接测试无法继续，请重试".into())
            }
            Err(e) => Err(e),
        };
        pending.stream.cancel();
        let _ = self.reply(
            &pending.client,
            pending.id,
            result.err().map(|e| crate::i18n::text(&e.to_string())),
        );
    }

    fn commit(&self, base: &str, draft: &ProfileDraft, opts: &Options) -> Result<(), Error> {
        let mut value = check_base(base)?;
        let mut profiles = preferences::named_profiles()?;
        let existing = profiles.iter().position(|profile| profile.id == draft.id);
        let mut new_slot = None;
        let secret = if !draft.key.is_empty() {
            let slot = (0..SLOT_COUNT)
                .map(|i| format!("key-{i:03}"))
                .find(|name| {
                    !profiles.iter().any(|profile| &profile.secret == name)
                        && !host::secret_is_set(name)
                })
                .ok_or("安全凭证存储槽已满，请在插件权限页清理不用的密钥")?;
            new_slot = Some(slot.clone());
            slot
        } else {
            profiles[existing.ok_or("配置已删除")?].secret.clone()
        };
        let id = if draft.id.is_empty() {
            format!(
                "profile-{}",
                crate::domain::hash(&format!("{}:{}", base, secret))[..24].to_owned()
            )
        } else {
            draft.id.clone()
        };
        let profile = preferences::NamedProfile {
            id: id.clone(),
            name: draft.name.trim().into(),
            endpoint: draft.endpoint.trim().into(),
            model: draft.model.trim().into(),
            secret,
        };
        if let Some(i) = existing {
            profiles[i] = profile;
        } else {
            profiles.push(profile);
        }
        value["apiProfiles"] = json!(profiles);
        value["selectedApiProfile"] = json!(id);
        value["apiProfilesVersion"] = json!(2);
        options(&mut value, opts)?;
        validate_size(&value)?;
        if let Some(slot) = &new_slot {
            host::secret_set(slot, &draft.key)?;
        }
        if let Err(e) = persist(&value) {
            if let Some(slot) = new_slot {
                let _ = host::secret_delete(&slot);
            }
            return Err(e);
        }
        // Old slots are retained: another in-flight request can still use them.
        Ok(())
    }
}
