//! Composite metrics and exported interface groups.
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn region_topic(method: &Method) -> Option<String> {
    if !method.export {
        return None;
    }
    for (index, region) in method.regions.iter().enumerate() {
        match name::fold(region).as_str() {
            "программныйинтерфейс" | "public" | "служебныйпрограммныйинтерфейс" | "internal" =>
            {
                return method.regions.get(index + 1).cloned();
            }
            "служебныепроцедурыифункции" | "private" => return None,
            _ => {}
        }
    }
    None
}

fn caller_groups(callers: &[CallerUsage]) -> Vec<CallerGroup> {
    let mut links: BTreeMap<String, BTreeSet<ModuleKey>> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for caller in callers.iter().filter(|caller| !caller.test) {
        for method in &caller.methods_used {
            let folded = name::fold(method);
            names
                .entry(folded.clone())
                .and_modify(|old| {
                    if method < old {
                        *old = method.clone();
                    }
                })
                .or_insert_with(|| method.clone());
            links.entry(folded).or_default().insert(caller.module.clone());
        }
    }
    let mut result = vec![];
    while let Some(first) = links.keys().next().cloned() {
        let mut group = CallerGroup::default();
        let mut pending = BTreeSet::from([first]);
        let mut callers = BTreeSet::new();
        while let Some(method) = pending.pop_first() {
            let Some(users) = links.remove(&method) else {
                continue;
            };
            group.methods.push(names[&method].clone());
            for caller in users {
                if callers.insert(caller.clone()) {
                    pending.extend(
                        links
                            .iter()
                            .filter(|(_, users)| users.contains(&caller))
                            .map(|(method, _)| method.clone()),
                    );
                }
            }
        }
        group.methods.sort();
        group.callers = callers.into_iter().collect();
        result.push(group);
    }
    result.sort_by(|a, b| b.methods.len().cmp(&a.methods.len()).then(a.cmp(b)));
    result
}

pub(crate) fn enrich(metrics: &mut GraphMetrics, settings: &Settings) {
    let t = &settings.thresholds;
    for metric in &mut metrics.modules {
        metric.caller_groups = caller_groups(&metric.callers);
        metric.god = metric.lines > t.god_lines
            && metric.exports >= t.god_exports
            && metric.lcom4 >= t.god_cohesion
            && metric.ce >= t.god_ce;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn caller(name: &str, methods: &[&str], test: bool) -> CallerUsage {
        CallerUsage {
            module: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
            methods_used: methods.iter().map(|s| (*s).into()).collect(),
            test,
            sites: methods.len() as u32,
            exports_total: 5,
            ..Default::default()
        }
    }
    #[test]
    fn groups_connect_methods_through_working_callers_only() {
        let a = caller("А", &["Первый", "Второй"], false);
        let b = caller("Б", &["Третий", "Четвёртый"], false);
        let test = caller("Тесты", &["Первый", "Третий", "ТолькоТесты"], true);
        let make_group = |methods: Vec<String>, callers| {
            let mut group = CallerGroup {
                methods,
                ..Default::default()
            };
            group.callers = callers;
            group
        };
        let expected = vec![
            make_group(vec!["Второй".into(), "Первый".into()], vec![a.module.clone()]),
            make_group(vec!["Третий".into(), "Четвёртый".into()], vec![b.module.clone()]),
        ];
        assert_eq!(caller_groups(&[a.clone(), b.clone(), test.clone()]), expected);
        assert_eq!(caller_groups(&[test, b.clone(), a.clone()]), expected);
        let bridge = caller("В", &["пЕРВЫЙ", "Третий"], false);
        let result = caller_groups(&[a.clone(), b.clone(), bridge.clone()]);
        assert_eq!(
            result,
            vec![make_group(
                vec![
                    "Второй".into(),
                    "Первый".into(),
                    "Третий".into(),
                    "Четвёртый".into()
                ],
                vec![a.module, b.module, bridge.module]
            )]
        );
        assert_eq!(caller_groups(&[caller("Пусто", &[], false)]), vec![]);
    }
    #[test]
    fn god_requires_all_four_thresholds_and_lines_strictly_exceed() {
        let config = Settings::default();
        let good = ModuleMetrics {
            lines: 1001,
            exports: 20,
            lcom4: 5,
            ce: 4,
            ..Default::default()
        };
        for missing in 0..5 {
            let mut m = good.clone();
            match missing {
                0 => m.lines = 1000,
                1 => m.exports = 19,
                2 => m.lcom4 = 4,
                3 => m.ce = 3,
                _ => {}
            }
            let mut graph = GraphMetrics {
                modules: vec![m],
                ..Default::default()
            };
            enrich(&mut graph, &config);
            assert_eq!(graph.modules[0].god, missing == 4);
        }
        let mut config = config;
        config.thresholds.god_exports = 21;
        let mut graph = GraphMetrics {
            modules: vec![good],
            ..Default::default()
        };
        enrich(&mut graph, &config);
        assert!(!graph.modules[0].god);
    }
    fn method(name: &str, regions: &[&str]) -> Method {
        Method {
            name: name.into(),
            export: true,
            regions: regions.iter().map(|s| (*s).into()).collect(),
            ..Default::default()
        }
    }
    #[test]
    fn regions_use_first_interface_subregion_and_exclude_unmarked_exports() {
        let m = Module {
            key: ModuleKey::new("Рабочий", "CommonModule.Темы", None),
            name: "Темы".into(),
            methods: vec![
                method(
                    "Расчёт",
                    &["Оболочка", "ПрограммныйИнтерфейс", "Расчёты", "Вложено"],
                ),
                method("Другой", &["ПрограммныйИнтерфейс", "рАСЧЁТЫ"]),
                method("Текст", &["Internal", "Тексты"]),
                method("БезТемы", &["Public"]),
                method("Служебный", &["Private", "Public", "Лишнее"]),
                method("БезОбластей", &[]),
            ],
            ..Default::default()
        };
        let s = Snapshot {
            modules: vec![m.clone()],
            ..Default::default()
        };
        let graph = crate::metrics(&s, &Settings::default(), &Default::default());
        let metric = &graph.modules[0];
        assert_eq!(
            metric
                .topics
                .iter()
                .filter(|t| t.source == TopicSource::Regions)
                .count(),
            2
        );
        assert_eq!(
            (metric.topic_source.clone(), metric.topic_count),
            (TopicSource::Regions, 2)
        );
        assert_eq!(
            metric
                .topics
                .iter()
                .filter(|t| t.source == TopicSource::Regions)
                .flat_map(|t| t.methods.clone())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["Расчёт".into(), "Другой".into(), "Текст".into()])
        );
        let s = Snapshot {
            modules: vec![Module {
                methods: vec![method("Пуск", &["Public"])],
                ..m
            }],
            ..Default::default()
        };
        let graph = crate::metrics(&s, &Settings::default(), &Default::default());
        assert_eq!(
            (
                graph.modules[0].topic_source.clone(),
                graph.modules[0].topic_count
            ),
            (TopicSource::Lcom4, 1)
        );
    }
    #[test]
    fn settings_and_split_take_priority_per_method_over_regions() {
        let m = Module {
            key: ModuleKey::new("Рабочий", "CommonModule.Темы", None),
            name: "Темы".into(),
            methods: vec![
                method("А", &["Public", "Первая"]),
                method("Б", &["Public", "Вторая"]),
                method("В", &["Public", "Третья"]),
            ],
            ..Default::default()
        };
        let settings = Settings {
            topics: vec![TopicRule {
                name: "Настройки".into(),
                modules: vec!["Темы".into()],
                methods: vec!["А".into()],
            }],
            ..Default::default()
        };
        let hints = [(format!("{}#Б", m.key.0), "Разделение".into())].into();
        let graph = crate::metrics(
            &Snapshot {
                modules: vec![m],
                ..Default::default()
            },
            &settings,
            &hints,
        );
        assert_eq!(graph.modules[0].topic_source, TopicSource::Settings);
        assert_eq!(
            graph.modules[0].topics,
            vec![
                Topic {
                    name: "Настройки".into(),
                    source: TopicSource::Settings,
                    methods: vec!["А".into()]
                },
                Topic {
                    name: "Разделение".into(),
                    source: TopicSource::Split,
                    methods: vec!["Б".into()]
                },
                Topic {
                    name: "Третья".into(),
                    source: TopicSource::Regions,
                    methods: vec!["В".into()]
                }
            ]
        );
    }
}

#[cfg(test)]
mod interface_tests {
    use super::*;

    #[test]
    fn regions_count_each_export_declaration_before_folding_method_names() {
        let module = Module {
            key: ModuleKey::new("Рабочий", "CommonModule.Темы", None),
            name: "Темы".into(),
            methods: ["Расчёты", "Печать"]
                .into_iter()
                .enumerate()
                .map(|(i, region)| Method {
                    name: "Итог".into(),
                    export: true,
                    line_start: 3 + i as u32 * 6,
                    regions: vec!["ПрограммныйИнтерфейс".into(), region.into()],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let graph = crate::metrics(
            &Snapshot {
                modules: vec![module],
                ..Default::default()
            },
            &Settings::default(),
            &Default::default(),
        );
        assert_eq!(
            (
                graph.modules[0].topic_source.clone(),
                graph.modules[0].topic_count
            ),
            (TopicSource::Regions, 2)
        );
        assert_eq!(
            graph.modules[0]
                .topics
                .iter()
                .map(|topic| (topic.name.as_str(), topic.methods.as_slice()))
                .collect::<Vec<_>>(),
            vec![
                ("Печать", &["Итог".to_string()][..]),
                ("Расчёты", &["Итог".to_string()][..])
            ]
        );
    }

    #[test]
    fn configured_topics_preserve_case_sensitive_names() {
        let module = Module {
            key: ModuleKey::new("Рабочий", "CommonModule.Темы", None),
            name: "Темы".into(),
            methods: ["А", "Б"]
                .into_iter()
                .map(|name| Method {
                    name: name.into(),
                    export: true,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let settings = Settings {
            topics: [("API", "А"), ("api", "Б")]
                .into_iter()
                .map(|(name, method)| TopicRule {
                    name: name.into(),
                    modules: vec!["Темы".into()],
                    methods: vec![method.into()],
                })
                .collect(),
            ..Default::default()
        };
        let graph = crate::metrics(
            &Snapshot {
                modules: vec![module],
                ..Default::default()
            },
            &settings,
            &Default::default(),
        );
        assert_eq!(
            (
                graph.modules[0].topic_source.clone(),
                graph.modules[0].topic_count
            ),
            (TopicSource::Settings, 2)
        );
        assert_eq!(
            graph.modules[0]
                .topics
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            vec!["API", "api"]
        );
    }
}
