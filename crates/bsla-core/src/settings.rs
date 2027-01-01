//! Analyzer settings and built-in defaults.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Settings {
    pub components: crate::ComponentsSettings,
    pub architecture: crate::ArchitectureSettings,
    #[serde(default)]
    pub boundaries: crate::BoundariesSettings,
    #[serde(default)]
    pub usage: UsageSettings,
    pub history: crate::HistorySettings,
    pub projects: ProjectsSettings,          // test_masks, exclude
    pub thresholds: Thresholds,              // Defaults: Ce 6, lines 1000, topics 1.
    pub thresholds_test: ThresholdsOverride, // Defaults: Ce 9, lines disabled. None inherits production thresholds.
    pub rules: BTreeMap<String, RuleLevel>,  // RuleLevel = Off | Info | Warn | Block
    pub public_api: Vec<String>,             // Module.Method masks.
    pub topics: Vec<TopicRule>,              // { name, modules: Vec<mask>, methods: Vec<mask> }
    pub dynamic: DynamicSettings,            // module_accessors
    pub by_name: ByNameSettings, // functions: Vec<{ function, argument }>, properties, any_literal
    pub external: ExternalSettings, // modules: Vec<mask>
    pub lsp: LspSettings,        // jvm_args, startup_timeout_s, request_timeout_s, max_passes, pipeline
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum RuleLevel {
    Off,
    Info,
    Warn,
    Block,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ProjectsSettings {
    pub test_masks: Vec<String>,
    pub exclude: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd)]
#[serde(deny_unknown_fields)]
pub struct Thresholds {
    pub server_calls: u32,
    pub complexity: u32,
    #[serde(default = "default_sdp_gap")]
    pub sdp_gap: f64,
    #[serde(default = "default_god_lines")]
    pub god_lines: u32,
    #[serde(default = "default_god_exports")]
    pub god_exports: u32,
    #[serde(default = "default_god_cohesion")]
    pub god_cohesion: u32,
    #[serde(default = "default_god_ce")]
    pub god_ce: u32,
    /// Production Ce threshold, default 6.
    pub ce: u32,
    pub module_lines: u32,
    pub topics: u32,
    pub cohesion_yellow: u32,
    pub cohesion_red: u32,
}

fn default_sdp_gap() -> f64 {
    0.1
}
fn default_god_lines() -> u32 {
    1000
}
fn default_god_exports() -> u32 {
    20
}
fn default_god_cohesion() -> u32 {
    5
}
fn default_god_ce() -> u32 {
    4
}

impl Default for Thresholds {
    fn default() -> Self {
        Settings::default().thresholds
    }
}

/// Thresholds for suggesting an exported interface split.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct UsageSettings {
    pub min_exports: u32,
    pub min_callers: u32,
    pub exclude: Vec<String>,
}
impl Default for UsageSettings {
    fn default() -> Self {
        Self {
            min_exports: 8,
            min_callers: 3,
            exclude: vec![],
        }
    }
}

/// None inherits production settings. Some(0) disables the corresponding check.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ThresholdsOverride {
    /// Test Ce threshold, default Some(9). None inherits the production threshold.
    #[serde(deserialize_with = "crate::required::value")]
    pub ce: Option<u32>,
    #[serde(deserialize_with = "crate::required::value")]
    pub module_lines: Option<u32>,
    #[serde(deserialize_with = "crate::required::value")]
    pub topics: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct TopicRule {
    pub name: String,
    pub modules: Vec<String>,
    pub methods: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct DynamicSettings {
    pub module_accessors: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ByNameFunction {
    pub function: String,
    pub argument: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ByNameSettings {
    pub functions: Vec<ByNameFunction>,
    pub properties: Vec<String>,
    pub any_literal: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ExternalSettings {
    pub modules: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct LspSettings {
    /// Concurrent requests. Set to 1 for sequential processing.
    pub pipeline: u32,
    pub jvm_args: Vec<String>,
    pub startup_timeout_s: u64,
    pub request_timeout_s: u64,
    pub max_passes: u32,
}

fn default_pipeline() -> u32 {
    32
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            boundaries: crate::BoundariesSettings::default(),
            usage: UsageSettings::default(),
            history: crate::HistorySettings::default(),
            architecture: crate::ArchitectureSettings::default(),
            components: crate::ComponentsSettings::default(),
            projects: ProjectsSettings {
                test_masks: ["yaxunit", "*tests*", "*тест*"].map(String::from).into(),
                exclude: vec![],
            },
            thresholds: Thresholds {
                server_calls: 3,
                complexity: 20,
                sdp_gap: default_sdp_gap(),
                god_lines: default_god_lines(),
                god_exports: default_god_exports(),
                god_cohesion: default_god_cohesion(),
                god_ce: default_god_ce(),
                ce: 6,
                module_lines: 1000,
                topics: 1,
                cohesion_yellow: 2,
                cohesion_red: 4,
            },
            thresholds_test: ThresholdsOverride {
                ce: Some(9),
                module_lines: Some(0),
                topics: None,
            },
            rules: [
                ("sdp", RuleLevel::Info),
                ("export-usage", RuleLevel::Info),
                ("god-module", RuleLevel::Warn),
                ("server-api", RuleLevel::Info),
                ("server-calls", RuleLevel::Info),
                ("complexity-growth", RuleLevel::Info),
                ("hotspot", RuleLevel::Info),
                ("pain-zone", RuleLevel::Info),
                ("change-coupling", RuleLevel::Off),
                ("removed-call", RuleLevel::Block),
                ("new-cycle", RuleLevel::Warn),
                ("subsystem-cycle", RuleLevel::Warn),
                ("architecture", RuleLevel::Warn),
                ("subsystem-cohesion", RuleLevel::Warn),
                ("subsystem-suggestion", RuleLevel::Info),
                ("no-subsystem", RuleLevel::Warn),
                ("ce", RuleLevel::Warn),
                ("module-size", RuleLevel::Warn),
                ("unused-export", RuleLevel::Info),
                ("topics", RuleLevel::Warn),
                ("export-changed", RuleLevel::Info),
                ("api-break", RuleLevel::Warn),
                ("hook-replace", RuleLevel::Warn),
                ("hook-modifying", RuleLevel::Info),
                ("dynamic-call", RuleLevel::Info),
                ("unparsed-file", RuleLevel::Warn),
                ("source-discrepancy", RuleLevel::Warn),
                ("api-visibility", RuleLevel::Warn),
                ("overridable-call", RuleLevel::Warn),
                ("overridable-shape", RuleLevel::Warn),
                ("overridable-dependency", RuleLevel::Warn),
                ("external-internal-api", RuleLevel::Warn),
                ("export-outside-api", RuleLevel::Info),
            ]
            .into_iter()
            .map(|(name, level)| (name.into(), level))
            .collect(),
            public_api: vec![],
            topics: vec![],
            dynamic: DynamicSettings {
                module_accessors: [
                    "ОбщегоНазначения.ОбщийМодуль",
                    "ОбщегоНазначенияКлиент.ОбщийМодуль",
                    "ОбщегоНазначенияКлиентСервер.ОбщийМодуль",
                    "CommonUse.CommonModule",
                    "Common.CommonModule",
                    "CommonClient.CommonModule",
                ]
                .map(String::from)
                .into(),
            },
            by_name: ByNameSettings {
                functions: [
                    ("ОбщегоНазначения.ВыполнитьМетодКонфигурации", 0),
                    ("ДлительныеОперации.ВыполнитьВФоне", 0),
                    ("ДлительныеОперации.ВыполнитьФункцию", 1),
                    ("ДлительныеОперации.ВыполнитьПроцедуру", 1),
                    ("ФоновыеЗадания.Выполнить", 0),
                ]
                .into_iter()
                .map(|(function, argument)| ByNameFunction {
                    function: function.into(),
                    argument,
                })
                .collect(),
                properties: ["Процедура", "Procedure", "ИмяМетода"].map(String::from).into(),
                any_literal: false,
            },
            external: ExternalSettings { modules: vec![] },
            lsp: LspSettings {
                pipeline: default_pipeline(),
                jvm_args: vec![],
                startup_timeout_s: 600,
                request_timeout_s: 120,
                max_passes: 5,
            },
        }
    }
}
