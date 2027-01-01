//! Production module history metrics from the raw bsla-history index.
use crate::ModuleKey;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct HistoryInfo {
    pub head: String,
    pub since: String,
    pub until: String,
    pub commits_total: u32,
    pub commits_used: u32,
    pub commits_with_task: u32,
    pub modules: Vec<ModuleHistory>,
    pub component_pairs: Vec<crate::ComponentChangePair>,
    #[serde(deserialize_with = "crate::subsystems::required_nullable")]
    pub ccp_inside_share: Option<f64>,
    pub pairs: Vec<ChangePair>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct ModuleHistory {
    pub module: ModuleKey,
    pub commits: u32,
    pub tasks: u32,
    pub wide_commit_share: f64,
    pub hotspot: bool,
    pub pain: bool,
}

/// Strong pair. Store strength to four decimal places and sort by the exact ratio.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct ChangePair {
    pub a: ModuleKey,
    pub b: ModuleKey,
    pub shared: u32,
    pub degree: f64,
    pub same_family: bool,
    pub static_link: bool,
    pub same_component: bool,
}

impl HistoryInfo {
    /// Sort by shared commits, exact strength and module keys.
    pub fn sort_pairs(&mut self) {
        let counts: std::collections::BTreeMap<_, _> =
            self.modules.iter().map(|m| (&m.module, m.commits)).collect();
        let total = |p: &ChangePair| {
            u64::from(*counts.get(&p.a).unwrap_or(&0)) + u64::from(*counts.get(&p.b).unwrap_or(&0))
        };
        self.pairs.sort_by(|a, b| {
            b.shared
                .cmp(&a.shared)
                .then_with(|| {
                    (u128::from(b.shared) * u128::from(total(a)))
                        .cmp(&(u128::from(a.shared) * u128::from(total(b))))
                })
                .then(a.a.cmp(&b.a))
                .then(a.b.cmp(&b.b))
        });
    }
}

/// History source settings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd)]
#[serde(deny_unknown_fields)]
pub struct HistorySettings {
    pub enabled: bool,
    pub months: u32,
    pub max_files_per_commit: u32,
    pub max_objects_per_commit: u32,
    pub task_digits_min: u32,
    pub task_digits_max: u32,
    #[serde(default = "default_coupling_min_shared")]
    pub coupling_min_shared: u32,
    #[serde(default = "default_coupling_min_degree")]
    pub coupling_min_degree: f64,
    #[serde(default = "default_coupling_same_family")]
    pub coupling_same_family: bool,
    #[serde(default = "default_wide_commit_objects")]
    pub wide_commit_objects: u32,
    #[serde(default = "default_hotspot_min_commits")]
    pub hotspot_min_commits: u32,
    #[serde(default = "default_hotspot_min_lines")]
    pub hotspot_min_lines: u32,
    #[serde(default = "default_pain_min_callers")]
    pub pain_min_callers: u32,
    #[serde(default = "default_pain_min_commits")]
    pub pain_min_commits: u32,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            months: 12,
            max_files_per_commit: 50,
            max_objects_per_commit: 20,
            task_digits_min: 4,
            task_digits_max: 6,
            coupling_min_shared: 5,
            coupling_min_degree: 0.5,
            coupling_same_family: false,
            wide_commit_objects: 5,
            hotspot_min_commits: 40,
            hotspot_min_lines: 1000,
            pain_min_callers: 10,
            pain_min_commits: 10,
        }
    }
}

fn default_coupling_min_shared() -> u32 {
    HistorySettings::default().coupling_min_shared
}
fn default_coupling_min_degree() -> f64 {
    HistorySettings::default().coupling_min_degree
}
fn default_coupling_same_family() -> bool {
    HistorySettings::default().coupling_same_family
}
fn default_wide_commit_objects() -> u32 {
    HistorySettings::default().wide_commit_objects
}
fn default_hotspot_min_commits() -> u32 {
    HistorySettings::default().hotspot_min_commits
}
fn default_hotspot_min_lines() -> u32 {
    HistorySettings::default().hotspot_min_lines
}
fn default_pain_min_callers() -> u32 {
    HistorySettings::default().pain_min_callers
}
fn default_pain_min_commits() -> u32 {
    HistorySettings::default().pain_min_commits
}
