mod domain;
mod preferences;
mod providers;
mod ui;

use domain::{
    BACKENDS, Config, ProjectState, changes_hash, clean_message, hash, prompts, request_hash,
};
use openidea_plugin::views::{Body, View, ViewEvent, Viewport, Views};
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

struct SettingsTest {
    backend: String,
    task: host::Task,
    transport: Transport,
    started: Instant,
}

#[derive(Default)]
pub struct GitCommitTool {
    running: HashMap<String, Running>,
    statuses: HashMap<String, String>,
    auto_attempts: HashMap<String, Instant>,
    auto_pending: HashSet<String>,
    ui_serial: u64,
    ui_epoch: Option<String>,
    settings_tests: HashMap<String, SettingsTest>,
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

fn configuration(backend: &str, ctx: &Invocation) -> Result<Config, Error> {
    let (_, key) = project_key(ctx)?;
    preferences::load(&key)?.config(backend)
}
fn auto_generate(ctx: &Invocation) -> bool {
    project_key(ctx)
        .and_then(|(_, key)| preferences::load(&key))
        .is_ok_and(|p| p.auto_generate)
}

impl GitCommitTool {
    fn handle_settings(&mut self, text: &str, ctx: &Invocation) -> Result<(), Error> {
        use preferences::SettingsEvent;
        let request = preferences::parse(text)?;
        let result = (|| -> Result<serde_json::Value, Error> {
            let (project, key) = project_key(ctx)?;
            if !matches!(request.event, SettingsEvent::Ready)
                && request.project.as_deref() != Some(&key)
            {
                return Err("项目已切换，请重新打开设置".into());
            }
            let mut status = "设置已载入".to_string();
            match request.event {
                SettingsEvent::Ready => {}
                SettingsEvent::Save {
                    revision,
                    preferences,
                } => {
                    if self.settings_tests.contains_key(&key) {
                        return Err("请先完成或取消当前项目连接测试，再修改配置".into());
                    }
                    preferences::save(&key, &revision, &preferences)?;
                    status = "已保存当前项目设置".into();
                    if preferences.auto_generate {
                        if host::subscribe(EventKind::ActionPerformed).is_err() {
                            status.push_str("；自动生成需要在权限管理中允许 events.input");
                        }
                    } else {
                        self.auto_pending.remove(&key);
                        host::cancel_schedule(&format!("auto-{key}"));
                    }
                }
                SettingsEvent::Secret { backend, value } => {
                    let name = preferences::secret_name(&backend)?;
                    if value.trim().is_empty()
                        || value.len() > 8192
                        || value.chars().any(char::is_control)
                    {
                        return Err("请输入有效的 API Key（不能包含换行）".into());
                    }
                    host::secret_set(&name, value.trim()).map_err(|_| {
                        Error::Invalid("密钥未保存，请检查 secrets 权限和系统钥匙串".into())
                    })?;
                    status = "密钥已单独保存，其他项目也可使用".into();
                }
                SettingsEvent::DeleteSecret { backend } => {
                    let name = preferences::secret_name(&backend)?;
                    if host::confirm("移除 API Key", "此密钥由本机项目共用，确定移除？")?
                    {
                        host::secret_delete(&name)
                            .map_err(|_| Error::Invalid("密钥移除失败，请检查权限".into()))?;
                        status = "密钥已移除".into();
                    } else {
                        status = "已取消移除密钥".into();
                    }
                }
                SettingsEvent::Test { backend } => {
                    if !BACKENDS.contains(&backend.as_str()) {
                        return Err("未知生成方式".into());
                    }
                    if self.settings_tests.contains_key(&key) {
                        return Err("本项目已有连接测试，请先取消或等待完成".into());
                    }
                    let config = preferences::load(&key)?.config(&backend)?;
                    let task = host::begin_task("Git Commit Tool：测试连接", true);
                    let transport = Transport::start(
                        &backend,
                        &config,
                        "You are testing a connection. Reply only OK.",
                        "Reply OK. No project files are needed.",
                        &project,
                    )?;
                    self.settings_tests.insert(
                        key.clone(),
                        SettingsTest {
                            backend: backend.clone(),
                            task,
                            transport,
                            started: Instant::now(),
                        },
                    );
                    if let Err(error) = host::schedule(&format!("settings-test-{key}"), 250) {
                        self.cancel_settings_test(&key);
                        return Err(error);
                    }
                    status = format!("正在测试 {backend} 连接，仅发送测试文本");
                    self.settings_test_status(&key, true, &status);
                }
                SettingsEvent::CancelTest => {
                    self.cancel_settings_test(&key);
                    status = "已取消连接测试".into();
                }
                SettingsEvent::Permissions => {
                    host::open_permissions()?;
                }
            }
            let preferences = preferences::load(&key)?;
            let secrets: HashMap<_, _> = BACKENDS[1..]
                .iter()
                .map(|id| (*id, host::secret_is_set(&format!("api-{id}"))))
                .collect();
            Ok(
                serde_json::json!({"project":key, "preferences":preferences, "revision":preferences.revision()?,
                "secrets":secrets, "status":status, "testing":self.settings_tests.contains_key(&key)}),
            )
        })();
        // Error replies are independent of a successful settings/storage snapshot.
        let reply = match result {
            Ok(data) => serde_json::json!({"client":request.client,"id":request.id,"data":data}),
            Err(error) => {
                serde_json::json!({"client":request.client,"id":request.id,"error":error.to_string()})
            }
        };
        host::post_view_message(preferences::VIEW, &reply.to_string())
    }

    fn settings_test_status(&self, key: &str, testing: bool, status: &str) {
        let _ = host::post_view_message(
            preferences::VIEW,
            &serde_json::json!({"project": key, "testStatus": status, "testing": testing})
                .to_string(),
        );
    }

    fn cancel_settings_test(&mut self, key: &str) {
        if let Some(test) = self.settings_tests.remove(key) {
            test.transport.cancel();
            self.settings_test_status(key, false, &format!("{} 连接测试已取消", test.backend));
        }
        host::cancel_schedule(&format!("settings-test-{key}"));
    }

    fn tick_settings_test(&mut self, key: &str) {
        let Some(mut test) = self.settings_tests.remove(key) else {
            return;
        };
        let result = if test.task.is_cancelled() {
            Err("连接测试已取消".into())
        } else if test.started.elapsed() > Duration::from_secs(60) {
            Err("连接测试超时，配置和提交草稿未修改".into())
        } else {
            test.transport.poll()
        };
        let status = match result {
            Ok(None) => {
                if host::schedule(&format!("settings-test-{key}"), 250).is_ok() {
                    self.settings_tests.insert(key.into(), test);
                    return;
                }
                "连接测试无法继续，请重试".to_string()
            }
            Ok(Some(_)) => "连接成功，已收到模型回复".into(),
            Err(error) => format!("连接失败：{error}"),
        };
        test.transport.cancel();
        self.settings_test_status(key, false, &format!("{}：{status}", test.backend));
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
        let config = configuration(&state.backend, ctx)?;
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
            "settings" => host::reveal_view(preferences::VIEW),
            "permissions" => host::open_permissions(),
            "add" | "detect" | "delete" | "clear" => self.tags(ctx, id),
            "cancel" => {
                let (_, key) = project_key(ctx)?;
                self.cancel(&key);
                Ok(())
            }
            "copy" | "copy-body" => {
                let (_, key) = project_key(ctx)?;
                let state = load(&key)?;
                let text = if id == "copy-body" {
                    domain::strip_tags(&state.body).to_owned()
                } else {
                    state.message()
                };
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
        if _ctx.has("events.input") {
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
                    self.cancel_settings_test(&key);
                }
                Event::Timer(id) if id.starts_with("settings-test-") => {
                    self.tick_settings_test(id.trim_start_matches("settings-test-"));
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
                        && auto_generate(ctx) =>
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
                    if !auto_generate(ctx) {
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
                    // Input events remain gated per project; another project may have its own override.
                    let _ = host::subscribe(EventKind::ActionPerformed);
                    host::refresh_view(VIEW);
                }
                _ => {}
            }
        }
    }
}

impl GitCommitTool {
    fn send_snapshot(
        &mut self,
        ctx: &Invocation,
        reply: Option<(u64, &str)>,
        error: Option<String>,
    ) -> Result<(), Error> {
        let (project, key) = project_key(ctx)?;
        let state = load(&key)?;
        let branch = project
            .vcs_status()?
            .and_then(|s| s.branch)
            .unwrap_or_else(|| "未检出分支".into());
        let run = self.running.get(&key);
        let body = run.map(|r| r.transport.preview()).unwrap_or(&state.body);
        // The host can reclaim idle Rust instances while retaining the HTML frame.
        let epoch = self.ui_epoch.get_or_insert_with(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
                .to_string()
        });
        self.ui_serial += 1;
        let message = serde_json::json!({
            "project": key, "id": reply.map(|r| r.0), "client": reply.map(|r| r.1),
            "epoch": epoch, "serial": self.ui_serial, "error": error,
            "state": {
                "branch": branch, "backend": state.backend,
                "tags": state.tags, "selected": state.selected,
                "body": body, "preview": domain::merge_tag(body, &state.selected),
                "busy": run.is_some(),
                "status": self.statuses.get(&key).map(String::as_str)
                    .unwrap_or("准备就绪：选择生成方式和迭代标签")
            }
        });
        host::post_view_message(VIEW, &message.to_string())
    }

    fn frame_event(&mut self, event: ui::Event, ctx: &Invocation) -> Result<(), Error> {
        let (_, key) = project_key(ctx)?;
        if !matches!(event, ui::Event::Ready)
            && !matches!(&event, ui::Event::Action { action } if action == "cancel")
            && self.running.contains_key(&key)
        {
            return Err("生成期间不能修改内容，请先取消".into());
        }
        match event {
            ui::Event::Ready => Ok(()),
            ui::Event::Field { field, value } => {
                self.handle(VIEW, ViewEvent::Field(field, value), ctx)
            }
            ui::Event::Action { action } => match action.as_str() {
                "generate" | "regenerate" | "cancel" | "copy" | "copy-body" | "apply"
                | "detect" | "delete" | "clear" | "settings" => self.action(&action, ctx),
                _ => Err("无效面板操作".into()),
            },
            ui::Event::AddTag { value } => {
                let mut state = load(&key)?;
                state.add_tag(&value)?;
                save(&key, &state)?;
                self.sync_tag(&key, &mut state);
                Ok(())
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
        let Ok((_, key)) = project_key(ctx) else {
            return Ok(View::message(
                "打开 Git 项目后，在 Commit 面板勾选变更，再生成提交信息。",
            ));
        };
        self.send_snapshot(ctx, None, None)?;
        Ok(View::new(Body::Html(ui::document(&key))))
    }
    fn handle(&mut self, view: &str, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        if view == preferences::VIEW {
            return match event {
                ViewEvent::Message(text) => self.handle_settings(&text, ctx),
                ViewEvent::Other { kind, .. } if kind == "closed" => {
                    if let Ok((_, key)) = project_key(ctx) {
                        self.cancel_settings_test(&key);
                    }
                    Ok(())
                }
                _ => Ok(()),
            };
        }
        match event {
            ViewEvent::Message(text) => {
                let request = ui::parse(&text)?;
                let (_, key) = project_key(ctx)?;
                if request.project != key {
                    return Err("项目已切换，请重新打开插件面板".into());
                }
                let result = self.frame_event(request.event, ctx);
                let error = result.err().map(|e| e.to_string());
                if let Err(refresh_error) =
                    self.send_snapshot(ctx, Some((request.id, &request.client)), error.clone())
                {
                    // Even a failed storage/VCS read must settle this frame's request.
                    let error = error.unwrap_or_else(|| {
                        format!("操作已处理，但界面刷新失败：{refresh_error}。请检查结果后重试")
                    });
                    host::post_view_message(VIEW, &serde_json::json!({
                        "project": key, "client": request.client, "id": request.id, "error": error
                    }).to_string())?;
                }
                Ok(())
            }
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
                        // Preserve the editing buffer, including trailing spaces/newlines.
                        // Only preview, copy and filling normalize the final message.
                        state.body = value;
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
