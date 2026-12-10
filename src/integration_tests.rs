use super::*;
use openidea_plugin::{CommitChange, HttpResponse, mock::MockHost};

#[test]
fn connection_test_uses_native_profile_and_never_fills_commit_draft() {
    let h = setup();
    set_global("configuration", r#""openai""#);
    set_global("openaiEndpoint", r#""https://api.openai.com/v1""#);
    set_global("openaiModel", r#""gpt-4o-mini""#);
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
    let mut p = GitCommitAuto::default();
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
    set_global("configuration", r#""openai""#);
    set_global("openaiEndpoint", r#""https://api.openai.com/v1""#);
    set_global("openaiModel", r#""gpt-4o-mini""#);
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitAuto::default();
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

fn frame(p: &mut GitCommitAuto, h: &MockHost, event: serde_json::Value) -> serde_json::Value {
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
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    for expected in 1..=2 {
        let reply = frame(
            &mut p,
            &h,
            serde_json::json!({"type":"action","action":"generate"}),
        );
        assert!(reply["error"].is_null());
        p.step(&key).unwrap();
        assert_eq!(h.requests().len(), expected);
    }
}

#[test]
fn row_delete_targets_clicked_tag_even_after_selection_changes() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    let mut state = load(&key).unwrap();
    state.tags = vec!["A".into(), "B".into()];
    state.selected = "B".into();
    tag_store::write(&state.tags, &state.selected).unwrap();
    save(&key, &state).unwrap();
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
    let added = frame(&mut p, &h, serde_json::json!({"type":"addTag","value":"A"}));
    assert!(added["error"].is_null());
    assert_eq!(load(&key).unwrap().tags, ["B", "A"]);
    assert_eq!(load(&key).unwrap().selected, "A");
}

#[test]
fn panel_body_submit_omits_tag_and_explicitly_overwrites_native_text() {
    let h = setup();
    set_global("commitListenerMergeTag", "true");
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, false).unwrap();
    p.step(&key).unwrap();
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
    assert!(result["error"].is_null());
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
}

#[test]
fn panel_rejects_body_edits_and_explicit_submit_replaces_native_draft() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.step(&key).unwrap();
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
    assert!(edited["error"].is_string());
    assert_eq!(edited["state"]["preview"], "[UI 验收] feat: update");
    h.edit_commit_message("用户的新草稿");
    let applied = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"action","action":"apply"}),
    );
    assert!(applied["error"].is_null());
    assert_eq!(h.commit_draft().unwrap().message, "[UI 验收] feat: update");
}

#[test]
fn frame_rejects_cross_project_and_unknown_messages() {
    let h = setup();
    let mut p = GitCommitAuto::default();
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
    let mut p = GitCommitAuto::default();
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
    p.step(&key).unwrap();
    assert!(p.running.is_empty());
    assert!(h.commit_draft().unwrap().message.is_empty());
}

#[test]
fn rendering_saved_result_never_requires_a_pending_commit_or_changes_draft_state() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut state = load(&key).unwrap();
    state.body = "feat: saved result".into();
    state.baseline_message = state.message();
    save(&key, &state).unwrap();
    tag_store::write(&["新标签".into()], "新标签").unwrap();
    let before = h.storage();
    // The official host disallows pending_commit in render. No draft also
    // makes any accidental read fail in the unmodified SDK mock.
    h.set_commit_draft(None);
    let mut p = GitCommitAuto::default();
    assert!(matches!(
        p.render(VIEW, None, &ctx).unwrap().body,
        Body::Html(_)
    ));
    assert_eq!(h.storage(), before);
    assert!(p.observed_selection.is_empty());
    let data: serde_json::Value =
        serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap();
    assert_eq!(data["state"]["body"], state.body);
    assert_eq!(data["state"]["preview"], "[新标签] feat: saved result");
}

#[test]
fn unavailable_native_draft_does_not_block_copy_or_settings() {
    let h = setup();
    let (_, key) = project_key(&h.invocation()).unwrap();
    let mut state = load(&key).unwrap();
    state.body = "feat: saved result".into();
    state.baseline_message = state.message();
    save(&key, &state).unwrap();
    h.set_commit_draft(None);
    let mut p = GitCommitAuto::default();
    for action in ["copy-body", "settings"] {
        let result = frame(
            &mut p,
            &h,
            serde_json::json!({"type":"action","action":action}),
        );
        assert!(result["error"].is_null(), "{result}");
        assert_eq!(result["state"]["body"], state.body);
    }
    assert_eq!(h.clipboard().as_deref(), Some("feat: saved result"));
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
    let mut p = GitCommitAuto::default();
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
fn frame_rejects_body_mutations_and_echoes_only_the_request_client() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    let result = frame(
        &mut p,
        &h,
        serde_json::json!({"type":"field","field":"body","value":"feat: \n\n"}),
    );
    assert_eq!(result["client"], "test-frame");
    assert!(result["error"].is_string());
    assert_eq!(result["state"]["body"], "");
    assert_eq!(result["state"]["preview"], "");
}

#[test]
fn failed_snapshot_still_sends_a_correlated_error_reply() {
    let h = setup();
    let mut p = GitCommitAuto::default();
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
    h.set_locale("zh-CN");
    h.on_command("toolwindow.commit", |_| Ok(None));
    h.on_command("vcs.commit", |_| Ok(None));
    h.set_project_root(Some("/project"));
    set_global("apiProfilesVersion", "0");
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
    set_global("configuration", r#""openai""#);
    set_global("openaiEndpoint", r#""https://api.openai.com/v1""#);
    set_global("openaiModel", r#""gpt-4o-mini""#);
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
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, false).unwrap();
    p.step(&key).unwrap();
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
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, false).unwrap();
    h.edit_commit_message("用户正在编辑");
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "用户正在编辑");
    assert_eq!(load(&key).unwrap().body, "feat: update");
    p.action("apply", &ctx).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
}

#[test]
fn changed_selection_blocks_write_even_when_message_is_identical() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, false).unwrap();
    let mut d = h.commit_draft().unwrap();
    d.changes[0].diff = Some("+later edit".into());
    h.set_commit_draft(Some(d));
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "");
}

#[test]
fn cancel_never_fills_a_partial_result() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, false).unwrap();
    p.cancel(&key);
    p.step(&key).unwrap();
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
    let mut p = GitCommitAuto::default();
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
        GitCommitAuto::default()
            .generate(&h.invocation(), false)
            .is_err()
    );
}

#[test]
fn switching_tag_replaces_existing_prefix_without_regenerating() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, false).unwrap();
    p.step(&key).unwrap();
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
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, false).unwrap();
    p.handle_events(&[Event::ProjectClosed("/project".into())], &ctx);
    assert!(!p.running.contains_key(&key));
    assert!(h.commit_draft().unwrap().message.is_empty());
    p.generate(&ctx, false).unwrap();
}

#[test]
fn disabling_auto_generate_blocks_queued_timer() {
    let h = setup();
    set_global("autoGenerate", "false");
    h.on_fetch(|_| panic!("disabled auto generation must not request network"));
    let mut p = GitCommitAuto::default();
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
    set_global("autoGenerate", "true");
    let mut p = GitCommitAuto::default();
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
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, false).unwrap();
    p.step(&key).unwrap();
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
    set_global("autoGenerate", "true");
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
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
    p.step(&key).unwrap();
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
    set_global("language", r#""en""#);
    set_global("openaiModel", r#""current-model""#);
    set_global("autoGenerate", "false");
    let config = configuration("api", &h.invocation()).unwrap();
    assert_eq!(config.language, "en");
    assert_eq!(config.model, "current-model");
    assert!(!auto_generate(&h.invocation()));
    assert_eq!(h.storage()[&format!("preferences-{key}")], saved);
    set_global("openaiModel", r#""changed-model""#);
    assert_eq!(
        configuration("api", &h.invocation()).unwrap().model,
        "changed-model"
    );
}

#[test]
fn panel_settings_text_opens_the_official_dialog() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    p.action("settings", &h.invocation()).unwrap();
    assert_eq!(h.revealed_views(), vec![settings::VIEW]);
}

#[test]
fn local_login_is_rejected_and_incomplete_unused_settings_do_not_block_api() {
    let h = setup();
    set_global("customEndpoint", r#""not-yet-a-url""#);
    set_global("autoGenerate", "true");
    assert!(configuration("codex", &h.invocation()).is_err());
    assert!(auto_generate(&h.invocation()));
    assert!(configuration("api", &h.invocation()).is_ok());
    assert!(configuration("custom", &h.invocation()).is_err());
}

#[test]
fn named_profiles_choose_their_own_key_and_accept_idea_base_urls() {
    let h = setup();
    set_global(
        "apiProfiles",
        r#"[{"id":"first","name":"开发","endpoint":"https://api.openai.com/v1","model":"first-model","secret":"key-first"},{"id":"second","name":"测试","endpoint":"https://api.openai.com/v1/chat/completions","model":"second-model","secret":"key-second"}]"#,
    );
    set_global("selectedApiProfile", r#""second""#);
    h.set_secret("key-first", "first-test-key");
    h.set_secret("key-second", "second-test-key");
    let c = configuration("api", &h.invocation()).unwrap();
    assert_eq!(c.model, "second-model");
    assert_eq!(c.endpoint, "https://api.openai.com/v1/chat/completions");
    assert_eq!(c.secret, "key-second");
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
    set_global("selectedApiProfile", r#""first""#);
    let c = configuration("api", &h.invocation()).unwrap();
    assert_eq!(c.endpoint, "https://api.openai.com/v1/chat/completions");
    assert_eq!(c.secret, "key-first");
}

#[test]
fn malformed_named_profiles_do_not_reset_or_fall_back_to_local_login() {
    let h = setup();
    set_global(
        "apiProfiles",
        r#"[{"id":"bad","name":"bad","endpoint":"https://example.com/v1","model":"m","secret":"unrelated-token"}]"#,
    );
    assert!(configuration("api", &h.invocation()).is_err());
    assert!(configuration("codex", &h.invocation()).is_err());
    assert!(
        settings::setting("apiProfiles")
            .unwrap()
            .contains("unrelated-token")
    );
}

#[test]
fn panel_auto_generation_fills_empty_native_draft_and_reuses_preview_safely() {
    for merge in [true, false] {
        let h = setup();
        set_global("panelAutoGenerate", "true");
        set_global(
            "commitListenerMergeTag",
            if merge { "true" } else { "false" },
        );
        let mut p = GitCommitAuto::default();
        let (_, key) = project_key(&h.invocation()).unwrap();
        p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
        p.step(&key).unwrap();
        let expected = if merge {
            "[本次迭代] feat: update"
        } else {
            "feat: update"
        };
        assert_eq!(h.commit_draft().unwrap().message, expected);
        assert!(!load(&key).unwrap().preview_only);
    }
    // A preview made while native text was manual can later fill an empty draft.
    let h = setup();
    set_global("panelAutoGenerate", "true");
    h.edit_commit_message("manual draft");
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "manual draft");
    h.edit_commit_message("");
    p.frame_event(ui::Event::Shown, &h.invocation()).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
    assert_eq!(h.requests().len(), 1);
}

#[test]
fn panel_auto_generation_streams_into_empty_native_draft() {
    let h = setup();
    set_global("panelAutoGenerate", "true");
    delayed_sse(&h, false);
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    p.step(&key).unwrap();
    assert!(p.running.contains_key(&key));
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: first");
    while p.running.contains_key(&key) {
        p.step(&key).unwrap();
    }
    assert_eq!(
        h.commit_draft().unwrap().message,
        "[本次迭代] feat: first second"
    );
}

#[test]
fn panel_auto_generation_does_not_overwrite_edits_made_during_generation() {
    let h = setup();
    set_global("panelAutoGenerate", "true");
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    h.edit_commit_message("typed while generating");
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "typed while generating");
    assert_eq!(load(&key).unwrap().body, "feat: update");
    assert!(load(&key).unwrap().preview_only);
}

#[test]
fn panel_auto_generate_preserves_commit_message_and_only_updates_preview() {
    let h = setup();
    set_global("panelAutoGenerate", "true");
    h.edit_commit_message("正在编写的提交消息");
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    assert!(p.running.contains_key(&key));
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "正在编写的提交消息");
    assert_eq!(load(&key).unwrap().body, "feat: update");
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    assert!(!p.running.contains_key(&key));
}

#[test]
fn reopening_panel_regenerates_changed_diff_without_overwriting_manual_draft() {
    let h = setup();
    set_global("panelAutoGenerate", "true");
    h.edit_commit_message("manual draft");
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    p.step(&key).unwrap();
    let mut draft = h.commit_draft().unwrap();
    draft.changes[0].diff = Some("+chosen change after hiding the panel".into());
    h.set_commit_draft(Some(draft));
    let reply = frame(&mut p, &h, serde_json::json!({"type":"shown"}));
    assert!(reply["error"].is_null(), "{reply}");
    assert!(p.running.contains_key(&key));
    p.step(&key).unwrap();
    assert_eq!(h.requests().len(), 2);
    assert_eq!(h.commit_draft().unwrap().message, "manual draft");
    // Reopening with unchanged inputs uses the result, not another API request.
    frame(&mut p, &h, serde_json::json!({"type":"shown"}));
    assert!(!p.running.contains_key(&key));
    assert_eq!(h.requests().len(), 2);
    set_global("panelAutoGenerate", "false");
    let mut draft = h.commit_draft().unwrap();
    draft.changes[0].diff = Some("+disabled automatic generation".into());
    h.set_commit_draft(Some(draft));
    frame(&mut p, &h, serde_json::json!({"type":"shown"}));
    assert!(!p.running.contains_key(&key));
}

#[test]
fn automatic_fill_can_omit_tag_without_removing_the_selected_tag() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    set_global("commitListenerMergeTag", "false");
    p.generate_mode(&h.invocation(), false, true).unwrap();
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    assert_eq!(load(&key).unwrap().selected, "本次迭代");
    assert_eq!(load(&key).unwrap().baseline_message, "feat: update");
}

#[test]
fn preview_only_tag_changes_do_not_claim_the_manual_draft() {
    let h = setup();
    set_global("panelAutoGenerate", "true");
    h.edit_commit_message("手动消息");
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.frame_event(ui::Event::Ready, &h.invocation()).unwrap();
    p.step(&key).unwrap();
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
    let mut p = GitCommitAuto::default();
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
    set_global(
        "apiProfiles",
        r#"[{"id":"openai","name":"OpenAI","endpoint":"https://api.openai.com/v1","model":"edited-model","secret":"api-openai"}]"#,
    );
    set_global("selectedApiProfile", r#""openai""#);
    let mut p = GitCommitAuto::default();
    let snapshot = frame(&mut p, &h, serde_json::json!({"type":"ready"}));
    assert_eq!(snapshot["state"]["namedApi"], true);
    assert_eq!(snapshot["state"]["backend"], "api");
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    assert_eq!(p.running[&key].state.backend, "api");
    assert_eq!(p.running[&key].config.model, "edited-model");
}

#[test]
fn commit_auto_fill_waits_for_panel_generation_without_duplicate_request() {
    let h = setup();
    set_global("panelAutoGenerate", "true");
    set_global("autoGenerate", "true");
    let ctx = h.invocation();
    let mut p = GitCommitAuto::default();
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
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
    h.on_fetch(|_| panic!("cached preview must not make another request"));
    let timer = h.fire_timer(&format!("auto-{key}")).unwrap();
    p.handle_events(&[timer], &ctx);
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
}

#[test]
fn deleting_all_named_profiles_does_not_restore_legacy_provider_modes() {
    let h = setup();
    set_global("apiProfilesVersion", "1");
    set_global("apiProfiles", "[]");
    set_global("selectedApiProfile", r#""""#);
    let mut p = GitCommitAuto::default();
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
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), false).unwrap();
    assert_eq!(p.running[&key].state.backend, "api");
    p.step(&key).unwrap();
}

#[test]
fn manual_generation_preview_copy_and_tag_changes_honor_global_merge_switch() {
    let h = setup();
    set_global("commitListenerMergeTag", "false");
    let (_, key) = project_key(&h.invocation()).unwrap();
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    let snapshot = frame(&mut p, &h, serde_json::json!({"type":"ready"}));
    assert_eq!(snapshot["state"]["preview"], "feat: update");
    assert_eq!(snapshot["state"]["mergeTag"], false);
    let mut state = load(&key).unwrap();
    state.add_tag("Next iteration").unwrap();
    p.sync_tag(&key, &mut state);
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    assert!(
        p.frame_event(
            ui::Event::Field {
                field: "body".into(),
                value: "[stale] feat: update".into(),
            },
            &h.invocation(),
        )
        .is_err()
    );
    p.action("copy", &h.invocation()).unwrap();
    assert_eq!(h.clipboard().as_deref(), Some("feat: update"));
    p.action("apply", &h.invocation()).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
}

#[test]
fn generation_completion_uses_the_latest_global_tag_policy() {
    for (initial, latest) in [(true, false), (false, true)] {
        let h = setup();
        set_global(
            "commitListenerMergeTag",
            if initial { "true" } else { "false" },
        );
        let (_, key) = project_key(&h.invocation()).unwrap();
        let mut p = GitCommitAuto::default();
        p.generate(&h.invocation(), false).unwrap();
        set_global(
            "commitListenerMergeTag",
            if latest { "true" } else { "false" },
        );
        p.step(&key).unwrap();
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
        set_global("autoCopy", "true");
        set_global(
            "commitListenerMergeTag",
            if merge { "true" } else { "false" },
        );
        let (_, key) = project_key(&h.invocation()).unwrap();
        let mut p = GitCommitAuto::default();
        p.generate_mode(&h.invocation(), false, false).unwrap();
        p.step(&key).unwrap();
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
    let mut p = GitCommitAuto::default();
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
    let mut p = GitCommitAuto::default();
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
    let mut p = GitCommitAuto::default();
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
fn generation_consumes_arrivals_until_complete_without_rescheduling() {
    let h = setup();
    delayed_sse(&h, false);
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick(&key).unwrap();
    assert!(
        p.running.is_empty(),
        "generation must not wait for another timer"
    );
    assert_eq!(
        h.commit_draft().unwrap().message,
        "[本次迭代] feat: first second"
    );
}

#[test]
fn commit_receives_real_partial_output_before_completion_and_status_is_visible() {
    let h = setup();
    delayed_sse(&h, false);
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.step(&key).unwrap();
    assert!(p.running.contains_key(&key));
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: first");
    assert_eq!(h.status_items()["generation"].command.as_deref(), None);
    while p.running.contains_key(&key) {
        p.step(&key).unwrap();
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
        let mut p = GitCommitAuto::default();
        p.generate(&h.invocation(), true).unwrap();
        let (_, key) = project_key(&h.invocation()).unwrap();
        p.step(&key).unwrap();
        assert!(h.commit_draft().unwrap().message.contains("feat: first"));
        if edit {
            h.edit_commit_message("user's new draft");
        }
        p.cancel(&key);
        p.step(&key).unwrap();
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
        let mut p = GitCommitAuto::default();
        p.generate(&h.invocation(), true).unwrap();
        let (_, key) = project_key(&h.invocation()).unwrap();
        p.step(&key).unwrap();
        if !fail {
            h.edit_commit_message("manual edit");
        }
        let mut failed = false;
        while p.running.contains_key(&key) {
            if p.step(&key).is_err() {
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
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), false).unwrap();
    assert!(p.generate(&h.invocation(), false).is_err());
    assert_eq!(h.status_items()["generation"].command.as_deref(), None);
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.cancel(&key);
    p.step(&key).unwrap();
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
    set_global("autoCopy", "true");
    let mut p = GitCommitAuto::default();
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
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
    assert!(p.statuses[&key].contains("复制"));
    assert!(p.generate(&h.invocation(), false).is_ok());
}

#[test]
fn cancel_defers_draft_restore_to_the_original_timer_window() {
    let h = setup();
    h.edit_commit_message("window A original");
    delayed_sse(&h, false);
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.step(&key).unwrap();
    let original_window = h.commit_draft().unwrap();
    let mut other_window = original_window.clone();
    other_window.message = "window B user draft".into();
    // Per-window revisions can coincide. Cancellation itself must not write to its caller.
    h.set_commit_draft(Some(other_window.clone()));
    p.cancel(&key);
    assert_eq!(h.commit_draft().unwrap().message, other_window.message);
    // The host routes the scheduled timer back to the window that started generation.
    h.set_commit_draft(Some(original_window));
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "window A original");
    assert!(p.running.is_empty());
}

#[test]
fn cancel_cleans_up_when_the_original_window_timer_is_gone() {
    let h = setup();
    delayed_sse(&h, false);
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), false).unwrap();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.step(&key).unwrap();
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
    let mut p = GitCommitAuto::default();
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
    set_global("configuration", r#""codex""#);
    assert!(configuration("api", &h.invocation()).is_err());
    let mut p = GitCommitAuto::default();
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
    set_global("configuration", r#""codex""#);
    set_global(
        "apiProfiles",
        r#"[{"id":"empty","name":"新配置","endpoint":"","model":"","secret":"key-empty"},{"id":"custom","name":"fshows","endpoint":"https://example.com/v1","model":"m","secret":"api-custom"}]"#,
    );
    set_global("selectedApiProfile", r#""empty""#);
    h.set_secret("api-custom", "synthetic-key");
    let config = configuration("api", &h.invocation()).unwrap();
    assert_eq!(config.model, "m");
    assert_eq!(config.secret, "api-custom");
    assert_eq!(config.endpoint, "https://example.com/v1/chat/completions");
}

#[test]
fn schema_defaults_do_not_hide_explicit_legacy_api_fields() {
    let h = setup();
    set_global("apiProfiles", "[]");
    set_global("apiProfilesVersion", "0");
    assert_eq!(
        configuration("api", &h.invocation()).unwrap().model,
        "gpt-4o-mini"
    );
}

#[test]
fn migrated_invalid_selection_is_not_silently_replaced_by_another_service() {
    let h = setup();
    set_global("apiProfilesVersion", "2");
    set_global(
        "apiProfiles",
        r#"[{"id":"saved","name":"Saved","endpoint":"https://example.com/v1","model":"m","secret":"key-saved"}]"#,
    );
    set_global("selectedApiProfile", r#""missing""#);
    h.set_secret("key-saved", "synthetic");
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
fn submit_opens_commit_without_committing_or_changing_inclusion() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let h = setup();
    let opens = Arc::new(AtomicUsize::new(0));
    let counter = opens.clone();
    let order = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let stripe_order = order.clone();
    h.on_command("toolwindow.commit", move |arg| {
        assert!(arg.is_none(), "a path argument could change inclusion");
        stripe_order.borrow_mut().push("stripe");
        Ok(None)
    });
    let focus_order = order.clone();
    h.on_command("vcs.commit", move |arg| {
        assert!(arg.is_none());
        assert!(!host::pending_commit().unwrap().unwrap().message.is_empty());
        focus_order.borrow_mut().push("focus");
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(None)
    });
    for forbidden in ["vcs.commitAndPush", "vcs.runCommitChecks"] {
        h.on_command(forbidden, |_| {
            panic!("Submit must never commit, push or run checks")
        });
    }
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    let before = h.commit_draft().unwrap();
    assert!(
        order.borrow().is_empty(),
        "automatic filling must not open Commit"
    );
    h.on_fetch(|_| panic!("submit must not regenerate"));
    p.action("apply-body", &h.invocation()).unwrap();
    assert_eq!(opens.load(Ordering::SeqCst), 1);
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    assert_eq!(
        changes_hash(&h.commit_draft().unwrap()),
        changes_hash(&before)
    );
    h.edit_commit_message("manual draft");
    p.action("apply", &h.invocation()).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
    assert_eq!(*order.borrow(), ["stripe", "focus", "stripe", "focus"]);
    assert_eq!(opens.load(Ordering::SeqCst), 2);
    assert_eq!(
        changes_hash(&h.commit_draft().unwrap()),
        changes_hash(&before)
    );
}

#[test]
fn submit_keeps_filled_message_when_commit_opener_is_denied_or_unavailable() {
    for denied in [true, false] {
        let h = setup();
        h.on_command("toolwindow.commit", move |_| {
            if denied {
                Err(Error::Denied("ide.commands".into()))
            } else {
                Err(Error::NotFound("toolwindow.commit".into()))
            }
        });
        h.on_command("vcs.commit", |_| {
            panic!("no modal fallback after a failed stripe gate")
        });
        let mut p = GitCommitAuto::default();
        let (_, key) = project_key(&h.invocation()).unwrap();
        p.generate(&h.invocation(), false).unwrap();
        p.step(&key).unwrap();
        h.edit_commit_message("manual draft");
        let before = h.commit_draft().unwrap();
        p.action("apply-body", &h.invocation()).unwrap();
        assert_eq!(h.commit_draft().unwrap().message, "feat: update");
        assert_eq!(
            changes_hash(&h.commit_draft().unwrap()),
            changes_hash(&before)
        );
        assert!(p.statuses[&key].contains(if denied { "权限" } else { "手动打开" }));
    }
}

#[test]
fn submit_keeps_message_when_focus_action_fails_after_opening_stripe() {
    let h = setup();
    h.on_command("vcs.commit", |_| {
        Err(Error::Invalid("focus unavailable".into()))
    });
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    p.action("apply-body", &h.invocation()).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    assert!(p.statuses[&key].contains("手动打开"));
}

#[test]
fn submit_does_not_open_commit_when_no_message_can_be_filled() {
    let h = setup();
    h.on_command("toolwindow.commit", |_| {
        panic!("empty Submit must not open Commit")
    });
    let mut p = GitCommitAuto::default();
    assert!(p.action("apply", &h.invocation()).is_err());
    assert!(h.commit_draft().unwrap().message.is_empty());
}

#[test]
fn global_tag_refresh_updates_owned_commit_and_preview_without_touching_manual_text() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    p.render(VIEW, None, &h.invocation()).unwrap();
    tag_store::write(&["新迭代".into(), "手工期间".into()], "新迭代").unwrap();
    p.render(VIEW, None, &h.invocation()).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
    frame(&mut p, &h, serde_json::json!({"type":"sync"}));
    assert_eq!(h.commit_draft().unwrap().message, "[新迭代] feat: update");
    assert_eq!(load(&key).unwrap().message(), "[新迭代] feat: update");
    h.edit_commit_message("manual draft");
    tag_store::write(&["新迭代".into(), "手工期间".into()], "手工期间").unwrap();
    p.render(VIEW, None, &h.invocation()).unwrap();
    frame(&mut p, &h, serde_json::json!({"type":"sync"}));
    assert_eq!(h.commit_draft().unwrap().message, "manual draft");
    assert_eq!(load(&key).unwrap().message(), "[手工期间] feat: update");
}

#[test]
fn global_tag_sync_does_not_require_opening_plugin_panel() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    tag_store::write(&["跨项目".into()], "跨项目").unwrap();
    p.handle_events(&[Event::Timer(format!("tag-sync-{key}"))], &h.invocation());
    assert_eq!(h.commit_draft().unwrap().message, "[跨项目] feat: update");
}

fn log_commit(id: &str, message: &str, parents: &[&str]) -> openidea_plugin::CommitInfo {
    openidea_plugin::CommitInfo {
        id: id.into(),
        short_id: id.into(),
        subject: message.into(),
        body: String::new(),
        parents: parents.iter().map(|s| s.to_string()).collect(),
        author: "Test".into(),
        author_email: "test@example.invalid".into(),
        date: 0,
    }
}

#[test]
fn official_commit_event_clears_only_matching_checked_result() {
    use openidea_plugin::commit::CommitChecks;
    for operation in [
        "commit: reviewed",
        "reset: moving to new",
        "checkout: moving to another",
    ] {
        let h = setup();
        let mut p = GitCommitAuto::default();
        let (_, key) = project_key(&h.invocation()).unwrap();
        p.generate(&h.invocation(), false).unwrap();
        p.step(&key).unwrap();
        h.edit_commit_message("feat: reviewed wording");
        h.set_vcs_reads(vec![log_commit("old", "previous", &[])], "", vec![], None);
        let before = "zero old Test <test@example.invalid> 100 +0000\tcommit: previous\n";
        h.add_file_bytes(".git/logs/HEAD", before.as_bytes());
        p.check("track-result", &h.commit_draft().unwrap(), &h.invocation())
            .unwrap();
        p.handle_events(&[Event::VcsChanged("/project".into())], &h.invocation());
        assert!(!load(&key).unwrap().body.is_empty());
        h.set_vcs_reads(
            vec![log_commit("new", "feat: reviewed wording", &["old"])],
            "",
            vec![],
            None,
        );
        h.add_file_bytes(
            ".git/logs/HEAD",
            format!("{before}old new Test <test@example.invalid> 101 +0000\t{operation}\n")
                .as_bytes(),
        );
        // Real host refreshes selected changes but leaves its message intact.
        let mut draft = h.commit_draft().unwrap();
        draft.changes.clear();
        draft.revision += 7;
        h.set_commit_draft(Some(draft));
        p.handle_events(&[Event::VcsChanged("/project".into())], &h.invocation());
        if operation.starts_with("commit:") {
            assert!(load(&key).unwrap().body.is_empty());
            assert!(h.commit_draft().unwrap().message.is_empty());
            assert_eq!(load(&key).unwrap().selected, "本次迭代");
        } else {
            assert!(!load(&key).unwrap().body.is_empty());
            assert_eq!(h.commit_draft().unwrap().message, "feat: reviewed wording");
        }
    }
}

#[test]
fn successful_commit_clears_result_even_when_other_changes_remain_selected() {
    use openidea_plugin::commit::CommitChecks;
    let h = setup();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    let message = h.commit_draft().unwrap().message;
    h.set_vcs_reads(vec![log_commit("old", "previous", &[])], "", vec![], None);
    let before = "zero old Test <test@example.invalid> 100 +0000\tcommit: previous\n";
    h.add_file_bytes(".git/logs/HEAD", before.as_bytes());
    p.check("track-result", &h.commit_draft().unwrap(), &h.invocation())
        .unwrap();
    h.set_vcs_reads(
        vec![log_commit("new", &message, &["old"])],
        "",
        vec![],
        None,
    );
    h.add_file_bytes(
        ".git/logs/HEAD",
        format!("{before}old new Test <test@example.invalid> 101 +0000\tcommit: new\n").as_bytes(),
    );
    let mut draft = h.commit_draft().unwrap();
    draft.changes[0].path = "/project/remaining.rs".into();
    h.set_commit_draft(Some(draft.clone()));
    p.handle_events(&[Event::VcsChanged("/project".into())], &h.invocation());
    assert!(h.commit_draft().unwrap().message.is_empty());
    assert!(load(&key).unwrap().body.is_empty());
    assert_eq!(h.commit_draft().unwrap().changes, draft.changes);
}

#[test]
fn native_cleanup_failure_does_not_block_preview_cleanup_and_can_retry() {
    use openidea_plugin::commit::CommitChecks;
    for newer_result in [false, true] {
        let h = setup();
        let mut p = GitCommitAuto::default();
        let ctx = h.invocation();
        let (_, key) = project_key(&ctx).unwrap();
        p.generate(&ctx, false).unwrap();
        p.step(&key).unwrap();
        let message = h.commit_draft().unwrap().message;
        h.set_vcs_reads(vec![log_commit("old", "previous", &[])], "", vec![], None);
        let before = "zero old Test <test@example.invalid> 100 +0000\tcommit: previous\n";
        h.add_file_bytes(".git/logs/HEAD", before.as_bytes());
        p.check("track-result", &h.commit_draft().unwrap(), &ctx)
            .unwrap();
        h.set_vcs_reads(
            vec![log_commit("new", &message, &["old"])],
            "",
            vec![],
            None,
        );
        h.add_file_bytes(
            ".git/logs/HEAD",
            format!("{before}old new Test <test@example.invalid> 101 +0000\tcommit: new\n")
                .as_bytes(),
        );
        let h = h.with_capabilities(&["project.read", "vcs.read", "storage", "events"]);
        assert!(completion::finish(&ctx).is_err());
        assert!(load(&key).unwrap().body.is_empty());
        assert_eq!(h.commit_draft().unwrap().message, message);
        if newer_result {
            let mut state = load(&key).unwrap();
            state.body = "feat: newer result".into();
            save(&key, &state).unwrap();
        }
        let h =
            h.with_capabilities(&["project.read", "vcs.read", "vcs.write", "storage", "events"]);
        assert_eq!(completion::finish(&ctx).unwrap(), !newer_result);
        if newer_result {
            assert_eq!(load(&key).unwrap().body, "feat: newer result");
            assert_eq!(h.commit_draft().unwrap().message, message);
        } else {
            assert!(h.commit_draft().unwrap().message.is_empty());
        }
    }
}

#[test]
fn proven_commit_preserves_a_new_manual_draft() {
    use openidea_plugin::commit::CommitChecks;
    let h = setup();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    let message = h.commit_draft().unwrap().message;
    h.set_vcs_reads(vec![log_commit("old", "previous", &[])], "", vec![], None);
    let before = "zero old Test <test@example.invalid> 100 +0000\tcommit: previous\n";
    h.add_file_bytes(".git/logs/HEAD", before.as_bytes());
    p.check("track-result", &h.commit_draft().unwrap(), &h.invocation())
        .unwrap();
    h.set_vcs_reads(
        vec![log_commit("new", &message, &["old"])],
        "",
        vec![],
        None,
    );
    h.add_file_bytes(
        ".git/logs/HEAD",
        format!("{before}old new Test <test@example.invalid> 101 +0000\tcommit: new\n").as_bytes(),
    );
    h.edit_commit_message("next manual draft");
    p.handle_events(&[Event::VcsChanged("/project".into())], &h.invocation());
    assert_eq!(h.commit_draft().unwrap().message, "next manual draft");
    assert!(load(&key).unwrap().body.is_empty());
}

#[test]
fn official_commit_event_preserves_new_result_and_unrelated_history() {
    use openidea_plugin::commit::CommitChecks;
    let h = setup();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    h.set_vcs_reads(vec![log_commit("old", "previous", &[])], "", vec![], None);
    p.check("track-result", &h.commit_draft().unwrap(), &h.invocation())
        .unwrap();
    h.set_vcs_reads(
        vec![log_commit("other", "unrelated checkout", &["old"])],
        "",
        vec![],
        None,
    );
    p.handle_events(&[Event::VcsChanged("/project".into())], &h.invocation());
    assert!(!load(&key).unwrap().body.is_empty());
    p.check("track-result", &h.commit_draft().unwrap(), &h.invocation())
        .unwrap();
    let mut updated = load(&key).unwrap();
    updated.body = "feat: another generation".into();
    save(&key, &updated).unwrap();
    h.set_vcs_reads(
        vec![log_commit(
            "new",
            &h.commit_draft().unwrap().message,
            &["other"],
        )],
        "",
        vec![],
        None,
    );
    p.handle_events(&[Event::VcsChanged("/project".into())], &h.invocation());
    assert_eq!(load(&key).unwrap().body, "feat: another generation");
}

#[test]
fn first_global_tag_after_restart_updates_a_previously_untagged_draft() {
    let h = setup();
    tag_store::write(&[], "").unwrap();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
    let mut restarted = GitCommitAuto::default();
    tag_store::write(&["首次标签".into()], "首次标签").unwrap();
    restarted.handle_events(&[Event::Timer(format!("tag-sync-{key}"))], &h.invocation());
    assert_eq!(h.commit_draft().unwrap().message, "[首次标签] feat: update");
    restarted.action("apply-body", &h.invocation()).unwrap();
    let mut restarted_again = GitCommitAuto::default();
    restarted_again.handle_events(&[Event::Timer(format!("tag-sync-{key}"))], &h.invocation());
    assert_eq!(h.commit_draft().unwrap().message, "feat: update");
}

#[test]
fn tag_change_during_cancelled_regeneration_is_retried_after_cleanup() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.generate(&h.invocation(), false).unwrap();
    p.step(&key).unwrap();
    p.generate(&h.invocation(), true).unwrap();
    assert!(p.running.contains_key(&key));
    tag_store::write(&["最新".into()], "最新").unwrap();
    p.handle_events(&[Event::Timer(format!("tag-sync-{key}"))], &h.invocation());
    p.cancel(&key);
    p.step(&key).unwrap();
    p.handle_events(&[Event::Timer(format!("tag-sync-{key}"))], &h.invocation());
    assert_eq!(h.commit_draft().unwrap().message, "[最新] feat: update");
}

fn set_global(key: &str, raw: &str) {
    let mut settings = crate::settings::read().unwrap();
    settings[key] = serde_json::from_str(raw).unwrap();
    host::storage::set(crate::settings::STORE, &settings.to_string()).unwrap();
}

fn settings_request(
    p: &mut GitCommitAuto,
    h: &MockHost,
    action: serde_json::Value,
) -> serde_json::Value {
    let mut request = action;
    request["client"] = serde_json::json!("settings-test");
    request["id"] = serde_json::json!(42);
    p.handle(
        settings::VIEW,
        ViewEvent::Message(request.to_string()),
        &h.invocation(),
    )
    .unwrap();
    serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap()
}

fn settings_save_request(base: &str) -> serde_json::Value {
    serde_json::json!({"action":"save","base":base,"profile":{
        "id":"","name":"My endpoint","endpoint":"https://api.openai.com/v1","model":"model-test","key":"candidate-test-key"},
        "options":{"language":"zh","commitListenerMergeTag":true}})
}

#[test]
fn official_settings_validate_before_creating_profile_or_storing_key() {
    let h = setup();
    h.declare_secret("key-000");
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 401,
            headers: vec![],
            body: vec![],
        })
    });
    let mut p = GitCommitAuto::default();
    let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    let before = h.storage();
    let response = settings_request(
        &mut p,
        &h,
        settings_save_request(snapshot["base"].as_str().unwrap()),
    );
    assert!(response["error"].as_str().unwrap().contains("401"));
    assert_eq!(h.storage(), before);
    assert!(!host::secret_is_set("key-000"));
}

#[test]
fn official_settings_success_saves_global_profile_and_key_but_never_echoes_key() {
    let h = setup();
    h.declare_secret("key-000");
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitAuto::default();
    let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    settings_request(
        &mut p,
        &h,
        settings_save_request(snapshot["base"].as_str().unwrap()),
    );
    assert!(!host::secret_is_set("key-000"));
    let timer = h
        .timers()
        .keys()
        .find(|s| s.starts_with("settings-save-"))
        .unwrap()
        .clone();
    p.handle_events(&[Event::Timer(timer)], &h.invocation());
    assert!(!host::secret_is_set("key-000"));
    settings_request(
        &mut p,
        &h,
        serde_json::json!({"action":"finishSave","requestId":42,"key":"candidate-test-key"}),
    );
    assert!(host::secret_is_set("key-000"));
    let profiles = preferences::named_profiles().unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].model, "model-test");
    assert!(
        h.storage()
            .values()
            .all(|s| !s.contains("candidate-test-key"))
    );
    assert!(
        h.view_messages()
            .iter()
            .all(|(_, s)| !s.contains("candidate-test-key"))
    );
    h.set_project_root(Some("/other-project"));
    assert_eq!(preferences::named_profiles().unwrap()[0].id, profiles[0].id);
    h.set_setting("selectedApiProfile", r#""wrong-project-override""#);
    assert_eq!(preferences::selected_profile().unwrap().id, profiles[0].id);
}

#[test]
fn ui_language_is_independent_of_generated_message_language() {
    let h = setup();
    h.set_locale("en");
    set_global("language", r#""zh""#);
    let mut p = GitCommitAuto::default();
    let reply = frame(&mut p, &h, serde_json::json!({"type":"ready"}));
    assert_eq!(reply["state"]["locale"], "en");
    assert_eq!(reply["state"]["translations"]["设置"], "Settings");
    assert_eq!(
        configuration("api", &h.invocation()).unwrap().language,
        "zh"
    );
    let reply = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    assert_eq!(reply["translations"]["校验并保存"], "Validate and save");
    h.set_locale("zh-CN");
    assert_eq!(i18n::text("设置"), "设置");
}

#[test]
fn validated_settings_cannot_save_after_cancel_or_with_a_different_key() {
    for cancel in [false, true] {
        let h = setup();
        h.declare_secret("key-000");
        h.on_fetch(|_| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![("content-type".into(), "application/json".into())],
                body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#
                    .to_vec(),
            })
        });
        let mut p = GitCommitAuto::default();
        let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
        let before = h.storage();
        settings_request(
            &mut p,
            &h,
            settings_save_request(snapshot["base"].as_str().unwrap()),
        );
        let timer = h
            .timers()
            .keys()
            .find(|s| s.starts_with("settings-save-"))
            .unwrap()
            .clone();
        p.handle_events(&[Event::Timer(timer)], &h.invocation());
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&h.view_messages().last().unwrap().1)
                .unwrap()["validated"],
            true
        );
        if cancel {
            h.cancel_tasks();
        }
        let reply = settings_request(
            &mut p,
            &h,
            serde_json::json!({"action":"finishSave","requestId":42,"key":if cancel {"candidate-test-key"} else {"changed-key"}}),
        );
        assert!(reply["error"].is_string());
        assert_eq!(h.storage(), before);
        assert!(!host::secret_is_set("key-000"));
    }
}

#[test]
fn settings_clients_in_one_project_do_not_cancel_each_others_validation() {
    let h = setup();
    h.declare_secret("key-000");
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitAuto::default();
    let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    settings_request(
        &mut p,
        &h,
        settings_save_request(snapshot["base"].as_str().unwrap()),
    );
    for action in ["load", "cancel"] {
        p.handle(
            settings::VIEW,
            ViewEvent::Message(
                serde_json::json!({"client":"other-frame","id":7,"action":action}).to_string(),
            ),
            &h.invocation(),
        )
        .unwrap();
    }
    let timer = h
        .timers()
        .keys()
        .find(|s| s.starts_with("settings-save-"))
        .unwrap()
        .clone();
    p.handle_events(&[Event::Timer(timer)], &h.invocation());
    settings_request(
        &mut p,
        &h,
        serde_json::json!({"action":"finishSave","requestId":42,"key":"candidate-test-key"}),
    );
    assert!(host::secret_is_set("key-000"));
}

#[test]
fn settings_reject_ninth_profile_before_network_or_storage_changes() {
    let h = setup();
    let profiles: Vec<_> = (0..8).map(|i| serde_json::json!({
        "id":format!("profile-{i}"),"name":format!("API {i}"),
        "endpoint":"https://example.com/v1","model":"test-model","secret":format!("key-{i:03}")
    })).collect();
    set_global("apiProfiles", &serde_json::to_string(&profiles).unwrap());
    h.on_fetch(|_| panic!("a full profile list must reject before contacting the API"));
    let mut p = GitCommitAuto::default();
    let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    let before = h.storage();
    let reply = settings_request(
        &mut p,
        &h,
        settings_save_request(snapshot["base"].as_str().unwrap()),
    );
    assert!(reply["error"].as_str().unwrap().contains("8"));
    assert_eq!(h.storage(), before);
    assert!(h.requests().is_empty());
}

#[test]
fn settings_full_credential_pool_preserves_profiles_and_existing_keys() {
    let h = setup();
    for i in 0..17 {
        let name = format!("key-{i:03}");
        h.declare_secret(&name);
        if i < 16 {
            h.set_secret(&name, "existing-key");
        }
    }
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitAuto::default();
    let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    let before = h.storage();
    settings_request(
        &mut p,
        &h,
        settings_save_request(snapshot["base"].as_str().unwrap()),
    );
    let timer = h
        .timers()
        .keys()
        .find(|s| s.starts_with("settings-save-"))
        .unwrap()
        .clone();
    p.handle_events(&[Event::Timer(timer)], &h.invocation());
    let reply = settings_request(
        &mut p,
        &h,
        serde_json::json!({"action":"finishSave","requestId":42,"key":"candidate-test-key"}),
    );
    assert!(reply["error"].as_str().unwrap().contains("存储槽已满"));
    assert_eq!(h.storage(), before);
    assert!(!host::secret_is_set("key-016"));
    for i in 0..16 {
        assert!(host::secret_is_set(&format!("key-{i:03}")));
    }
}

#[test]
fn first_api_domain_permission_uses_native_action_without_saving_or_exposing_key() {
    let h = setup();
    h.on_fetch(|_| Err(Error::Denied("net:api.openai.com".into())));
    let mut p = GitCommitAuto::default();
    let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    let before = h.storage();
    let reply = settings_request(
        &mut p,
        &h,
        settings_save_request(snapshot["base"].as_str().unwrap()),
    );
    assert!(reply["error"].as_str().unwrap().contains("始终允许"));
    assert_eq!(h.storage(), before);
    let notifications = h.notifications_with_actions();
    let action = &notifications.last().unwrap().actions[0];
    assert_eq!(action.command, "authorize-api");
    assert_eq!(action.argument.as_deref(), Some("https://api.openai.com"));
    assert!(!format!("{notifications:?}").contains("candidate-test-key"));
}

#[test]
fn native_api_authorization_probe_has_no_credentials_and_does_not_validate_model() {
    let h = setup();
    h.on_fetch(|req| {
        assert_eq!(req.method, "HEAD");
        assert_eq!(req.url, "https://api.openai.com:8443/");
        assert!(req.headers.is_empty());
        assert!(req.body.is_none());
        Ok(HttpResponse {
            status: 405,
            headers: vec![],
            body: vec![],
        })
    });
    let before = h.storage();
    let mut p = GitCommitAuto::default();
    p.run_command(
        "authorize-api",
        &h.invocation(),
        Some("https://api.openai.com:8443/private-path"),
    )
    .unwrap();
    assert_eq!(h.storage(), before);
    assert!(h.notifications().last().unwrap().body.contains("重新校验"));
    let n = h.requests().len();
    assert!(
        p.run_command(
            "authorize-api",
            &h.invocation(),
            Some("https://api.openai.com?key=secret")
        )
        .is_err()
    );
    assert_eq!(h.requests().len(), n);
}

fn settings_local_save_request(base: &str) -> serde_json::Value {
    let mut request = settings_save_request(base);
    request["action"] = serde_json::json!("saveProfile");
    request
}

#[test]
fn settings_plain_save_creates_and_updates_without_network_or_key_echo() {
    let h = setup();
    h.declare_secret("key-000");
    h.on_fetch(|_| panic!("Save must not contact the API"));
    let mut p = GitCommitAuto::default();
    let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    let saved = settings_request(
        &mut p,
        &h,
        settings_local_save_request(snapshot["base"].as_str().unwrap()),
    );
    assert!(saved["error"].is_null(), "{saved}");
    let profile = preferences::named_profiles().unwrap().remove(0);
    assert!(host::secret_is_set(&profile.secret));
    let mut edit = settings_local_save_request(saved["base"].as_str().unwrap());
    edit["profile"]["id"] = serde_json::json!(profile.id);
    edit["profile"]["key"] = serde_json::json!("");
    edit["profile"]["model"] = serde_json::json!(" updated-model ");
    edit["options"]["autoCopy"] = serde_json::json!(true);
    let updated = settings_request(&mut p, &h, edit);
    assert!(updated["error"].is_null(), "{updated}");
    let profiles = preferences::named_profiles().unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].model, "updated-model");
    assert_eq!(profiles[0].secret, profile.secret);
    assert_eq!(settings::boolean("autoCopy"), Some(true));
    assert!(h.requests().is_empty());
    assert!(!h.timers().keys().any(|s| s.starts_with("settings-save-")));
    assert!(
        h.storage()
            .values()
            .all(|s| !s.contains("candidate-test-key"))
    );
    assert!(
        h.view_messages()
            .iter()
            .all(|(_, s)| !s.contains("candidate-test-key"))
    );
}

#[test]
fn settings_plain_save_rejects_invalid_local_inputs_before_writes() {
    for (field, value) in [
        ("key", "".to_owned()),
        ("key", "a\r\nb".into()),
        ("key", "{{secret:other}}".into()),
        ("key", "x".repeat(8193)),
        ("endpoint", "https://user:pass@example.com/v1".into()),
        ("endpoint", "http://example.com/v1".into()),
        ("name", " ".into()),
        ("model", "".into()),
        ("id", "unknown-profile".into()),
    ] {
        let h = setup();
        h.declare_secret("key-000");
        h.on_fetch(|_| panic!("invalid inputs must not reach the network"));
        let mut p = GitCommitAuto::default();
        let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
        let before = h.storage();
        let mut request = settings_local_save_request(snapshot["base"].as_str().unwrap());
        request["profile"][field] = serde_json::json!(value);
        let response = settings_request(&mut p, &h, request);
        assert!(response["error"].is_string(), "accepted invalid {field}");
        assert_eq!(h.storage(), before);
        assert!(!host::secret_is_set("key-000"));
        assert!(h.requests().is_empty());
    }
}

#[test]
fn settings_plain_save_rejects_stale_or_closed_sessions() {
    for closed in [false, true] {
        let h = setup();
        h.declare_secret("key-000");
        let mut p = GitCommitAuto::default();
        let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
        if closed {
            settings_request(&mut p, &h, serde_json::json!({"action":"cancel"}));
        } else {
            set_global("customPrompt", r#""changed in another window""#);
        }
        let before = h.storage();
        let response = settings_request(
            &mut p,
            &h,
            settings_local_save_request(snapshot["base"].as_str().unwrap()),
        );
        assert!(response["error"].is_string());
        assert_eq!(h.storage(), before);
        assert!(!host::secret_is_set("key-000"));
        assert!(h.requests().is_empty());
    }
}

#[test]
fn settings_plain_save_keychain_failure_preserves_configuration() {
    let h = setup(); // No declared credential slots: the keychain write must fail.
    h.on_fetch(|_| panic!("Save must not contact the API"));
    let mut p = GitCommitAuto::default();
    let snapshot = settings_request(&mut p, &h, serde_json::json!({"action":"load"}));
    let before = h.storage();
    let response = settings_request(
        &mut p,
        &h,
        settings_local_save_request(snapshot["base"].as_str().unwrap()),
    );
    assert!(response["error"].is_string());
    assert_eq!(h.storage(), before);
    assert!(!host::secret_is_set("key-000"));
}

#[test]
fn closing_generation_before_initial_timer_broadcasts_idle_to_other_projects() {
    let h = setup();
    let mut p = GitCommitAuto::default();
    p.generate(&h.invocation(), true).unwrap();
    let start: serde_json::Value =
        serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap();
    assert_eq!(start["activity"]["busy"], true);
    let root = h.invocation().project().unwrap().root().unwrap();
    p.handle_events(&[Event::ProjectClosed(root)], &h.invocation());
    let end: serde_json::Value =
        serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap();
    assert_eq!(end["activity"]["busy"], false);
    assert_eq!(end["activity"]["succeeded"], false);
    assert!(p.running.is_empty());
}

#[test]
fn clearing_filled_commit_resets_preview_and_cache_without_changing_global_tags() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.action("generate", &ctx).unwrap();
    p.tick(&key).unwrap();
    assert!(!load(&key).unwrap().body.is_empty());
    assert!(!h.commit_draft().unwrap().message.is_empty());
    h.edit_commit_message("");
    p.handle_events(&[Event::Timer(format!("tag-sync-{key}"))], &ctx);
    let state = load(&key).unwrap();
    eprintln!(
        "after clearing: body_empty={}, cache_empty={}, native_empty={}",
        state.body.is_empty(),
        state.request_hash.is_empty(),
        h.commit_draft().unwrap().message.is_empty()
    );
    assert!(
        state.body.is_empty(),
        "clearing the filled draft must clear its linked preview"
    );
    assert!(state.request_hash.is_empty());
    assert!(state.baseline_message.is_empty());
    assert_eq!(state.selected, "本次迭代");
    assert_eq!(state.tags, ["本次迭代"]);
    assert!(h.commit_draft().unwrap().message.is_empty());
}

#[test]
fn toolbar_generate_after_clear_requests_fresh_output_before_sync_timer() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.run_command("generate", &ctx, None).unwrap();
    p.tick(&key).unwrap();
    h.edit_commit_message("");
    let result = p.run_command("generate", &ctx, None);
    eprintln!("toolbar retry: {result:?}; requests={}", h.requests().len());
    result.unwrap();
    p.tick(&key).unwrap();
    assert_eq!(
        h.requests().len(),
        2,
        "an explicit icon click must not reuse the previous request"
    );
    assert_eq!(h.commit_draft().unwrap().message, "[本次迭代] feat: update");
}

#[test]
fn reopening_commit_after_clear_can_generate_again_inside_previous_cooldown() {
    let h = setup();
    set_global("autoGenerate", "true");
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    let action = Event::ActionPerformed(openidea_plugin::ActionPerformed {
        action: "vcs.commit".into(),
        title: "Commit".into(),
        source: openidea_plugin::ActionSource::Menu,
        shortcut: None,
    });
    for expected in 1..=2 {
        p.handle_events(std::slice::from_ref(&action), &ctx);
        let timer = h.fire_timer(&format!("auto-{key}")).unwrap();
        p.handle_events(&[timer], &ctx);
        p.tick(&key).unwrap();
        eprintln!(
            "open cycle {expected}: requests={}, empty={}",
            h.requests().len(),
            h.commit_draft().unwrap().message.is_empty()
        );
        assert_eq!(h.requests().len(), expected);
        assert!(!h.commit_draft().unwrap().message.is_empty());
        h.edit_commit_message("");
    }
}

#[test]
fn blank_native_draft_does_not_discard_a_preview_only_result() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.generate_mode(&ctx, true, false).unwrap();
    p.tick(&key).unwrap();
    assert!(h.commit_draft().unwrap().message.is_empty());
    p.handle_events(&[Event::Timer(format!("tag-sync-{key}"))], &ctx);
    assert_eq!(load(&key).unwrap().body, "feat: update");
    assert!(load(&key).unwrap().preview_only);
}

#[test]
fn clear_sync_preserves_nonempty_manual_drafts_and_inflight_or_independent_previews() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, true).unwrap();
    p.tick(&key).unwrap();
    h.edit_commit_message("manual draft");
    p.sync_cleared_draft(&key).unwrap();
    assert_eq!(load(&key).unwrap().body, "feat: update");
    assert_eq!(h.commit_draft().unwrap().message, "manual draft");
    p.generate(&ctx, true).unwrap();
    h.edit_commit_message("");
    p.sync_cleared_draft(&key).unwrap();
    assert!(!load(&key).unwrap().body.is_empty());
    p.tick(&key).unwrap();
    assert!(
        load(&key).unwrap().preview_only,
        "failed protected fill is an independent preview"
    );
    p.sync_cleared_draft(&key).unwrap();
    assert_eq!(load(&key).unwrap().body, "feat: update");
}

#[test]
fn cleared_state_survives_instance_reclamation_and_does_not_touch_other_projects() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    p.generate(&ctx, true).unwrap();
    p.tick(&key).unwrap();
    h.set_project_root(Some("/other"));
    let (_, other_key) = project_key(&h.invocation()).unwrap();
    save(&other_key, &load(&key).unwrap()).unwrap();
    h.set_project_root(Some("/project"));
    h.edit_commit_message("  \n");
    let mut reclaimed = GitCommitAuto::default();
    reclaimed.handle_events(&[Event::Timer(format!("tag-sync-{key}"))], &h.invocation());
    assert!(load(&key).unwrap().body.is_empty());
    assert_eq!(load(&other_key).unwrap().body, "feat: update");
    let snapshot = frame(&mut reclaimed, &h, serde_json::json!({"type":"ready"}));
    assert_eq!(snapshot["state"]["body"], "");
    assert_eq!(snapshot["state"]["preview"], "");
}

#[test]
fn failed_auto_generation_still_has_cooldown_and_manual_retry_is_not_blocked() {
    let h = setup();
    let ctx = h.invocation();
    let (_, key) = project_key(&ctx).unwrap();
    let mut p = GitCommitAuto::default();
    set_global("autoGenerate", "true");
    h.on_fetch(|_| Err(Error::Failed("connection failed".into())));
    let action = Event::ActionPerformed(openidea_plugin::ActionPerformed {
        action: "vcs.commit".into(),
        title: "Commit".into(),
        source: openidea_plugin::ActionSource::Menu,
        shortcut: None,
    });
    for _ in 0..2 {
        p.handle_events(std::slice::from_ref(&action), &ctx);
        let timer = h.fire_timer(&format!("auto-{key}")).unwrap();
        p.handle_events(&[timer], &ctx);
    }
    assert_eq!(
        h.requests().len(),
        1,
        "repeated failed auto opens must not flood the API"
    );
    assert!(p.action("generate", &ctx).is_err());
    assert_eq!(
        h.requests().len(),
        2,
        "manual retry bypasses automatic cooldown"
    );
}

#[test]
fn panel_sync_recovers_state_without_automatic_generation() {
    let h = setup();
    set_global("panelAutoGenerate", "true");
    let mut p = GitCommitAuto::default();
    let reply = frame(&mut p, &h, serde_json::json!({"type":"sync"}));
    assert!(reply["error"].is_null());
    assert_eq!(reply["state"]["busy"], false);
    assert!(p.running.is_empty());
    assert!(h.requests().is_empty());
}
