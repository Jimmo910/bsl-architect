//! Subsystem quality, suggestions and placement hints.
use crate::{ComponentKey, Placement};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, PartialOrd)]
#[serde(deny_unknown_fields)]
pub struct ComponentsSettings {
    pub shared_data_max_users: u32,
    pub min_objects: u32,
    pub min_group: u32,
    pub cohesive_share: f64,
    pub dump_share: f64,
    pub interface_only: Vec<String>,
    pub suggest_min_objects: u32,
    pub suggest_min_shared_callers: u32,
    pub suggest_min_sites: u32,
    pub suggest_min_share: f64,
    pub suggest_covered_share: f64,
    pub ignore_suggestions: Vec<String>,
    pub generic_stems: Vec<String>,
    pub hint_min_sites: u32,
    pub exempt: Vec<String>,
    pub container_is_placement: bool,
}
impl Default for ComponentsSettings {
    fn default() -> Self {
        Self {
            shared_data_max_users: 5,
            min_objects: 4,
            min_group: 2,
            cohesive_share: 0.6,
            dump_share: 0.4,
            interface_only: vec![],
            suggest_min_objects: 5,
            suggest_min_shared_callers: 2,
            suggest_min_sites: 5,
            suggest_min_share: 0.3,
            suggest_covered_share: 0.8,
            ignore_suggestions: vec![],
            generic_stems: [
                "Настройки",
                "Настройка",
                "Обработка",
                "Обновление",
                "Выгрузка",
                "Загрузка",
                "Обмен",
                "Работа",
                "Получение",
                "Создание",
                "Заполнение",
                "Проверка",
                "Общий",
                "Общие",
                "Общего",
                "Сервис",
                "Утилиты",
                "Интеграция",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            hint_min_sites: 3,
            exempt: vec![],
            container_is_placement: false,
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct ContainerInfo {
    pub key: ComponentKey,
    pub direct_objects: Vec<String>,
    pub share: f64,
    pub dump: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionBasis {
    #[default]
    NameStem,
    Calls,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SubsystemSuggestion {
    pub name: String,
    pub objects: Vec<String>,
    pub basis: SuggestionBasis,
    pub shared_callers: u32,
    pub internal_sites: u32,
    pub current: Vec<ComponentKey>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum PlacementHintKind {
    #[default]
    Existing,
    Suggested,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlacementHint {
    /// Component key for Existing or suggestion name for Suggested.
    pub target: String,
    pub kind: PlacementHintKind,
    /// Call sites in either direction between this object and subsystem or suggestion members.
    pub sites: u32,
    /// Evidence for a confident match.
    pub basis: HintBasis,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum HintBasis {
    #[default]
    Group,
    Name,
    Mutual,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnplacedObject {
    pub object: String,
    pub placement: Placement,
    #[serde(deserialize_with = "required_nullable")]
    pub hint: Option<PlacementHint>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct ComponentChangePair {
    pub a: ComponentKey,
    pub b: ComponentKey,
    pub shared: u32,
    pub degree: f64,
}
impl crate::ComponentsReport {
    /// Normalize quality lists without changing exact threshold decisions.
    pub fn normalize_quality(&mut self) {
        for c in &mut self.components {
            for group in &mut c.groups {
                group.sort();
                group.dedup();
            }
            // Reorder linked lists together to keep parts paired with users.
            if c.groups.len() == c.group_users.len() {
                let mut pairs: Vec<_> = std::mem::take(&mut c.groups)
                    .into_iter()
                    .zip(std::mem::take(&mut c.group_users))
                    .collect();
                for (_, users) in &mut pairs {
                    users.sort_by(|a, b| b.sites.cmp(&a.sites).then(a.component.cmp(&b.component)));
                }
                pairs.sort_by(|(a, _), (b, _)| b.len().cmp(&a.len()).then(a.cmp(b)));
                (c.groups, c.group_users) = pairs.into_iter().unzip();
            }
        }
        for c in &mut self.containers {
            c.direct_objects.sort();
            c.direct_objects.dedup();
        }
        self.containers.sort_by(|a, b| a.key.cmp(&b.key));
        for s in &mut self.suggestions {
            s.objects.sort();
            s.objects.dedup();
            s.current.sort();
            s.current.dedup();
        }
        self.suggestions.sort_by(|a, b| {
            b.objects
                .len()
                .cmp(&a.objects.len())
                .then(a.name.cmp(&b.name))
                .then(a.objects.cmp(&b.objects))
        });
        self.unplaced.sort();
    }
}

/// Require the nullable field in stored reports. Absence differs from explicit null.
pub(crate) fn required_nullable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

impl ComponentsSettings {
    /// Mask and rejected suggestion order does not affect calculations.
    pub fn normalize(&mut self) {
        self.interface_only.sort();
        self.ignore_suggestions.sort();
        self.generic_stems.sort();
        self.exempt.sort();
    }
}

impl SubsystemSuggestion {
    /// Keep the object project in the suggestion key for labels and revision matching.
    pub fn component_key(&self) -> ComponentKey {
        let project = self
            .objects
            .first()
            .and_then(|o| o.split_once(':'))
            .map_or("", |(p, _)| p);
        ComponentKey::new(project, &self.name)
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    #[test]
    fn component_labels_prefer_head_paths_and_disambiguate_projects() {
        let base = Snapshot {
            projects: vec![Project {
                name: "Рабочий".into(),
                ..Default::default()
            }],
            subsystems: vec![Subsystem {
                project: "Рабочий".into(),
                path: "КОРЕНЬ/ЛИСТ".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut head = base.clone();
        head.subsystems[0].path = "Корень/Лист".into();
        let labels = label::LabelContext::new(&head, Some(&base));
        assert_eq!(
            labels.component(&ComponentKey::new("Рабочий", "корень/лист")),
            "Корень/Лист"
        );
        assert_eq!(
            labels.component(&ComponentKey::new("Рабочий", "Неизвестная")),
            "Неизвестная"
        );
        head.projects.push(Project {
            name: "Второй".into(),
            ..Default::default()
        });
        let labels = label::LabelContext::new(&head, Some(&base));
        assert_eq!(
            labels.component(&ComponentKey::new("Рабочий", "корень/лист")),
            "Рабочий: Корень/Лист"
        );
        assert_eq!(
            labels.component(&ComponentKey::new("", "Предложение")),
            "Предложение"
        );
    }
    #[test]
    fn nullable_quality_fields_are_required_and_null_round_trips() {
        let info = HistoryInfo::default();
        let mut value = serde_json::to_value(&info).unwrap();
        assert_eq!(
            serde_json::from_value::<HistoryInfo>(value.clone()).unwrap(),
            info
        );
        value.as_object_mut().unwrap().remove("ccp_inside_share");
        assert!(
            serde_json::from_value::<HistoryInfo>(value)
                .unwrap_err()
                .to_string()
                .contains("ccp_inside_share")
        );
        let object = UnplacedObject {
            object: "Рабочий:CommonModule.А".into(),
            ..Default::default()
        };
        let mut value = serde_json::to_value(&object).unwrap();
        assert_eq!(
            serde_json::from_value::<UnplacedObject>(value.clone()).unwrap(),
            object
        );
        value.as_object_mut().unwrap().remove("hint");
        assert!(
            serde_json::from_value::<UnplacedObject>(value)
                .unwrap_err()
                .to_string()
                .contains("hint")
        );
    }
    #[test]
    fn normalization_sorts_quality_lists_and_keeps_rounded_decisions() {
        let mut report = ComponentsReport {
            components: vec![ComponentMetrics {
                key: ComponentKey::new("П", "Лист"),
                groups: vec![vec!["Б".into()], vec!["В".into(), "А".into()]],
                group_users: vec![vec![], vec![]],
                mixed: true,
                share: 0.3333,
                dump: true,
                ..Default::default()
            }],
            suggestions: vec![SubsystemSuggestion {
                name: "Предложение".into(),
                objects: vec!["Б".into(), "А".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        report.normalize();
        assert_eq!(
            report.components[0].groups,
            [vec!["А".to_owned(), "В".to_owned()], vec!["Б".to_owned()]]
        );
        assert_eq!(report.suggestions[0].objects, ["А", "Б"]);
        assert_eq!(
            (
                report.components[0].mixed,
                report.components[0].share,
                report.components[0].dump
            ),
            (true, 0.3333, true)
        );
        let first = serde_json::to_string(&report).unwrap();
        report.normalize();
        assert_eq!(serde_json::to_string(&report).unwrap(), first);
    }
}

impl PlacementHint {
    /// Placement hint with a readable target and rationale.
    pub fn text(&self, project: &str, labels: &crate::label::LabelContext) -> String {
        use crate::label::inline_code;
        let basis = match self.basis {
            HintBasis::Group => "belongs to the suggested group",
            HintBasis::Name => "by name",
            HintBasis::Mutual => "by mutual calls",
        };
        match self.kind {
            PlacementHintKind::Existing => format!(
                "add to existing subsystem {} ({basis})",
                inline_code(&labels.component(&ComponentKey(self.target.clone())))
            ),
            PlacementHintKind::Suggested => format!(
                "create subsystem {} for this placement ({basis})",
                inline_code(&labels.component(&ComponentKey::new(project, &self.target)))
            ),
        }
    }
}

impl crate::ComponentMetrics {
    /// Every large part has users and their user sets are pairwise disjoint.
    pub fn separate_users(&self, min_group: u32) -> bool {
        let users: Vec<std::collections::BTreeSet<_>> = self
            .groups
            .iter()
            .zip(&self.group_users)
            .filter(|(group, users)| group.len() >= min_group as usize && !users.is_empty())
            .map(|(_, users)| users.iter().map(|u| &u.component).collect())
            .collect();
        users.len() >= 2
            && users
                .iter()
                .enumerate()
                .all(|(i, a)| users[i + 1..].iter().all(|b| a.is_disjoint(b)))
    }
    /// List part users in metric order and count hidden names.
    /// Always show at least one available name.
    ///
    /// When `shares` is supplied, show interface usage in parentheses
    /// only for users included by name.
    pub fn users_text(
        &self,
        group: usize,
        min_group: u32,
        labels: &crate::label::LabelContext,
        limit: usize,
        mut shares: Option<&mut UserShares<'_>>,
    ) -> String {
        if self
            .groups
            .get(group)
            .is_none_or(|g| g.len() < min_group as usize)
        {
            return String::new();
        }
        let Some(users) = self.group_users.get(group).filter(|u| !u.is_empty()) else {
            return String::new();
        };
        let shown = limit.max(1);
        let mut names = Vec::with_capacity(users.len());
        for (i, user) in users.iter().enumerate() {
            let label = crate::label::inline_code(&labels.component(&user.component));
            let share = shares
                .as_mut()
                .filter(|_| i < shown)
                .and_then(|shares| shares.take(&user.component, &self.key));
            names.push(match share {
                Some(share) => format!("{label} ({share})"),
                None => label,
            });
        }
        format!(". Used by: {}", crate::boundaries::short_list(&names, shown))
    }
}

/// Subsystem interface usage within a single message.
///
/// Track component edges and whether the unit has appeared.
/// Use one instance per comment item or summary entry.
/// Only the first fraction names the unit.
pub struct UserShares<'a> {
    edges: &'a [crate::ComponentEdge],
    unit_printed: bool,
}

impl<'a> UserShares<'a> {
    pub fn new(edges: &'a [crate::ComponentEdge]) -> Self {
        Self {
            edges,
            unit_printed: false,
        }
    }

    /// Share of the subsystem interface used by one caller.
    ///
    /// Show "2 of 10 subsystem interface methods" first, then just "3 of 10".
    /// Skip absent edges, empty interfaces and unused methods without
    /// consuming the unit label.
    fn take(&mut self, user: &ComponentKey, subsystem: &ComponentKey) -> Option<String> {
        let edge = self
            .edges
            .iter()
            .find(|edge| &edge.from == user && &edge.to == subsystem)?;
        if edge.interface_methods == 0 || edge.used_methods == 0 {
            return None;
        }
        let share = format!("{} of {}", edge.used_methods, edge.interface_methods);
        if std::mem::replace(&mut self.unit_printed, true) {
            return Some(share);
        }
        // Match the noun to the total number of interface methods.
        let word = crate::boundaries::counted_word(edge.interface_methods as usize, ["method", "methods"]);
        Some(format!("{share} subsystem interface {word}"))
    }
}

#[cfg(test)]
mod placement_contract_tests {
    use crate::*;
    #[test]
    fn paired_group_normalization_keeps_users_and_sorts_by_sites_then_key() {
        let user = |name: &str, sites| {
            let mut user = GroupUser {
                component: ComponentKey::new("П", name),
                ..Default::default()
            };
            user.sites = sites;
            user
        };
        let mut report = ComponentsReport {
            components: vec![ComponentMetrics {
                groups: vec![vec!["Б".into()], vec!["В".into(), "А".into()]],
                group_users: vec![vec![user("Б", 1)], vec![user("Г", 2), user("А", 2), user("В", 3)]],
                ..Default::default()
            }],
            ..Default::default()
        };
        report.normalize();
        assert_eq!(report.components[0].groups, [vec!["А", "В"], vec!["Б"]]);
        assert_eq!(
            report.components[0].group_users,
            [vec![user("В", 3), user("А", 2), user("Г", 2)], vec![user("Б", 1)]]
        );
        let first = report.clone();
        report.normalize();
        assert_eq!(report, first);
    }
    #[test]
    fn separation_requires_all_large_nonempty_user_sets_to_be_pairwise_disjoint() {
        let user = |name| {
            let mut user = GroupUser {
                component: ComponentKey::new("П", name),
                ..Default::default()
            };
            user.sites = 1;
            user
        };
        let mut c = ComponentMetrics {
            groups: vec![vec!["А".into(), "Б".into()]; 3],
            group_users: vec![vec![user("А")], vec![user("Б")], vec![user("В")]],
            ..Default::default()
        };
        assert!(c.separate_users(2));
        c.group_users[2].push(user("А"));
        assert!(!c.separate_users(2));
        c.groups[2].pop();
        assert!(c.separate_users(2));
        c.group_users[1].clear();
        assert!(!c.separate_users(2));
    }
}

#[cfg(test)]
mod user_text_tests {
    use crate::*;
    #[test]
    fn large_part_users_show_three_labels_and_the_exact_remainder() {
        let users = ["А", "Б", "В", "Г", "Д"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                let mut user = GroupUser {
                    component: ComponentKey::new("П", name),
                    ..Default::default()
                };
                user.sites = 5 - u32::try_from(i).unwrap();
                user
            })
            .collect();
        let mut component = ComponentMetrics {
            groups: vec![vec![
                "П:CommonModule.Первая".into(),
                "П:CommonModule.Вторая".into(),
            ]],
            group_users: vec![users],
            ..Default::default()
        };
        let labels = label::LabelContext::new(&Snapshot::default(), None);
        assert_eq!(
            component.users_text(0, 2, &labels, 3, None),
            ". Used by: `А`, `Б`, `В` and 2 more"
        );
        component.groups[0].pop();
        assert_eq!(component.users_text(0, 2, &labels, 3, None), "");
        component.groups[0].push("П:CommonModule.Вторая".into());
        component.group_users[0].clear();
        assert_eq!(component.users_text(0, 2, &labels, 3, None), "");
    }
}

#[cfg(test)]
mod user_share_tests {
    use crate::*;

    fn subsystem() -> ComponentKey {
        ComponentKey::new("П", "Часть")
    }
    /// Subsystem with one large part and users in the given order.
    fn component(users: &[&str]) -> ComponentMetrics {
        ComponentMetrics {
            key: subsystem(),
            groups: vec![vec![
                "П:CommonModule.Первая".into(),
                "П:CommonModule.Вторая".into(),
            ]],
            group_users: vec![
                users
                    .iter()
                    .map(|name| GroupUser {
                        component: ComponentKey::new("П", name),
                        sites: 1,
                    })
                    .collect(),
            ],
            ..Default::default()
        }
    }
    fn edge(from: &str, used: u32, interface: u32) -> ComponentEdge {
        ComponentEdge {
            from: ComponentKey::new("П", from),
            to: subsystem(),
            used_methods: used,
            interface_methods: interface,
            // Use distinct module counts to ensure only method shares appear.
            used_modules: 7,
            interface_modules: 9,
            ..Default::default()
        }
    }
    fn text(component: &ComponentMetrics, edges: &[ComponentEdge], limit: usize) -> String {
        let labels = label::LabelContext::new(&Snapshot::default(), None);
        component.users_text(0, 2, &labels, limit, Some(&mut UserShares::new(edges)))
    }

    #[test]
    fn three_users_get_shares_and_the_hidden_ones_only_the_remainder() {
        let component = component(&["А", "Б", "В", "Г", "Д"]);
        // The last two users have edges but no visible shares.
        let edges = [
            edge("А", 2, 10),
            edge("Б", 3, 10),
            edge("В", 1, 10),
            edge("Г", 4, 10),
            edge("Д", 5, 10),
        ];
        assert_eq!(
            text(&component, &edges, 3),
            ". Used by: `А` (2 of 10 subsystem interface methods), `Б` (3 of 10), `В` (1 of 10) and 2 more"
        );
        assert_eq!(
            text(&component, &edges, 0),
            ". Used by: `А` (2 of 10 subsystem interface methods) and 4 more"
        );
    }

    #[test]
    fn a_user_without_an_edge_is_named_without_brackets() {
        // The second user shares a component with its targets, so there is no edge.
        let component = component(&["А", "Б", "В"]);
        let edges = [edge("А", 2, 10), edge("В", 1, 10)];
        assert_eq!(
            text(&component, &edges, 3),
            ". Used by: `А` (2 of 10 subsystem interface methods), `Б`, `В` (1 of 10)"
        );
    }

    #[test]
    fn an_edge_of_another_direction_or_to_another_subsystem_gives_no_share() {
        let component = component(&["А", "Б"]);
        let mut reverse = edge("А", 2, 10);
        std::mem::swap(&mut reverse.from, &mut reverse.to);
        let mut elsewhere = edge("Б", 3, 10);
        elsewhere.to = ComponentKey::new("П", "Другая");
        assert_eq!(text(&component, &[reverse, elsewhere], 3), ". Used by: `А`, `Б`");
    }

    #[test]
    fn an_empty_interface_or_no_used_methods_give_no_share() {
        let component = component(&["А", "Б", "В"]);
        // The first two lack usable shares. The third gets the unit label.
        let edges = [edge("А", 0, 10), edge("Б", 3, 0), edge("В", 1, 4)];
        assert_eq!(
            text(&component, &edges, 3),
            ". Used by: `А`, `Б`, `В` (1 of 4 subsystem interface methods)"
        );
    }

    #[test]
    fn the_unit_words_go_to_the_first_user_with_a_share_and_survive_across_parts() {
        let mut component = component(&["А", "Б"]);
        component.groups.push(vec![
            "П:CommonModule.Третья".into(),
            "П:CommonModule.Четвёртая".into(),
        ]);
        component.group_users.push(vec![GroupUser {
            component: ComponentKey::new("П", "В"),
            sites: 1,
        }]);
        let edges = [edge("А", 2, 10), edge("Б", 3, 10), edge("В", 4, 10)];
        let labels = label::LabelContext::new(&Snapshot::default(), None);
        let mut shares = UserShares::new(&edges);
        assert_eq!(
            component.users_text(0, 2, &labels, 3, Some(&mut shares)),
            ". Used by: `А` (2 of 10 subsystem interface methods), `Б` (3 of 10)"
        );
        // The first part already named the unit. The second uses the short form.
        assert_eq!(
            component.users_text(1, 2, &labels, 3, Some(&mut shares)),
            ". Used by: `В` (4 of 10)"
        );
        // A new item resets the unit label.
        assert_eq!(
            component.users_text(1, 2, &labels, 3, Some(&mut UserShares::new(&edges))),
            ". Used by: `В` (4 of 10 subsystem interface methods)"
        );
    }

    #[test]
    fn the_unit_words_are_not_spent_by_a_user_without_a_share() {
        let mut component = component(&["А"]);
        component.groups.push(vec![
            "П:CommonModule.Третья".into(),
            "П:CommonModule.Четвёртая".into(),
        ]);
        component.group_users.push(vec![GroupUser {
            component: ComponentKey::new("П", "Б"),
            sites: 1,
        }]);
        let edges = [edge("Б", 2, 5)];
        let labels = label::LabelContext::new(&Snapshot::default(), None);
        let mut shares = UserShares::new(&edges);
        assert_eq!(
            component.users_text(0, 2, &labels, 3, Some(&mut shares)),
            ". Used by: `А`"
        );
        assert_eq!(
            component.users_text(1, 2, &labels, 3, Some(&mut shares)),
            ". Used by: `Б` (2 of 5 subsystem interface methods)"
        );
    }

    #[test]
    fn the_unit_word_agrees_with_the_interface_size() {
        let component = component(&["А"]);
        for (interface, expected) in [
            (1, "1 of 1 subsystem interface method"),
            (2, "1 of 2 subsystem interface methods"),
            (5, "1 of 5 subsystem interface methods"),
            (11, "1 of 11 subsystem interface methods"),
            (21, "1 of 21 subsystem interface methods"),
            (12, "1 of 12 subsystem interface methods"),
        ] {
            assert_eq!(
                text(&component, &[edge("А", 1, interface)], 3),
                format!(". Used by: `А` ({expected})")
            );
        }
    }
}

/// Shared container-only placement text with labels and an exact remainder.
pub fn container_only_text(
    containers: &[ComponentKey],
    labels: &crate::label::LabelContext,
    objects: usize,
) -> String {
    container_only_text_limited(containers, labels, objects, 3)
}

/// Shorten only the container list, preserving the explanation and remainder count.
pub fn container_only_text_limited(
    containers: &[ComponentKey],
    labels: &crate::label::LabelContext,
    objects: usize,
    limit: usize,
) -> String {
    use crate::boundaries::{counted_word, short_list};
    let names = containers
        .iter()
        .map(|c| crate::label::inline_code(&labels.component(c)))
        .collect::<Vec<_>>();
    // Keep at least one available container name.
    let names = short_list(&names, limit.max(1));
    // Match the verb to objects and the pronoun to containers.
    let subject = objects.min(2);
    let count = containers.len().min(2);
    let included = counted_word(subject, ["is", "are"]);
    let placement = counted_word(count, ["the parent subsystem", "the parent subsystems"]);
    let pronoun = counted_word(count, ["its", "their"]);
    format!("{included} assigned only to {placement} {names}, not to {pronoun} children")
}

#[cfg(test)]
mod container_text_tests {
    use crate::*;
    #[test]
    fn container_names_have_three_labels_a_remainder_and_agree_with_the_subject() {
        let keys: Vec<_> = ["А", "Б", "В", "Г"]
            .map(|name| ComponentKey::new("П", name))
            .into();
        let labels = label::LabelContext::new(&Snapshot::default(), None);
        assert_eq!(
            container_only_text(&keys[..1], &labels, 1),
            "is assigned only to the parent subsystem `А`, not to its children"
        );
        assert_eq!(
            container_only_text(&keys, &labels, 1),
            "is assigned only to the parent subsystems `А`, `Б`, `В` and 1 more, not to their children"
        );
        assert_eq!(
            container_only_text(&keys[..1], &labels, 21),
            "are assigned only to the parent subsystem `А`, not to its children"
        );
    }
}
