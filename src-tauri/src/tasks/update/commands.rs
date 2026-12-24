//! Command projection shares the source representation used by execution.
use crate::tr;
use super::{ExecutionPlan, UpdateItem, UpdatePlan, UpdateSkip, UpdateTarget};
use crate::cli::{
    CliRuntime,
    commands::display_command,
    preview::{CliCommandEntry, CliCommandPreview, CommandPlan},
};
use crate::scope_layout::ScopeLayout;

pub(crate) fn project_update_commands(
    layout: &ScopeLayout,
    runtime: Option<&CliRuntime>,
    items: &[UpdateItem],
    skipped: &[UpdateSkip],
) -> CliCommandPreview {
    let entries = items
        .iter()
        .map(|item| {
            let target = item.prepared_target.as_ref();
            if let Some(reference_label) =
                target.and_then(UpdateTarget::clawhub_reference_label)
            {
                return CliCommandEntry {
                    name: item.name.clone(),
                    command: None,
                    reason: Some(tr!(
                        "task.update.commands.clawhub_native",
                        reference = reference_label
                    )),
                };
            }
            if target.is_some_and(UpdateTarget::uses_native) {
                let version = target
                    .and_then(UpdateTarget::skillhub_version)
                    .unwrap_or_default();
                return CliCommandEntry {
                    name: item.name.clone(),
                    command: None,
                    reason: Some(tr!(
                        "task.update.commands.skillhub_prestaged",
                        version = version
                    )),
                };
            }
            CliCommandEntry {
                name: item.name.clone(),
                command: Some(display_command(
                    &item
                        .prepared_target
                        .as_ref()
                        .and_then(UpdateTarget::independent_command)
                        .unwrap_or_else(|| {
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
        .chain(skipped.iter().map(|skip| CliCommandEntry {
            name: skip.name.clone(),
            command: None,
            reason: Some(skip.error.message.clone()),
        }))
        .collect();
    let mut preview = CliCommandPreview::new(layout_scope(layout), "update", entries);
    preview.marketplace_cli_required = skipped
        .iter()
        .any(|s| s.error.code == crate::error::ErrorCode::MarketplaceCliUnavailable);
    preview.marketplace_versions = items
        .iter()
        .filter_map(|item| {
            let target = item.prepared_target.as_ref()?;
            target
                .skillhub_version()
                .map(|version| (item.name.clone(), version.to_string()))
                .or_else(|| {
                    target
                        .clawhub_reference_label()
                        .map(|label| (item.name.clone(), label))
                })
        })
        .collect();
    preview
}

fn layout_scope(layout: &ScopeLayout) -> &crate::scope::ScopeId {
    &layout.scope
}

impl CommandPlan for UpdatePlan {
    fn needs_cli(&self) -> bool {
        UpdatePlan::needs_cli(self)
    }

    fn command_preview(
        &self,
        layout: &ScopeLayout,
        runtime: Option<&CliRuntime>,
    ) -> CliCommandPreview {
        project_update_commands(layout, runtime, &self.items, &self.skipped)
    }
}

impl CommandPlan for ExecutionPlan {
    fn needs_cli(&self) -> bool {
        self.items.iter().any(|item| item.target.is_git())
    }

    fn command_preview(
        &self,
        layout: &ScopeLayout,
        runtime: Option<&CliRuntime>,
    ) -> CliCommandPreview {
        let items: Vec<UpdateItem> = self.items.iter().map(|item| item.item.clone()).collect();
        project_update_commands(layout, runtime, &items, &self.skipped)
    }
}
