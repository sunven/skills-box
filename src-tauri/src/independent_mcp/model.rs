use super::{Change, Host, Snapshot};
use crate::native_plugins::{Context, ResolvedContext};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub host: Host,
    pub context: ResolvedContext,
    pub snapshot: Snapshot,
    pub cli_available: bool,
    pub cli_error: Option<String>,
    pub operation: Option<Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub host: Host,
    pub context: Context,
    pub fingerprint: String,
    pub changes: Vec<Change>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub token: String,
    pub context: ResolvedContext,
    pub changes: Vec<Value>,
    pub paths: Vec<String>,
    pub consequences: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub status: String,
    pub message: String,
    pub snapshot: Option<Snapshot>,
    pub items: Vec<Value>,
    pub backup_directory: String,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeAction {
    Check,
    Login,
    Logout,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeResult {
    pub name: String,
    pub status: String,
    pub message: String,
    pub checked_at: u64,
    pub fingerprint: String,
}
