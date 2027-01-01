#![allow(dead_code)]

use bsla_core::label::prose_parts;
use bsla_core::*;
use std::collections::BTreeSet;

pub fn key(name: &str) -> ModuleKey {
    ModuleKey::new("Расширение", &format!("CommonModule.{name}"), None)
}

pub fn module(name: &str) -> Module {
    Module {
        key: key(name),
        project: "Расширение".into(),
        role: ProjectRole::Production,
        kind: ModuleKind::CommonModule,
        owner: format!("CommonModule.{name}"),
        part: Some("ManagerModule".into()),
        name: name.into(),
        path: format!("Расширение/src/CommonModules/{name}/Module.bsl"),
        uuid: Some(format!("uuid-{name}")),
        belonging: Belonging::Own,
        common: Some(CommonModuleProps {
            server: true,
            client_managed: false,
            client_ordinary: false,
            external_connection: false,
            server_call: true,
            global: false,
            privileged: false,
            return_values_reuse: "DontUse".into(),
        }),
        lines: 5,
        methods: vec![Method {
            name: "Получить".into(),
            kind: MethodKind::Function,
            export: true,
            line_start: 1,
            line_end: 5,
            name_line: 1,
            header_end_line: 1,
            name_col: 8,
            params: vec!["Значение".into(), "Параметры".into()],
            parameters: vec![
                Param {
                    name: "Значение".into(),
                    ..Default::default()
                },
                Param {
                    name: "Параметры".into(),
                    ..Default::default()
                },
            ],
            context: MethodContext::Server,
            complexity: 2,
            loops: vec![Span {
                start_line: 2,
                start_col: 4,
                end_line: 4,
                end_col: 14,
            }],
            annotations: vec![Annotation {
                name: "НаСервере".into(),
                argument: Some("Аргумент".into()),
            }],
            body_hash: "a".repeat(64),
            signature_hash: "b".repeat(64),
            body_sketch: vec![1, 2, 3],
            module_vars_used: vec!["Кеш".into()],
            ..Default::default()
        }],
        module_vars: vec![ModuleVar {
            name: "Кеш".into(),
            export: false,
            line: 1,
        }],
        ..Default::default()
    }
}

pub fn edge() -> Edge {
    Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Both,
        from_module: Some(key("Клиент")),
        from_method: Some("Обновить".into()),
        from_object: Some("ScheduledJob.Обновление".into()),
        to: Target::Internal {
            module: key("Заплаты"),
            method: "Получить".into(),
        },
        file: "Расширение/src/CommonModules/Клиент/Module.bsl".into(),
        line: 3,
        col: 0,
        method_line: 3,
        method_col: 8,
        method_end_col: 16,
    }
}

pub fn unresolved() -> UnresolvedCall {
    UnresolvedCall {
        kind: UnresolvedKind::CommonModuleAccessor,
        module: key("Клиент"),
        method: Some("Обновить".into()),
        file: "Расширение/src/CommonModules/Клиент/Module.bsl".into(),
        line: 4,
        accessor: Some("ОбщегоНазначения.ОбщийМодуль".into()),
        literal_module: Some("Заплаты".into()),
    }
}

pub fn metrics(name: &str) -> ModuleMetrics {
    ModuleMetrics {
        module: key(name),
        ce: 5,
        ce_sites: 7,
        ce_external: 1,
        ce_by_name: 2,
        ca_files: 3,
        ca_sites: 4,
        ca_test_files: 1,
        ca_test_sites: 2,
        instability: Some(0.625),
        lcom4: 1,
        lcom4_groups: vec![vec!["Получить".into()]],
        topic_source: TopicSource::Settings,
        topics: vec![Topic {
            name: "Заплаты".into(),
            source: TopicSource::Settings,
            methods: vec!["Получить".into()],
        }],
        topic_count: 1,
        lines: 5,
        methods: 1,
        exports: 1,
        callers: vec![CallerUsage {
            module: key("Клиент"),
            test: false,
            sites: 4,
            methods_used: vec!["Получить".into()],
            exports_total: 1,
            topics_used: vec!["Заплаты".into()],
        }],
        callees: vec![CalleeUsage {
            module: key("Утилиты"),
            sites: 7,
        }],
        externals: vec![ExternalUsage {
            module: "ОбщегоНазначения".into(),
            sites: 1,
        }],
        unused_exports: vec![UnusedExport {
            method: "Проверить".into(),
            state: UnusedState::NoCalls,
        }],
        ..Default::default()
    }
}

pub fn cycle() -> Cycle {
    Cycle {
        modules: vec![key("Заплаты"), key("Утилиты")],
        edges: vec![
            CycleEdge {
                from: key("Заплаты"),
                to: key("Утилиты"),
                sites: 1,
            },
            CycleEdge {
                from: key("Утилиты"),
                to: key("Заплаты"),
                sites: 2,
            },
        ],
    }
}

pub fn finding(level: Level) -> Finding {
    Finding {
        rule: "ce".into(),
        level,
        module: Some(key("Заплаты")),
        title: "module depends on more modules".into(),
        advice: Some("check whether the new dependency is necessary.".into()),
        message: "Outgoing coupling increased from 3 to 5".into(),
        sites: vec![SiteRef {
            file: "Расширение/src/CommonModules/Клиент/Module.bsl".into(),
            line: 3,
        }],
        value: Some(5),
        base_value: Some(3),
        threshold: Some(20),
        ..Default::default()
    }
}

pub fn report(mode: ReportMode) -> Report {
    let head = sample_head();
    let head_metrics = sample_head_metrics();
    let mut base = head.clone();
    base.revision.sha = Some("0123456789abcdef".into());
    base.revision.label = "base".into();
    let mut base_metrics = head_metrics.clone();
    base_metrics.modules[0].ce = 3;
    base_metrics.modules[0].ca_files = 4;
    base_metrics.modules[0].instability = Some(0.4286);
    let diff = sample_diff(&base_metrics);
    let query = sample_query();
    Report {
        schema_version: SCHEMA_VERSION.into(),
        tool: ToolInfo {
            analyzer_version: "0.2.0".into(),
            bsl_ls_version: "1.1.0-rc.10".into(),
            java_version: "21".into(),
        },
        run_mode: RunMode::Block,
        settings: SettingsBlock {
            file: Some("bsl-architect.toml".into()),
            effective: Settings::default(),
            deviations: vec![],
        },
        head,
        head_metrics,
        base: (mode == ReportMode::Diff).then_some(base),
        base_metrics: (mode == ReportMode::Diff).then_some(base_metrics),
        diff: (mode == ReportMode::Diff).then_some(diff),
        query: (mode == ReportMode::Query).then_some(query),
        mode,
        findings: vec![finding(Level::Warn)],
        summary: Summary {
            modules: 1,
            methods: 1,
            edges: 1,
            cycles: 1,
            unresolved: 1,
            unparsed: 1,
            discrepancies_unexplained: 0,
            findings_info: 0,
            findings_warn: 1,
            findings_block: 0,
            exit_code: 74,
            exit_reason: "Warnings present".into(),
        },
        ..Default::default()
    }
}

fn sample_head() -> Snapshot {
    Snapshot {
        object_belongings: Default::default(),
        subsystems: vec![],
        revision: Revision {
            sha: Some("fedcba9876543210".into()),
            dirty: false,
            label: "head".into(),
        },
        projects: vec![Project {
            name: "Расширение".into(),
            role: ProjectRole::Production,
            configuration_name: "Расширение".into(),
            uuid: "uuid-project".into(),
            is_extension: true,
            name_prefix: Some("Расш_".into()),
        }],
        modules: vec![module("Заплаты")],
        edges: vec![edge()],
        unresolved: vec![unresolved()],
        unparsed: vec![UnparsedFile {
            file: "Расширение/src/Ошибка.bsl".into(),
            line: Some(2),
            reason: "Unterminated string".into(),
        }],
        discrepancies: vec![Discrepancy {
            kind: DiscrepancyKind::OwnOnly,
            file: edge().file,
            line: 3,
            col: 0,
            target_module: Some("Заплаты".into()),
            target_method: Some("Получить".into()),
            explained: Some("global-unqualified".into()),
            detail: "Unqualified call".into(),
        }],
        unclassified_receivers: 1,
    }
}

fn sample_head_metrics() -> GraphMetrics {
    GraphMetrics {
        components: Default::default(),
        modules: vec![metrics("Заплаты")],
        cycles: vec![cycle()],
        sdp_violations: vec![SdpViolation {
            from: key("Клиент"),
            to: key("Заплаты"),
            from_instability: 0.5,
            to_instability: 0.625,
        }],

        ..Default::default()
    }
}

fn sample_diff(base_metrics: &GraphMetrics) -> DiffResult {
    DiffResult {
        modules_changed: vec![key("Заплаты")],
        edges_added: vec![ModuleEdgeDelta {
            from: key("Клиент"),
            to: key("Заплаты"),
            sites: 1,
        }],
        edges_removed: vec![ModuleEdgeDelta {
            from: key("Заплаты"),
            to: key("Утилиты"),
            sites: 2,
        }],
        sites_added: vec![edge()],
        sites_removed: vec![edge()],
        cycles_added: vec![cycle()],
        cycles_removed: vec![cycle()],
        metric_deltas: vec![MetricDelta {
            relation: DeltaRelation::Changed,
            base_module: Some(key("Заплаты")),
            head_module: Some(key("Заплаты")),
            base: Some(base_metrics.modules[0].clone()),
            head: Some(metrics("Заплаты")),
        }],
        removed_calls: vec![RemovedCall {
            kind: RemovedKind::Module,
            module: "Удалённый".into(),
            method: "Получить".into(),
            file: edge().file,
            line: 3,
            from_module: key("Клиент"),
            from_method: Some("Обновить".into()),
            ..Default::default()
        }],
        exports_changed: vec![ExportChange {
            module: key("Заплаты"),
            method: "Получить".into(),
            change: ExportChangeKind::BodyChanged,
            callers_base: vec![SiteRef {
                file: edge().file,
                line: 2,
            }],
            callers_head: vec![SiteRef {
                file: edge().file,
                line: 3,
            }],

            compatibility: Compatibility::BodyOnly,
            ..Default::default()
        }],
        unresolved_added: vec![unresolved()],
        ..Default::default()
    }
}

fn sample_query() -> QueryResult {
    QueryResult {
        reference: vec![],
        masks: vec!["*Заплаты*".into()],
        direction: Direction::Both,
        depth: 1,
        roots: vec![QueryNode {
            module: key("Заплаты"),
            method: Some("Получить".into()),
            depth: 0,
        }],
        nodes: vec![QueryNode {
            module: key("Клиент"),
            method: Some("Обновить".into()),
            depth: 1,
        }],
        sites: vec![edge()],
    }
}

pub fn example() -> Report {
    let mut report = report(ReportMode::Diff);
    report.settings.deviations.push(Deviation {
        key: "thresholds.ce".into(),
        default: "20".into(),
        value: "10".into(),
    });
    report.settings.effective.thresholds.ce = 10;
    report.diff.as_mut().unwrap().methods_moved.push(MovedMethod {
        method: "Получить".into(),
        from: key("Общий"),
        to: key("Заплаты"),
        to_method: "Получить".into(),
        basis: MoveBasis::NameAndBody,
        base_line: 1,
        line: 1,
    });
    report
}

/// Words allowed between consecutive names in a list.
const LIST_WORDS: &[&str] = &[
    "and",
    "of",
    "changes",
    "change",
    "line",
    "lines",
    "Ce",
    "Ca",
    "Outgoing",
    "coupling",
    "Incoming",
    "Instability",
    "Cohesion",
];

pub(super) fn violations(text: &str, limit: usize) -> BTreeSet<&'static str> {
    let mut errors = BTreeSet::new();
    if text.chars().count() > limit {
        errors.insert("length");
    }
    let (overlong_list, plain) = scan_lists(text);
    if overlong_list {
        errors.insert("list");
    }
    if broken_markup(text) {
        errors.insert("truncation");
    }
    // Check versions and links in Details separately from numeric values.
    if !text.starts_with("Analyzer ") && !text.starts_with("[Architecture map") && has_decimal_comma(&plain) {
        errors.insert("decimal comma");
    }
    // Separate clauses with a spaced hyphen. An em dash denotes a missing value.
    if plain.contains(" — ") {
        errors.insert("em dash");
    }
    if repeats_sentence(&plain) || repeats_word_phrase(text) {
        errors.insert("repetition");
    }
    errors
}

/// Detect overlong lists and replace inline code with "name" in the plain text.
fn scan_lists(text: &str) -> (bool, String) {
    let mut overlong = false;
    let mut run = 0;
    let mut numeric = false;
    let mut plain = String::new();
    let mut bridge = String::new();
    for (code, part) in prose_parts(text) {
        if code {
            if !is_list_bridge(&bridge) || is_name_chain(&bridge) {
                run = 0;
                numeric = false;
            }
            numeric |= is_numeric_bridge(&bridge);
            run += 1;
            if run > if numeric { 5 } else { 3 } {
                overlong = true;
            }
            bridge.clear();
            plain.push_str(" name ");
        } else {
            bridge.push_str(part);
            plain.push_str(part);
        }
    }
    (overlong, plain)
}

/// Only list words and punctuation may separate names.
fn is_list_bridge(bridge: &str) -> bool {
    let listed = bridge
        .split(|c: char| !name::identifier_start(c))
        .filter(|s| !s.is_empty())
        .all(|word| LIST_WORDS.contains(&word));
    listed
        && bridge.chars().all(|c| {
            c.is_whitespace()
                || name::identifier_continue(c)
                || [',', ';', '(', ')', '→', '-', '>'].contains(&c)
        })
}

/// Arrows linking names without numbers form a chain, not a list.
fn is_name_chain(bridge: &str) -> bool {
    (bridge.contains('→') || bridge.contains("->")) && !bridge.chars().any(|c| c.is_ascii_digit())
}

/// Numeric entries have an arrow, a leading number or a metric with a value.
fn is_numeric_bridge(bridge: &str) -> bool {
    bridge.contains('→')
        || bridge.contains("->")
        || bridge.trim_start().starts_with(|c: char| c.is_ascii_digit())
        || (bridge.chars().any(|c| c.is_ascii_digit())
            && bridge.trim_start().starts_with(name::identifier_start)
            && !bridge.contains('(')
            && !bridge.contains("line"))
}

/// Detect stray backticks, ellipses inside words and unmatched opening parentheses.
fn broken_markup(text: &str) -> bool {
    let mut depth = 0_usize;
    let mut broken = false;
    for (code, part) in prose_parts(text) {
        if code {
            continue;
        }
        for ch in part.chars() {
            if ch == '(' {
                depth += 1;
            }
            if ch == ')' {
                depth = depth.saturating_sub(1);
            }
        }
        // Separate an ellipsis from the preceding word with a space.
        let broken_word = part.match_indices("...").any(|(i, _)| {
            part[..i]
                .chars()
                .next_back()
                .is_some_and(name::identifier_continue)
        });
        if part.contains('`') || broken_word {
            broken = true;
        }
    }
    broken || depth > 0
}

fn has_decimal_comma(plain: &str) -> bool {
    plain
        .as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_digit() && w[1] == b',' && w[2].is_ascii_digit())
}

/// Check for duplicate sentences longer than 30 characters.
fn repeats_sentence(plain: &str) -> bool {
    let mut phrases = BTreeSet::new();
    for phrase in plain
        .split(['.', ';', '\n'])
        .map(str::trim)
        .filter(|s| s.chars().count() > 30)
    {
        if !phrases.insert(phrase) {
            return true;
        }
    }
    false
}

// Names and numbers break up phrases so numeric groups can reuse labels.
fn repeats_word_phrase(text: &str) -> bool {
    let mut word_phrases = BTreeSet::new();
    for (code, part) in prose_parts(text) {
        if code {
            continue;
        }
        for fragment in part.split(|c: char| c.is_ascii_digit()) {
            let words = fragment
                .split(|c| !name::identifier_start(c))
                .filter(|s| !s.is_empty())
                .map(name::fold)
                .collect::<Vec<_>>();
            for start in 0..words.len() {
                if let Some(phrase) = long_phrase(&words[start..])
                    && !word_phrases.insert(phrase)
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Find the shortest sequence of words longer than 30 characters.
fn long_phrase(words: &[String]) -> Option<String> {
    let mut phrase = String::new();
    for word in words {
        if !phrase.is_empty() {
            phrase.push(' ');
        }
        phrase.push_str(word);
        if phrase.chars().count() > 30 {
            return Some(phrase);
        }
    }
    None
}

/// Check all finding fields and reject change descriptions in project mode.
pub(super) fn assert_finding(f: &Finding, project: bool) {
    for text in [&f.title, &f.message, f.advice.as_deref().unwrap_or("")] {
        assert_eq!(
            violations(text, bsla_core::boundaries::FINDING_TEXT_LIMIT),
            std::collections::BTreeSet::new(),
            "{}: {text}",
            f.rule
        );
        assert!(
            !text.contains("CommonModule.")
                && !text.contains(":Document.")
                && !text.contains("Documents.")
                && !text.contains("ManagerModule"),
            "{}: {text}",
            f.rule
        );
        if project {
            for (code, part) in bsla_core::label::prose_parts(text) {
                if code {
                    continue;
                }
                let part = name::fold(part);
                for word in ["appeared", "new", "added", "in this mr", "increased", "grew"] {
                    assert!(!part.contains(word), "{}: {text}", f.rule);
                }
            }
        }
    }
}
