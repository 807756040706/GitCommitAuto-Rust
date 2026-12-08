use super::*;
use openidea_plugin::{CommitChange, HttpResponse, mock::MockHost};

#[test]
fn connection_test_uses_native_profile_and_never_fills_commit_draft() {
    let h = setup();
    h.set_setting("configuration", r#""openai""#);
    h.set_setting("openaiEndpoint", r#""https://api.openai.com/v1""#);
    h.set_setting("openaiModel", r#""gpt-4o-mini""#);
    h.on_fetch(|req| {
        let body = String::from_utf8(req.body.clone().unwrap()).unwrap();
        assert!(body.contains("Reply OK"));
        assert!(!body.contains("chosen change"));
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitTool::default();
    p.test_connection(&h.invocation()).unwrap();
    assert!(p.test_connection(&h.invocation()).is_err());
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick_settings_test(&key);
    assert!(p.settings_tests.is_empty());
    assert!(h.notifications().last().unwrap().body.contains("连接成功"));
    assert!(h.commit_draft().unwrap().message.is_empty());
}

#[test]
fn closing_project_cancels_connection_test() {
    let h = setup();
    h.set_setting("configuration", r#""openai""#);
    h.set_setting("openaiEndpoint", r#""https://api.openai.com/v1""#);
    h.set_setting("openaiModel", r#""gpt-4o-mini""#);
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitTool::default();
    p.test_connection(&h.invocation()).unwrap();
    let (project, _) = project_key(&h.invocation()).unwrap();
    p.handle_events(
        &[Event::ProjectClosed(project.root().unwrap())],
        &h.invocation(),
    );
    assert!(p.settings_tests.is_empty());
    assert!(h.tasks().last().unwrap().ended);
    assert!(h.commit_draft().unwrap().message.is_empty());
}

fn frame(p: &mut GitCommitTool, h: &MockHost, event: serde_json::Value) -> serde_json::Value {
    let (_, key) = project_key(&h.invocation()).unwrap();
    let request =
        serde_json::json!({ "id": 1, "client": "test-frame", "project": key, "event": event });
    p.handle(
        VIEW,
        ViewEvent::Message(request.to_string()),
        &h.invocation(),
    )
    .unwrap();
    serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap()
}

#[test]
fn panel_explicit_generation_requests_fresh_output_on_unchanged_diff() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    for expected in 1..=2 {
        let reply = frame(
            &mut p,
            &h,
            serde_json::json!({"type":"action","action":"generate"}),
        );
        assert!(reply["error"].is_null());
        p.tick(&key).unwrap();
        assert_eq!(h.requests().len(), expected);
    }
}

#[test]
fn row_delete_targets_clicked_tag_even_after_selection_changes() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    let mut state = load(&key).unwrap();
    state.tags = vec!["A".into(), "B".into()];
    state.selected = "B".into();
    tag_store::write(&state.tags, &state.selected).unwrap();
    save(&key, &state).unwrap();
    h.answer_next_prompt(Some(&[]));
    let reply = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"deleteTag","value":"A"}),
    );
    assert!(reply["error"].is_null());
    assert_eq!(load(&key).unwrap().tags, ["B"]);
    assert_eq!(load(&key).unwrap().selected, "B");
    let reply = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"deleteTag","value":"A"}),
    );
    assert!(reply["error"].as_str().unwrap().contains("标签已变化"));
    h.answer_next_prompt(None);
    frame(
        &mut p,
        &h,
        serde_json::json!({"type":"deleteTag","value":"B"}),
    );
    assert_eq!(load(&key).unwrap().tags, ["B"]);
}

#[test]
fn panel_body_submit_omits_tag_and_keeps_draft_protection() {
    let h = setup();
    h.set_setting("commitListenerMergeTag", "true");
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    p.tick(&key).unwrap();
    let mut state = load(&key).unwrap();
    state.add_tag("界面验收").unwrap();
    tag_store::write(&state.tags, &state.selected).unwrap();
    save(&key, &state).unwrap();
    for (action, expected) in [
        ("apply-body", "feat: update"),
        ("apply", "[界面验收] feat: update"),
    ] {
        let result = frame(
            &mut p,
            &h,
            serde_json::json!({"type":"action", "action":action}),
        );
        assert!(result["error"].is_null(), "{result}");
        assert_eq!(h.commit_draft().unwrap().message, expected);
    }
    h.edit_commit_message("用户手工修改");
    let result = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"action", "action":"apply-body"}),
    );
    assert!(result["error"].as_str().unwrap().contains("未覆盖"));
    assert_eq!(h.commit_draft().unwrap().message, "用户手工修改");
}

#[test]
fn frame_edits_and_adds_tags_then_uses_existing_draft_protection() {
    let h = setup();
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick(&key).unwrap();
    let added = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"addTag","value":"UI 验收"}),
    );
    assert!(added["error"].is_null());
    assert_eq!(added["state"]["selected"], "UI 验收");
    let edited = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"field","field":"body","value":"[不可信] docs: update UI"}),
    );
    assert_eq!(edited["state"]["preview"], "[UI 验收] docs: update UI");
    h.edit_commit_message("用户的新草稿");
    let applied = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"action","action":"apply"}),
    );
    assert!(applied["error"].as_str().unwrap().contains("未覆盖"));
    assert_eq!(h.commit_draft().unwrap().message, "用户的新草稿");
}

#[test]
fn frame_rejects_cross_project_and_unknown_messages() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let request = serde_json::json!({"project":"previous-project","client":"test-frame","id":1,"event":{"type":"addTag","value":"wrong"}});
    assert!(
        p.handle(
            VIEW,
            ViewEvent::Message(request.to_string()),
            &h.invocation()
        )
        .is_err()
    );
    assert!(
        ui::parse(r#"{"project":"x","client":"test-frame","id":1,"event":{"type":"shell","command":"cmd"}}"#).is_err()
    );
    let result = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"action","action":"arbitrary"}),
    );
    assert!(result["error"].as_str().unwrap().contains("无效"));
    let (_, key) = project_key(&h.invocation()).unwrap();
    assert_eq!(load(&key).unwrap().tags, ["本次迭代"]);
}

#[test]
fn frame_busy_guard_and_cancel_are_enforced_in_rust() {
    let h = setup();
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    let result = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"field","field":"body","value":"overwrite"}),
    );
    assert!(result["state"]["busy"].as_bool().unwrap());
    assert!(result["error"].as_str().unwrap().contains("生成期间"));
    let result = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"action","action":"cancel"}),
    );
    assert_eq!(result["state"]["busy"], true);
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick(&key).unwrap();
    assert!(p.running.is_empty());
    assert!(h.commit_draft().unwrap().message.is_empty());
}

#[test]
fn frame_never_interpolates_generated_text_as_markup() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut state = load(&key).unwrap();
    state.body = "</script><script>attack()</script>".into();
    state.add_tag("<img src=x onerror=attack()>").unwrap();
    tag_store::write(&state.tags, &state.selected).unwrap();
    save(&key, &state).unwrap();
    let mut p = GitCommitTool::default();
    let view = p.render(VIEW, None, &ctx).unwrap();
    let Body::Html(html) = view.body else {
        panic!("expected HTML")
    };
    assert!(!html.contains("attack()"));
    let data: serde_json::Value =
        serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap();
    assert_eq!(data["state"]["body"], state.body);
    assert_eq!(data["state"]["selected"], state.selected);
}

#[test]
fn frame_keeps_editing_whitespace_and_echoes_only_the_request_client() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let result = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"field","field":"body","value":"feat: \n\n"}),
    );
    assert_eq!(result["client"], "test-frame");
    assert_eq!(result["state"]["body"], "feat: \n\n");
    assert_eq!(result["state"]["preview"], "[本次迭代] feat:");
}

#[test]
fn failed_snapshot_still_sends_a_correlated_error_reply() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    frame(&mut p, &h, serde_json::json!({"type":"ready"}));
    host::storage::set(&key, "invalid state").unwrap();
    let reply = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"action","action":"copy"}),
    );
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["client"], "test-frame");
    assert!(reply["error"].as_str().is_some_and(|e| !e.is_empty()));
    assert!(reply.get("state").is_none());
}

fn setup() -> MockHost {
    let h = MockHost::install().with_capabilities(&[
        "project.read",
        "vcs.read",
        "vcs.write",
        "storage",
        "events",
        "clipboard",
        "ide.commands",
        "secrets",
        "net:api.openai.com",
    ]);
    h.on_command("vcs.openCommitMessage", |_| Ok(None));
    h.set_project_root(Some("/project"));
    h.set_commit_draft(Some(CommitDraft {
        revision: 1,
        changes: vec![CommitChange {
            repository: "/project".into(),
            path: "/project/selected.rs".into(),
            status: "modified".into(),
            diff: Some("+chosen change".into()),
            ..Default::default()
        }],
        ..Default::default()
    }));
    let (_, key) = project_key(&h.invocation()).unwrap();
    let mut s = ProjectState::fresh();
    s.backend = "openai".into();
    h.set_setting("configuration", r#""openai""#);
    h.set_setting("openaiEndpoint", r#""https://api.openai.com/v1""#);
    h.set_setting("openaiModel", r#""gpt-4o-mini""#);
    s.add_tag("本次迭代").unwrap();
    tag_store::write(&s.tags, &s.selected).unwrap();
    save(&key, &s).unwrap();
    h.set_secret("api-openai", "test-key");
    h.on_fetch(|req|{
        assert_eq!(req.url,"https://api.openai.com/v1/chat/completions");
        assert!(req.headers.iter().any(|(k,v)|k=="Authorization"&&v=="Bearer test-key"));
        let body=String::from_utf8(req.body.clone().unwrap()).unwrap();
        assert!(body.contains("chosen change"));assert!(!body.contains("test-key"));
        Ok(HttpResponse {status:200,headers:vec![("content-type".into(),"text/event-stream".into())],body:b"data: {\"choices\":[{\"delta\":{\"content\":\"[AI-tag] feat: update\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".to_vec()})
    });
    h
}

#[test]
fn generates_selected_diff_and_fills_exactly_one_user_tag() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
    assert!(
        h.storage()
            .values()
            .all(|s| !s.contains("test-key") && !s.contains("chosen change"))
    );
}

#[test]
fn changed_message_during_generation_is_preserved() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    h.edit_commit_message("用户正在编辑");
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "用户正在编辑");
    assert_eq!(load(&key).unwrap().body, "feat: update");
    assert!(p.action("apply", &ctx).is_err());
}

#[test]
fn changed_selection_blocks_write_even_when_message_is_identical() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    let mut d = h.commit_draft().unwrap();
    d.changes[0].diff = Some("+later edit".into());
    h.set_commit_draft(Some(d));
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "");
}

#[test]
fn cancel_never_fills_a_partial_result() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    p.cancel(&key);
    p.tick(&key).unwrap();
    assert!(h.commit_draft().unwrap().message.is_empty());
    assert!(load(&key).unwrap().body.is_empty());
}

#[test]
fn api_error_never_destroys_draft_or_echoes_server_secrets() {
    let h = setup();
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 401,
            body: b"Authorization secret should not render".to_vec(),
            ..Default::default()
        })
    });
    h.edit_commit_message("keep me");
    let mut p = GitCommitTool::default();
    let error = p.generate(&h.invocation(), false).unwrap_err().to_string();
    assert!(error.contains("401"));
    assert!(!error.contains("Authorization"));
    assert_eq!(h.commit_draft().unwrap().message, "keep me");
}

#[test]
fn projects_share_tags_and_selection_but_keep_independent_results() {
    let h = setup();
    let (_, a) = project_key(&h.invocation()).unwrap();
    h.set_project_root(Some("/other"));
    let (_, b) = project_key(&h.invocation()).unwrap();
    assert_ne!(a, b);
    assert_eq!(load(&b).unwrap().tags, ["本次迭代"]);
    assert_eq!(load(&b).unwrap().selected, "本次迭代");
    let mut state = load(&a).unwrap();
    state.body = "docs: project A".into();
    save(&a, &state).unwrap();
    assert!(load(&b).unwrap().body.is_empty());
    tag_store::write(&["全局迭代".into()], "全局迭代").unwrap();
    assert_eq!(load(&b).unwrap().selected, "全局迭代");
    assert_eq!(load(&a).unwrap().body, "docs: project A");
    assert_eq!(load(&a).unwrap().selected, "全局迭代");
}

#[test]
fn no_selected_changes_never_starts_provider() {
    let h = setup();
    h.set_commit_draft(Some(CommitDraft::default()));
    h.on_fetch(|_| panic!("must not request network"));
    assert!(
        GitCommitTool::default()
            .generate(&h.invocation(), false)
            .is_err()
    );
}

#[test]
fn switching_tag_replaces_existing_prefix_without_regenerating() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    p.tick(&key).unwrap();
    let mut state = load(&key).unwrap();
    state.add_tag("第二轮").unwrap();
    tag_store::write(&state.tags, &state.selected).unwrap();
    save(&key, &state).unwrap();
    p.sync_tag(&key, &mut state);
    assert_eq!(h.commit_draft().unwrap().message, "[第二轮] feat: update");
}

#[test]
fn closing_project_releases_running_task() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    p.handle_events(&[Event::ProjectClosed("/project".into())], &ctx);
    assert!(!p.running.contains_key(&key));
    assert!(h.commit_draft().unwrap().message.is_empty());
    p.generate(&ctx, false).unwrap();
}

#[test]
fn disabling_auto_generate_blocks_queued_timer() {
    let h = setup();
    h.set_setting("autoGenerate", "false");
    h.on_fetch(|_| panic!("disabled auto generation must not request network"));
    let mut p = GitCommitTool::default();
    p.auto_pending
        .insert(project_key(&h.invocation()).unwrap().1);
    p.handle_events(
        &[Event::Timer(format!(
            "auto-{}",
            project_key(&h.invocation()).unwrap().1
        ))],
        &h.invocation(),
    );
    assert!(p.running.is_empty());
}

#[test]
fn no_tag_placeholder_cannot_be_a_tag() {
    assert!(ProjectState::fresh().add_tag(domain::NO_TAG).is_err());
}

#[test]
fn auto_generation_timers_are_independent_per_project() {
    let h = setup();
    h.set_setting("autoGenerate", "true");
    let mut p = GitCommitTool::default();
    let action = Event::ActionPerformed(openidea_plugin::ActionPerformed {
        action: "vcs.commit".into(),
        title: "Commit".into(),
        source: openidea_plugin::ActionSource::Menu,
        shortcut: None,
    });
    p.handle_events(std::slice::from_ref(&action), &h.invocation());
    h.set_project_root(Some("/other"));
    p.handle_events(&[action], &h.invocation());
    assert_eq!(h.timers().len(), 2);
}

#[test]
fn failed_post_write_storage_reports_that_draft_was_written() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    p.tick(&key).unwrap();
    let mut state = load(&key).unwrap();
    state.add_tag("第二轮").unwrap();
    let h = h.with_capabilities(&["vcs.read", "vcs.write"]);
    p.sync_tag(&key, &mut state);
    assert_eq!(h.commit_draft().unwrap().message, "[第二轮] feat: update");
    assert!(p.statuses[&key].contains("已填入"));
    assert!(p.statuses[&key].contains("保存失败"));
}

#[test]
fn cancelling_also_discards_queued_auto_generation() {
    let h = setup();
    h.set_setting("autoGenerate", "true");
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&ctx, false).unwrap();
    let action = Event::ActionPerformed(openidea_plugin::ActionPerformed {
        action: "vcs.commit".into(),
        title: "Commit".into(),
        source: openidea_plugin::ActionSource::Menu,
        shortcut: None,
    });
    p.handle_events(&[action], &ctx);
    let queued = h.fire_timer(&format!("auto-{key}")).unwrap();
    p.cancel(&key);
    h.on_fetch(|_| panic!("cancelled auto generation must not start"));
    p.handle_events(&[queued], &ctx);
    p.tick(&key).unwrap();
    assert!(p.running.is_empty());
    assert!(p.auto_pending.is_empty());
}

#[test]
fn native_settings_are_authoritative_over_retired_dialog_storage() {
    let h = setup();
    let (_, key) = project_key(&h.invocation()).unwrap();
    let saved = serde_json::json!({"version":1,"language":"zh","codexModel":"retired-model","autoGenerate":true,"autoCopy":false,"useCustomPrompt":false,"customPrompt":"","profiles":{
        "openai":{"endpoint":"https://api.openai.com/v1/chat/completions","model":"gpt-4o-mini"},
        "deepseek":{"endpoint":"https://api.deepseek.com/v1/chat/completions","model":"deepseek-chat"},
        "qwen":{"endpoint":"https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions","model":"qwen-plus"},
        "custom":{"endpoint":"","model":""}}}).to_string();
    host::storage::set(&format!("preferences-{key}"), &saved).unwrap();
    h.set_setting("language", r#""en""#);
    h.set_setting("openaiModel", r#""current-model""#);
    h.set_setting("autoGenerate", "false");
    let config = configuration("api", &h.invocation()).unwrap();
    assert_eq!(config.language, "en");
    assert_eq!(config.model, "current-model");
    assert!(!auto_generate(&h.invocation()));
    assert_eq!(h.storage()[&format!("preferences-{key}")], saved);
    h.set_setting("openaiModel", r#""changed-model""#);
    assert_eq!(
        configuration("api", &h.invocation()).unwrap().model,
        "changed-model"
    );
}

#[test]
fn panel_gear_opens_the_single_native_settings_page() {
    let h = setup();
    let mut p = GitCommitTool::default();
    p.action("settings", &h.invocation()).unwrap();
    assert_eq!(h.opened_settings(), vec![None]);
}

#[test]
fn local_login_is_rejected_and_incomplete_unused_settings_do_not_block_api() {
    let h = setup();
    h.set_setting("customEndpoint", r#""not-yet-a-url""#);
    h.set_setting("autoGenerate", "true");
    assert!(configuration("codex", &h.invocation()).is_err());
    assert!(auto_generate(&h.invocation()));
    assert!(configuration("api", &h.invocation()).is_ok());
    assert!(configuration("custom", &h.invocation()).is_err());
}

#[test]
fn named_profiles_choose_their_own_key_and_accept_idea_base_urls() {
    let h = setup();
    h.set_setting("apiProfiles", r#"[{"id":"first","name":"开发","endpoint":"https://api.openai.com/v1","model":"first-model","secret":"api-profile-first"},{"id":"second","name":"测试","endpoint":"https://api.openai.com/v1/chat/completions","model":"second-model","secret":"api-profile-second"}]"#);
    h.set_setting("selectedApiProfile", r#""second""#);
    h.set_secret("api-profile-first", "first-test-key");
    h.set_secret("api-profile-second", "second-test-key");
    let c = configuration("api", &h.invocation()).unwrap();
    assert_eq!(c.model, "second-model");
    assert_eq!(c.endpoint, "https://api.openai.com/v1/chat/completions");
    assert_eq!(c.secret, "api-profile-second");
    h.on_fetch(|req| {
        assert!(
            req.headers
                .iter()
                .any(|(_, v)| v == "Bearer second-test-key")
        );
        let body = String::from_utf8(req.body.clone().unwrap()).unwrap();
        assert!(body.contains("second-model"));
        assert!(!body.contains("first-test-key") && !body.contains("second-test-key"));
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let project = h.invocation().project().unwrap();
    let mut transport = Transport::start("api", &c, "test", "test", &project).unwrap();
    assert_eq!(transport.poll().unwrap(), Some("OK".into()));
    h.set_setting("selectedApiProfile", r#""first""#);
    let c = configuration("api", &h.invocation()).unwrap();
    assert_eq!(c.endpoint, "https://api.openai.com/v1/chat/completions");
    assert_eq!(c.secret, "api-profile-first");
}

#[test]
fn malformed_named_profiles_do_not_reset_or_fall_back_to_local_login() {
    let h = setup();
    h.set_setting("apiProfiles", r#"[{"id":"bad","name":"bad","endpoint":"https://example.com/v1","model":"m","secret":"unrelated-token"}]"#);
    assert!(configuration("api", &h.invocation()).is_err());
    assert!(configuration("codex", &h.invocation()).is_err());
    assert!(
        host::setting("apiProfiles")
            .unwrap()
            .contains("unrelated-token")
    );
}

#[test]
fn panel_auto_generate_preserves_commit_message_and_only_updates_preview() {
    let h = setup();
    h.set_setting("panelAutoGenerate", "true");
    h.edit_commit_message("正在编写的提交消息");
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    assert!(p.running.contains_key(&key));
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "正在编写的提交消息");
    assert_eq!(load(&key).unwrap().body, "feat: update");
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    assert!(!p.running.contains_key(&key));
}

#[test]
fn automatic_fill_can_omit_tag_without_removing_the_selected_tag() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    h.set_setting("commitListenerMergeTag", "false");
    p.generate_mode(&h.invocation(), false, true).unwrap();
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    assert_eq!(load(&key).unwrap().selected, "本次迭代");
    assert_eq!(load(&key).unwrap().baseline_message, "feat: update");
}

#[test]
fn preview_only_tag_changes_do_not_claim_the_manual_draft() {
    let h = setup();
    h.set_setting("panelAutoGenerate", "true");
    h.edit_commit_message("手动消息");
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    p.tick(&key).unwrap();
    let mut state = load(&key).unwrap();
    state.add_tag("下一迭代").unwrap();
    p.sync_tag(&key, &mut state);
    assert_eq!(h.commit_draft().unwrap().message, "手动消息");
    apply_saved(&mut state).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[下一迭代] feat: update");
}

#[test]
fn settings_metadata_does_not_need_an_open_project_or_return_keys() {
    let h = setup();
    h.set_secret("api-openai", "synthetic-private-value");
    h.set_project_root(None);
    let mut p = GitCommitTool::default();
    let raw = p
        .run_command("settings-state", &h.invocation(), None)
        .unwrap()
        .unwrap();
    let metadata: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(metadata["secrets"]["api-openai"], true);
    assert_eq!(metadata["busy"], false);
    assert!(!raw.contains("synthetic-private-value"));
}

#[test]
fn named_settings_migrate_legacy_panel_mode_visibly_and_use_edited_profile() {
    let h = setup();
    h.set_setting("apiProfiles", r#"[{"id":"openai","name":"OpenAI","endpoint":"https://api.openai.com/v1","model":"edited-model","secret":"api-openai"}]"#);
    h.set_setting("selectedApiProfile", r#""openai""#);
    let mut p = GitCommitTool::default();
    let snapshot = frame(&mut p, &h, serde_json::json!({"type":"ready"}));
    assert_eq!(snapshot["state"]["namedApi"], true);
    assert_eq!(snapshot["state"]["backend"], "api");
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    assert_eq!(p.running[&key].state.backend, "api");
    assert_eq!(p.running[&key].config.model, "edited-model");
}

#[test]
fn commit_auto_fill_waits_for_panel_preview_and_has_an_independent_cooldown() {
    let h = setup();
    h.set_setting("panelAutoGenerate", "true");
    h.set_setting("autoGenerate", "true");
    let ctx = h.invocation();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&ctx).unwrap();
    p.frame_event(ui::Event::Ready, &ctx).unwrap();
    let action = Event::ActionPerformed(openidea_plugin::ActionPerformed {
        action: "vcs.commit".into(),
        title: "Commit".into(),
        source: openidea_plugin::ActionSource::Menu,
        shortcut: None,
    });
    p.handle_events(&[action], &ctx);
    let timer = h.fire_timer(&format!("auto-{key}")).unwrap();
    p.handle_events(&[timer], &ctx);
    assert!(p.auto_pending.contains(&key));
    p.tick(&key).unwrap();
    assert!(h.commit_draft().unwrap().message.is_empty());
    h.on_fetch(|_| panic!("cached preview must not make another request"));
    let timer = h.fire_timer(&format!("auto-{key}")).unwrap();
    p.handle_events(&[timer], &ctx);
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
}

#[test]
fn deleting_all_named_profiles_does_not_restore_legacy_provider_modes() {
    let h = setup();
    h.set_setting("apiProfilesVersion", "1");
    h.set_setting("apiProfiles", "[]");
    h.set_setting("selectedApiProfile", r#""""#);
    let mut p = GitCommitTool::default();
    let snapshot = frame(&mut p, &h, serde_json::json!({"type":"ready"}));
    assert_eq!(snapshot["state"]["namedApi"], true);
    assert_eq!(snapshot["state"]["backend"], "api");
    assert!(p.generate(&h.invocation(), false).is_err());
    assert!(p.running.is_empty());
}

#[test]
fn global_backend_overrides_a_saved_panel_choice() {
    let h = setup();
    let (_, key) = project_key(&h.invocation()).unwrap();
    let mut state = load(&key).unwrap();
    state.backend = "codex".into();
    save(&key, &state).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    assert_eq!(p.running[&key].state.backend, "api");
    p.tick(&key).unwrap();
}

#[test]
fn manual_generation_preview_copy_and_tag_changes_honor_global_merge_switch() {
    let h = setup();
    h.set_setting("commitListenerMergeTag", "false");
    let (_, key) = project_key(&h.invocation()).unwrap();
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    let snapshot = frame(&mut p, &h, serde_json::json!({"type":"ready"}));
    assert_eq!(snapshot["state"]["preview"], "feat: update");
    assert_eq!(snapshot["state"]["mergeTag"], false);
    let mut state = load(&key).unwrap();
    state.add_tag("Next iteration").unwrap();
    p.sync_tag(&key, &mut state);
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    p.frame_event(
        ui::Event::Field {
            field: "body".into(),
            value: "[stale] feat: update".into(),
        },
        &h.invocation(),
    )
    .unwrap();
    p.action("copy", &h.invocation()).unwrap();
    assert_eq!(h.clipboard().as_deref(), Some("feat: update"));
    p.action("apply", &h.invocation()).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
}

#[test]
fn generation_completion_uses_the_latest_global_tag_policy() {
    for (initial, latest) in [(true, false), (false, true)] {
        let h = setup();
        h.set_setting(
            "commitListenerMergeTag",
            if initial { "true" } else { "false" },
        );
        let (_, key) = project_key(&h.invocation()).unwrap();
        let mut p = GitCommitTool::default();
        p.generate(&h.invocation(), false).unwrap();
        h.set_setting(
            "commitListenerMergeTag",
            if latest { "true" } else { "false" },
        );
        p.tick(&key).unwrap();
        let snapshot = frame(&mut p, &h, serde_json::json!({"type":"ready"}));
        assert_eq!(
            snapshot["state"]["preview"].as_str().unwrap(),
            h.commit_draft().unwrap().message
        );
    }
}

#[test]
fn automatic_preview_copies_the_same_message_as_the_global_preview() {
    for merge in [true, false] {
        let h = setup();
        h.set_setting("autoCopy", "true");
        h.set_setting(
            "commitListenerMergeTag",
            if merge { "true" } else { "false" },
        );
        let (_, key) = project_key(&h.invocation()).unwrap();
        let mut p = GitCommitTool::default();
        p.generate_mode(&h.invocation(), false, false).unwrap();
        p.tick(&key).unwrap();
        let snapshot = frame(&mut p, &h, serde_json::json!({"type":"ready"}));
        assert_eq!(
            snapshot["state"]["preview"].as_str(),
            h.clipboard().as_deref()
        );
        assert!(h.commit_draft().unwrap().message.is_empty());
    }
}

fn draft_test_argument(key: Option<&str>) -> String {
    serde_json::json!({"requestId":"draft-one","backend":"api","model":"candidate-model","endpoint":"https://api.openai.com/v1","secret":"api-openai","candidateKey":key}).to_string()
}

#[test]
fn draft_verification_uses_candidate_without_replacing_stored_key_or_settings() {
    let h = setup();
    let before_storage = h.storage();
    h.set_secret("api-openai", "stored-key");
    h.on_fetch(|req| {
        assert!(
            req.headers
                .iter()
                .any(|(name, value)| name == "Authorization" && value == "Bearer candidate-key")
        );
        let body: serde_json::Value = serde_json::from_slice(req.body.as_ref().unwrap()).unwrap();
        assert_eq!(body["model"], "candidate-model");
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitTool::default();
    p.run_command(
        "test-connection",
        &h.invocation(),
        Some(&draft_test_argument(Some("candidate-key"))),
    )
    .unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick_settings_test(&key);
    let state = p
        .run_command("settings-state", &h.invocation(), None)
        .unwrap()
        .unwrap();
    assert!(state.contains("draft-one"));
    assert!(!state.contains("candidate-key"));
    assert_eq!(p.settings_results[&key], ("draft-one".into(), true));
    assert_eq!(h.storage(), before_storage);
    assert_eq!(
        configuration("api", &h.invocation()).unwrap().model,
        "gpt-4o-mini"
    );
    h.on_fetch(|req| {
        assert!(
            req.headers
                .iter()
                .any(|(name, value)| name == "Authorization" && value == "Bearer stored-key")
        );
        Ok(HttpResponse {
            status: 401,
            headers: vec![],
            body: vec![],
        })
    });
    assert!(p.test_connection(&h.invocation()).is_err());
}

#[test]
fn draft_verification_rejects_http_errors_and_cancellation_never_reports_success() {
    let h = setup();
    let before_storage = h.storage();
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 401,
            headers: vec![],
            body: b"do not expose server body".to_vec(),
        })
    });
    let mut p = GitCommitTool::default();
    let error = p
        .run_command(
            "test-connection",
            &h.invocation(),
            Some(&draft_test_argument(Some("candidate-key"))),
        )
        .unwrap_err();
    assert!(error.to_string().contains("401"));
    assert!(!error.to_string().contains("server body"));
    assert_eq!(h.storage(), before_storage);
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![],
            body: vec![],
        })
    });
    p.run_command(
        "test-connection",
        &h.invocation(),
        Some(&draft_test_argument(Some("candidate-key"))),
    )
    .unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.cancel_settings_test(&key);
    assert_eq!(p.settings_results[&key], ("draft-one".into(), false));
    assert!(h.commit_draft().unwrap().message.is_empty());
}

#[test]
fn draft_key_cannot_inject_a_secret_placeholder_or_control_header() {
    let h = setup();
    let mut p = GitCommitTool::default();
    for key in ["{{secret:another-key}}", "bad\r\nHeader: value", ""] {
        assert!(
            p.run_command(
                "test-connection",
                &h.invocation(),
                Some(&draft_test_argument(Some(key)))
            )
            .is_err()
        );
    }
    assert!(h.requests().is_empty());
}

fn delayed_sse(h: &MockHost, fail_after_partial: bool) {
    let mut wire = b"data: {\"choices\":[{\"delta\":{\"content\":\"feat: first\"},\"finish_reason\":null}]}\n\n".to_vec();
    // The mock returns buffered bytes; padding forces multiple bounded receive turns.
    wire.extend(": keepalive\n\n".repeat(24000).bytes());
    if fail_after_partial {
        wire.extend(b"data: {\"error\":{\"message\":\"private server detail\"}}\n\n");
    } else {
        wire.extend(b"data: {\"choices\":[{\"delta\":{\"content\":\" second\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n");
    }
    h.on_fetch(move |_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "text/event-stream".into())],
            body: wire.clone(),
        })
    });
}

#[test]
fn commit_receives_real_partial_output_before_completion_and_status_is_visible() {
    let h = setup();
    delayed_sse(&h, false);
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick(&key).unwrap();
    assert!(p.running.contains_key(&key));
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: first");
    assert_eq!(
        h.status_items()["generation"].command.as_deref(),
        Some("cancel")
    );
    while p.running.contains_key(&key) {
        p.tick(&key).unwrap();
    }
    assert_eq!(
        h.commit_draft().unwrap().message,
        "[本次迭代] feat: first second"
    );
    assert!(h.status_items()["generation"].text.contains("已完成"));
    assert!(h.status_items()["generation"].command.is_none());
}

#[test]
fn cancelling_stream_restores_original_but_never_overwrites_a_user_edit() {
    for edit in [false, true] {
        let h = setup();
        h.edit_commit_message("original draft");
        delayed_sse(&h, false);
        let mut p = GitCommitTool::default();
        p.generate(&h.invocation(), false).unwrap();
        let (_, key) = project_key(&h.invocation()).unwrap();
        p.tick(&key).unwrap();
        assert!(h.commit_draft().unwrap().message.contains("feat: first"));
        if edit {
            h.edit_commit_message("user's new draft");
        }
        p.cancel(&key);
        p.tick(&key).unwrap();
        assert_eq!(
            h.commit_draft().unwrap().message,
            if edit {
                "user's new draft"
            } else {
                "original draft"
            }
        );
    }
}

#[test]
fn streaming_error_restores_original_and_user_edits_block_later_deltas() {
    for fail in [false, true] {
        let h = setup();
        h.edit_commit_message("original draft");
        delayed_sse(&h, fail);
        let mut p = GitCommitTool::default();
        p.generate(&h.invocation(), false).unwrap();
        let (_, key) = project_key(&h.invocation()).unwrap();
        p.tick(&key).unwrap();
        if !fail {
            h.edit_commit_message("manual edit");
        }
        let mut failed = false;
        while p.running.contains_key(&key) {
            if p.tick(&key).is_err() {
                failed = true;
            }
        }
        assert_eq!(failed, fail);
        assert_eq!(
            h.commit_draft().unwrap().message,
            if fail {
                "original draft"
            } else {
                "manual edit"
            }
        );
    }
}

#[test]
fn duplicate_generate_preserves_busy_status_and_automatic_errors_end_it() {
    let h = setup();
    delayed_sse(&h, false);
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    assert!(p.generate(&h.invocation(), false).is_err());
    assert_eq!(
        h.status_items()["generation"].command.as_deref(),
        Some("cancel")
    );
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.cancel(&key);
    p.tick(&key).unwrap();
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 401,
            headers: vec![],
            body: vec![],
        })
    });
    assert!(p.generate_mode(&h.invocation(), true, false).is_err());
    assert!(h.status_items()["generation"].text.contains("失败"));
    assert!(h.status_items()["generation"].command.is_none());
}

#[test]
fn clipboard_failure_does_not_revert_completed_stream_or_break_cached_result() {
    let h = setup();
    h.set_setting("autoCopy", "true");
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    let h = h.with_capabilities(&[
        "project.read",
        "vcs.read",
        "vcs.write",
        "storage",
        "events",
        "secrets",
        "net:api.openai.com",
    ]);
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
    assert!(p.statuses[&key].contains("复制"));
    assert!(p.generate(&h.invocation(), false).is_ok());
}

#[test]
fn cancel_defers_draft_restore_to_the_original_timer_window() {
    let h = setup();
    h.edit_commit_message("window A original");
    delayed_sse(&h, false);
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick(&key).unwrap();
    let original_window = h.commit_draft().unwrap();
    let mut other_window = original_window.clone();
    other_window.message = "window B user draft".into();
    // Per-window revisions can coincide. Cancellation itself must not write to its caller.
    h.set_commit_draft(Some(other_window.clone()));
    p.cancel(&key);
    assert_eq!(h.commit_draft().unwrap().message, other_window.message);
    // The host routes the scheduled timer back to the window that started generation.
    h.set_commit_draft(Some(original_window));
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "window A original");
    assert!(p.running.is_empty());
}

#[test]
fn cancel_cleans_up_when_the_original_window_timer_is_gone() {
    let h = setup();
    delayed_sse(&h, false);
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick(&key).unwrap();
    host::cancel_schedule(&p.running[&key].stream_timer);
    h.edit_commit_message("other window user's draft");
    p.cancel(&key);
    let cleanup = h.fire_timer(&p.running[&key].cancel_timer).unwrap();
    p.handle_events(&[cleanup], &h.invocation());
    assert!(p.running.is_empty());
    assert_eq!(
        h.commit_draft().unwrap().message,
        "other window user's draft"
    );
}

#[test]
fn cancelled_run_can_restart_after_all_cleanup_timers_disappear() {
    let h = setup();
    delayed_sse(&h, false);
    let mut p = GitCommitTool::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    let old_timer = Event::Timer(p.running[&key].stream_timer.clone());
    let old_cleanup = Event::Timer(p.running[&key].cancel_timer.clone());
    p.cancel(&key);
    host::cancel_schedule(&p.running[&key].stream_timer);
    host::cancel_schedule(&p.running[&key].cancel_timer);
    h.edit_commit_message("surviving window draft");
    p.generate_mode(&h.invocation(), true, true).unwrap();
    p.handle_events(&[old_timer, old_cleanup], &h.invocation());
    assert_eq!(h.commit_draft().unwrap().message, "surviving window draft");
    assert!(!p.running[&key].cancelled);
}

#[test]
fn no_presets_and_no_local_process_even_with_legacy_codex_selection() {
    let h =
        MockHost::install().with_capabilities(&["project.read", "vcs.read", "events", "storage"]);
    h.set_project_root(Some("/project"));
    h.set_setting("configuration", r#""codex""#);
    assert!(configuration("api", &h.invocation()).is_err());
    let mut p = GitCommitTool::default();
    let draft = serde_json::json!({"requestId":"retired", "backend":"codex", "model":"", "endpoint":"", "secret":"", "candidateKey":null}).to_string();
    assert!(
        p.run_command("test-connection", &h.invocation(), Some(&draft))
            .is_err()
    );
    assert!(p.settings_tests.is_empty());
}

#[test]
fn upgrading_past_empty_drafts_selects_the_existing_custom_profile() {
    let h = setup();
    h.set_setting("configuration", r#""codex""#);
    h.set_setting("apiProfiles", r#"[{"id":"empty","name":"新配置","endpoint":"","model":"","secret":"api-profile-empty"},{"id":"custom","name":"fshows","endpoint":"https://example.com/v1","model":"m","secret":"api-custom"}]"#);
    h.set_setting("selectedApiProfile", r#""empty""#);
    h.set_secret("api-custom", "synthetic-key");
    let config = configuration("api", &h.invocation()).unwrap();
    assert_eq!(config.model, "m");
    assert_eq!(config.secret, "api-custom");
    assert_eq!(config.endpoint, "https://example.com/v1/chat/completions");
}

#[test]
fn schema_defaults_do_not_hide_explicit_legacy_api_fields() {
    let h = setup();
    h.set_setting("apiProfiles", "[]");
    h.set_setting("apiProfilesVersion", "0");
    assert_eq!(
        configuration("api", &h.invocation()).unwrap().model,
        "gpt-4o-mini"
    );
}

#[test]
fn migrated_invalid_selection_is_not_silently_replaced_by_another_service() {
    let h = setup();
    h.set_setting("apiProfilesVersion", "2");
    h.set_setting("apiProfiles", r#"[{"id":"saved","name":"Saved","endpoint":"https://example.com/v1","model":"m","secret":"api-profile-saved"}]"#);
    h.set_setting("selectedApiProfile", r#""missing""#);
    h.set_secret("api-profile-saved", "synthetic");
    assert!(configuration("api", &h.invocation()).is_err());
}

#[test]
fn global_tags_migrate_all_projects_once_and_preserve_project_records() {
    let h = MockHost::install().with_capabilities(&["storage"]);
    let old = |tags: &[&str], selected: &str| {
        serde_json::json!({
            "version":1,"backend":"api","tags":tags,"selected":selected,"body":"feat: old"
        })
        .to_string()
    };
    let a = old(&["共享", "甲"], "甲");
    let b = old(&["乙", "共享"], "乙");
    host::storage::set("project-a", &a).unwrap();
    host::storage::set("project-b", &b).unwrap();
    let tags = tag_store::load("project-b").unwrap();
    assert_eq!(tags.tags, ["乙", "共享", "甲"]);
    assert_eq!(tags.selected, "乙");
    assert_eq!(h.storage()["project-a"], a);
    assert_eq!(h.storage()["project-b"], b);
    tag_store::write(&[], "").unwrap();
    assert!(tag_store::load("project-a").unwrap().tags.is_empty());
}

#[test]
fn malformed_global_or_legacy_tags_are_never_replaced_by_empty_defaults() {
    let h = MockHost::install().with_capabilities(&["storage"]);
    host::storage::set("project-bad", "broken").unwrap();
    assert!(tag_store::load("project-bad").is_err());
    assert!(!h.storage().contains_key(tag_store::KEY));
    for raw in [
        "broken",
        r#"{"version":1,"tags":["A"],"selected":"missing"}"#,
        r#"{"version":2,"tags":[],"selected":""}"#,
    ] {
        host::storage::set(tag_store::KEY, raw).unwrap();
        assert!(tag_store::load("project-bad").is_err());
        assert_eq!(h.storage()[tag_store::KEY], raw);
    }
}

#[test]
fn submit_opens_commit_without_regenerating_or_changing_inclusion() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let h = setup();
    let opens = Arc::new(AtomicUsize::new(0));
    let counter = opens.clone();
    h.on_command("vcs.openCommitMessage", move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(None)
    });
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    let before = h.commit_draft().unwrap();
    h.on_fetch(|_| panic!("submit must not regenerate"));
    p.action("apply-body", &h.invocation()).unwrap();
    assert_eq!(opens.load(Ordering::SeqCst), 1);
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    assert_eq!(
        changes_hash(&h.commit_draft().unwrap()),
        changes_hash(&before)
    );
    h.edit_commit_message("manual draft");
    assert!(p.action("apply", &h.invocation()).is_err());
    assert_eq!(h.commit_draft().unwrap().message, "manual draft");
}

#[test]
fn global_tag_refresh_updates_owned_commit_and_preview_without_touching_manual_text() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    p.render(VIEW, None, &h.invocation()).unwrap();
    tag_store::write(&["新迭代".into(), "手工期间".into()], "新迭代").unwrap();
    p.render(VIEW, None, &h.invocation()).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[新迭代] feat: update");
    assert_eq!(load(&key).unwrap().message(), "[新迭代] feat: update");
    h.edit_commit_message("manual draft");
    tag_store::write(&["新迭代".into(), "手工期间".into()], "手工期间").unwrap();
    p.render(VIEW, None, &h.invocation()).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "manual draft");
    assert_eq!(load(&key).unwrap().message(), "[手工期间] feat: update");
}

fn capture_success(p: &mut GitCommitTool, h: &MockHost) -> String {
    p.run_command(
        "capture-commit",
        &h.invocation(),
        Some(
            &serde_json::json!({
                "root":"/project", "message":h.commit_draft().unwrap().message
            })
            .to_string(),
        ),
    )
    .unwrap()
    .unwrap()
}

#[test]
fn actual_commit_completion_clears_only_captured_project_output_and_keeps_global_tags() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    let ticket = capture_success(&mut p, &h);
    assert!(!load(&key).unwrap().body.is_empty()); // capture/failure alone never clears
    h.set_project_root(Some("/other"));
    let (_, other) = project_key(&h.invocation()).unwrap();
    let mut other_state = ProjectState::fresh();
    other_state.body = "other draft".into();
    save(&other, &other_state).unwrap();
    assert_eq!(
        p.run_command("finish-commit", &h.invocation(), Some(&ticket))
            .unwrap()
            .as_deref(),
        Some("cleared")
    );
    let state = load(&key).unwrap();
    assert!(
        state.body.is_empty()
            && state.baseline_message.is_empty()
            && state.request_hash.is_empty()
            && state.changes_hash.is_empty()
    );
    assert_eq!(state.selected, "本次迭代");
    assert_eq!(load(&other).unwrap().body, "other draft");
    assert!(
        p.run_command("finish-commit", &h.invocation(), Some(&ticket))
            .unwrap()
            .is_none()
    );
}

#[test]
fn stale_commit_completion_preserves_new_generation_even_if_text_is_identical() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    let ticket = capture_success(&mut p, &h);
    p.generate(&h.invocation(), true).unwrap();
    assert!(
        p.run_command("finish-commit", &h.invocation(), Some(&ticket))
            .unwrap()
            .is_none()
    );
    p.tick(&key).unwrap();
    assert!(
        p.run_command("finish-commit", &h.invocation(), Some(&ticket))
            .unwrap()
            .is_none()
    );
    assert_eq!(load(&key).unwrap().body, "feat: update");
}

#[test]
fn direct_commit_after_upgrade_migrates_tags_before_clearing_the_legacy_record() {
    let h = MockHost::install().with_capabilities(&["storage", "project.read"]);
    h.set_project_root(Some("/project"));
    let (_, key) = project_key(&h.invocation()).unwrap();
    let old = serde_json::json!({"version":1,"backend":"api","tags":["旧标签"],"selected":"旧标签","body":"feat: old"}).to_string();
    host::storage::set(&key, &old).unwrap();
    let mut p = GitCommitTool::default();
    let ticket = p
        .run_command(
            "capture-commit",
            &h.invocation(),
            Some(r#"{"root":"/project","message":"[旧标签] feat: old"}"#),
        )
        .unwrap()
        .unwrap();
    p.run_command("finish-commit", &h.invocation(), Some(&ticket))
        .unwrap();
    assert_eq!(tag_store::load(&key).unwrap().selected, "旧标签");
    assert!(load(&key).unwrap().body.is_empty());
    host::storage::delete(tag_store::KEY).unwrap();
    host::storage::set(&key, &old).unwrap();
    host::storage::set("project-corrupt", "invalid").unwrap();
    assert!(save(&key, &ProjectState::fresh()).is_err());
    assert_eq!(h.storage()[&key], old);
}

#[test]
fn global_tag_sync_does_not_require_opening_plugin_panel() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    tag_store::write(&["跨项目".into()], "跨项目").unwrap();
    p.run_command("sync-global-tags", &h.invocation(), None)
        .unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[跨项目] feat: update");
    p.run_command("sync-global-tags", &h.invocation(), None)
        .unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[跨项目] feat: update");
}

#[test]
fn reviewed_commit_message_still_clears_the_pre_commit_output() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    h.edit_commit_message("feat: reviewed wording");
    let ticket = capture_success(&mut p, &h);
    p.run_command("finish-commit", &h.invocation(), Some(&ticket))
        .unwrap();
    assert!(load(&key).unwrap().body.is_empty());
}

#[test]
fn first_global_tag_after_restart_updates_a_previously_untagged_draft() {
    let h = setup();
    tag_store::write(&[], "").unwrap();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    let mut restarted = GitCommitTool::default();
    tag_store::write(&["首次标签".into()], "首次标签").unwrap();
    restarted
        .run_command("sync-global-tags", &h.invocation(), None)
        .unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[首次标签] feat: update");
    restarted.action("apply-body", &h.invocation()).unwrap();
    let mut restarted_again = GitCommitTool::default();
    restarted_again
        .run_command("sync-global-tags", &h.invocation(), None)
        .unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
}

#[test]
fn tag_change_during_cancelled_regeneration_is_retried_after_cleanup() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.tick(&key).unwrap();
    p.generate(&h.invocation(), true).unwrap();
    assert!(p.running.contains_key(&key));
    tag_store::write(&["最新".into()], "最新").unwrap();
    p.run_command("sync-global-tags", &h.invocation(), None)
        .unwrap();
    p.cancel(&key);
    p.tick(&key).unwrap();
    p.run_command("sync-global-tags", &h.invocation(), None)
        .unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[最新] feat: update");
}
