//! Shared report and graph query model.
use crate::*;
use serde::{Deserialize, Serialize};

/// Serialized report schema version.
pub const SCHEMA_VERSION: &str = "1.1.0";

/// Check the stored version before reading typed sections.
pub fn validate_schema_version(found: Option<&str>) -> Result<(), String> {
    let found = found.ok_or("Report is missing the schema_version string field")?;
    if found != SCHEMA_VERSION {
        return Err(format!(
            "Unsupported report schema version: found {found}, expected {SCHEMA_VERSION}"
        ));
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Deviation {
    pub key: String,
    pub default: String,
    pub value: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum RunMode {
    #[default]
    Warn,
    Block,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReportMode {
    #[default]
    Project,
    Diff,
    Query,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Callers,
    Callees,
    #[default]
    Both,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct QueryNode {
    pub module: ModuleKey,
    #[serde(deserialize_with = "crate::required::value")]
    pub method: Option<String>,
    pub depth: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub struct QueryResult {
    pub reference: Vec<QueryReference>,
    pub masks: Vec<String>,
    pub direction: Direction,
    pub depth: u32,
    pub roots: Vec<QueryNode>,
    pub nodes: Vec<QueryNode>,
    pub sites: Vec<Edge>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct Summary {
    pub modules: u32,
    pub methods: u32,
    pub edges: u32,
    pub cycles: u32,
    pub unresolved: u32,
    pub unparsed: u32,
    pub discrepancies_unexplained: u32,
    pub findings_info: u32,
    pub findings_warn: u32,
    pub findings_block: u32,
    pub exit_code: i32,
    pub exit_reason: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd, Default)]
#[serde(rename_all = "snake_case")]
pub struct SettingsBlock {
    #[serde(deserialize_with = "crate::required::value")]
    pub file: Option<String>,
    pub effective: Settings,
    pub deviations: Vec<Deviation>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd, Default)]
#[serde(rename_all = "snake_case")]
pub struct Report {
    pub schema_version: String,
    pub tool: ToolInfo,
    pub mode: ReportMode,
    pub run_mode: RunMode,
    pub settings: SettingsBlock,
    pub head: Snapshot,
    pub head_metrics: GraphMetrics,
    #[serde(deserialize_with = "crate::required::value")]
    pub base: Option<Snapshot>,
    #[serde(deserialize_with = "crate::required::value")]
    pub base_metrics: Option<GraphMetrics>,
    #[serde(deserialize_with = "crate::required::value")]
    pub diff: Option<DiffResult>,
    #[serde(deserialize_with = "crate::required::value")]
    pub query: Option<QueryResult>,
    pub findings: Vec<Finding>,
    pub checks: Vec<Check>,
    pub summary: Summary,
    #[serde(deserialize_with = "crate::required::value")]
    pub history: Option<HistoryInfo>,
    #[serde(deserialize_with = "crate::required::value")]
    pub history_note: Option<String>,
}
