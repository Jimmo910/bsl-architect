//! Snapshot comparison results.
use crate::*;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct SiteRef {
    pub file: String,
    pub line: u32,
}
/// Subsystem renamed or moved under another parent with the same UUID.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SubsystemRenamed {
    pub from: ComponentKey,
    pub to: ComponentKey,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Renamed {
    pub from: ModuleKey,
    pub to: ModuleKey,
    pub uuid: String,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Split {
    pub from: ModuleKey,
    pub into: Vec<ModuleKey>,
    pub methods: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum MoveBasis {
    #[default]
    NameAndBody,
    Name,
    NearName,
    Similarity,
    Callers,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct MovedMethod {
    pub method: String,
    pub from: ModuleKey,
    pub to: ModuleKey,
    pub to_method: String,
    pub basis: MoveBasis,
    /// Name lines of moved declarations from the shared matching pass.
    #[serde(deserialize_with = "crate::required::line")]
    pub base_line: u32,
    #[serde(deserialize_with = "crate::required::line")]
    pub line: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct ModuleEdgeDelta {
    pub from: ModuleKey,
    pub to: ModuleKey,
    pub sites: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum DeltaRelation {
    Added,
    Removed,
    Renamed,
    Changed,
    Neighbor,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub struct MetricDelta {
    pub relation: DeltaRelation,
    #[serde(deserialize_with = "crate::required::value")]
    pub base_module: Option<ModuleKey>,
    #[serde(deserialize_with = "crate::required::value")]
    pub head_module: Option<ModuleKey>,
    #[serde(deserialize_with = "crate::required::value")]
    pub base: Option<ModuleMetrics>,
    #[serde(deserialize_with = "crate::required::value")]
    pub head: Option<ModuleMetrics>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum RemovedKind {
    #[default]
    Module,
    Method,
    ExportRemoved,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct RemovedCall {
    pub kind: RemovedKind,
    pub module: String,
    /// Unique base target module. The field is required even for unknown targets.
    #[serde(deserialize_with = "Option::deserialize")]
    pub target: Option<ModuleKey>,
    pub method: String,
    pub file: String,
    pub line: u32,
    pub from_module: ModuleKey,
    #[serde(deserialize_with = "crate::required::value")]
    pub from_method: Option<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExportChangeKind {
    #[default]
    Removed,
    Moved,
    SignatureChanged,
    BodyChanged,
    Added,
    ExportRemoved,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub struct ExportChange {
    pub module: ModuleKey,
    pub method: String,
    pub change: ExportChangeKind,
    pub callers_base: Vec<SiteRef>,
    pub callers_head: Vec<SiteRef>,
    pub compatibility: Compatibility,
    pub public: bool,
    pub details: Vec<SignatureChange>,
    /// Declaration lines from the shared matching pass.
    #[serde(deserialize_with = "crate::required::optional_line")]
    pub base_line: Option<u32>,
    #[serde(deserialize_with = "crate::required::optional_line")]
    pub head_line: Option<u32>,
}
/// Head method without a base match.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct MethodRef {
    pub module: ModuleKey,
    pub method: String,
    /// One-based name line of the head declaration.
    #[serde(deserialize_with = "crate::required::line")]
    pub line: u32,
}
/// Matched methods with changed bodies or headers, retaining declared names.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct MethodChange {
    pub module: ModuleKey,
    pub method: String,
    pub base_module: ModuleKey,
    pub base_method: String,
    /// Name lines of declarations matched across revisions.
    #[serde(deserialize_with = "crate::required::line")]
    pub line: u32,
    #[serde(deserialize_with = "crate::required::line")]
    pub base_line: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd, Default)]
#[serde(rename_all = "snake_case")]
pub struct DiffResult {
    pub subsystems_renamed: Vec<SubsystemRenamed>,
    pub modules_added: Vec<ModuleKey>,
    pub modules_removed: Vec<ModuleKey>,
    pub modules_renamed: Vec<Renamed>,
    pub modules_split: Vec<Split>,
    pub modules_changed: Vec<ModuleKey>,
    pub methods_moved: Vec<MovedMethod>,
    /// Local renames from the shared declaration matching pass.
    pub methods_renamed: Vec<MethodChange>,
    pub methods_added: Vec<MethodRef>,
    pub methods_changed: Vec<MethodChange>,
    pub hooks_changed: Vec<HookChange>,
    pub edges_added: Vec<ModuleEdgeDelta>,
    pub edges_removed: Vec<ModuleEdgeDelta>,
    pub sites_added: Vec<Edge>,
    pub sites_removed: Vec<Edge>,
    pub cycles_added: Vec<Cycle>,
    pub cycles_removed: Vec<Cycle>,
    pub metric_deltas: Vec<MetricDelta>, // Changed modules and their graph neighbors.
    pub removed_calls: Vec<RemovedCall>,
    pub exports_changed: Vec<ExportChange>,
    pub unresolved_added: Vec<UnresolvedCall>,
}
