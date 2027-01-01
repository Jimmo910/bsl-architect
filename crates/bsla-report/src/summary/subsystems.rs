//! Short subsystem quality and co-change lists.
use bsla_core::{
    boundaries::{decimal, percent},
    label::{LabelContext, inline_code},
    *,
};
/// One entry per line with a shared family limit and round-robin allocation.
pub(super) fn summary(report: &Report) -> Vec<String> {
    rows(report)
        .iter()
        .flat_map(|block| block.lines().map(str::to_string).collect::<Vec<_>>())
        .collect()
}

fn rows(report: &Report) -> Vec<String> {
    let c = &report.head_metrics.components;
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    let mut rows = vec![quality_headline(c)];
    for (caption, items) in [
        ("Mixed subsystem", mixed_items(c, &labels)),
        ("High module share", dump_items(c, &labels)),
        ("Suggestion", suggestion_items(c, &labels)),
    ] {
        push_listing(&mut rows, caption, &items);
    }
    push_listing(&mut rows, "Part users", &part_users_items(report, &labels));
    push_listing(&mut rows, "Separating parts", &separable_items(report, &labels));
    push_listing(
        &mut rows,
        "Objects without components",
        &unplaced_items(c, &labels),
    );
    if let Some(history) = &report.history {
        push_history_rows(&mut rows, c, history, &labels);
    }
    rows
}

fn quality_headline(c: &ComponentsReport) -> String {
    let unplaced = |placement: Placement| c.unplaced.iter().filter(|o| o.placement == placement).count();
    format!(
        "Subsystem quality: mixed {}, high module share {}, suggestions {}, objects without components {} (containers only {}, adopted only {}, unassigned {}).",
        c.components.iter().filter(|c| c.mixed).count(),
        c.components.iter().filter(|c| c.dump).count() + c.containers.iter().filter(|c| c.dump).count(),
        c.suggestions.len(),
        c.unplaced.len(),
        unplaced(Placement::ContainerOnly),
        unplaced(Placement::AdoptedOnly),
        unplaced(Placement::None)
    )
}

fn mixed_items(c: &ComponentsReport, labels: &LabelContext) -> Vec<String> {
    c.components
        .iter()
        .filter(|c| c.mixed)
        .map(|c| {
            format!(
                "{}: parts {}",
                inline_code(&labels.component(&c.key)),
                c.groups.len()
            )
        })
        .collect()
}

fn dump_items(c: &ComponentsReport, labels: &LabelContext) -> Vec<String> {
    c.components
        .iter()
        .filter(|c| c.dump)
        .map(|c| format!("{}: {}", inline_code(&labels.component(&c.key)), percent(c.share)))
        .chain(c.containers.iter().filter(|c| c.dump).map(|c| {
            format!(
                "{} (container): {}",
                inline_code(&labels.component(&c.key)),
                percent(c.share)
            )
        }))
        .collect()
}

fn suggestion_items(c: &ComponentsReport, labels: &LabelContext) -> Vec<String> {
    c.suggestions
        .iter()
        .map(|s| {
            format!(
                "{}: objects {}, shared callers {}, internal sites {}",
                inline_code(&labels.component(&s.component_key())),
                s.objects.len(),
                s.shared_callers,
                s.internal_sites
            )
        })
        .collect()
}

fn part_users_items(report: &Report, labels: &LabelContext) -> Vec<String> {
    report
        .head_metrics
        .components
        .components
        .iter()
        .flat_map(|c| {
            c.groups
                .iter()
                .enumerate()
                .filter(|(i, g)| {
                    g.len() >= report.settings.effective.components.min_group as usize
                        && c.group_users.get(*i).is_some_and(|users| !users.is_empty())
                })
                .map(|(i, _)| part_users_record(report, labels, c, i))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn separable_items(report: &Report, labels: &LabelContext) -> Vec<String> {
    report
        .head_metrics
        .components
        .components
        .iter()
        .filter(|c| c.separate_users(report.settings.effective.components.min_group))
        .map(|c| {
            format!(
                "{}: different subsystems use different parts. Consider separating them.",
                inline_code(&labels.component(&c.key))
            )
        })
        .collect()
}

fn unplaced_items(c: &ComponentsReport, labels: &LabelContext) -> Vec<String> {
    let mut unplaced = bare_objects_entry(c, labels);
    unplaced.extend(c.unplaced.iter().filter_map(|o| {
        let project = o.object.split_once(':').map_or("", |(p, _)| p);
        let hint = o.hint.as_ref()?.text(project, labels);
        Some(format!("{}: {hint}.", inline_code(&labels.object(&o.object))))
    }));
    unplaced
}

// Co-changes within components, subsystem pairs and module pairs without a shared component.
fn push_history_rows(
    rows: &mut Vec<String>,
    c: &ComponentsReport,
    history: &HistoryInfo,
    labels: &LabelContext,
) {
    rows.push(format!(
        "Co-changes within a component or family: {}.",
        history
            .ccp_inside_share
            .map_or_else(|| "no strong pairs across objects".into(), percent)
    ));
    let components: Vec<_> = history
        .component_pairs
        .iter()
        .map(|p| {
            format!(
                "{} and {} (shared changes {}, strength {})",
                inline_code(&labels.component(&p.a)),
                inline_code(&labels.component(&p.b)),
                p.shared,
                decimal(p.degree, 2)
            )
        })
        .collect();
    if !components.is_empty() {
        push_listing(rows, "Strong subsystem pairs", &components);
    }
    let placed = PlacedObjects::new(c);
    let has_component = |key: &ModuleKey| placed.contains(key);
    let pairs: Vec<_> = history
        .pairs
        .iter()
        .filter(|p| !p.same_component && !p.same_family)
        .collect();
    for (caption, is_placed) in [
        ("Strong module pairs across components", true),
        ("Strong module pairs with at least one unplaced object", false),
    ] {
        let items: Vec<_> = pairs
            .iter()
            .filter(|p| (has_component(&p.a) && has_component(&p.b)) == is_placed)
            .map(|p| {
                format!(
                    "{} and {} (shared changes {})",
                    inline_code(&labels.module(&p.a)),
                    inline_code(&labels.module(&p.b)),
                    p.shared
                )
            })
            .collect();
        if !items.is_empty() {
            push_listing(rows, caption, &items);
        }
    }
}

/// One large subsystem part and its users per list entry.
///
/// Drop shares with their labels. Retry from the start without shares
/// only if even the smallest list exceeds 298 characters.
fn part_users_record(
    report: &Report,
    labels: &LabelContext,
    component: &ComponentMetrics,
    part: usize,
) -> String {
    let min_group = report.settings.effective.components.min_group;
    let objects = component.groups.get(part).map_or(0, Vec::len);
    let mut text = String::new();
    'fit: for edges in [Some(report.head_metrics.components.edges.as_slice()), None] {
        for limit in (0..=3).rev() {
            text = format!(
                "{}: part {}, {objects} {}{}.",
                inline_code(&labels.component(&component.key)),
                part + 1,
                boundaries::counted_word(objects, ["object", "objects"]),
                component.users_text(
                    part,
                    min_group,
                    labels,
                    limit,
                    edges.map(UserShares::new).as_mut()
                )
            );
            if text.chars().count() <= 298 {
                break 'fit;
            }
        }
    }
    text
}

/// Group objects without hints in the first entry. Sort by folded label,
/// show up to three names and a remainder, and include the bullet in the 300-character limit.
/// Return nothing if all objects have hints.
fn bare_objects_entry(c: &ComponentsReport, labels: &LabelContext) -> Vec<String> {
    const LEAD: &str = "no clear candidate. Choose a subsystem based on the purpose of the object: ";
    let mut names: Vec<_> = c
        .unplaced
        .iter()
        .filter(|o| o.hint.is_none())
        .map(|o| labels.object(&o.object))
        .collect();
    names.sort_by_cached_key(|label| (name::fold(label), label.clone()));
    let codes: Vec<_> = names.iter().map(|label| inline_code(label)).collect();
    let budget = 300 - "- ".chars().count() - LEAD.chars().count() - ".".chars().count();
    if codes.is_empty() {
        return Vec::new();
    }
    let shown = bsla_core::boundaries::short_list_with_budget(&codes, 3, budget);
    vec![format!("{LEAD}{shown}.")]
}

#[cfg(test)]
mod unplaced_tests;

/// Split strong pairs into cross-component pairs and pairs with unplaced objects.
/// A module object is placed if it belongs to at least one component.
/// The summary and map normalize project and owner with `name::nfc`
/// and fold the owner with `name::fold` to handle case and Unicode variants.
pub(crate) struct PlacedObjects(std::collections::BTreeSet<String>);

impl PlacedObjects {
    /// Snapshot objects belonging to at least one component.
    pub(crate) fn new(components: &ComponentsReport) -> Self {
        Self(
            components
                .placements
                .iter()
                .filter(|p| !p.components.is_empty())
                .map(|p| object_identity(&p.object))
                .collect(),
        )
    }

    /// Check whether a component contains the module object.
    pub(crate) fn contains(&self, key: &ModuleKey) -> bool {
        self.0
            .contains(&object_identity(&format!("{}:{}", key.project(), key.owner())))
    }
}

fn object_identity(value: &str) -> String {
    value.split_once(':').map_or_else(
        || name::nfc(value),
        |(project, owner)| format!("{}:{}", name::nfc(project), name::fold(&name::nfc(owner))),
    )
}
// Use the shared format of five entries up to 300 characters and a remainder line.
fn push_listing(rows: &mut Vec<String>, caption: &str, items: &[String]) {
    let lines = super::listing(&format!("{caption}:"), items.to_vec());
    if !lines.is_empty() {
        rows.push(lines.join("\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summary_shows_component_pairs_even_without_any_strong_module_pair() {
        let report = Report {
            history: Some(HistoryInfo {
                component_pairs: vec![ComponentChangePair {
                    a: ComponentKey::new("П", "Первая"),
                    b: ComponentKey::new("П", "Вторая"),
                    shared: 5,
                    degree: 1.0,
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let rows = rows(&report);
        assert_eq!(
            rows[2],
            "Strong subsystem pairs:\n- `Первая` and `Вторая` (shared changes 5, strength 1.00)"
        );
        assert!(!rows.join(" ").contains("П:"));
    }
    #[test]
    fn summary_separates_different_components_from_missing_placement() {
        let key = |n| ModuleKey::new("П", &format!("CommonModule.{n}"), None);
        let mut report = Report {
            history: Some(HistoryInfo {
                pairs: vec![
                    ChangePair {
                        a: key("А"),
                        b: key("Б"),
                        shared: 5,
                        ..Default::default()
                    },
                    ChangePair {
                        a: key("А"),
                        b: key("В"),
                        shared: 6,
                        ..Default::default()
                    },
                    ChangePair {
                        a: key("Г"),
                        b: key("Д"),
                        shared: 7,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        report.head_metrics.components.placements = [("А", "Первая"), ("Б", "Вторая")]
            .iter()
            .map(|(n, c)| ObjectPlacement {
                object: format!("П:CommonModule.{n}"),
                components: vec![ComponentKey::new("П", c)],
                placement: Placement::Placed,
                ..Default::default()
            })
            .collect();
        let rows = rows(&report);
        assert_eq!(
            rows[2],
            "Strong module pairs across components:\n- `А` and `Б` (shared changes 5)"
        );
        assert_eq!(
            rows[3],
            "Strong module pairs with at least one unplaced object:\n- `А` and `В` (shared changes 6)\n- `Г` and `Д` (shared changes 7)"
        );
    }
    #[test]
    fn quality_summary_keeps_each_list_and_caps_items_with_shared_labels() {
        let mut report = Report::default();
        report.head_metrics.components.components = (0..12)
            .map(|n| ComponentMetrics {
                key: ComponentKey::new("П", &format!("Лист{n:02}")),
                mixed: true,
                dump: true,
                groups: vec![vec!["А".into()], vec!["Б".into()]],
                ..Default::default()
            })
            .collect();
        report.head_metrics.components.suggestions = (0..12)
            .map(|n| SubsystemSuggestion {
                name: format!("Группа{n:02}"),
                objects: vec!["П:CommonModule.А".into()],
                ..Default::default()
            })
            .collect();
        let rows = rows(&report);
        assert_eq!(rows.len(), 4);
        assert!(rows[1].contains("`Лист04`"));
        assert!(!rows.join(" ").contains("`Лист05`"));
        assert!(rows[3].contains("`Группа04`"));
        assert!(rows[3].ends_with("and 7 more - see the full architecture map"));
        assert!(!rows.join(" ").contains("П:"));
    }
}

#[cfg(test)]
mod placement_text_tests {
    use super::*;
    #[test]
    fn quality_text_guard_covers_users_bases_absent_hints_decimal_point_and_list_limits() {
        let mut report = Report::default();
        let labels = LabelContext::new(&report.head, None);
        let user = |name, sites| {
            let mut user = GroupUser {
                component: ComponentKey::new("П", name),
                ..Default::default()
            };
            user.sites = sites;
            user
        };
        report.head_metrics.components.components = vec![ComponentMetrics {
            key: ComponentKey::new("П", "Части"),
            mixed: true,
            dump: true,
            share: 0.125,
            groups: vec![vec!["А".into(), "Б".into()], vec!["В".into(), "Г".into()]],
            group_users: vec![vec![user("Первый", 2)], vec![user("Второй", 1)]],
            ..Default::default()
        }];
        // Two users use three and one of the ten interface methods respectively.
        report.head_metrics.components.edges = [("Первый", 3), ("Второй", 1)]
            .into_iter()
            .map(|(from, used)| ComponentEdge {
                from: ComponentKey::new("П", from),
                to: ComponentKey::new("П", "Части"),
                interface_methods: 10,
                used_methods: used,
                ..Default::default()
            })
            .collect();
        report.head_metrics.components.unplaced = [
            None,
            Some(HintBasis::Group),
            Some(HintBasis::Name),
            Some(HintBasis::Mutual),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, basis)| UnplacedObject {
            object: format!("П:Document.Объект{i}"),
            hint: basis.map(|basis| PlacementHint {
                target: if basis == HintBasis::Group {
                    "Группа".into()
                } else {
                    "П:Цель".into()
                },
                kind: if basis == HintBasis::Group {
                    PlacementHintKind::Suggested
                } else {
                    PlacementHintKind::Existing
                },
                basis,
                ..Default::default()
            }),
            ..Default::default()
        })
        .collect();
        let rows = rows(&report);
        let text = rows.join("\n");
        for expected in [
            "12.5%",
            // Each independent entry names the unit.
            "- `Части`: part 1, 2 objects. Used by: `Первый` (3 of 10 subsystem interface methods).",
            "- `Части`: part 2, 2 objects. Used by: `Второй` (1 of 10 subsystem interface methods).",
            "different subsystems use different parts. Consider separating them",
            "no clear candidate",
            "belongs to the suggested group",
            "by name",
            "by mutual calls",
            "`Document.Объект0`",
        ] {
            assert!(text.contains(expected), "{expected}: {text}");
        }
        for line in text.lines() {
            assert!(line.chars().count() <= 300, "{line}");
        }
        // The English display kind matches the raw kind. Require all four
        // labels in code spans and reject any additional raw occurrences.
        let mut prose = text.clone();
        for i in 0..4 {
            let label = format!("`Document.Объект{i}`");
            assert_eq!(text.matches(&label).count(), 1);
            prose = prose.replace(&label, "");
        }
        for key in ["П:", "Document.", "CommonModule.", "0.125"] {
            assert!(!prose.contains(key));
        }
        let unplaced = rows
            .iter()
            .find(|r| r.starts_with("Objects without components:"))
            .unwrap();
        assert_eq!(unplaced.lines().filter(|r| r.starts_with("- ")).count(), 4);
        assert_eq!(labels.component(&ComponentKey::new("П", "Цель")), "Цель");
    }
}

#[cfg(test)]
mod family_limit_tests {
    use super::*;
    #[test]
    fn all_quality_lists_survive_the_outer_family_limit() {
        let user = |name| {
            let mut user = GroupUser {
                component: ComponentKey::new("П", name),
                ..Default::default()
            };
            user.sites = 1;
            user
        };
        let key = |name| ModuleKey::new("П", &format!("CommonModule.{name}"), None);
        let mut report = Report {
            history: Some(HistoryInfo {
                component_pairs: vec![ComponentChangePair {
                    a: ComponentKey::new("П", "А"),
                    b: ComponentKey::new("П", "Б"),
                    ..Default::default()
                }],
                pairs: vec![
                    ChangePair {
                        a: key("А"),
                        b: key("Б"),
                        ..Default::default()
                    },
                    ChangePair {
                        a: key("В"),
                        b: key("Г"),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        report.head_metrics.components = ComponentsReport {
            components: vec![ComponentMetrics {
                key: ComponentKey::new("П", "Части"),
                mixed: true,
                dump: true,
                groups: vec![vec!["А".into(), "Б".into()], vec!["В".into(), "Г".into()]],
                group_users: vec![vec![user("А")], vec![user("Б")]],
                ..Default::default()
            }],
            placements: ["А", "Б"]
                .into_iter()
                .map(|n| ObjectPlacement {
                    object: format!("П:CommonModule.{n}"),
                    components: vec![ComponentKey::new("П", n)],
                    ..Default::default()
                })
                .collect(),
            suggestions: vec![SubsystemSuggestion {
                name: "Группа".into(),
                ..Default::default()
            }],
            unplaced: vec![UnplacedObject {
                object: "П:CommonModule.В".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let text = crate::summary::families(&report);
        for caption in [
            "Part users:",
            "Separating parts:",
            "Objects without components:",
            "Strong subsystem pairs:",
            "Strong module pairs across components:",
            "Strong module pairs with at least one unplaced object:",
        ] {
            assert!(text.contains(caption), "{caption}: {text}");
        }
        assert!(text.contains("- `В` and `Г` (shared changes 0)"));
    }
}

#[cfg(test)]
mod summary_render_tests {
    use super::*;
    #[test]
    fn large_part_users_are_shown_without_mixed_and_fit_the_line_budget() {
        let mut r = Report::default();
        r.head_metrics.components.components.push(ComponentMetrics {
            key: ComponentKey::new("П", &"Ч".repeat(75)),
            mixed: false,
            groups: vec![vec!["А".into(), "Б".into()]],
            group_users: vec![
                (0..4)
                    .map(|i| GroupUser {
                        component: ComponentKey::new("П", &format!("{}{i}", "П".repeat(74))),

                        ..Default::default()
                    })
                    .collect(),
            ],
            ..Default::default()
        });
        let text = rows(&r).join("\n");
        let part = text.lines().find(|line| line.contains("Used by:")).unwrap();
        assert!(part.chars().count() <= 300, "{part}");
        assert_eq!(part.matches('`').count(), 6, "{part}");
        assert!(part.ends_with(" and 2 more."), "{part}");
        assert!(!text.contains("Mixed subsystem:"));
        r.head_metrics.components.components[0].groups[0].truncate(1);
        assert!(!rows(&r).join("\n").contains("Part users:"));
    }
}

#[cfg(test)]
mod user_share_tests {
    use super::*;
    fn key(name: &str) -> ComponentKey {
        ComponentKey::new("П", name)
    }
    fn user(name: &str) -> GroupUser {
        GroupUser {
            component: key(name),
            sites: 1,
        }
    }
    fn edge(from: &str, to: &ComponentKey, used: u32, interface: u32) -> ComponentEdge {
        ComponentEdge {
            from: key(from),
            to: to.clone(),
            used_methods: used,
            interface_methods: interface,
            ..Default::default()
        }
    }
    /// Report with one subsystem, two objects per part and users for each part.
    fn report(subsystem: &str, users: &[&[&str]], edges: Vec<ComponentEdge>) -> Report {
        let mut report = Report::default();
        report.head_metrics.components.components.push(ComponentMetrics {
            key: key(subsystem),
            groups: users.iter().map(|_| vec!["А".into(), "Б".into()]).collect(),
            group_users: users
                .iter()
                .map(|part| part.iter().map(|u| user(u)).collect())
                .collect(),
            ..Default::default()
        });
        report.head_metrics.components.edges = edges;
        report
    }
    fn records(report: &Report) -> Vec<String> {
        let text = rows(report).join("\n");
        text.lines()
            .skip_while(|line| *line != "Part users:")
            .skip(1)
            .take_while(|line| line.starts_with("- "))
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn each_record_prints_the_unit_words_once_and_skips_users_without_a_share() {
        let part = key("Части");
        let report = report(
            "Части",
            &[&["А", "Б", "В"], &["Б"]],
            // The third user shares a component with its targets, so there is no edge.
            vec![edge("А", &part, 2, 5), edge("Б", &part, 1, 5)],
        );
        assert_eq!(
            records(&report),
            [
                "- `Части`: part 1, 2 objects. Used by: `А` (2 of 5 subsystem interface methods), `Б` (1 of 5), `В`.",
                "- `Части`: part 2, 2 objects. Used by: `Б` (1 of 5 subsystem interface methods).",
            ]
        );
    }

    #[test]
    fn a_long_record_keeps_the_share_of_every_shown_user_and_stays_within_the_line_budget() {
        let subsystem = "Ч".repeat(75);
        let part = key(&subsystem);
        let users: Vec<String> = (0..4).map(|i| format!("{}{i}", "П".repeat(74))).collect();
        let refs: Vec<&str> = users.iter().map(String::as_str).collect();
        let edges = refs.iter().map(|u| edge(u, &part, 1, 3)).collect();
        let report = report(&subsystem, &[&refs], edges);
        // Two names with shares exceed 298 characters. Keep one name, its share and the remainder.
        assert_eq!(
            records(&report),
            [format!(
                "- `{subsystem}`: part 1, 2 objects. Used by: `{}` (1 of 3 subsystem interface methods) and 3 more.",
                users[0]
            )]
        );
    }

    #[test]
    fn the_shares_go_away_only_when_the_record_does_not_fit_even_at_the_smallest_limit() {
        let subsystem = "Ч".repeat(60);
        let part = key(&subsystem);
        let users: Vec<String> = (1..=2).map(|i| format!("{}{i}", "П".repeat(169))).collect();
        let refs: Vec<&str> = users.iter().map(String::as_str).collect();
        let edges = refs.iter().map(|u| edge(u, &part, 1, 3)).collect();
        let report = report(&subsystem, &[&refs], edges);
        // One name fits only without its share. Restart selection without shares.
        let record = records(&report).pop().unwrap();
        assert_eq!(
            record,
            format!(
                "- `{subsystem}`: part 1, 2 objects. Used by: `{}` and 1 more.",
                users[0]
            )
        );
        assert!(record.chars().count() <= 300);
    }
}

#[cfg(test)]
mod list_budget_tests {
    use super::*;
    #[test]
    fn summary_keeps_five_fitting_records_and_counts_every_hidden_record() {
        let mut r = Report::default();
        r.head_metrics.components.suggestions = [
            "Д".repeat(310),
            "А".into(),
            "Б".into(),
            "В".into(),
            "Г".into(),
            "Е".into(),
        ]
        .into_iter()
        .map(|name| SubsystemSuggestion {
            name,
            ..Default::default()
        })
        .collect();
        let text = rows(&r).join("\n");
        // Keep five entries in order, shorten entries over 300 characters
        // and count the sixth in one remainder line.
        let records: Vec<_> = text
            .lines()
            .filter(|l| l.starts_with("- ") && !l.starts_with("- and "))
            .collect();
        assert_eq!(records.len(), 5);
        assert!(
            records[0].ends_with("... - see the full architecture map"),
            "{}",
            records[0]
        );
        assert_eq!(
            records[1..],
            [
                "- `А`: objects 0, shared callers 0, internal sites 0",
                "- `Б`: objects 0, shared callers 0, internal sites 0",
                "- `В`: objects 0, shared callers 0, internal sites 0",
                "- `Г`: objects 0, shared callers 0, internal sites 0",
            ]
        );
        assert!(text.ends_with("\n- and 1 more - see the full architecture map"));
        assert!(!text.contains("`Е`"));
        for line in text.lines() {
            assert!(line.chars().count() <= 300, "{line}");
        }
    }
}
