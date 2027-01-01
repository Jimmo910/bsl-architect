use bsla_core::name;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

fn rows(data: &str) -> impl Iterator<Item = Vec<&str>> {
    data.lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.split('|').collect())
}

pub(crate) fn platform(value: &str) -> bool {
    static VALUES: OnceLock<BTreeSet<String>> = OnceLock::new();
    VALUES
        .get_or_init(|| {
            rows(include_str!("data/global-context.txt"))
                .flatten()
                .map(name::fold)
                .collect()
        })
        .contains(&name::fold(value))
}

pub(crate) fn collection(value: &str) -> Option<&'static str> {
    static VALUES: OnceLock<BTreeMap<String, &'static str>> = OnceLock::new();
    VALUES
        .get_or_init(|| {
            rows(include_str!("data/manager-collections.txt"))
                .flat_map(|row| {
                    row[1..]
                        .iter()
                        .map(|s| (name::fold(s), row[0]))
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .get(&name::fold(value))
        .copied()
}

/// Fact collections include managers with no user-defined methods in the call graph.
pub(crate) fn data_collection(value: &str) -> Option<&'static str> {
    collection(value).or_else(|| match name::fold(value).as_str() {
        "критерииотбора" | "filtercriteria" => Some("FilterCriterion"),
        "внешниеисточникиданных" | "externaldatasources" => Some("ExternalDataSource"),
        _ => None,
    })
}

pub(crate) fn manager_method(kind: &str, value: &str) -> bool {
    static VALUES: OnceLock<BTreeMap<&'static str, BTreeSet<String>>> = OnceLock::new();
    let values = VALUES.get_or_init(|| {
        let mut map: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
        for row in rows(include_str!("data/manager-methods.txt")) {
            for kind in row[0].split(',') {
                map.entry(kind)
                    .or_default()
                    .extend(row[1..].iter().map(|s| name::fold(s)));
            }
        }
        map
    });
    let value = name::fold(value);
    values.get(kind).is_some_and(|set| set.contains(&value))
        || values.get("*").is_some_and(|set| set.contains(&value))
}
