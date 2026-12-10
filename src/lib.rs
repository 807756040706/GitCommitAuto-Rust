mod completion;
mod domain;
mod i18n;
mod preferences;
mod providers;
mod settings;
mod tag_store;
mod ui;

use domain::{Config, ProjectState, changes_hash, clean_message, hash, prompts, request_hash};
use openidea_plugin::views::{Body, View, ViewEvent, Viewport, Views};
use openidea_plugin::{
    CommitDraft, Context, Error, Event, EventKind, Invocation, NotificationLevel, Plugin, host,
    register_plugin,
};
use providers::Transport;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const VIEW: &str = "commit-auto";
// One initial yield lets HTML acknowledge generation before the continuous task.
const STREAM_INTERVAL_MS: u32 = 250;

struct Running {
    fill: bool,
    expected_revision: u64,
    last_written: String,
    last_preview: String,
    changes_hash: String,
    merge_tag: bool,
    last_progress: Instant,
    streaming_blocked: bool,
    cancelled: bool,
    stream_timer: String,
    cancel_timer: String,
    transport: Transport,
    draft: CommitDraft,
    config: Config,
    state: ProjectState,
    request: String,
    started: Instant,
    task: host::Task,
}

impl Running {
    fn write_partial(&mut self, text: &str) -> Result<(), Error> {
        self.write_message(text, true)
    }

    fn write_message(&mut self, text: &str, read_back: bool) -> Result<(), Error> {
        if !self.fill || self.streaming_blocked || text.is_empty() || text == self.last_written {
            return Ok(());
        }
        match host::set_commit_message(self.expected_revision, text) {
            Ok(()) => {
                // The final write has no next delta: no need to reconstruct the selected diff again.
                if !read_back {
                    self.last_written = text.to_owned();
                    return Ok(());
                }
                // The official API does not specify how many store observers advance the revision.
                // Read it back only while the message, selection and Amend still match our write.
                let after = current_draft()?;
                if after.message.trim() != text.trim()
                    || after.changes != self.draft.changes
                    || after.amend != self.draft.amend
                {
                    self.streaming_blocked = true;
                } else {
                    self.expected_revision = after.revision;
                    self.last_written = text.to_owned();
                }
                Ok(())
            }
            Err(Error::Stale) => {
                self.streaming_blocked = true;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn restore_draft(&mut self) {
        if self.fill && !self.streaming_blocked && self.last_written != self.draft.message {
            // Never restore over a user edit or changed selection.
            if let Err(error) =
                host::set_commit_message(self.expected_revision, &self.draft.message)
                && !matches!(error, Error::Stale)
            {
                notify(
                    NotificationLevel::Warning,
                    "Git Commit Auto",
                    "未能恢复原草稿，请检查提交框中的部分结果",
                );
            }
        }
    }
}

fn generation_status(text: &str, detail: &str, _busy: bool) {
    let _ = host::set_window_status_item(
        "generation",
        &openidea_plugin::StatusItem {
            text: format!("Git Commit Auto · {}", i18n::text(text)),
            tooltip: Some(i18n::text(detail)),
            // Plugin commands queue behind streaming. Cancellation belongs to the native Task.
            command: None,
        },
    );
}

fn notify(level: NotificationLevel, title: &str, body: &str) {
    host::notify(level, &i18n::text(title), &i18n::text(body));
}

fn begin_task(title: &str, cancellable: bool) -> host::Task {
    host::begin_task(&i18n::text(title), cancellable)
}
fn confirm(title: &str, body: &str) -> Result<bool, Error> {
    host::confirm(&i18n::text(title), body)
}
fn input(title: &str, initial: Option<&str>) -> Result<Option<String>, Error> {
    host::input(&i18n::text(title), initial)
}

struct SettingsTest {
    request_id: Option<String>,
    backend: String,
    task: host::Task,
    transport: Transport,
    started: Instant,
}

#[derive(Default)]
pub struct GitCommitAuto {
    running: HashMap<String, Running>,
    statuses: HashMap<String, String>,
    observed_selection: HashMap<String, (String, bool)>,
    observed_locale: HashMap<String, String>,
    auto_attempts: HashMap<String, Instant>,
    panel_attempts: HashMap<String, Instant>,
    auto_pending: HashSet<String>,
    ui_serial: u64,
    generation_serial: u64,
    generation_outcomes: HashMap<String, bool>,
    ui_epoch: Option<String>,
    settings_tests: HashMap<String, SettingsTest>,
    settings_dialog: settings::Dialog,
    settings_statuses: HashMap<String, String>,
    settings_results: HashMap<String, (String, bool)>,
}

fn project_key(ctx: &Invocation) -> Result<(host::Project, String), Error> {
    let project = ctx.project().ok_or("请先打开一个 Git 项目")?;
    let key = format!("project-{}", hash(&project.root()?));
    Ok((project, key))
}

fn load(key: &str) -> Result<ProjectState, Error> {
    let mut state = host::storage::get(key)?
        .map(|raw| ProjectState::decode(&raw))
        .unwrap_or_else(|| Ok(ProjectState::fresh()))?;
    let tags = tag_store::load(key)?;
    state.tags = tags.tags;
    state.selected = tags.selected;
    Ok(state)
}
fn save(key: &str, state: &ProjectState) -> Result<(), Error> {
    // Migration must finish before any legacy project record loses its private tags.
    tag_store::load(key)?;
    let mut state = state.clone();
    state.revision = host::storage::get(key)?
        .map(|raw| ProjectState::decode(&raw))
        .transpose()?
        .map_or(0, |previous| previous.revision)
        .checked_add(1)
        .ok_or("项目状态版本已满，未覆盖原数据")?;
    state.observed_tag = Some((state.selected.clone(), merge_tag_enabled()));
    state.version = 2;
    state.tags.clear();
    state.selected.clear();
    let json =
        serde_json::to_string(&state).map_err(|_| Error::Invalid("无法保存插件状态".into()))?;
    host::storage::set(key, &json)
}

fn configuration(backend: &str, ctx: &Invocation) -> Result<Config, Error> {
    project_key(ctx)?;
    preferences::load()?.config(backend)
}
fn named_api() -> bool {
    true
}
fn current_backend(state: &mut ProjectState) {
    state.backend = "api".into();
}
fn merge_tag_enabled() -> bool {
    settings::boolean("commitListenerMergeTag").unwrap_or(true)
}

fn ui_epoch() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .to_string()
}

fn auto_generate(ctx: &Invocation) -> bool {
    ctx.project().is_some() && settings::boolean("autoGenerate").unwrap_or(false)
}

impl GitCommitAuto {
    fn test_connection(&mut self, ctx: &Invocation) -> Result<(), Error> {
        let backend = "api";
        let config = configuration(backend, ctx)?;
        self.start_settings_test(ctx, backend, &config, None, None)
    }

    fn start_settings_test(
        &mut self,
        ctx: &Invocation,
        backend: &str,
        config: &Config,
        candidate_key: Option<&str>,
        request_id: Option<String>,
    ) -> Result<(), Error> {
        let (project, key) = project_key(ctx)?;
        if self.settings_tests.contains_key(&key) {
            return Err("本项目已有连接测试，请先取消或等待完成".into());
        }
        self.settings_results.remove(&key);
        let task = begin_task("Git Commit Auto：测试连接", true);
        let transport = Transport::start_with_key(
            backend,
            config,
            "You are testing a connection. Reply only OK.",
            "Reply OK. No project files are needed.",
            &project,
            candidate_key,
        )?;
        self.settings_tests.insert(
            key.clone(),
            SettingsTest {
                request_id,
                backend: backend.to_owned(),
                task,
                transport,
                started: Instant::now(),
            },
        );
        if let Err(error) = host::schedule(&format!("settings-test-{key}"), 250) {
            self.cancel_settings_test(&key);
            return Err(error);
        }
        self.settings_test_status(&key, true, &format!("正在测试 {backend} 连接"));
        Ok(())
    }

    fn settings_test_status(&mut self, key: &str, testing: bool, status: &str) {
        self.settings_statuses.insert(key.into(), status.into());
        if !testing {
            notify(NotificationLevel::Info, "Git Commit Auto", status);
        }
    }

    fn cancel_settings_test(&mut self, key: &str) {
        if let Some(test) = self.settings_tests.remove(key) {
            test.transport.cancel();
            if let Some(id) = test.request_id {
                self.settings_results.insert(key.into(), (id, false));
            }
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
        let success = matches!(&result, Ok(Some(_)));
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
        if let Some(id) = test.request_id {
            self.settings_results.insert(key.into(), (id, success));
        }
        self.settings_test_status(key, false, &format!("{}：{status}", test.backend));
    }
}

fn current_draft() -> Result<CommitDraft, Error> {
    host::pending_commit()?.ok_or_else(|| Error::Invalid("当前窗口没有可用 Git 仓库".into()))
}

/// Only the original draft (or the message this plugin last wrote) may be replaced.
fn apply_saved(state: &mut ProjectState) -> Result<(), Error> {
    apply_saved_with_tag(state, merge_tag_enabled(), false)
}

fn apply_saved_with_tag(
    state: &mut ProjectState,
    merge_tag: bool,
    explicit: bool,
) -> Result<(), Error> {
    let draft = current_draft()?;
    if !explicit
        && (state.changes_hash.is_empty()
            || changes_hash(&draft) != state.changes_hash
            || draft.message != state.baseline_message)
    {
        return Err(
            "提交内容或消息已变化，未覆盖当前草稿。请重新生成，或复制预览后手动填写".into(),
        );
    }
    let message = if merge_tag {
        state.message()
    } else {
        domain::merge_tag(&state.body, "")
    };
    if message.is_empty() {
        return Err("还没有可填入的提交信息".into());
    }
    host::set_commit_message(draft.revision, &message)?;
    state.changes_hash = changes_hash(&draft);
    state.baseline_message = message;
    state.preview_only = false;
    Ok(())
}

/// The Commit stripe action exists only while the non-modal Commit UI is registered.
/// Do not fall back to `vcs.commit` when that gate fails: the modal action resets
/// inclusion. Once the stripe succeeds, Commit… ensures it is shown even when the
/// user's shortcut preference toggled the stripe closed, and focuses the message.
/// Fixed IDs and no path argument keep this separate from commit/check/push actions.
fn reveal_submitted_commit() -> Result<(), Error> {
    host::execute_command("toolwindow.commit", None)?;
    host::execute_command("vcs.commit", None)?;
    Ok(())
}

impl GitCommitAuto {
    fn status(&mut self, key: &str, text: impl Into<String>) {
        self.statuses.insert(key.into(), text.into());
        host::refresh_view(VIEW);
    }

    fn generate(&mut self, ctx: &Invocation, force: bool) -> Result<(), Error> {
        self.generate_mode(ctx, force, true)
    }

    fn generate_mode(&mut self, ctx: &Invocation, force: bool, fill: bool) -> Result<(), Error> {
        let result = self.start_generation(ctx, force, fill);
        if let Err(error) = &result
            && !project_key(ctx).is_ok_and(|(_, key)| self.running.contains_key(&key))
        {
            generation_status("生成失败", &error.to_string(), false);
        }
        result
    }

    fn start_generation(&mut self, ctx: &Invocation, force: bool, fill: bool) -> Result<(), Error> {
        let (project, key) = project_key(ctx)?;
        if self.running.get(&key).is_some_and(|run| run.cancelled)
            && let Some(run) = self.running.remove(&key)
        {
            host::cancel_schedule(&run.stream_timer);
            host::cancel_schedule(&run.cancel_timer);
        }
        if self.running.contains_key(&key) {
            return Err("正在生成，请等待完成或先取消".into());
        }
        self.sync_cleared_draft(&key)?;
        let mut state = load(&key)?;
        self.observed_selection
            .insert(key.clone(), (state.selected.clone(), merge_tag_enabled()));
        let draft = current_draft()?;
        // Automatic entrypoints may only claim an empty native draft. Decide
        // using the same revision snapshot that guards all subsequent writes.
        let fill = fill && (force || draft.message.trim().is_empty());
        current_backend(&mut state);
        let config = configuration(&state.backend, ctx)?;
        let (system, user) = prompts(&draft, &config)?;
        let request = request_hash(&draft, &config, &state.backend);
        if !force && request == state.request_hash && !state.body.is_empty() {
            // An automatic fill can claim a now-empty draft even if this result
            // was originally preview-only beside manual text. The second read
            // and CAS still reject edits or selection changes during the fill.
            if fill {
                state.baseline_message = draft.message.clone();
                apply_saved(&mut state)?;
            }
            save(&key, &state)?;
            self.status(
                &key,
                "变更和配置未变化，已复用上次结果；需要新结果可在插件面板点击“生成 Commit 信息”",
            );
            generation_status("已复用结果", "提交消息已准备好", false);
            return Ok(());
        }
        generation_status(
            "正在连接…",
            "正在连接生成服务；请在底部任务进度中取消",
            true,
        );
        let task = begin_task("Git Commit Auto：生成提交信息", true);
        task.report(0, None, Some("正在连接生成服务"));
        let transport = Transport::start(&state.backend, &config, &system, &user, &project)?;
        self.generation_serial += 1;
        let stream_timer = format!("gca-stream-{key}-{}", self.generation_serial);
        let cancel_timer = format!("gca-cancel-{key}-{}", self.generation_serial);
        self.running.insert(
            key.clone(),
            Running {
                fill,
                expected_revision: draft.revision,
                last_written: draft.message.clone(),
                last_preview: String::new(),
                changes_hash: changes_hash(&draft),
                merge_tag: merge_tag_enabled(),
                last_progress: Instant::now(),
                streaming_blocked: false,
                cancelled: false,
                stream_timer: stream_timer.clone(),
                cancel_timer,
                transport,
                draft,
                config,
                state,
                request,
                started: Instant::now(),
                task,
            },
        );
        self.generation_outcomes.remove(&key);
        if let Err(e) = host::schedule(&stream_timer, STREAM_INTERVAL_MS) {
            if let Some(run) = self.running.remove(&key) {
                run.transport.cancel();
            }
            return Err(e);
        }
        self.status(&key, "正在接收模型输出；请在 OpenIDEA 底部任务进度中取消");
        self.broadcast_activity(None);
        generation_status(
            "正在生成…",
            "按模型返回的数据实时更新；请在底部任务进度中取消",
            true,
        );
        Ok(())
    }

    fn tick(&mut self, key: &str) -> Result<(), Error> {
        while self.running.contains_key(key) {
            if let Err(error) = self.step(key) {
                self.broadcast_activity(Some(false));
                return Err(error);
            }
        }
        self.broadcast_activity(self.generation_outcomes.get(key).copied());
        Ok(())
    }

    fn broadcast_activity(&mut self, succeeded: Option<bool>) {
        let epoch = self.ui_epoch.get_or_insert_with(ui_epoch);
        self.ui_serial += 1;
        // Official post_view_message broadcasts to frames in every project.
        let _ = host::post_view_message(
            VIEW,
            &serde_json::json!({
                "epoch":epoch, "serial":self.ui_serial,
                "activity":{"busy":!self.running.is_empty(), "succeeded":succeeded}
            })
            .to_string(),
        );
    }

    // A single receive step is also exercised separately to inject manual edits in tests.
    fn step(&mut self, key: &str) -> Result<(), Error> {
        let Some(mut run) = self.running.remove(key) else {
            return Ok(());
        };
        match self.advance(key, &mut run) {
            Ok(true) => {
                self.generation_outcomes.insert(key.into(), !run.cancelled);
                run.transport.cancel();
                host::cancel_schedule(&run.cancel_timer);
                Ok(())
            }
            Ok(false) => {
                self.running.insert(key.into(), run);
                Ok(())
            }
            Err(error) => {
                self.generation_outcomes.insert(key.into(), false);
                run.transport.cancel();
                run.restore_draft();
                generation_status("生成失败", &error.to_string(), false);
                Err(error)
            }
        }
    }

    fn advance(&mut self, key: &str, run: &mut Running) -> Result<bool, Error> {
        if run.cancelled || run.task.is_cancelled() {
            run.cancelled = true;
            run.restore_draft();
            self.status(key, "已取消；请检查提交草稿，用户编辑保持不变");
            generation_status("已取消", "已停止接收模型输出", false);
            return Ok(true);
        }
        if run.started.elapsed() > Duration::from_secs(180) {
            return Err("生成超时（180 秒），已停止输出".into());
        }
        // The plugin actor serializes commands: keep settings/tags stable for this generation.
        // Renew task progress even during idle/keepalive reads, without repeating catalog parsing per token.
        if run.last_progress.elapsed() >= Duration::from_secs(1) {
            run.task.report(0, None, Some("正在接收模型输出"));
            run.last_progress = Instant::now();
        }
        match run.transport.receive()? {
            None => {
                let preview = run.transport.preview().to_owned();
                if preview != run.last_preview {
                    let message = domain::merge_tag(
                        &preview,
                        if run.merge_tag {
                            &run.state.selected
                        } else {
                            ""
                        },
                    );
                    let was_blocked = run.streaming_blocked;
                    run.write_partial(&message)?;
                    let first = run.last_preview.is_empty();
                    run.last_preview = preview;
                    let label = if run.streaming_blocked {
                        "生成中，已停止填入"
                    } else {
                        "正在生成…"
                    };
                    if first || was_blocked != run.streaming_blocked {
                        generation_status(label, "接收真实模型输出；请在底部任务进度中取消", true);
                    }
                    if let Some(epoch) = &self.ui_epoch {
                        self.ui_serial += 1;
                        let _ = host::post_view_message(
                            VIEW,
                            &serde_json::json!({
                                "project":key, "epoch":epoch, "serial":self.ui_serial,
                                "stream": { "body":run.last_preview, "preview":message }
                            })
                            .to_string(),
                        );
                    }
                }
                Ok(false)
            }
            Some(body) => {
                // Reconcile once at completion, not once per network chunk.
                let tags = tag_store::load(key)?;
                run.state.tags = tags.tags;
                run.state.selected = tags.selected;
                run.merge_tag = merge_tag_enabled();
                run.state.body = clean_message(&body)?;
                run.state.changes_hash = run.changes_hash.clone();
                run.state.baseline_message = run.last_written.clone();
                // Until the final protected fill succeeds, this is an independent preview.
                run.state.preview_only = true;
                run.state.request_hash = if run.fill {
                    String::new()
                } else {
                    run.request.clone()
                };
                save(key, &run.state)?;
                if !run.fill {
                    if run.config.auto_copy {
                        host::copy_to_clipboard(&domain::merge_tag(
                            &run.state.body,
                            if run.merge_tag {
                                &run.state.selected
                            } else {
                                ""
                            },
                        ))?;
                    }
                    self.status(key, "生成完成");
                    generation_status("生成完成", "预览已更新", false);
                    return Ok(true);
                }
                let current = current_draft()?;
                if run.streaming_blocked
                    || current.revision != run.expected_revision
                    || current.changes != run.draft.changes
                    || current.amend != run.draft.amend
                {
                    run.restore_draft();
                    self.status(
                        key,
                        "生成完成，草稿或勾选变更已变化，已停止覆盖；结果保留在预览中",
                    );
                    generation_status("结果已保留", "草稿发生变化，未覆盖用户编辑", false);
                    notify(
                        NotificationLevel::Warning,
                        "Git Commit Auto",
                        "草稿已变化，生成结果保留在插件面板中，未覆盖提交消息",
                    );
                    return Ok(true);
                }
                let message = domain::merge_tag(
                    &run.state.body,
                    if run.merge_tag {
                        &run.state.selected
                    } else {
                        ""
                    },
                );
                // The final compare-and-set retains revision protection through the last byte.
                run.write_message(&message, false)?;
                if run.streaming_blocked {
                    generation_status("结果已保留", "草稿发生变化，未覆盖用户编辑", false);
                    self.status(key, "生成完成，未覆盖用户编辑；结果保留在预览中");
                    return Ok(true);
                }
                run.state.baseline_message = message;
                run.state.preview_only = false;
                run.state.request_hash = run.request.clone();
                if save(key, &run.state).is_err() {
                    self.status(key, "提交信息已填入，但状态保存失败；请检查存储后重试");
                    generation_status(
                        "已填入，保存失败",
                        "提交消息保留，插件结果状态未保存",
                        false,
                    );
                    return Ok(true);
                }
                run.task.report(1, Some(1), Some("已填入提交信息"));
                if run.config.auto_copy
                    && host::copy_to_clipboard(&run.state.baseline_message).is_err()
                {
                    self.status(key, "提交信息已填入，但复制到剪贴板失败");
                    generation_status("已填入，复制失败", "提交消息保留，请手动复制", false);
                    return Ok(true);
                }
                self.status(key, "已生成并填入提交信息");
                generation_status("已完成", "已填入提交信息", false);
                Ok(true)
            }
        }
    }

    fn cancel(&mut self, key: &str) {
        if let Some(run) = self.running.get_mut(key) {
            run.cancelled = true;
            run.transport.cancel();
            // The original timer owns the invoking window; this command may come from another window.
            if host::schedule(&run.cancel_timer, 500).is_err() {
                self.running.remove(key);
                self.broadcast_activity(Some(false));
            }
        }
        host::cancel_schedule(&format!("auto-{key}"));
        self.auto_pending.remove(key);
        self.status(key, "已取消；请检查提交草稿，用户编辑保持不变");
        generation_status("已取消", "已停止接收模型输出", false);
    }

    fn tags(&mut self, ctx: &Invocation, action: &str) -> Result<(), Error> {
        let (project, key) = project_key(ctx)?;
        if self.running.contains_key(&key) {
            return Err("请在生成完成或取消后修改标签".into());
        }
        let mut state = load(&key)?;
        match action {
            "add" => {
                if let Some(tag) = input("新增迭代标签（重复名称会选中已有标签）", None)?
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
                if let Some(tag) = input("从分支提取的标签，确认后添加并选中", Some(&tag))?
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
                if !confirm(
                    "删除迭代标签",
                    &format!("{} \"{}\"?", i18n::text("删除"), state.selected),
                )? {
                    return Ok(());
                }
                state.tags.retain(|t| t != &state.selected);
                state.selected.clear();
            }
            "clear" => {
                if !confirm(
                    "清空全局标签",
                    &i18n::text("清空全部迭代标签？所有项目都会同步清空。"),
                )? {
                    return Ok(());
                }
                state.tags.clear();
                state.selected.clear();
            }
            _ => return Err(Error::NotFound(action.into())),
        }
        tag_store::write(&state.tags, &state.selected)?;
        self.sync_tag(&key, &mut state);
        Ok(())
    }

    /// Clearing a filled message ends its generation cycle. Independent previews and
    /// in-flight output must survive an already-empty or temporarily edited draft.
    fn sync_cleared_draft(&mut self, key: &str) -> Result<(), Error> {
        if self.running.contains_key(key) {
            return Ok(());
        }
        let mut state = load(key)?;
        if state.preview_only || state.body.is_empty() || state.baseline_message.is_empty() {
            return Ok(());
        }
        if !current_draft()?.message.trim().is_empty() {
            return Ok(());
        }
        state.body.clear();
        state.baseline_message.clear();
        state.changes_hash.clear();
        state.request_hash.clear();
        state.preview_only = false;
        save(key, &state)?;
        // A deliberate clear starts a new cycle; repeated failed opens still retain cooldown.
        self.auto_attempts.remove(key);
        self.panel_attempts.remove(key);
        self.generation_outcomes.remove(key);
        self.statuses.remove(key);
        let _ = host::remove_window_status_item("generation");
        host::refresh_view(VIEW);
        Ok(())
    }

    fn sync_global_selection(&mut self, key: &str) -> Result<(), Error> {
        // Keep a pending selection change observable if this request later fails/cancels.
        if self.running.contains_key(key) {
            return Ok(());
        }
        let mut state = load(key)?;
        let selection = (state.selected.clone(), merge_tag_enabled());
        let previous = self
            .observed_selection
            .insert(key.to_owned(), selection.clone())
            .or_else(|| state.observed_tag.clone());
        let changed = previous.as_ref().is_some_and(|old| old != &selection);
        let legacy_changed = previous.is_none()
            && state.baseline_message
                != domain::merge_tag(&state.body, if selection.1 { &selection.0 } else { "" });
        if changed || legacy_changed {
            self.sync_tag(key, &mut state);
        }
        Ok(())
    }

    fn sync_tag(&mut self, key: &str, state: &mut ProjectState) {
        self.observed_selection
            .insert(key.into(), (state.selected.clone(), merge_tag_enabled()));
        if !state.body.is_empty() && !state.preview_only {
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
        self.settings_dialog.sweep();
        if let Ok((_, key)) = project_key(ctx) {
            let _ = host::schedule(&format!("tag-sync-{key}"), 1000);
        }
        match id {
            // Explicit toolbar/command requests must never be blocked by a stale cache.
            "generate" => self.generate(ctx, true),
            "regenerate" => self.generate(ctx, true),
            "settings" => host::reveal_view(settings::VIEW),
            "test-connection" => self.test_connection(ctx),
            "cancel-connection-test" => {
                let (_, key) = project_key(ctx)?;
                self.cancel_settings_test(&key);
                Ok(())
            }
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
                    domain::merge_tag(
                        &state.body,
                        if merge_tag_enabled() {
                            &state.selected
                        } else {
                            ""
                        },
                    )
                };
                if text.is_empty() {
                    return Err("还没有可复制的提交信息".into());
                }
                host::copy_to_clipboard(&text)?;
                self.status(&key, "已复制提交信息");
                Ok(())
            }
            "apply" | "apply-body" => {
                let (_, key) = project_key(ctx)?;
                let mut state = load(&key)?;
                if state.body.trim().is_empty() {
                    return Err("还没有可填入的提交信息".into());
                }
                // Clicking Submit explicitly replaces the whole current message.
                // Automatic generation/tag sync still use draft ownership checks.
                apply_saved_with_tag(&mut state, id == "apply" && merge_tag_enabled(), true)?;
                self.observed_selection
                    .insert(key.clone(), (state.selected.clone(), merge_tag_enabled()));
                save(&key, &state)?;
                let status = match reveal_submitted_commit() {
                    Ok(()) => "已打开 Commit 窗口并填入提交信息",
                    Err(Error::Denied(_)) => {
                        "已填入提交信息；请授予执行 IDE 命令权限以自动打开 Commit 窗口"
                    }
                    Err(_) => "已填入提交信息；当前无法自动打开 Commit 窗口，请手动打开",
                };
                self.status(&key, status);
                Ok(())
            }
            _ => Err(Error::NotFound(id.into())),
        }
    }
}

impl Plugin for GitCommitAuto {
    fn activate(&mut self, _ctx: &Context) -> Result<(), Error> {
        host::subscribe(EventKind::SettingsChanged)?;
        host::subscribe(EventKind::ProjectClosed)?;
        host::subscribe(EventKind::VcsChanged)?;
        if _ctx.has("events.input") {
            let _ = host::subscribe(EventKind::ActionPerformed);
        }
        Ok(())
    }
    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        self.settings_dialog.sweep();
        if id == "authorize-api" {
            settings::authorize_endpoint(
                arg.filter(|s| s.len() <= 2048)
                    .ok_or("请从设置校验通知中允许 API 连接")?,
            )?;
            return Ok(None);
        }
        if id == "test-connection" && arg.is_some() {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Draft {
                request_id: String,
                backend: String,
                model: String,
                endpoint: String,
                secret: String,
                candidate_key: Option<String>,
            }
            let raw = arg.filter(|s| s.len() <= 16384).ok_or("校验参数无效")?;
            let draft: Draft =
                serde_json::from_str(raw).map_err(|_| Error::Invalid("校验参数无效".into()))?;
            if draft.request_id.is_empty()
                || draft.request_id.len() > 64
                || draft.backend != "api"
                || draft.model.len() > 256
                || draft.endpoint.len() > 2048
            {
                return Err("校验参数无效".into());
            }
            if draft.backend == "api"
                && !(matches!(
                    draft.secret.as_str(),
                    "api-openai" | "api-deepseek" | "api-qwen" | "api-custom"
                ) || draft.secret.strip_prefix("api-profile-").is_some_and(|s| {
                    !s.is_empty()
                        && s.len() <= 64
                        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                }))
            {
                return Err("密钥名称无效".into());
            }
            let config = Config {
                language: "en".into(),
                model: draft.model,
                endpoint: preferences::complete_endpoint(&draft.endpoint)?,
                prompt: String::new(),
                auto_copy: false,
                secret: draft.secret,
            };
            self.start_settings_test(
                ctx,
                &draft.backend,
                &config,
                draft.candidate_key.as_deref(),
                Some(draft.request_id),
            )?;
            return Ok(None);
        }
        if id == "settings-state" {
            let key = project_key(ctx).ok().map(|(_, key)| key);
            let profiles = preferences::named_profiles()?;
            let mut secrets = serde_json::Map::new();
            for name in ["api-openai", "api-deepseek", "api-qwen", "api-custom"]
                .into_iter()
                .map(str::to_owned)
                .chain(profiles.iter().map(|p| p.secret.clone()))
            {
                secrets.insert(name.clone(), serde_json::json!(host::secret_is_set(&name)));
            }
            let busy = key
                .as_ref()
                .is_some_and(|k| self.settings_tests.contains_key(k));
            let status = key.as_ref().and_then(|k| self.settings_statuses.get(k));
            let result = key
                .as_ref()
                .and_then(|k| self.settings_results.get(k))
                .map(|(id, success)| serde_json::json!({"requestId": id, "success": success}));
            return Ok(Some(
                serde_json::json!({"busy":busy, "status":status, "secrets":secrets, "result":result}).to_string(),
            ));
        }
        self.action(id, ctx)
            .map_err(|e| Error::Failed(i18n::text(&e.to_string())))?;
        Ok(None)
    }
    fn handle_events(&mut self, events: &[Event], ctx: &Invocation) {
        for event in events {
            self.settings_dialog.sweep();
            match event {
                Event::ProjectClosed(root) => {
                    let key = format!("project-{}", hash(root));
                    self.settings_dialog.cancel(&key);
                    host::cancel_schedule(&format!("tag-sync-{key}"));
                    // The window has already closed; stop I/O without issuing draft writes to another window.
                    if let Some(run) = self.running.remove(&key) {
                        run.transport.cancel();
                        host::cancel_schedule(&run.stream_timer);
                        host::cancel_schedule(&run.cancel_timer);
                        self.broadcast_activity(Some(false));
                    }
                    self.generation_outcomes.remove(&key);
                    host::cancel_schedule(&format!("auto-{key}"));
                    self.auto_pending.remove(&key);
                    self.statuses.remove(&key);
                    self.auto_attempts.remove(&key);
                    self.panel_attempts.remove(&key);
                    self.cancel_settings_test(&key);
                    self.settings_statuses.remove(&key);
                    self.settings_results.remove(&key);
                }
                Event::Timer(id) if id.starts_with("gca-cancel-") => {
                    if let Some(key) = self.running.iter().find_map(|(key, run)| {
                        (run.cancelled && run.cancel_timer == *id).then(|| key.clone())
                    }) {
                        // Closing only one of several project windows drops its timer without ProjectClosed.
                        if let Some(run) = self.running.remove(&key) {
                            host::cancel_schedule(&run.stream_timer);
                        }
                        self.broadcast_activity(Some(false));
                        self.status(&key, "已取消；原窗口未完成草稿恢复，请检查部分结果");
                        generation_status("已取消", "已停止输出，请检查提交草稿", false);
                    }
                }
                Event::VcsChanged(_) => {
                    if let Ok((_, key)) = project_key(ctx) {
                        if !self.running.contains_key(&key) {
                            let _ = completion::finish(ctx);
                        }
                        let _ = self.sync_cleared_draft(&key);
                        let _ = self.sync_global_selection(&key);
                        let _ = host::schedule(&format!("tag-sync-{key}"), 1000);
                    }
                }
                Event::Timer(id) if id.starts_with("tag-sync-") => {
                    if let Ok((_, key)) = project_key(ctx)
                        && id == &format!("tag-sync-{key}")
                    {
                        let _ = self.sync_cleared_draft(&key);
                        let _ = self.sync_global_selection(&key);
                        if !self.running.contains_key(&key) {
                            let _ = completion::finish(ctx);
                        }
                        let locale = host::locale();
                        if self.observed_locale.get(&key) != Some(&locale) {
                            self.observed_locale.insert(key.clone(), locale);
                            let _ = self.send_snapshot(ctx, None, None);
                        }
                        let _ = host::schedule(id, 1000);
                    }
                }
                Event::Timer(id) if id.starts_with("settings-save-") => {
                    self.settings_dialog.tick(id);
                }
                Event::Timer(id) if id.starts_with("settings-test-") => {
                    self.tick_settings_test(id.trim_start_matches("settings-test-"));
                }
                Event::Timer(id) if id.starts_with("gca-stream-project-") => {
                    let key = self
                        .running
                        .iter()
                        .find_map(|(key, run)| (run.stream_timer == *id).then(|| key.clone()));
                    if let Some(key) = key
                        && let Err(e) = self.tick(&key)
                    {
                        self.status(&key, e.to_string());
                        notify(
                            NotificationLevel::Warning,
                            "Git Commit Auto",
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
                        if self.running.contains_key(&key) {
                            if host::schedule(&format!("auto-{key}"), 500).is_ok() {
                                self.auto_pending.insert(key);
                            }
                            continue;
                        }
                        if let Err(e) = self.sync_cleared_draft(&key) {
                            self.status(&key, e.to_string());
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
                            if let Err(e) = self.generate_mode(ctx, false, true) {
                                self.status(&key, e.to_string());
                            }
                        }
                    }
                }
                Event::Other { kind, .. } if kind == "settings-changed" => {
                    // Apply the global automation switches to future input events.
                    let _ = host::subscribe(EventKind::ActionPerformed);
                    host::refresh_view(VIEW);
                }
                _ => {}
            }
        }
    }
}

impl GitCommitAuto {
    fn send_snapshot(
        &mut self,
        ctx: &Invocation,
        reply: Option<(u64, &str)>,
        error: Option<String>,
    ) -> Result<(), Error> {
        let (project, key) = project_key(ctx)?;
        // Render also sends snapshots. It must never query or mutate the native
        // Commit draft: the official host permits those APIs only in events/commands.
        let mut state = load(&key)?;
        current_backend(&mut state);
        let branch = project
            .vcs_status()?
            .and_then(|s| s.branch)
            .unwrap_or_else(|| "未检出分支".into());
        let run = self.running.get(&key);
        let body = run.map(|r| r.transport.preview()).unwrap_or(&state.body);
        // The host can reclaim idle Rust instances while retaining the HTML frame.
        let epoch = self.ui_epoch.get_or_insert_with(ui_epoch);
        self.ui_serial += 1;
        let message = serde_json::json!({
            "project": key, "id": reply.map(|r| r.0), "client": reply.map(|r| r.1),
            "epoch": epoch, "serial": self.ui_serial, "error": error,
            "state": {
                "locale": host::locale(), "translations": i18n::catalog(), "branch": branch, "backend": state.backend, "namedApi": named_api(),
                "tags": state.tags, "selected": state.selected,
                "body": body, "mergeTag": merge_tag_enabled(),
                "preview": domain::merge_tag(body, if merge_tag_enabled() { &state.selected } else { "" }),
                "busy": run.is_some(),
                "actorBusy": !self.running.is_empty(),
                "generationSucceeded": self.generation_outcomes.get(&key),
                "status": i18n::text(self.statuses.get(&key).map(String::as_str).unwrap_or_default())
            }
        });
        host::post_view_message(VIEW, &message.to_string())
    }

    fn frame_event(&mut self, event: ui::Event, ctx: &Invocation) -> Result<(), Error> {
        let (_, key) = project_key(ctx)?;
        // Native selection may be temporarily unavailable. Copy/settings/tag
        // actions still work; generation and Submit enforce their own draft checks.
        let _ = self.sync_cleared_draft(&key);
        self.sync_global_selection(&key)?;
        if !matches!(event, ui::Event::Ready | ui::Event::Shown | ui::Event::Sync)
            && !matches!(&event, ui::Event::Action { action } if action == "cancel")
            && self.running.contains_key(&key)
        {
            return Err("生成期间不能修改内容，请先取消".into());
        }
        match event {
            ui::Event::Sync => Ok(()),
            ui::Event::Ready | ui::Event::Shown => {
                let reopened = matches!(event, ui::Event::Shown);
                if settings::boolean("panelAutoGenerate").unwrap_or(false)
                    && !self.running.contains_key(&key)
                    // A real reopen may follow new edits or enabling the setting.
                    // The request fingerprint still deduplicates unchanged inputs.
                    && (reopened || self
                        .panel_attempts
                        .get(&key)
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(60)))
                    && current_draft().is_ok_and(|d| !d.changes.is_empty())
                {
                    self.panel_attempts.insert(key, Instant::now());
                    self.generate_mode(ctx, false, true)?;
                }
                Ok(())
            }
            ui::Event::Field { field, value } => {
                self.handle(VIEW, ViewEvent::Field(field, value), ctx)
            }
            ui::Event::Action { action } => match action.as_str() {
                // The single explicit panel button always requests a fresh result.
                "generate" => self.generate(ctx, true),
                "regenerate" | "cancel" | "copy" | "copy-body" | "apply" | "apply-body"
                | "detect" | "delete" | "clear" | "settings" => self.action(&action, ctx),
                _ => Err("无效面板操作".into()),
            },
            ui::Event::AddTag { value } => {
                let mut state = load(&key)?;
                state.add_tag(&value)?;
                tag_store::write(&state.tags, &state.selected)?;
                self.sync_tag(&key, &mut state);
                Ok(())
            }
            ui::Event::DeleteTag { value } => {
                let mut state = load(&key)?;
                if !state.tags.contains(&value) {
                    return Err("标签已变化，请检查后重试".into());
                }
                // Confirmation is rendered inside the sandboxed HTML panel.
                state.tags.retain(|tag| tag != &value);
                if state.selected == value {
                    state.selected.clear();
                }
                tag_store::write(&state.tags, &state.selected)?;
                self.sync_tag(&key, &mut state);
                Ok(())
            }
        }
    }
}

impl Views for GitCommitAuto {
    fn render(
        &mut self,
        _view: &str,
        _viewport: Option<Viewport>,
        ctx: &Invocation,
    ) -> Result<View, Error> {
        self.settings_dialog.sweep();
        let Ok((_, key)) = project_key(ctx) else {
            return Ok(View::message(&i18n::text(
                "打开 Git 项目后，在 Commit 面板勾选变更，再生成提交信息。",
            )));
        };
        let _ = host::schedule(&format!("tag-sync-{key}"), 1000);
        self.send_snapshot(ctx, None, None)?;
        Ok(View::new(Body::Html(ui::document(&key))))
    }
    fn handle(&mut self, view: &str, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        self.settings_dialog.sweep();
        if view == settings::VIEW {
            if let ViewEvent::Message(text) = event {
                return self.settings_dialog.handle(&text, ctx);
            }
            // The standard SDK does not expose the closing window's client id.
            // Saving requires a second acknowledgement from the originating HTML frame;
            // closed frames cannot commit a completed validation. Pending memory expires.
            return Ok(());
        }
        if view != VIEW {
            return Err("未知插件面板".into());
        }
        match event {
            ViewEvent::Message(text) => {
                let request = ui::parse(&text)?;
                let (_, key) = project_key(ctx)?;
                if request.project != key {
                    return Err("项目已切换，请重新打开插件面板".into());
                }
                let result = self.frame_event(request.event, ctx);
                let error = result.err().map(|e| i18n::text(&e.to_string()));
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
                    "tag" if state.tags.contains(&value) => state.selected = value,
                    _ => return Err("无效字段内容".into()),
                }
                current_backend(&mut state);
                if field == "tag" {
                    tag_store::write(&state.tags, &state.selected)?;
                    self.sync_tag(&key, &mut state);
                } else {
                    save(&key, &state)?;
                    host::refresh_view(VIEW);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

impl openidea_plugin::commit::CommitChecks for GitCommitAuto {
    fn check(
        &mut self,
        _check: &str,
        draft: &CommitDraft,
        ctx: &Invocation,
    ) -> Result<Vec<openidea_plugin::commit::CommitProblem>, Error> {
        if let Ok((_, key)) = project_key(ctx)
            && !self.running.contains_key(&key)
            && let Err(error) = completion::capture(draft, ctx)
        {
            notify(
                NotificationLevel::Warning,
                "Git Commit Auto",
                &format!("无法记录提交完成状态，预览将保留：{error}"),
            );
        }
        Ok(Vec::new())
    }
}

register_plugin!(GitCommitAuto, views, commit_checks);

#[cfg(test)]
mod integration_tests;
