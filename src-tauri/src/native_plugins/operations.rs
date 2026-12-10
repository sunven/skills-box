use super::{
    hosts::{CommandResult, Observation},
    model::*,
};
use crate::tr;

pub fn outcome(
    preview: Preview,
    before: &Observation,
    after: Result<Observation, String>,
    output: Result<CommandResult, String>,
) -> Outcome {
    let executed = true;
    let command_succeeded = output.as_ref().ok().map(|o| o.success);
    let error = output.as_ref().err().cloned().or_else(|| {
        output
            .as_ref()
            .ok()
            .filter(|o| !o.response_accepted)
            .map(|o| o.diagnostic.clone())
    });
    match after {
        Err(e) => Outcome {
            status: "unconfirmed".into(),
            message: tr!("native.operations.verification_failed", error = e),
            executed,
            command_succeeded,
            verification: "unknown".into(),
            snapshot: None,
            preview,
        },
        Ok(after) => {
            if let Some(reason) = after
                .snapshot
                .capabilities
                .iter()
                .find(|c| c.action == preview.request.action)
                .and_then(|c| c.blocked_reason.as_ref())
            {
                return Outcome {
                    status: "unconfirmed".into(),
                    message: tr!("native.operations.result_unconfirmed", reason = reason),
                    executed,
                    command_succeeded,
                    verification: "unknown".into(),
                    snapshot: Some(after.snapshot),
                    preview,
                };
            }
            let verified = after
                .snapshot
                .capabilities
                .iter()
                .any(|c| c.action == preview.request.action && c.blocked_reason.is_none())
                && output.as_ref().is_ok_and(|o| {
                    o.response_accepted && before.verify(&preview.request, &after, o)
                });
            let changed = before.snapshot.fingerprint != after.snapshot.fingerprint;
            let needs_host = error.as_ref().is_some_and(|e| {
                let e = e.to_lowercase();
                [
                    "approval",
                    "authentication",
                    "credential",
                    "trust",
                    "permission",
                    "command_source_refused",
                    "headers_helper_refused",
                    "not an interactive terminal",
                ]
                .iter()
                .any(|w| e.contains(w))
            });
            let status = if verified {
                "succeeded"
            } else if changed {
                "partial"
            } else if needs_host {
                "needs_host"
            } else if command_succeeded == Some(false) {
                "failed"
            } else {
                "unconfirmed"
            };
            let message = if verified {
                tr!("native.operations.completed")
            } else {
                let prefix = if needs_host {
                    tr!("native.operations.prefix_needs_host")
                } else {
                    tr!("native.operations.prefix_unverified")
                };
                let detail = if needs_host {
                    String::new()
                } else {
                    error.unwrap_or_default()
                };
                tr!(
                    "native.operations.unverified_message",
                    prefix = prefix,
                    detail = detail
                )
            };
            Outcome {
                status: status.into(),
                message,
                executed,
                command_succeeded,
                verification: if verified { "verified" } else { "observed" }.into(),
                snapshot: Some(after.snapshot),
                preview,
            }
        }
    }
}
