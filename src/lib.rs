mod domain;
mod providers;

use domain::{
    BACKENDS, Config, ProjectState, changes_hash, clean_message, hash, prompts, request_hash,
};
use openidea_plugin::views::{Body, Button, Field, FieldValue, View, ViewEvent, Viewport, Views};
use openidea_plugin::{
    CommitDraft, Context, Error, Event, EventKind, Invocation, NotificationLevel, Plugin, host,
    register_plugin,
};
use providers::Transport;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const VIEW: &str = "commit-tool";
const NO_TAG: &str = domain::NO_TAG;

struct Running {
    transport: Transport,
    draft: CommitDraft,
    config: Config,
    state: ProjectState,
    request: String,
    started: Instant,
    task: host::Task,
}

#[derive(Default)]
pub struct GitCommitTool {
    running: HashMap<String, Running>,
    statuses: HashMap<String, String>,
    auto_attempts: HashMap<String, Instant>,
    auto_pending: HashSet<String>,
}

fn project_key(ctx: &Invocation) -> Result<(host::Project, String), Error> {
    let project = ctx.project().ok_or("请先打开一个 Git 项目")?;
    let key = format!("project-{}", hash(&project.root()?));
    Ok((project, key))
}

fn load(key: &str) -> Result<ProjectState, Error> {
    host::storage::get(key)?
        .map(|raw| ProjectState::decode(&raw))
        .unwrap_or_else(|| Ok(ProjectState::fresh()))
}
fn save(key: &str, state: &ProjectState) -> Result<(), Error> {
    let json =
        serde_json::to_string(state).map_err(|_| Error::Invalid("无法保存插件状态".into()))?;
    host::storage::set(key, &json)
}

fn configuration(backend: &str) -> Config {
    let default = match backend {
        "openai" => ("https://api.openai.com/v1/chat/completions", "gpt-4o-mini"),
        "deepseek" => (
            "https://api.deepseek.com/v1/chat/completions",
            "deepseek-chat",
        ),
        "qwen" => (
            "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions",
            "qwen-plus",
        ),
        _ => ("", ""),
    };
    Config {
        language: host::setting_string("language").unwrap_or_else(|| "zh".into()),
        model: host::setting_string(&format!("{backend}Model")).unwrap_or_else(|| default.1.into()),
        endpoint: host::setting_string(&format!("{backend}Endpoint"))
            .unwrap_or_else(|| default.0.into()),
        prompt: if host::setting_bool("useCustomPrompt").unwrap_or(false) {
            host::setting_string("customPrompt").unwrap_or_default()
        } else {
            String::new()
        },
        auto_copy: host::setting_bool("autoCopy").unwrap_or(false),
    }
}

fn current_draft() -> Result<CommitDraft, Error> {
    host::pending_commit()?.ok_or_else(|| Error::Invalid("当前窗口没有可用 Git 仓库".into()))
}

/// Only the original draft (or the message this plugin last wrote) may be replaced.
fn apply_saved(state: &mut ProjectState) -> Result<(), Error> {
    let draft = current_draft()?;
    if state.changes_hash.is_empty()
        || changes_hash(&draft) != state.changes_hash
        || draft.message != state.baseline_message
    {
        return Err(
            "提交内容或消息已变化，未覆盖当前草稿。请重新生成，或复制预览后手动填写".into(),
        );
    }
    let message = state.message();
    if message.is_empty() {
        return Err("还没有可填入的提交信息".into());
    }
    host::set_commit_message(draft.revision, &message)?;
    state.baseline_message = message;
    Ok(())
}

impl GitCommitTool {
    fn status(&mut self, key: &str, text: impl Into<String>) {
        self.statuses.insert(key.into(), text.into());
        host::refresh_view(VIEW);
    }

    fn generate(&mut self, ctx: &Invocation, force: bool) -> Result<(), Error> {
        let (project, key) = project_key(ctx)?;
        if self.running.contains_key(&key) {
            return Err("正在生成，请等待完成或先取消".into());
        }
        let mut state = load(&key)?;
        let draft = current_draft()?;
        let config = configuration(&state.backend);
        let (system, user) = prompts(&draft, &config)?;
        let request = request_hash(&draft, &config, &state.backend);
        if !force && request == state.request_hash && !state.body.is_empty() {
            // Reuse a result only when it still owns the current message.
            apply_saved(&mut state)?;
            save(&key, &state)?;
            self.status(
                &key,
                "变更和配置未变化，已复用上次结果；需要新结果可点击重新生成",
            );
            return Ok(());
        }
        let task = host::begin_task("Git Commit Tool：生成提交信息", true);
        task.report(0, None, Some("正在连接生成服务"));
        let transport = Transport::start(&state.backend, &config, &system, &user, &project)?;
        self.running.insert(
            key.clone(),
            Running {
                transport,
                draft,
                config,
                state,
                request,
                started: Instant::now(),
                task,
            },
        );
        if let Err(e) = host::schedule(&key, 250) {
            if let Some(run) = self.running.remove(&key) {
                run.transport.cancel();
            }
            return Err(e);
        }
        self.status(&key, "正在生成，可点击取消；提交面板暂不写入部分结果");
        Ok(())
    }

    fn tick(&mut self, key: &str) -> Result<(), Error> {
        let Some(mut run) = self.running.remove(key) else {
            return Ok(());
        };
        if run.task.is_cancelled() {
            run.transport.cancel();
            self.status(key, "已取消，提交草稿未修改");
            return Ok(());
        }
        if run.started.elapsed() > Duration::from_secs(180) {
            run.transport.cancel();
            return Err("生成超时（180 秒），提交草稿未修改".into());
        }
        match run.transport.poll() {
            Err(e) => {
                run.transport.cancel();
                Err(e)
            }
            Ok(None) => {
                run.task.report(0, None, Some("正在生成提交信息"));
                self.running.insert(key.into(), run);
                if let Err(e) = host::schedule(key, 250) {
                    if let Some(run) = self.running.remove(key) {
                        run.transport.cancel();
                    }
                    return Err(e);
                }
                host::refresh_view(VIEW);
                Ok(())
            }
            Ok(Some(body)) => {
                run.state.body = clean_message(&body)?;
                run.state.changes_hash = changes_hash(&run.draft);
                run.state.baseline_message = run.draft.message.clone();
                run.state.request_hash = run.request;
                // Persist a recoverable preview first. A failed save must not claim success.
                save(key, &run.state)?;
                // The original revision catches edits even if the user later restores the old text.
                let current = current_draft()?;
                if current.revision != run.draft.revision
                    || changes_hash(&current) != run.state.changes_hash
                {
                    self.status(
                        key,
                        "生成完成，期间草稿已变化，未覆盖；结果已保留，可复制预览",
                    );
                    host::notify(
                        NotificationLevel::Warning,
                        "Git Commit Tool",
                        "草稿已变化，生成结果保留在插件面板中，未覆盖提交消息",
                    );
                    return Ok(());
                }
                apply_saved(&mut run.state)?;
                save(key, &run.state)?;
                run.task.report(1, Some(1), Some("已填入提交信息"));
                if run.config.auto_copy {
                    host::copy_to_clipboard(&run.state.message())?;
                }
                self.status(key, "已生成并填入提交信息，请在 Commit 面板检查后提交");
                Ok(())
            }
        }
    }

    fn cancel(&mut self, key: &str) {
        if let Some(run) = self.running.remove(key) {
            run.transport.cancel();
        }
        host::cancel_schedule(key);
        host::cancel_schedule(&format!("auto-{key}"));
        self.auto_pending.remove(key);
        self.status(key, "已取消，提交草稿未修改");
    }

    fn tags(&mut self, ctx: &Invocation, action: &str) -> Result<(), Error> {
        let (project, key) = project_key(ctx)?;
        if self.running.contains_key(&key) {
            return Err("请在生成完成或取消后修改标签".into());
        }
        let mut state = load(&key)?;
        match action {
            "add" => {
                if let Some(tag) = host::input("新增迭代标签（重复名称会选中已有标签）", None)?
                {
                    state.add_tag(&tag)?;
                } else {
                    return Ok(());
                }
            }
            "detect" => {
                let branch = project
                    .vcs_status()?
                    .and_then(|s| s.branch)
                    .ok_or("当前分支不可用")?;
                let tag =
                    domain::branch_tag(&branch).ok_or("该分支没有可识别的迭代名称，请手动新增")?;
                if let Some(tag) = host::input("从分支提取的标签，确认后添加并选中", Some(&tag))?
                {
                    state.add_tag(&tag)?;
                } else {
                    return Ok(());
                }
            }
            "delete" => {
                if state.selected.is_empty() {
                    return Err("请先选择要删除的标签".into());
                }
                if !host::confirm("删除迭代标签", &format!("删除「{}」？", state.selected))?
                {
                    return Ok(());
                }
                state.tags.retain(|t| t != &state.selected);
                state.selected.clear();
            }
            "clear" => {
                if !host::confirm(
                    "清空本项目标签",
                    "清空本项目的全部迭代标签？其他项目不受影响。",
                )? {
                    return Ok(());
                }
                state.tags.clear();
                state.selected.clear();
            }
            _ => return Err(Error::NotFound(action.into())),
        }
        save(&key, &state)?;
        self.sync_tag(&key, &mut state);
        Ok(())
    }

    fn sync_tag(&mut self, key: &str, state: &mut ProjectState) {
        if !state.body.is_empty() {
            match apply_saved(state) {
                Ok(()) => match save(key, state) {
                    Ok(()) => self.status(key, "标签已更新，提交信息已同步"),
                    Err(_) => self.status(
                        key,
                        "提交信息已填入，但同步状态保存失败；请检查存储后重新生成",
                    ),
                },
                Err(e) => self.status(key, format!("标签已保存；提交消息未同步：{e}")),
            }
        } else {
            self.status(key, "标签已保存");
        }
    }

    fn action(&mut self, id: &str, ctx: &Invocation) -> Result<(), Error> {
        match id {
            "generate" => self.generate(ctx, false),
            "regenerate" => self.generate(ctx, true),
            "show" => host::reveal_view(VIEW),
            "settings" => host::open_settings(None),
            "permissions" => host::open_permissions(),
            "add" | "detect" | "delete" | "clear" => self.tags(ctx, id),
            "cancel" => {
                let (_, key) = project_key(ctx)?;
                self.cancel(&key);
                Ok(())
            }
            "copy" => {
                let (_, key) = project_key(ctx)?;
                let text = load(&key)?.message();
                if text.is_empty() {
                    return Err("还没有可复制的提交信息".into());
                }
                host::copy_to_clipboard(&text)?;
                self.status(&key, "已复制提交信息");
                Ok(())
            }
            "apply" => {
                let (_, key) = project_key(ctx)?;
                let mut state = load(&key)?;
                apply_saved(&mut state)?;
                save(&key, &state)?;
                self.status(&key, "已填入提交信息");
                Ok(())
            }
            _ => Err(Error::NotFound(id.into())),
        }
    }
}

impl Plugin for GitCommitTool {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        host::subscribe(EventKind::SettingsChanged)?;
        host::subscribe(EventKind::ProjectClosed)?;
        if host::setting_bool("autoGenerate").unwrap_or(false) {
            let _ = host::subscribe(EventKind::ActionPerformed);
        }
        Ok(())
    }
    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        self.action(id, ctx)?;
        Ok(None)
    }
    fn handle_events(&mut self, events: &[Event], ctx: &Invocation) {
        for event in events {
            match event {
                Event::ProjectClosed(root) => {
                    let key = format!("project-{}", hash(root));
                    self.cancel(&key);
                    self.statuses.remove(&key);
                    self.auto_attempts.remove(&key);
                }
                Event::Timer(id) if id.starts_with("project-") => {
                    if let Err(e) = self.tick(id) {
                        self.status(id, e.to_string());
                        host::notify(
                            NotificationLevel::Warning,
                            "Git Commit Tool",
                            &e.to_string(),
                        );
                    }
                }
                Event::ActionPerformed(a)
                    if matches!(a.action.as_str(), "vcs.commit" | "toolwindow.commit")
                        && host::setting_bool("autoGenerate").unwrap_or(false) =>
                {
                    if let Ok((_, key)) = project_key(ctx)
                        && host::schedule(&format!("auto-{key}"), 500).is_ok()
                    {
                        self.auto_pending.insert(key);
                    }
                }
                Event::Timer(id) if id.starts_with("auto-project-") => {
                    let expected = id.trim_start_matches("auto-");
                    if !self.auto_pending.remove(expected) {
                        continue;
                    }
                    if !host::setting_bool("autoGenerate").unwrap_or(false) {
                        continue;
                    }
                    if let Ok((_, key)) = project_key(ctx) {
                        if key != expected {
                            continue;
                        }
                        let cooled = self
                            .auto_attempts
                            .get(&key)
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(60));
                        if cooled
                            && !self.running.contains_key(&key)
                            && current_draft()
                                .is_ok_and(|d| d.message.trim().is_empty() && !d.changes.is_empty())
                        {
                            self.auto_attempts.insert(key.clone(), Instant::now());
                            if let Err(e) = self.generate(ctx, false) {
                                self.status(&key, e.to_string());
                            }
                        }
                    }
                }
                Event::Other { kind, .. } if kind == "settings-changed" => {
                    if host::setting_bool("autoGenerate").unwrap_or(false) {
                        let _ = host::subscribe(EventKind::ActionPerformed);
                    } else {
                        host::unsubscribe(EventKind::ActionPerformed);
                        for key in self.auto_pending.drain() {
                            host::cancel_schedule(&format!("auto-{key}"));
                        }
                    }
                    host::refresh_view(VIEW);
                }
                _ => {}
            }
        }
    }
}

impl Views for GitCommitTool {
    fn render(
        &mut self,
        _view: &str,
        _viewport: Option<Viewport>,
        ctx: &Invocation,
    ) -> Result<View, Error> {
        let Ok((project, key)) = project_key(ctx) else {
            return Ok(View::message(
                "打开 Git 项目后，在 Commit 面板勾选变更，再生成提交信息。",
            ));
        };
        let state = load(&key)?;
        let branch = project
            .vcs_status()?
            .and_then(|s| s.branch)
            .unwrap_or_else(|| "未检出分支".into());
        let running = self.running.get(&key);
        let busy = running.is_some();
        let mut tags = vec![NO_TAG.to_owned()];
        tags.extend(state.tags.clone());
        let body = running
            .map(|r| r.transport.preview())
            .unwrap_or(&state.body);
        let fields = vec![
            Field::new("branch", "当前分支", FieldValue::label(&branch)),
            Field::new(
                "backend",
                "生成方式",
                if busy {
                    FieldValue::label(&state.backend)
                } else {
                    FieldValue::Choice(
                        BACKENDS.iter().map(|s| s.to_string()).collect(),
                        state.backend.clone(),
                    )
                },
            ),
            Field::new(
                "tag",
                "迭代标签",
                if busy {
                    FieldValue::label(&state.selected)
                } else {
                    FieldValue::Choice(
                        tags,
                        if state.selected.is_empty() {
                            NO_TAG.into()
                        } else {
                            state.selected.clone()
                        },
                    )
                },
            ),
            Field::new(
                "body",
                "提交正文",
                if busy {
                    FieldValue::readonly_text(body, true)
                } else {
                    FieldValue::Multiline(body.to_owned())
                },
            ),
            Field::new(
                "preview",
                "最终预览",
                FieldValue::readonly_text(&domain::merge_tag(body, &state.selected), true),
            ),
            Field::new(
                "help",
                "使用说明",
                FieldValue::label(
                    "只分析 Commit 面板勾选的变更。标签由你选择；生成后检查消息，再在 Commit 面板提交。API Key 在插件设置中管理。",
                ),
            ),
        ];
        let status = self
            .statuses
            .get(&key)
            .map(String::as_str)
            .unwrap_or("准备就绪：选择生成方式和迭代标签");
        let mut v = View::new(Body::Form(fields)).status(status);
        for (id, label, icon, enabled) in [
            ("generate", "生成并填入", "run", !busy),
            ("regenerate", "重新生成", "refresh", !busy),
            ("cancel", "取消", "stop", busy),
            ("apply", "填入", "check", !busy && !state.body.is_empty()),
            ("copy", "复制", "copy", !busy && !state.body.is_empty()),
            ("add", "新增标签", "add", !busy),
            ("detect", "从分支识别", "branch", !busy),
            (
                "delete",
                "删除标签",
                "remove",
                !busy && !state.selected.is_empty(),
            ),
            (
                "clear",
                "清空标签",
                "clear",
                !busy && !state.tags.is_empty(),
            ),
            ("settings", "设置", "settings", !busy),
        ] {
            v = v.button(Button::new(id, label).icon(icon).enabled(enabled));
        }
        Ok(v)
    }
    fn handle(&mut self, _view: &str, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        match event {
            ViewEvent::Button(id) => self.action(&id, ctx),
            ViewEvent::Field(field, value) => {
                let (_, key) = project_key(ctx)?;
                if self.running.contains_key(&key) {
                    return Err("生成期间不能修改标签或正文，请先取消".into());
                }
                let mut state = load(&key)?;
                match field.as_str() {
                    "backend" if BACKENDS.contains(&value.as_str()) => state.backend = value,
                    "tag" if value == NO_TAG || state.tags.contains(&value) => {
                        state.selected = if value == NO_TAG {
                            String::new()
                        } else {
                            value
                        }
                    }
                    "body" if value.len() <= domain::MAX_MESSAGE => {
                        state.body = domain::strip_tags(&value).to_owned();
                        state.request_hash.clear();
                    }
                    _ => return Err("无效字段内容".into()),
                }
                save(&key, &state)?;
                if field == "tag" {
                    self.sync_tag(&key, &mut state);
                } else {
                    host::refresh_view(VIEW);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

register_plugin!(GitCommitTool, views);

#[cfg(test)]
mod integration_tests;
