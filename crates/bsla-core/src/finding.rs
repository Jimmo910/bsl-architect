//! Rule findings.
use crate::*;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    #[default]
    Info,
    Warn,
    Block,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct Finding {
    pub rule: String,
    pub level: Level,
    #[serde(deserialize_with = "crate::required::value")]
    pub module: Option<ModuleKey>,
    pub cause: Option<FindingCause>,
    pub title: String,
    #[serde(deserialize_with = "crate::required::value")]
    pub advice: Option<String>,
    pub message: String, // Formatted message.
    pub sites: Vec<SiteRef>,
    #[serde(deserialize_with = "crate::required::value")]
    pub value: Option<i64>,
    #[serde(deserialize_with = "crate::required::value")]
    pub base_value: Option<i64>,
    #[serde(deserialize_with = "crate::required::value")]
    pub threshold: Option<i64>,
}

/// A completed check with no findings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Check {
    pub id: String,
    pub text: String,
}

/// Shared cause for grouping findings in reports.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FindingCause {
    ModuleSplit { donor: ModuleKey, parts: u32 },
}
