//! Shared helpers for checking existing violation sites through EDT and BSL parsing, revision matching
//! and boundary rules.
use bsla_core::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub fn snapshot(sources: &[(&str, &str)], settings: &Settings) -> Snapshot {
    snapshot_with_ids(sources, settings, &[])
}

pub fn snapshot_with_ids(sources: &[(&str, &str)], settings: &Settings, ids: &[(&str, &str)]) -> Snapshot {
    snapshot_and_unbound(sources, settings, ids).0
}

pub fn snapshot_and_unbound(
    sources: &[(&str, &str)],
    settings: &Settings,
    ids: &[(&str, &str)],
) -> (Snapshot, Vec<UnboundCall>) {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("Рабочий/src");
    std::fs::create_dir_all(src.join("Configuration")).unwrap();
    let mut config = String::from(
        "<mdclass:Configuration xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"configuration\"><name>Проверка</name>",
    );
    for (name, text) in sources {
        let uuid = ids.iter().find(|(n, _)| n == name).map_or(*name, |(_, id)| *id);
        write!(config, "<commonModules>CommonModule.{name}</commonModules>").unwrap();
        let module = src.join("CommonModules").join(name);
        std::fs::create_dir_all(&module).unwrap();
        fs::write_text(module.join("Module.bsl"), text).unwrap();
        fs::write_text(
            module.join(format!("{name}.mdo")),
            &format!("<mdclass:CommonModule xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"{uuid}\"><name>{name}</name><server>true</server></mdclass:CommonModule>"),
        ).unwrap();
    }
    config.push_str("</mdclass:Configuration>");
    fs::write_text(src.join("Configuration/Configuration.mdo"), &config).unwrap();
    let model = bsla_model::load(dir.path(), settings);
    assert_eq!(model.unparsed, []);
    let own = bsla_bsl::extract(dir.path(), &model, settings);
    assert_eq!(own.unparsed, []);
    assert_eq!(own.modules.len(), sources.len());
    let mut result = Snapshot {
        projects: model.projects.clone(),
        object_belongings: model.object_belongings(),
        modules: own.modules,
        edges: own.edges,
        ..Default::default()
    };
    result.normalize();
    (result, own.unbound_calls)
}

pub fn compare(
    base: &Snapshot,
    head: &Snapshot,
    settings: &Settings,
) -> (DiffResult, bsla_rules::Evaluation) {
    let bm = bsla_graph::metrics(base, settings, &BTreeMap::new());
    let hm = bsla_graph::metrics(head, settings, &BTreeMap::new());
    let matched = bsla_diff::match_revisions(base, head, &[]);
    let diff = bsla_diff::diff_with_match(&matched, base, &bm, head, &hm, &[]);
    let result = bsla_rules::evaluate(&bsla_rules::RuleInput {
        head,
        head_metrics: &hm,
        base: Some((base, &bm)),
        diff: Some(&diff),
        settings,
        history: None,
        history_changed_modules: None,
    });
    (diff, result)
}

pub fn settings() -> Settings {
    let mut s = Settings::default();
    s.rules.retain(|r, _| {
        matches!(
            r.as_str(),
            "api-visibility"
                | "overridable-call"
                | "overridable-dependency"
                | "overridable-shape"
                | "external-internal-api"
                | "export-outside-api"
        )
    });
    s
}

pub const PRIVATE: &str =
    "#Область СлужебныеПроцедурыИФункции\nПроцедура Внутренний() Экспорт\nКонецПроцедуры\n#КонецОбласти\n";
pub const CALLER: &str = "Процедура Запуск() Экспорт\nСкрытый.Внутренний();\nОбменПереопределяемый.Дополнить();\nХСлужебный.Получить();\nКонецПроцедуры\n";
pub const OVERRIDE: &str = "Процедура Дополнить() Экспорт\nКонецПроцедуры\n";

pub fn callers(name: &str, text: &str) -> Snapshot {
    if name == "ОбменПереопределяемый" {
        snapshot(
            &[(name, &format!("{OVERRIDE}{text}")), ("Скрытый", PRIVATE)],
            &settings(),
        )
    } else {
        snapshot(
            &[
                (name, text),
                ("Скрытый", PRIVATE),
                ("ОбменПереопределяемый", OVERRIDE),
            ],
            &settings(),
        )
    }
}

pub fn assert_no_new_calls(base: &Snapshot, head: &Snapshot) {
    let (diff, result) = compare(base, head, &settings());
    assert_eq!(diff.sites_added, Vec::<Edge>::new());
    assert_eq!(diff.sites_removed, Vec::<Edge>::new());
    assert_eq!(result.findings, []);
    assert_eq!(
        result
            .checks
            .iter()
            .filter(|c| c.id != "modules")
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        vec!["api-visibility", "external-internal-api"]
    );
}
