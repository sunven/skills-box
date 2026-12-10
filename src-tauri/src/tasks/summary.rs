//! Shared per-skill outcome roll-up for install / update / uninstall.
//!
//! The three mutations differ only in which [`TaskSkillStatus`] counts as a
//! success and in their user-facing wording. Keeping one implementation here
//! guarantees that the overall state and summary sentence can never drift
//! apart between the actions.

use super::manager::{TaskAction, TaskOverall, TaskSkillResult, TaskSkillStatus};
use crate::tr;

/// Number of successful rows and of everything else.
pub fn counts(results: &[TaskSkillResult], success: TaskSkillStatus) -> (usize, usize) {
    let succeeded = results
        .iter()
        .filter(|result| result.status == success)
        .count();
    (succeeded, results.len().saturating_sub(succeeded))
}

/// Roll per-skill rows up into the task-level outcome. An empty result set is
/// a failure, never a vacuous success.
pub fn overall_for(results: &[TaskSkillResult], success: TaskSkillStatus) -> TaskOverall {
    let (succeeded, _) = counts(results, success);
    if results.is_empty() {
        TaskOverall::Failed
    } else if succeeded == results.len() {
        TaskOverall::Success
    } else if succeeded > 0 {
        TaskOverall::Partial
    } else {
        TaskOverall::Failed
    }
}

/// One summary sentence per action and overall state. Uninstall keeps its
/// single-skill wording; install/update use the per-skill counts.
pub fn message(action: TaskAction, overall: TaskOverall, results: &[TaskSkillResult]) -> String {
    let success = match action {
        TaskAction::Install => TaskSkillStatus::Installed,
        TaskAction::Update => TaskSkillStatus::Updated,
        TaskAction::Uninstall => TaskSkillStatus::Removed,
        TaskAction::Preview | TaskAction::Batch => TaskSkillStatus::Installed,
    };
    let (succeeded, unfinished) = counts(results, success);
    let name = results
        .first()
        .map(|result| result.name.as_str())
        .unwrap_or("");
    match action {
        TaskAction::Install => match overall {
            TaskOverall::Success => tr!("task.summary.install_done", succeeded = succeeded),
            TaskOverall::Partial => {
                tr!("task.summary.install_partial", succeeded = succeeded, unfinished = unfinished)
            }
            TaskOverall::Failed => tr!("task.summary.install_failed", unfinished = unfinished),
            TaskOverall::Cancelled => tr!("task.summary.install_cancelled"),
        },
        TaskAction::Update => match overall {
            TaskOverall::Success => tr!("task.summary.update_done", succeeded = succeeded),
            TaskOverall::Partial => {
                tr!("task.summary.update_partial", succeeded = succeeded, unfinished = unfinished)
            }
            TaskOverall::Failed => tr!("task.summary.update_failed", unfinished = unfinished),
            TaskOverall::Cancelled => tr!("task.summary.update_cancelled", succeeded = succeeded),
        },
        TaskAction::Uninstall => match overall {
            TaskOverall::Success => tr!("task.summary.uninstall_done", name = &name),
            TaskOverall::Partial => tr!("task.summary.uninstall_partial", name = &name),
            TaskOverall::Failed => {
                tr!("task.summary.uninstall_incomplete", name = &name)
            }
            TaskOverall::Cancelled => tr!("task.summary.uninstall_cancelled"),
        },
        TaskAction::Batch => tr!("task.summary.batch_done"),
        TaskAction::Preview => match overall {
            TaskOverall::Success => tr!("task.summary.preview_done"),
            TaskOverall::Partial => tr!("task.summary.preview_partial"),
            TaskOverall::Failed => tr!("task.summary.preview_failed"),
            TaskOverall::Cancelled => tr!("task.summary.preview_cancelled"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, status: TaskSkillStatus) -> TaskSkillResult {
        TaskSkillResult {
            name: name.to_string(),
            status,
            error: None,
            backup_path: None,
        }
    }

    #[test]
    fn overall_rolls_up_per_action_and_never_treats_empty_as_success() {
        assert_eq!(
            overall_for(&[], TaskSkillStatus::Installed),
            TaskOverall::Failed
        );
        assert_eq!(
            overall_for(
                &[row("a", TaskSkillStatus::Installed)],
                TaskSkillStatus::Installed
            ),
            TaskOverall::Success
        );
        assert_eq!(
            overall_for(
                &[
                    row("a", TaskSkillStatus::Installed),
                    row("b", TaskSkillStatus::Failed)
                ],
                TaskSkillStatus::Installed
            ),
            TaskOverall::Partial
        );
        assert_eq!(
            overall_for(
                &[row("a", TaskSkillStatus::Failed)],
                TaskSkillStatus::Installed
            ),
            TaskOverall::Failed
        );
        assert_eq!(
            overall_for(
                &[row("a", TaskSkillStatus::Updated)],
                TaskSkillStatus::Updated
            ),
            TaskOverall::Success
        );
        assert_eq!(
            overall_for(
                &[row("a", TaskSkillStatus::Removed)],
                TaskSkillStatus::Removed
            ),
            TaskOverall::Success
        );
    }

    #[test]
    fn messages_keep_the_action_wording_and_counts() {
        let installed = vec![
            row("a", TaskSkillStatus::Installed),
            row("b", TaskSkillStatus::Failed),
        ];
        assert_eq!(
            message(TaskAction::Install, TaskOverall::Partial, &installed),
            "部分安装完成：1 个成功，1 个未完成。"
        );
        let updated = vec![row("a", TaskSkillStatus::Updated)];
        assert_eq!(
            message(TaskAction::Update, TaskOverall::Success, &updated),
            "更新完成：1 个 skill 已更新。"
        );
        let removed = vec![row("alpha", TaskSkillStatus::Removed)];
        assert_eq!(
            message(TaskAction::Uninstall, TaskOverall::Success, &removed),
            "已彻底卸载「alpha」。"
        );
    }
}
