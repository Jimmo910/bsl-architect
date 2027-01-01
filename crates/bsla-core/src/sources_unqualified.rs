//! Compact representation of unqualified calls in the source cache.
use crate::{ModuleKey, UnboundCall};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

type Positions = Vec<(u32, u32)>;
type Callers = Vec<(Option<String>, Positions)>;
type Targets = Vec<(String, Callers)>;
type Modules = Vec<(ModuleKey, String, Targets)>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Compact {
    modules: Modules,
}

pub(super) fn serialize<S: Serializer>(calls: &[UnboundCall], serializer: S) -> Result<S::Ok, S::Error> {
    type Groups<'a> =
        BTreeMap<(&'a ModuleKey, &'a str), BTreeMap<&'a str, BTreeMap<&'a Option<String>, Positions>>>;
    let mut groups: Groups<'_> = BTreeMap::new();
    for call in calls {
        groups
            .entry((&call.from_module, &call.file))
            .or_default()
            .entry(&call.method)
            .or_default()
            .entry(&call.from_method)
            .or_default()
            .push((call.line, call.col));
    }
    let modules = groups
        .into_iter()
        .map(|((module, file), targets)| {
            (
                module.clone(),
                file.to_string(),
                targets
                    .into_iter()
                    .map(|(method, callers)| {
                        (
                            method.to_string(),
                            callers
                                .into_iter()
                                .map(|(caller, mut sites)| {
                                    sites.sort();
                                    (caller.clone(), sites)
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    Compact { modules }.serialize(serializer)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<UnboundCall>, D::Error> {
    // Require an object even for an empty list. Reject bare arrays.
    let value = Compact::deserialize(deserializer)?;
    let mut calls = vec![];
    for (module, file, targets) in value.modules {
        for (method, callers) in targets {
            for (caller, sites) in callers {
                for (line, col) in sites {
                    calls.push(UnboundCall {
                        from_module: module.clone(),
                        file: file.clone(),
                        method: method.clone(),
                        from_method: caller.clone(),
                        line,
                        col,
                        receiver: String::new(),
                        missing_method: true,
                    });
                }
            }
        }
    }
    calls.sort_by(|a, b| {
        (&a.file, a.line, a.col)
            .cmp(&(&b.file, b.line, b.col))
            .then(a.cmp(b))
    });
    Ok(calls)
}
