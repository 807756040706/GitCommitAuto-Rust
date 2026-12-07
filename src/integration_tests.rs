use super::*;
use openidea_plugin::{CommitChange, HttpResponse, mock::MockHost};

fn settings(p: &mut GitCommitTool, h: &MockHost, event: serde_json::Value) -> serde_json::Value {
    let (_, key) = project_key(&h.invocation()).unwrap();
    let request = serde_json::json!({"id":7,"client":"settings-test","project":key,"event":event});
    p.handle(
        preferences::VIEW,
        ViewEvent::Message(request.to_string()),
        &h.invocation(),
    )
    .unwrap();
    serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap()
}

#[test]
fn independent_settings_preserve_legacy_values_and_apply_to_generation() {
    let h = setup();
    h.set_setting("language", r#""en""#);
    let mut p = GitCommitTool::default();
    let initial = settings(&mut p, &h, serde_json::json!({"type":"ready"}));
    assert_eq!(initial["data"]["preferences"]["language"], "en");
    let mut values = initial["data"]["preferences"].clone();
    values["language"] = "zh".into();
    values["codexModel"] = "test-model".into();
    values["useCustomPrompt"] = true.into();
    values["customPrompt"] = "第一行\n第二行".into();
    let saved = settings(
        &mut p,
        &h,
        serde_json::json!({"type":"save","revision":initial["data"]["revision"],"preferences":values}),
    );
    assert!(saved.get("error").is_none(), "{saved}");
    let config = configuration("codex", &h.invocation()).unwrap();
    assert_eq!(
        (
            config.model.as_str(),
            config.language.as_str(),
            config.prompt.as_str()
        ),
        ("test-model", "zh", "第一行\n第二行")
    );
    let stale = settings(
        &mut p,
        &h,
        serde_json::json!({"type":"save","revision":initial["data"]["revision"],"preferences":values}),
    );
    assert!(stale["error"].as_str().unwrap().contains("其他窗口"));
    h.set_project_root(Some("/another-project"));
    assert_eq!(configuration("codex", &h.invocation()).unwrap().model, "");
}

#[test]
fn settings_secrets_never_enter_storage_or_replies() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let result = settings(
        &mut p,
        &h,
        serde_json::json!({"type":"secret","backend":"openai","value":"new-secret-for-testing"}),
    );
    assert!(result.get("error").is_none(), "{result}");
    assert!(result["data"]["secrets"]["openai"].as_bool().unwrap());
    assert!(
        h.storage()
            .values()
            .all(|s| !s.contains("new-secret-for-testing"))
    );
    assert!(
        h.view_messages()
            .iter()
            .all(|(_, s)| !s.contains("new-secret-for-testing"))
    );
    let invalid = settings(
        &mut p,
        &h,
        serde_json::json!({"type":"secret","backend":"other-secret","value":"no"}),
    );
    assert!(invalid.get("error").is_some());
}

#[test]
fn connection_test_uses_test_text_and_never_fills_commit_draft() {
    let h = setup();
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
    let reply = settings(
        &mut p,
        &h,
        serde_json::json!({"type":"test","backend":"openai"}),
    );
    assert_eq!(reply["data"]["testing"], true);
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick_settings_test(&key);
    assert!(p.settings_tests.is_empty());
    assert!(h.view_messages().last().unwrap().1.contains("连接成功"));
    assert!(h.commit_draft().unwrap().message.is_empty());
}

#[test]
fn settings_test_holds_task_locks_configuration_and_broadcasts_cancellation() {
    let h = setup();
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitTool::default();
    let ready = settings(&mut p, &h, serde_json::json!({"type":"ready"}));
    let started = settings(
        &mut p,
        &h,
        serde_json::json!({"type":"test","backend":"openai"}),
    );
    assert_eq!(started["data"]["testing"], true);
    assert!(!h.tasks().last().unwrap().ended);
    let rejected = settings(
        &mut p,
        &h,
        serde_json::json!({"type":"save","revision":ready["data"]["revision"],"preferences":ready["data"]["preferences"]}),
    );
    assert!(rejected["error"].as_str().unwrap().contains("连接测试"));
    h.cancel_tasks();
    let (_, key) = project_key(&h.invocation()).unwrap();
    p.tick_settings_test(&key);
    let broadcast: serde_json::Value =
        serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap();
    assert_eq!(broadcast["project"], key);
    assert_eq!(broadcast["testing"], false);
    assert!(broadcast.get("client").is_none());
    assert!(broadcast["testStatus"].as_str().unwrap().contains("openai"));
    assert!(broadcast["testStatus"].as_str().unwrap().contains("取消"));
    assert!(h.tasks().last().unwrap().ended);
    assert!(p.settings_tests.is_empty());
}

#[test]
fn closing_settings_notifies_all_project_frames_and_preserves_draft() {
    let h = setup();
    h.on_fetch(|_| {
        Ok(HttpResponse {
            status: 200,
            headers: vec![],
            body: br#"{"choices":[{"message":{"content":"OK"},"finish_reason":"stop"}]}"#.to_vec(),
        })
    });
    let mut p = GitCommitTool::default();
    settings(
        &mut p,
        &h,
        serde_json::json!({"type":"test","backend":"openai"}),
    );
    p.handle(
        preferences::VIEW,
        ViewEvent::Other {
            kind: "closed".into(),
            data: "{}".into(),
        },
        &h.invocation(),
    )
    .unwrap();
    assert!(p.settings_tests.is_empty());
    let broadcast: serde_json::Value =
        serde_json::from_str(&h.view_messages().last().unwrap().1).unwrap();
    assert_eq!(broadcast["testing"], false);
    assert!(broadcast.get("client").is_none());
    assert!(h.commit_draft().unwrap().message.is_empty());
}

#[test]
fn settings_reject_stale_projects_and_invalid_endpoints_without_reset() {
    let h = setup();
    let mut p = GitCommitTool::default();
    let initial = settings(&mut p, &h, serde_json::json!({"type":"ready"}));
    let mut values = initial["data"]["preferences"].clone();
    values["profiles"]["custom"]["endpoint"] = "http://example.com/v1/chat/completions".into();
    let reply = settings(
        &mut p,
        &h,
        serde_json::json!({"type":"save","revision":initial["data"]["revision"],"preferences":values}),
    );
    assert!(reply.get("error").is_some());
    assert!(!h.storage().keys().any(|k| k.starts_with("preferences-")));
    let text=serde_json::json!({"id":1,"client":"x","project":"wrong-project","event":{"type":"secret","backend":"openai","value":"must-not-be-saved"}}).to_string();
    p.handle(preferences::VIEW, ViewEvent::Message(text), &h.invocation())
        .unwrap();
    assert!(h.view_messages().last().unwrap().1.contains("项目已切换"));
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
    assert_eq!(result["state"]["busy"], false);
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
        "secrets",
        "net:api.openai.com",
    ]);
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
    s.add_tag("本次迭代").unwrap();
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
fn projects_have_independent_tags_and_results() {
    let h = setup();
    let (_, a) = project_key(&h.invocation()).unwrap();
    h.set_project_root(Some("/other"));
    let (_, b) = project_key(&h.invocation()).unwrap();
    assert_ne!(a, b);
    assert!(load(&b).unwrap().tags.is_empty());
    assert_eq!(load(&a).unwrap().selected, "本次迭代");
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
    assert!(ProjectState::fresh().add_tag(NO_TAG).is_err());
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
    assert!(p.running.is_empty());
    assert!(p.auto_pending.is_empty());
}
