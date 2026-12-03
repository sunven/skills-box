use super::*;

#[tokio::test]
async fn ttl_preserves_execute_inclusive_boundary_and_prepare_exclusive_retention() {
    let f = Fixture::new();
    f.env.available.store(false, Ordering::SeqCst);
    f.write(&f.user(Host::Codex), OLD);
    let at_limit = f
        .preview(Host::Codex, &Context::default(), vec![update()])
        .await;
    f.now.fetch_add(600_000, Ordering::SeqCst);
    assert_eq!(
        f.service.execute(at_limit.token).await.unwrap().status,
        "succeeded"
    );
    let expired = f
        .preview(Host::Codex, &Context::default(), vec![update()])
        .await;
    f.now.fetch_add(600_001, Ordering::SeqCst);
    assert_eq!(
        error(f.service.execute(expired.token.clone()).await),
        "预览已过期。"
    );
    assert!(error(f.service.execute(expired.token).await).contains("失效"));
    let evicted = f
        .preview(Host::Codex, &Context::default(), vec![update()])
        .await;
    f.now.fetch_add(600_000, Ordering::SeqCst);
    let retained = f
        .preview(Host::Codex, &Context::default(), vec![update()])
        .await;
    assert!(error(f.service.execute(evicted.token).await).contains("失效"));
    assert_eq!(
        f.service.execute(retained.token).await.unwrap().status,
        "succeeded"
    );
}

#[tokio::test]
async fn seventeenth_preview_clears_all_previous_tokens() {
    let f = Fixture::new();
    f.env.available.store(false, Ordering::SeqCst);
    f.write(&f.user(Host::Codex), OLD);
    let mut tokens = vec![];
    for _ in 0..17 {
        tokens.push(
            f.preview(Host::Codex, &Context::default(), vec![update()])
                .await
                .token,
        );
    }
    let retained = tokens.pop().unwrap();
    for token in tokens {
        assert!(error(f.service.execute(token).await).contains("失效"));
    }
    assert_eq!(
        f.service.execute(retained).await.unwrap().status,
        "succeeded"
    );
}

#[tokio::test]
async fn busy_execute_consumes_token_and_busy_action_precedes_scope_resolution() {
    let f = Fixture::new();
    f.env.available.store(false, Ordering::SeqCst);
    f.write(&f.user(Host::Codex), OLD);
    let preview = f
        .preview(Host::Codex, &Context::default(), vec![update()])
        .await;
    let guard = f
        .tasks
        .begin_mcp(ScopeId::global(), "other operation".into())
        .unwrap();
    let busy = error(f.service.execute(preview.token.clone()).await);
    let invalid = Context {
        layer: Layer::Project,
        ..Context::default()
    };
    assert_eq!(
        error(
            f.service
                .runtime_action(
                    Host::Codex,
                    invalid,
                    "missing".into(),
                    "stale".into(),
                    RuntimeAction::Check
                )
                .await
        ),
        busy
    );
    drop(guard);
    assert!(error(f.service.execute(preview.token).await).contains("失效"));
    assert!(!f.record_path(Host::Codex).exists());
}

#[tokio::test]
async fn config_root_errors_and_project_global_edit_restriction_keep_their_order() {
    let f = Fixture::new();
    f.env.roots.lock().unwrap()[0] = Err("root unavailable".into());
    let request = || Request {
        host: Host::Codex,
        context: f.project.clone(),
        fingerprint: "stale".into(),
        changes: vec![update()],
    };
    assert_eq!(
        error(f.service.prepare(request()).await),
        "root unavailable"
    );
    f.env.roots.lock().unwrap()[0] = Ok(f.paths.home().join(".codex"));
    f.write(&f.user(Host::Codex), "[");
    assert!(error(f.service.prepare(request()).await).contains("切换到全局管理"));
    assert!(f.env.discovered.lock().unwrap().is_empty());
}

#[tokio::test]
async fn changed_user_file_or_project_revision_consumes_confirmation_before_observation() {
    for host in [Host::Codex, Host::Claude] {
        let f = Fixture::new();
        let change = if host == Host::Codex {
            update()
        } else {
            Change::put("docs", Layer::User, json!({"command":"server"}), false)
        };
        if host == Host::Codex {
            f.write(&f.user(host), OLD);
        }
        let preview = f.preview(host, &Context::default(), vec![change]).await;
        f.env.roots.lock().unwrap()[usize::from(host == Host::Claude)] =
            Ok(f.paths.home().join("different"));
        f.env.claude_override.store(true, Ordering::SeqCst);
        let calls = f.env.discovered.lock().unwrap().len();
        assert!(error(f.service.execute(preview.token).await).contains("配置根已变化"));
        assert_eq!(f.env.discovered.lock().unwrap().len(), calls);
    }
    let f = Fixture::new();
    let preview = f
        .preview(
            Host::Claude,
            &f.project,
            vec![Change::put(
                "docs",
                Layer::Project,
                json!({"command":"server"}),
                false,
            )],
        )
        .await;
    let id = f.project.scope.project_id().unwrap().to_string();
    let relocated = f.project_root.with_file_name("relocated");
    fs::create_dir(&relocated).unwrap();
    f.projects
        .relocate(&id, relocated.to_str().unwrap())
        .unwrap();
    f.projects
        .relocate(&id, f.project_root.to_str().unwrap())
        .unwrap();
    assert!(error(f.service.execute(preview.token).await).contains("项目或配置根已变化"));
    assert!(!f.project_root.join(".mcp.json").exists());
}

#[tokio::test]
async fn writing_record_failure_prevents_host_side_effects() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    fs::create_dir_all(f.record_path(Host::Codex)).unwrap();
    let preview = f
        .preview(Host::Codex, &Context::default(), vec![update()])
        .await;
    assert!(f.service.execute(preview.token).await.is_err());
    assert!(
        f.action(Host::Codex, &Context::default(), RuntimeAction::Check)
            .await
            .is_err()
    );
    assert!(f.calls("config/batchWrite").is_empty());
    assert!(f.calls("mcp_status").is_empty());
    assert_eq!(fs::read_to_string(f.user(Host::Codex)).unwrap(), OLD);
    assert!(f.tasks.active_mutation().is_none());
}

#[tokio::test]
async fn successful_write_keeps_outcome_when_finished_record_cannot_be_saved() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    let user = f.user(Host::Codex);
    let record = f.record_path(Host::Codex);
    *f.env.io.batch.lock().unwrap() = Box::new(move |_| {
        fs::write(&user, NEW).unwrap();
        fs::remove_file(&record).unwrap();
        fs::create_dir(&record).unwrap();
        Ok(json!({}))
    });
    let outcome = f
        .save(Host::Codex, &Context::default(), vec![update()])
        .await;
    assert_eq!(outcome.status, "succeeded");
    assert!(outcome.message.contains("操作记录保存失败"));
    assert!(f.tasks.active_mutation().is_none());
}

#[tokio::test]
async fn dropped_runtime_request_keeps_guard_context_and_cancellation_until_worker_finishes() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    let gate = Arc::new(Gate::default());
    *f.env.io.gate.lock().unwrap() = Some(gate.clone());
    let page = f
        .service
        .read(Host::Codex, f.project.clone())
        .await
        .unwrap();
    let service = f.service.clone();
    let context = f.project.clone();
    let request = tokio::spawn(async move {
        service
            .runtime_action(
                Host::Codex,
                context,
                "docs".into(),
                page.snapshot.fingerprint,
                RuntimeAction::Check,
            )
            .await
    });
    gate.entered().await;
    request.abort();
    assert!(request.await.err().unwrap().is_cancelled());
    assert!(
        f.tasks
            .begin_mcp(ScopeId::global(), "blocked".into())
            .is_err()
    );
    assert!(f.service.cancel_action(Host::Claude, &f.project).is_err());
    assert!(
        f.service
            .cancel_action(Host::Codex, &Context::default())
            .is_err()
    );
    let page = f
        .service
        .read(Host::Codex, f.project.clone())
        .await
        .unwrap();
    let record = page.operation.unwrap();
    assert_eq!(record["phase"], "writing");
    assert_eq!(record["inCurrentContext"], true);
    assert_eq!(record["canCancel"], true);
    f.service.cancel_action(Host::Codex, &f.project).unwrap();
    gate.release();
    f.idle().await;
    assert_eq!(f.record(Host::Codex)["message"], "native cancelled");
    assert_eq!(f.record(Host::Codex)["phase"], "finished");
    assert!(
        f.service
            .cancel_action(Host::Claude, &Context::default())
            .is_ok()
    );
}

#[tokio::test]
async fn explicit_cancellation_returns_cancelled_and_releases_permit() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    let gate = Arc::new(Gate::default());
    *f.env.io.gate.lock().unwrap() = Some(gate.clone());
    let page = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    let service = f.service.clone();
    let request = tokio::spawn(async move {
        service
            .runtime_action(
                Host::Codex,
                Context::default(),
                "docs".into(),
                page.snapshot.fingerprint,
                RuntimeAction::Check,
            )
            .await
    });
    gate.entered().await;
    f.service
        .cancel_action(Host::Codex, &Context::default())
        .unwrap();
    gate.release();
    let result = request.await.unwrap().unwrap();
    assert_eq!(result.status, "cancelled");
    assert_eq!(result.message, "native cancelled");
    assert!(f.tasks.active_mutation().is_none());
}

#[tokio::test]
async fn dropped_write_request_keeps_non_cancellable_worker_and_permit_until_readback() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    let gate = Arc::new(Gate::default());
    let worker_gate = gate.clone();
    let user = f.user(Host::Codex);
    *f.env.io.batch.lock().unwrap() = Box::new(move |_| {
        worker_gate.block();
        fs::write(&user, NEW).unwrap();
        Ok(json!({}))
    });
    let preview = f
        .preview(Host::Codex, &Context::default(), vec![update()])
        .await;
    let service = f.service.clone();
    let request = tokio::spawn(async move { service.execute(preview.token).await });
    gate.entered().await;
    request.abort();
    assert!(request.await.err().unwrap().is_cancelled());
    assert!(
        f.tasks
            .begin_mcp(ScopeId::global(), "blocked".into())
            .is_err()
    );
    f.service
        .cancel_action(Host::Codex, &Context::default())
        .unwrap();
    let page = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    assert_eq!(page.operation.unwrap()["canCancel"], false);
    gate.release();
    f.idle().await;
    assert_eq!(fs::read_to_string(f.user(Host::Codex)).unwrap(), NEW);
    assert_eq!(f.record(Host::Codex)["phase"], "finished");
}

#[tokio::test]
async fn persisted_writing_record_is_interrupted_without_its_active_task() {
    let f = Fixture::new();
    f.write(&f.record_path(Host::Claude), serde_json::to_vec(&json!({
        "context":ResolvedContext::default(),"phase":"writing","message":"old","taskId":"previous"
    })).unwrap());
    let page = f
        .service
        .read(Host::Claude, Context::default())
        .await
        .unwrap();
    let record = page.operation.unwrap();
    assert_eq!(record["phase"], "interrupted");
    assert_eq!(record["inCurrentContext"], true);
    assert_eq!(record["canCancel"], false);
    let other = f
        .service
        .read(Host::Claude, f.project.clone())
        .await
        .unwrap()
        .operation
        .unwrap();
    assert_eq!(other["inCurrentContext"], false);
}
