use super::*;
use crate::marketplace::{Coordinate, records::Installation};
use std::sync::Mutex;

struct MarketStarted {
    coordinate: Coordinate,
    finish: oneshot::Sender<Result<String, AppError>>,
}

fn market_executor() -> (
    LatestCheck,
    mpsc::UnboundedReceiver<MarketStarted>,
    oneshot::Sender<()>,
) {
    let (started, requests) = mpsc::unbounded_channel();
    let (resource, retained) = oneshot::channel();
    let retained = Arc::new(retained);
    let latest: LatestCheck = Arc::new(move |coordinate| {
        let (finish, result) = oneshot::channel();
        started.send(MarketStarted { coordinate, finish }).unwrap();
        let retained = Arc::clone(&retained);
        Box::pin(async move {
            let _retained = retained;
            result.await.unwrap()
        })
    });
    (latest, requests, resource)
}

fn records(entries: &[(&str, MarketplaceSource)]) -> Records {
    let mut records = Records::default();
    for (name, source) in entries {
        let coordinate =
            Coordinate::from_canonical_for(*source, &format!("@owner/{name}")).unwrap();
        records.skills.insert(
            (*name).into(),
            Installation::fixture(name, coordinate, "1.0.0"),
        );
    }
    records
}

fn mixed_records() -> Records {
    records(&[
        ("a", MarketplaceSource::Clawhub),
        ("b", MarketplaceSource::Skillhub),
        ("c", MarketplaceSource::Clawhub),
        ("d", MarketplaceSource::Skillhub),
    ])
}

#[tokio::test]
async fn ready_and_uncheckable_git_leave_each_marketplace_its_own_remainder_after_selection() {
    for selected in [None, Some(BTreeSet::from(["c".into(), "d".into()]))] {
        let (git, mut requests, resource) = executor();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let latest: LatestCheck = {
            let seen = Arc::clone(&seen);
            Arc::new(move |coordinate| {
                seen.lock().unwrap().push(coordinate.slug);
                Box::pin(async { Ok("2.0.0".into()) })
            })
        };
        let mut input = prepared(vec![
            PreparedSource::Ready(Box::new(outcome("cache", UpdateSourceStatus::Cached))),
            PreparedSource::Pending("git"),
        ]);
        input.skills = outcome("unsupported", UpdateSourceStatus::Skipped).skills;
        input.marketplace = mixed_records();
        input.selected = selected.clone();
        let before = crate::time::now_ms();
        let mut check = Box::pin(run(
            input,
            SchedulingLimits {
                max_sources: 2,
                ..limits()
            },
            git,
            latest,
        ));
        assert!(futures::poll!(&mut check).is_pending());
        complete(requests.try_recv().unwrap(), UpdateSourceStatus::Ok);
        let report = check.await;
        assert!(resource.is_closed());
        assert_eq!(
            *seen.lock().unwrap(),
            if selected.is_some() {
                vec!["c", "d"]
            } else {
                vec!["a", "b"]
            }
        );
        assert_eq!(report.cached_source_count, 1);
        assert_eq!(
            report.skipped_source_count,
            if selected.is_some() { 0 } else { 2 }
        );
        assert_eq!(
            report.warnings,
            ["completed:git"],
            "Marketplace skips do not add a Git limit warning"
        );
        assert_eq!(report.checked_at_epoch_ms, 100);
        let success = report.last_success_at_epoch_ms.unwrap();
        assert!((before..=crate::time::now_ms()).contains(&success));
        assert!(report.sources[2..].iter().all(|s| !s.cached));
        assert_eq!(
            report
                .skills
                .iter()
                .filter(|s| s.state == UpdateState::Update)
                .count(),
            2
        );
    }
}

#[tokio::test]
async fn git_pending_reserves_budget_even_when_skipped_or_failed_and_warnings_count_only_git() {
    let (git, mut requests, resource) = executor();
    let mut input = prepared(vec![
        PreparedSource::Pending("git-a"),
        PreparedSource::Pending("git-b"),
    ]);
    input.marketplace = mixed_records();
    let mut check = Box::pin(run(
        input,
        SchedulingLimits {
            max_sources: 1,
            ..limits()
        },
        git,
        no_marketplace(),
    ));
    assert!(futures::poll!(&mut check).is_pending());
    complete(requests.try_recv().unwrap(), UpdateSourceStatus::Error);
    let report = check.await;
    assert!(resource.is_closed());
    assert!(requests.try_recv().is_err());
    assert_eq!(report.skipped_source_count, 5);
    assert_eq!(report.cached_source_count, 0);
    assert_eq!(report.last_success_at_epoch_ms, None);
    assert_eq!(
        report.warnings,
        [
            "skipped:git-b:1",
            "completed:git-a",
            "本次检查达到来源上限（1 个），有 1 个来源尚未检查。",
        ]
    );
}

#[tokio::test]
async fn mixed_checks_share_slots_and_release_git_resources_while_marketplace_is_pending() {
    let (git, mut git_requests, git_resource) = executor();
    let (latest, mut market_requests, market_resource) = market_executor();
    let mut input = prepared(vec![PreparedSource::Pending("git")]);
    input.marketplace = records(&[
        ("a", MarketplaceSource::Clawhub),
        ("b", MarketplaceSource::Skillhub),
    ]);
    let mut check = Box::pin(run(
        input,
        SchedulingLimits {
            concurrency: 1,
            ..limits()
        },
        git,
        latest,
    ));
    assert!(futures::poll!(&mut check).is_pending());
    let git = git_requests.try_recv().unwrap();
    assert!(market_requests.try_recv().is_err());
    complete(git, UpdateSourceStatus::Ok);
    let first = futures::future::poll_fn(|cx| {
        assert!(check.as_mut().poll(cx).is_pending());
        market_requests.poll_recv(cx)
    })
    .await
    .unwrap();
    assert!(
        git_resource.is_closed(),
        "Git's owner must not survive until Marketplace finishes"
    );
    assert_eq!(first.coordinate.source, MarketplaceSource::Clawhub);
    assert!(market_requests.try_recv().is_err());
    let failure = AppError::clawhub_unavailable("offline");
    first.finish.send(Err(failure.clone())).unwrap();
    let next = futures::future::poll_fn(|cx| {
        assert!(check.as_mut().poll(cx).is_pending());
        market_requests.poll_recv(cx)
    })
    .await
    .unwrap();
    assert_eq!(next.coordinate.source, MarketplaceSource::Skillhub);
    next.finish.send(Ok("1.0.0".into())).unwrap();
    let report = check.await;
    assert!(market_resource.is_closed());
    let failed = report.skills.iter().find(|s| s.name == "a").unwrap();
    assert_eq!(failed.error, Some(failure));
    assert_eq!(failed.state, UpdateState::Error);
    assert_eq!(
        report.skills.iter().find(|s| s.name == "b").unwrap().state,
        UpdateState::Current
    );
}

#[tokio::test]
async fn report_keeps_marketplace_completion_order_after_sorted_git_sources() {
    let (git, mut git_requests, _) = executor();
    let (latest, mut market_requests, _) = market_executor();
    let mut cached = outcome("z/cache", UpdateSourceStatus::Cached);
    cached.warnings = vec!["repeat".into(), "repeat".into()];
    let mut input = prepared(vec![
        PreparedSource::Ready(Box::new(cached)),
        PreparedSource::Pending("git"),
    ]);
    input.marketplace = records(&[
        ("a", MarketplaceSource::Clawhub),
        ("b", MarketplaceSource::Skillhub),
    ]);
    let mut check = Box::pin(run(
        input,
        SchedulingLimits {
            concurrency: 3,
            ..limits()
        },
        git,
        latest,
    ));
    assert!(futures::poll!(&mut check).is_pending());
    let a = market_requests.try_recv().unwrap();
    let b = market_requests.try_recv().unwrap();
    assert_eq!((&*a.coordinate.slug, &*b.coordinate.slug), ("a", "b"));
    b.finish.send(Ok("2.0.0".into())).unwrap();
    assert!(futures::poll!(&mut check).is_pending());
    complete(git_requests.try_recv().unwrap(), UpdateSourceStatus::Ok);
    assert!(futures::poll!(&mut check).is_pending());
    a.finish.send(Ok("1.0.0".into())).unwrap();
    let report = check.await;
    assert_eq!(
        report
            .sources
            .iter()
            .map(|s| s.source.as_str())
            .collect::<Vec<_>>(),
        ["git", "z/cache", "@owner/b", "@owner/a"]
    );
    assert_eq!(
        report
            .skills
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "git", "z/cache"]
    );
    assert_eq!(report.warnings, ["repeat", "completed:git"]);
    assert_eq!(report.cached_source_count, 1);
    assert_eq!(report.skipped_source_count, 0);
    assert_eq!(
        report.last_success_at_epoch_ms,
        report
            .sources
            .iter()
            .filter_map(|s| s.last_success_at_epoch_ms)
            .max()
    );
}

#[tokio::test]
async fn dropping_a_mixed_attempt_releases_active_requests_waiters_and_both_adapters() {
    let (git, mut git_requests, git_resource) = executor();
    let (latest, mut market_requests, market_resource) = market_executor();
    let mut input = prepared(vec![PreparedSource::Pending("git")]);
    input.marketplace = mixed_records();
    let mut check = Box::pin(run(input, limits(), git, latest));
    assert!(futures::poll!(&mut check).is_pending());
    let git = git_requests.try_recv().unwrap();
    let market = market_requests.try_recv().unwrap();
    assert!(
        market_requests.try_recv().is_err(),
        "one shared permit remains for Marketplace"
    );
    drop(check);
    assert!(git.finish.is_closed());
    assert!(market.finish.is_closed());
    assert!(git_resource.is_closed());
    assert!(market_resource.is_closed());
    assert!(market_requests.try_recv().is_err());
}

#[tokio::test]
async fn queued_marketplace_work_shares_the_deadline_and_keeps_its_timeout_mapping() {
    let (git, mut git_requests, git_resource) = executor();
    let (latest, mut market_requests, market_resource) = market_executor();
    let mut input = prepared(vec![PreparedSource::Pending("git")]);
    input.marketplace = mixed_records();
    let mut check = Box::pin(run(
        input,
        SchedulingLimits {
            concurrency: 1,
            deadline_ms: 40,
            ..limits()
        },
        git,
        latest,
    ));
    assert!(futures::poll!(&mut check).is_pending());
    let git = git_requests.try_recv().unwrap();
    assert!(market_requests.try_recv().is_err());
    let report = tokio::time::timeout(Duration::from_secs(1), check)
        .await
        .unwrap();
    assert!(git.finish.is_closed());
    assert!(git_resource.is_closed());
    assert!(market_resource.is_closed());
    while let Ok(started) = market_requests.try_recv() {
        // timeout_at can poll an immediately ready permit after expiry; any
        // provider future it creates must still be dropped before returning.
        assert!(started.finish.is_closed());
    }
    assert_eq!(report.skills.len(), 5);
    for skill in report.skills.iter().filter(|s| s.name != "git") {
        assert_eq!(skill.state, UpdateState::Error);
        assert_eq!(
            skill.error,
            Some(AppError::marketplace_unavailable("检查更新超时"))
        );
    }
    assert_eq!(report.skipped_source_count, 0);
}

#[tokio::test]
async fn zero_deadline_and_concurrency_preserve_each_paths_timeout_and_release_resources() {
    let (git, mut git_requests, git_resource) = executor();
    let (latest, mut market_requests, market_resource) = market_executor();
    let mut input = prepared(vec![PreparedSource::Pending("git")]);
    input.marketplace = mixed_records();
    let report = run(
        input,
        SchedulingLimits {
            concurrency: 0,
            deadline_ms: 0,
            ..limits()
        },
        git,
        latest,
    )
    .await;
    assert!(git_resource.is_closed());
    assert!(market_resource.is_closed());
    assert_eq!(report.skills.len(), 5);
    assert!(report.skills.iter().all(|s| s.state == UpdateState::Error));
    assert!(git_requests.try_recv().unwrap().finish.is_closed());
    while let Ok(started) = market_requests.try_recv() {
        assert!(started.finish.is_closed());
    }
}

#[test]
fn zero_budget_and_empty_selection_never_call_marketplace() {
    for selected in [None, Some(BTreeSet::new())] {
        let (git, _, resource) = executor();
        let mut input = prepared(vec![PreparedSource::Ready(Box::new(outcome(
            "cache",
            UpdateSourceStatus::Cached,
        )))]);
        input.marketplace = mixed_records();
        input.selected = selected.clone();
        let report = futures::executor::block_on(run(
            input,
            SchedulingLimits {
                max_sources: 0,
                ..limits()
            },
            git,
            no_marketplace(),
        ));
        assert!(resource.is_closed());
        assert_eq!(report.cached_source_count, 1);
        assert_eq!(
            report.skipped_source_count,
            if selected.is_some() { 0 } else { 4 }
        );
        assert_eq!(report.warnings, Vec::<String>::new());
    }
}

#[tokio::test]
async fn clawhub_checks_compare_resolved_references_and_preserve_provider_errors() {
    const COMMIT: &str = "b4416dddac9b6a0cc5412136e6dbf8f07ffdb31c";
    for (result, state) in [
        (Ok(COMMIT.to_string()), UpdateState::Current),
        (
            Ok("0000000000000000000000000000000000000000".into()),
            UpdateState::Update,
        ),
        (
            Err(AppError::clawhub_unavailable("offline")),
            UpdateState::Error,
        ),
    ] {
        let (git, _, _) = executor();
        let mut input = prepared(vec![]);
        input.marketplace = records(&[("a", MarketplaceSource::Clawhub)]);
        input.marketplace.skills.get_mut("a").unwrap().version = COMMIT.into();
        let latest: LatestCheck = Arc::new(move |coordinate| {
            assert_eq!(coordinate.source, MarketplaceSource::Clawhub);
            let result = result.clone();
            Box::pin(async move { result })
        });
        let report = run(input, limits(), git, latest).await;
        let skill = &report.skills[0];
        assert_eq!(skill.state, state);
        assert_eq!(skill.lock_hash.as_deref(), Some(COMMIT));
        assert!(skill.note.as_deref().unwrap().contains("ClawHub"));
        if state == UpdateState::Error {
            assert_eq!(skill.error, Some(AppError::clawhub_unavailable("offline")));
            assert!(skill.remote_hash.is_none());
        }
    }
}
