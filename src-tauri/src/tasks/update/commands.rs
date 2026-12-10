//! Command projection shares the source representation used by execution.
use crate::tr;
use super::{ExecutionPlan, UpdatePlan};
use crate::cli::{
    CliRuntime,
    commands::display_command,
    preview::{CliCommandEntry, CliCommandPreview, CommandPlan},
};
use crate::scope_layout::ScopeLayout;

fn update_preview(
    layout: &ScopeLayout,
    runtime: Option<&CliRuntime>,
    plan: &UpdatePlan,
) -> CliCommandPreview {
    let entries = plan
        .items
        .iter()
        .map(|item| {
            if let Some(plan) = item.clawhub() {
                return CliCommandEntry {
                    name: item.name.clone(),
                    command: None,
                    reason: Some(tr!(
                        "task.update.commands.clawhub_native",
                        reference = plan.reference_label()
                    )),
                };
            }
            if let Some(plan) = item.skillhub().filter(|plan| plan.prestaged) {
                return CliCommandEntry {
                    name: item.name.clone(),
                    command: None,
                    reason: Some(tr!(
                        "task.update.commands.skillhub_prestaged",
                        version = &plan.detail.summary.version
                    )),
                };
            }
            CliCommandEntry {
                name: item.name.clone(),
                command: Some(display_command(
                    &item.skillhub().map(|p| p.command()).unwrap_or_else(|| {
                        item.command(
                            layout,
                            runtime.expect("executable update runtime"),
                            crate::timeouts::WRITE_TIMEOUT,
                        )
                    }),
                )),
                reason: None,
            }
        })
        .chain(plan.skipped.iter().map(|skip| CliCommandEntry {
            name: skip.name.clone(),
            command: None,
            reason: Some(skip.error.message.clone()),
        }))
        .collect();
    let mut preview = CliCommandPreview::new(&layout.scope, "update", entries);
    preview.marketplace_cli_required = plan
        .skipped
        .iter()
        .any(|s| s.error.code == crate::error::ErrorCode::MarketplaceCliUnavailable);
    preview.marketplace_versions = plan
        .items
        .iter()
        .filter_map(|i| {
            i.skillhub()
                .map(|p| (i.name.clone(), p.detail.summary.version.clone()))
                .or_else(|| i.clawhub().map(|p| (i.name.clone(), p.reference_label())))
        })
        .collect();
    preview
}
impl CommandPlan for UpdatePlan {
    fn needs_cli(&self) -> bool {
        self.items.iter().any(super::UpdateItem::is_git)
    }
    fn command_preview(
        &self,
        layout: &ScopeLayout,
        runtime: Option<&CliRuntime>,
    ) -> CliCommandPreview {
        update_preview(layout, runtime, self)
    }
}

impl CommandPlan for ExecutionPlan {
    fn needs_cli(&self) -> bool {
        self.0.needs_cli()
    }
    fn command_preview(
        &self,
        layout: &ScopeLayout,
        runtime: Option<&CliRuntime>,
    ) -> CliCommandPreview {
        self.0.command_preview(layout, runtime)
    }
}
