//! Graph metric types.
use crate::*;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum TopicSource {
    Settings,
    Split,
    Regions,
    #[default]
    Lcom4,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Topic {
    pub name: String,
    pub source: TopicSource,
    pub methods: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub struct CallerUsage {
    pub module: ModuleKey,
    pub test: bool,
    pub sites: u32,
    pub methods_used: Vec<String>, // Exports used by this caller.
    pub exports_total: u32,        // Total exports in the module.
    pub topics_used: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct CalleeUsage {
    pub module: ModuleKey,
    pub sites: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct ExternalUsage {
    pub module: String,
    pub sites: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum UnusedState {
    NoCalls,
    TestsOnly,
    InternalOnly,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct UnusedExport {
    pub method: String,
    pub state: UnusedState,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd, Default)]
#[serde(rename_all = "snake_case")]
pub struct ModuleMetrics {
    pub envy: Vec<Envy>,
    pub depth: u32,
    #[serde(deserialize_with = "crate::reference::required_option")]
    pub depth_next: Option<ModuleKey>,
    pub server_calls: Vec<ServerCalls>,
    pub pass_through: u32,
    pub caller_groups: Vec<CallerGroup>,
    pub god: bool,
    pub module: ModuleKey,
    pub ce: u32,
    pub ce_sites: u32,
    pub ce_external: u32,
    pub ce_by_name: u32,
    pub ca_files: u32,
    pub ca_sites: u32,
    pub ca_test_files: u32,
    pub ca_test_sites: u32,
    #[serde(deserialize_with = "crate::required::value")]
    pub instability: Option<f64>, // Four decimal places. None when ca_files + ce = 0.
    pub lcom4: u32,
    pub lcom4_groups: Vec<Vec<String>>,
    pub topic_source: TopicSource,
    pub topics: Vec<Topic>,
    pub topic_count: u32,
    /// Count interface areas of exported declarations regardless of topic source.
    pub region_topics: u32,
    pub lines: u32,
    pub methods: u32,
    pub exports: u32,
    pub callers: Vec<CallerUsage>,
    pub callees: Vec<CalleeUsage>,
    pub externals: Vec<ExternalUsage>,
    pub unused_exports: Vec<UnusedExport>,
}

/// Connected component of exported methods and production caller modules.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct CallerGroup {
    pub methods: Vec<String>,
    pub callers: Vec<ModuleKey>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct CycleEdge {
    pub from: ModuleKey,
    pub to: ModuleKey,
    pub sites: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub struct Cycle {
    pub modules: Vec<ModuleKey>,
    pub edges: Vec<CycleEdge>,
} // Sorted modules.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub struct SdpViolation {
    pub from: ModuleKey,
    pub to: ModuleKey,
    pub from_instability: f64,
    pub to_instability: f64,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd, Default)]
#[serde(rename_all = "snake_case")]
pub struct GraphMetrics {
    #[serde(default)]
    pub boundaries: BoundaryReport,
    pub hooks: HookStats,
    pub components: ComponentsReport,
    pub modules: Vec<ModuleMetrics>,
    pub cycles: Vec<Cycle>,
    pub sdp_violations: Vec<SdpViolation>,
}

/// Placement of an own production object with at least one module.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct ObjectPlacement {
    pub object: String,
    pub components: Vec<ComponentKey>,
    pub containers: Vec<ComponentKey>,
    pub adopted: Vec<String>,
    pub placement: Placement,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Placed,
    ContainerOnly,
    AdoptedOnly,
    #[default]
    None,
}

/// Count each object once across memberships and record module counts.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SubsystemCoverage {
    pub subsystems: u32,
    pub components: u32,
    pub containers: u32,
    pub objects: u32,
    pub objects_in_own: u32,
    pub objects_placed: u32,
    pub objects_multi: u32,
    pub objects_container_only: u32,
    pub objects_adopted_only: u32,
    pub objects_none: u32,
    pub modules: u32,
    pub modules_in_own: u32,
    pub modules_placed: u32,
    pub modules_multi: u32,
}

/// Component coverage and placement.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct ComponentsReport {
    pub containers: Vec<ContainerInfo>,
    pub unplaced: Vec<UnplacedObject>,
    pub suggestions: Vec<SubsystemSuggestion>,
    pub components: Vec<ComponentMetrics>,
    pub edges: Vec<ComponentEdge>,
    pub mutual: Vec<(ComponentKey, ComponentKey)>,
    pub cycles: Vec<Vec<ComponentKey>>,
    pub contract_violations: Vec<ContractViolation>,
    pub coverage: SubsystemCoverage,
    pub placements: Vec<ObjectPlacement>,
}
