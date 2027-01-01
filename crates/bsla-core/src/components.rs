//! Component graph and named architecture contracts.
use crate::{ComponentKey, ModuleKey, SiteRef};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureSettings {
    pub groups: Vec<ArchitectureGroup>,
    pub layers: Vec<ArchitectureLayers>,
    pub forbidden: Vec<ArchitectureForbidden>,
    pub independent: Vec<ArchitectureIndependent>,
    pub only_through: Vec<ArchitectureOnlyThrough>,
}
impl ArchitectureSettings {
    /// True if at least one contract exists beyond group definitions.
    pub fn has_contracts(&self) -> bool {
        !self.layers.is_empty()
            || !self.forbidden.is_empty()
            || !self.independent.is_empty()
            || !self.only_through.is_empty()
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureGroup {
    pub name: String,
    pub subsystems: Vec<String>,
    pub modules: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureLayers {
    pub name: String,
    pub order: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureForbidden {
    pub name: String,
    pub from: String,
    pub to: String,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureIndependent {
    pub name: String,
    pub groups: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureOnlyThrough {
    pub name: String,
    pub group: String,
    pub modules: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct ComponentMetrics {
    pub key: ComponentKey,
    pub objects: u32,
    pub modules: u32,
    pub lines: u32,
    pub ce: u32,
    pub ca: u32,
    pub instability: Option<f64>,
    pub groups: Vec<Vec<String>>,
    pub group_users: Vec<Vec<GroupUser>>,
    pub mixed: bool,
    pub share: f64,
    pub dump: bool,
}

impl<'de> Deserialize<'de> for ComponentMetrics {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(remote = "ComponentMetrics")]
        struct Fields {
            key: ComponentKey,
            objects: u32,
            modules: u32,
            lines: u32,
            ce: u32,
            ca: u32,
            #[serde(deserialize_with = "crate::required::value")]
            instability: Option<f64>,
            groups: Vec<Vec<String>>,
            group_users: Vec<Vec<GroupUser>>,
            mixed: bool,
            share: f64,
            dump: bool,
        }
        let value = Fields::deserialize(deserializer)?;
        if value.groups.len() != value.group_users.len() {
            return Err(serde::de::Error::custom(
                "group_users must have the same length as groups",
            ));
        }
        Ok(value)
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct GroupUser {
    pub component: ComponentKey,
    pub sites: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ComponentEdge {
    pub from: ComponentKey,
    pub to: ComponentKey,
    pub sites: u32,
    pub module_pairs: Vec<(ModuleKey, ModuleKey)>,
    pub interface_methods: u32,
    pub used_methods: u32,
    pub interface_modules: u32,
    pub used_modules: u32,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContractViolation {
    pub contract: String,
    pub from: ModuleKey,
    pub to: ModuleKey,
    pub sites: Vec<SiteRef>,
    /// Groups on each side of this contract. Null means the side lies outside them.
    #[serde(deserialize_with = "required_group")]
    pub from_group: Option<String>,
    #[serde(deserialize_with = "required_group")]
    pub to_group: Option<String>,
    /// Allowed `only_through` entry modules from ComponentIndex. Empty for other kinds.
    pub entry_modules: Vec<ModuleKey>,
}

// Option alone treats missing fields as null. This field must be present.
fn required_group<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Option::deserialize(deserializer)
}

impl crate::ComponentsReport {
    /// Normalize the graph with deterministic keys for all nested lists.
    pub fn normalize(&mut self) {
        self.normalize_quality();
        self.components.sort_by(|a, b| {
            a.key
                .cmp(&b.key)
                .then(a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
        });
        for edge in &mut self.edges {
            edge.module_pairs.sort();
            edge.module_pairs.dedup();
        }
        self.edges.sort();
        for (a, b) in &mut self.mutual {
            if a > b {
                std::mem::swap(a, b);
            }
        }
        self.mutual.sort();
        self.mutual.dedup();
        for cycle in &mut self.cycles {
            cycle.sort();
            cycle.dedup();
        }
        self.cycles.sort();
        self.cycles.dedup();
        for v in &mut self.contract_violations {
            v.sites.sort();
            v.entry_modules.sort();
            v.entry_modules.dedup();
        }
        self.contract_violations.sort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ComponentsReport;
    #[test]
    fn component_graph_normalization_orders_all_nested_keys() {
        let a = ComponentKey::new("Рабочий", "А");
        let b = ComponentKey::new("Рабочий", "Б");
        let x = ModuleKey::new("Рабочий", "CommonModule.А", None);
        let y = ModuleKey::new("Рабочий", "CommonModule.Б", None);
        let mut report = ComponentsReport {
            components: vec![
                ComponentMetrics {
                    key: b.clone(),
                    ..Default::default()
                },
                ComponentMetrics {
                    key: a.clone(),
                    ..Default::default()
                },
            ],
            edges: vec![ComponentEdge {
                from: b.clone(),
                to: a.clone(),
                module_pairs: vec![(y.clone(), x.clone()), (x.clone(), y.clone())],
                ..Default::default()
            }],
            mutual: vec![(b.clone(), a.clone())],
            cycles: vec![vec![b.clone(), a.clone()]],
            contract_violations: vec![ContractViolation {
                contract: "Запрет".into(),
                from: x.clone(),
                to: y.clone(),
                sites: vec![
                    SiteRef {
                        file: "Б.bsl".into(),
                        line: 3,
                    },
                    SiteRef {
                        file: "А.bsl".into(),
                        line: 2,
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        report.normalize();
        assert_eq!(
            report
                .components
                .iter()
                .map(|c| c.key.clone())
                .collect::<Vec<_>>(),
            [a.clone(), b.clone()]
        );
        assert_eq!(
            report.edges[0].module_pairs,
            [
                (x, y.clone()),
                (y, ModuleKey::new("Рабочий", "CommonModule.А", None))
            ]
        );
        assert_eq!(report.mutual, [(a.clone(), b.clone())]);
        assert_eq!(report.cycles, [vec![a, b]]);
        assert_eq!(
            report.contract_violations[0].sites,
            [
                SiteRef {
                    file: "А.bsl".into(),
                    line: 2
                },
                SiteRef {
                    file: "Б.bsl".into(),
                    line: 3
                }
            ]
        );
        let value = serde_json::to_string(&report).unwrap();
        let mut twice = report;
        twice.normalize();
        assert_eq!(serde_json::to_string(&twice).unwrap(), value);
    }
}
