//! Serial unattended updates over already-enabled policies.
//!
//! The coordinator is intentionally not a mutation task itself: every skill is
//! executed through the existing single-skill update task, which owns the
//! writer, backup, verification, baseline and exit protection. The coordinator
//! only prepares pinned previews, starts one strict task at a time and records
//! the run summary.

use crate::tr;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::mpsc;

use crate::cli::preview::CliCommandRequest;
use crate::error::ErrorCode;
use crate::read_model::ReadModel;
use crate::scope::ScopeId;
use crate::skill_auto_update::{
    Authorization, RunEntry, RunSummary, RunTarget, Service,
};
use crate::tasks::{
    EventSink, TaskEvent, TaskManager, TaskPhase, TaskSkillStatus,
};

const RUN_TIMEOUT: Duration = Duration::from_secs(16 * 60);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoUpdateRun {
    pub summary: RunSummary,
    pub warnings: Vec<String>,
}

/// `None` means the run was deferred before any skill was processed. The
/// deferred attempt is recorded in the policy state instead of replacing the
/// last completed run summary.
pub async fn run(
    tasks: TaskManager,
    read_model: Arc<ReadModel>,
    policies: Arc<Service>,
    scope: ScopeId,
    candidate_ids: Vec<String>,
) -> Result<Option<AutoUpdateRun>, crate::error::AppError> {
    if !scope.is_global() {
        return Err(crate::error::AppError::auto_update_ineligible(tr!("auto_update.global_only")));
    }
    if candidate_ids.is_empty() {
        return Ok(None);
    }
    if tasks.active_mutation().is_some() {
        policies.record_deferred(&scope, "task_busy")?;
        return Ok(None);
    }

    let candidates: HashSet<String> = candidate_ids.into_iter().collect();
    let matched = policies.matched_policies(&scope)?;
    let mut targets: Vec<_> = matched
        .into_iter()
        .filter(|matched| candidates.contains(&matched.skill_id))
        .collect();
    if targets.is_empty() {
        return Ok(None);
    }
    targets.sort_by(|left, right| left.skill_name.cmp(&right.skill_name));
    let policy_identities: HashMap<String, crate::skill_auto_update::PolicyIdentity> = targets
        .iter()
        .map(|target| {
            (
                target.skill_id.clone(),
                crate::skill_auto_update::identity_of(&target.policy),
            )
        })
        .collect();

    let started_at = crate::time::now_ms();
    let mut entries = Vec::new();
    for target in targets {
        if !policies.is_enabled(&target.policy) {
            entries.push(skipped(&target.skill_id, &target.skill_name, "policy_disabled"));
            continue;
        }
        if tasks.active_mutation().is_some() {
            entries.push(skipped(&target.skill_id, &target.skill_name, "task_busy"));
            break;
        }
        let detail = match read_model.detail(&scope, &target.skill_id) {
            Ok(detail) => detail,
            Err(_) => {
                entries.push(skipped(
                    &target.skill_id,
                    &target.skill_name,
                    "detail_unavailable",
                ));
                continue;
            }
        };
        if let Some(reason) =
            crate::skill_auto_update::runtime_blockers(&detail).first()
        {
            entries.push(skipped(&target.skill_id, &target.skill_name, reason));
            continue;
        }

        let command = match tasks
            .preview_cli_commands(
                scope.clone(),
                CliCommandRequest::Update {
                    skills: vec![target.skill_id.clone()],
                },
            )
            .await
        {
            Ok(command) => command,
            Err(_) => {
                entries.push(skipped(
                    &target.skill_id,
                    &target.skill_name,
                    "preview_failed",
                ));
                continue;
            }
        };
        let changes = match tasks
            .preview_update_changes(scope.clone(), target.skill_id.clone(), command.id)
            .await
        {
            Ok(changes) => changes,
            Err(_) => {
                entries.push(skipped(
                    &target.skill_id,
                    &target.skill_name,
                    "preview_failed",
                ));
                continue;
            }
        };
        if changes.files.is_empty() {
            entries.push(skipped(&target.skill_id, &target.skill_name, "no_update"));
            continue;
        }

        let target_evidence = RunTarget {
            kind: changes.evidence.kind.clone(),
            value: changes.evidence.label.clone(),
        };
        let command_text = changes
            .command_preview
            .entries
            .iter()
            .find_map(|entry| entry.command.clone());
        let (sender, mut receiver) = mpsc::unbounded_channel::<TaskEvent>();
        let sink: EventSink = Arc::new(move |event| {
            let _ = sender.send(event);
        });
        let task = tasks
            .start_auto_update_skill(
                scope.clone(),
                target.skill_id.clone(),
                changes.command_preview.id,
                changes.id,
                Authorization {
                    service: Arc::clone(&policies),
                    identity: crate::skill_auto_update::identity_of(&target.policy),
                },
                sink,
            )
            .await;
        let task_id = match task {
            Ok(task_id) => task_id,
            Err(error) if error.code == ErrorCode::TaskBusy => {
                entries.push(skipped(&target.skill_id, &target.skill_name, "task_busy"));
                break;
            }
            Err(_) => {
                entries.push(RunEntry {
                    skill_id: target.skill_id,
                    skill_name: target.skill_name,
                    state: "failed".to_string(),
                    reason: Some("start_failed".to_string()),
                    target: Some(target_evidence),
                    command: command_text,
                    backup_path: None,
                    log_path: None,
                });
                continue;
            }
        };

        let final_event = tokio::time::timeout(RUN_TIMEOUT, wait_terminal(&mut receiver))
            .await
            .ok()
            .flatten();
        let Some(event) = final_event else {
            let _ = tasks.cancel_task(&task_id);
            entries.push(RunEntry {
                skill_id: target.skill_id,
                skill_name: target.skill_name,
                state: "failed".to_string(),
                reason: Some("no_terminal_event".to_string()),
                target: Some(target_evidence),
                command: command_text,
                backup_path: None,
                log_path: None,
            });
            break;
        };

        entries.push(entry_from_event(
            &target.skill_id,
            &target.skill_name,
            target_evidence,
            command_text,
            event,
        ));
    }

    let summary = summarize(started_at, entries);
    let results: Vec<_> = summary
        .entries
        .iter()
        .filter_map(|entry| {
            policy_identities
                .get(&entry.skill_id)
                .map(|identity| (identity.clone(), entry.state.as_str()))
        })
        .collect();
    let mut warnings = Vec::new();
    if let Err(error) = policies.record_run(&scope, summary.clone(), &results) {
        warnings.push(error.message);
    }
    Ok(Some(AutoUpdateRun { summary, warnings }))
}

async fn wait_terminal(receiver: &mut mpsc::UnboundedReceiver<TaskEvent>) -> Option<TaskEvent> {
    while let Some(event) = receiver.recv().await {
        if event.phase.is_final() {
            return Some(event);
        }
    }
    None
}

fn entry_from_event(
    skill_id: &str,
    skill_name: &str,
    target: RunTarget,
    command: Option<String>,
    event: TaskEvent,
) -> RunEntry {
    let TaskEvent {
        phase,
        result,
        error,
        ..
    } = event;
    if phase == TaskPhase::Cancelled {
        return RunEntry {
            skill_id: skill_id.to_string(),
            skill_name: skill_name.to_string(),
            state: "skipped".to_string(),
            reason: Some("cancelled".to_string()),
            target: Some(target),
            command,
            backup_path: None,
            log_path: result.and_then(|result| result.log_path),
        };
    }
    if phase == TaskPhase::Failed {
        return RunEntry {
            skill_id: skill_id.to_string(),
            skill_name: skill_name.to_string(),
            state: "failed".to_string(),
            reason: error.map(|error| error.code.as_str().to_string()),
            target: Some(target),
            command,
            backup_path: None,
            log_path: result.and_then(|result| result.log_path),
        };
    }
    let Some(result) = result else {
        return RunEntry {
            skill_id: skill_id.to_string(),
            skill_name: skill_name.to_string(),
            state: "failed".to_string(),
            reason: Some("missing_result".to_string()),
            target: Some(target),
            command,
            backup_path: None,
            log_path: None,
        };
    };
    let skill = result
        .skills
        .iter()
        .find(|skill| skill.name == skill_name || skill.name == skill_id);
    let backup = skill
        .and_then(|skill| skill.backup_path.clone())
        .or(result.backup_path);
    let log = result.log_path;
    match skill.map(|skill| skill.status) {
        Some(TaskSkillStatus::Updated) => RunEntry {
            skill_id: skill_id.to_string(),
            skill_name: skill_name.to_string(),
            state: "updated".to_string(),
            reason: None,
            target: Some(target),
            command,
            backup_path: backup,
            log_path: log,
        },
        Some(TaskSkillStatus::Skipped) => RunEntry {
            skill_id: skill_id.to_string(),
            skill_name: skill_name.to_string(),
            state: "skipped".to_string(),
            reason: skill
                .and_then(|skill| skill.error.as_ref())
                .map(|error| match error.code {
                    ErrorCode::AutoUpdatePolicyChanged => "policy_disabled".to_string(),
                    code => code.as_str().to_string(),
                })
                .or_else(|| Some("skipped".to_string())),
            target: Some(target),
            command,
            backup_path: backup,
            log_path: log,
        },
        Some(TaskSkillStatus::Failed)
        | Some(TaskSkillStatus::Installed)
        | Some(TaskSkillStatus::Removed)
        | None => RunEntry {
            skill_id: skill_id.to_string(),
            skill_name: skill_name.to_string(),
            state: "failed".to_string(),
            reason: skill
                .and_then(|skill| skill.error.as_ref())
                .map(|error| error.code.as_str().to_string())
                .or_else(|| Some("execution_failed".to_string())),
            target: Some(target),
            command,
            backup_path: backup,
            log_path: log,
        },
    }
}

fn skipped(skill_id: &str, skill_name: &str, reason: &str) -> RunEntry {
    RunEntry {
        skill_id: skill_id.to_string(),
        skill_name: skill_name.to_string(),
        state: "skipped".to_string(),
        reason: Some(reason.to_string()),
        target: None,
        command: None,
        backup_path: None,
        log_path: None,
    }
}

fn summarize(started_at: u64, entries: Vec<RunEntry>) -> RunSummary {
    let failed = entries
        .iter()
        .filter(|entry| entry.state == "failed")
        .count();
    let attempted = entries
        .iter()
        .filter(|entry| entry.state != "skipped")
        .count();
    let outcome = if failed == 0 {
        "ok"
    } else if failed >= attempted {
        "failed"
    } else {
        "partial"
    };
    RunSummary {
        started_at_epoch_ms: started_at,
        finished_at_epoch_ms: crate::time::now_ms(),
        outcome: outcome.to_string(),
        entries,
    }
}
