//! Display labels for modules, methods and objects.
use crate::{ComponentKey, ModuleKey, ProjectRole, Snapshot, name};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

/// Use both revisions, preferring the head declaration spelling.
pub struct LabelContext {
    modules: BTreeMap<String, ModuleKey>,
    objects: BTreeMap<String, ModuleKey>,
    owners: BTreeMap<String, BTreeSet<String>>,
    identities: BTreeMap<String, BTreeSet<String>>,
    production: BTreeSet<String>,
    components: BTreeMap<ComponentKey, ComponentKey>,
    component_projects: BTreeMap<String, BTreeSet<String>>,
}

fn normalized(value: &str) -> String {
    value.nfc().collect()
}
fn folded(value: &str) -> String {
    name::fold(&normalized(value))
}
fn identity(key: &ModuleKey) -> String {
    format!("{}/{}", folded(key.owner()), folded(key.part().unwrap_or("")))
}

fn lookup(key: &ModuleKey) -> String {
    format!("{}:{}", normalized(key.project()), identity(key))
}

impl LabelContext {
    /// Build the name context from head and optional base snapshots.
    pub fn new(head: &Snapshot, base: Option<&Snapshot>) -> Self {
        let mut context = Self {
            modules: BTreeMap::new(),
            objects: BTreeMap::new(),
            owners: BTreeMap::new(),
            identities: BTreeMap::new(),
            production: BTreeSet::new(),
            components: BTreeMap::new(),
            component_projects: BTreeMap::new(),
        };
        for snapshot in std::iter::once(head).chain(base) {
            for project in &snapshot.projects {
                if project.role == ProjectRole::Production {
                    context.production.insert(normalized(&project.name));
                }
            }
            for subsystem in &snapshot.subsystems {
                let key = ComponentKey::new(&subsystem.project, &subsystem.path);
                context
                    .components
                    .entry(crate::component_match::identity(&key))
                    .or_insert(key);
                context
                    .component_projects
                    .entry(folded(&subsystem.path))
                    .or_default()
                    .insert(subsystem.project.clone());
            }
            let mut modules: Vec<_> = snapshot.modules.iter().collect();
            modules.sort_by_key(|m| &m.key);
            for module in modules {
                let key = ModuleKey(normalized(&module.key.0));
                let object = ModuleKey::new(key.project(), key.owner(), None);
                context.objects.entry(lookup(&object)).or_insert(object);
                context
                    .identities
                    .entry(identity(&key))
                    .or_default()
                    .insert(normalized(key.project()));
                context
                    .owners
                    .entry(folded(key.owner()))
                    .or_default()
                    .insert(normalized(key.project()));
                context.modules.entry(lookup(&key)).or_insert(key);
            }
        }
        context
    }

    /// Include the module part and a project prefix where ambiguous.
    pub fn module(&self, key: &ModuleKey) -> String {
        let key = self.modules.get(&lookup(key)).unwrap_or(key);
        self.prefixed(
            key.project(),
            &translate(key),
            self.identities.get(&identity(key)),
        )
    }

    /// Use the same module label in a qualified method name.
    pub fn method(&self, key: &ModuleKey, method: &str) -> String {
        format!("{}.{}", self.module(key), normalized(method))
    }

    /// Label a base configuration target without the extension project.
    pub fn external_module(&self, receiver: &str) -> String {
        let (owner, part) = match manager_owner(receiver) {
            Some(owner) => (owner, Some("ManagerModule")),
            None => (format!("CommonModule.{receiver}"), None),
        };
        translate(&ModuleKey::new("", &owner, part))
    }

    /// Add the project to ambiguous subsystem labels.
    pub fn component(&self, key: &ComponentKey) -> String {
        let key = self
            .components
            .get(&crate::component_match::identity(key))
            .unwrap_or(key);
        let (project, path) = key.0.split_once(':').unwrap_or(("", &key.0));
        if project.is_empty() {
            return normalized(path);
        }
        self.prefixed(
            project,
            &normalized(path),
            self.component_projects.get(&folded(path)),
        )
    }

    /// Label the object without the module part.
    pub fn object(&self, object_key: &str) -> String {
        let input = ModuleKey(normalized(object_key));
        let owner = ModuleKey::new(input.project(), input.owner(), None);
        let key = self.objects.get(&lookup(&owner)).unwrap_or(&owner);
        self.prefixed(
            key.project(),
            &translate(key),
            self.owners.get(&folded(key.owner())),
        )
    }

    fn prefixed(&self, project: &str, label: &str, projects: Option<&BTreeSet<String>>) -> String {
        if self.production.len() > 1
            || projects.is_some_and(|projects| projects.iter().any(|p| *p != normalized(project)))
        {
            format!("{}: {label}", normalized(project))
        } else {
            label.into()
        }
    }
}

fn translate(key: &ModuleKey) -> String {
    let tail = key.0.split_once(':').map_or(key.0.as_str(), |(_, tail)| tail);
    normalized(tail)
        .split('/')
        .map(|part| {
            let (kind, name) = part.split_once('.').unwrap_or((part, ""));
            let kind = match name::fold(kind).as_str() {
                "commonmodule" => "",
                "document" => "Document",
                "catalog" => "Catalog",
                "dataprocessor" => "DataProcessor",
                "report" => "Report",
                "informationregister" => "InformationRegister",
                "accumulationregister" => "AccumulationRegister",
                "accountingregister" => "AccountingRegister",
                "calculationregister" => "CalculationRegister",
                "chartofcharacteristictypes" => "ChartOfCharacteristicTypes",
                "chartofaccounts" => "ChartOfAccounts",
                "chartofcalculationtypes" => "ChartOfCalculationTypes",
                "exchangeplan" => "ExchangePlan",
                "businessprocess" => "BusinessProcess",
                "task" => "Task",
                "enum" => "Enum",
                "documentjournal" => "DocumentJournal",
                "constant" => "Constant",
                "sequence" => "Sequence",
                "settingsstorage" => "SettingsStorage",
                "commonform" => "CommonForm",
                "commoncommand" => "CommonCommand",
                "configuration" => "Configuration",
                "form" => "Form",
                "command" => "Command",
                "managermodule" => "Manager",
                "objectmodule" => "Object",
                "recordsetmodule" => "RecordSet",
                "valuemanagermodule" => "ValueManager",
                "sessionmodule" => "Session",
                "managedapplicationmodule" => "ManagedApplication",
                "ordinaryapplicationmodule" => "OrdinaryApplication",
                "externalconnectionmodule" => "ExternalConnection",
                _ => kind,
            };

            if kind.is_empty() {
                name.into()
            } else if name.is_empty() {
                kind.into()
            } else {
                format!("{kind}.{name}")
            }
        })
        .collect::<Vec<String>>()
        .join("/")
}

fn manager_owner(receiver: &str) -> Option<String> {
    let (collection, object) = receiver.split_once('.')?;
    let collections = [
        ("Справочники", "Catalogs", "Catalog"),
        ("Документы", "Documents", "Document"),
        ("Обработки", "DataProcessors", "DataProcessor"),
        ("Отчеты", "Reports", "Report"),
        ("РегистрыСведений", "InformationRegisters", "InformationRegister"),
        (
            "РегистрыНакопления",
            "AccumulationRegisters",
            "AccumulationRegister",
        ),
        ("РегистрыБухгалтерии", "AccountingRegisters", "AccountingRegister"),
        ("РегистрыРасчета", "CalculationRegisters", "CalculationRegister"),
        (
            "ПланыВидовХарактеристик",
            "ChartsOfCharacteristicTypes",
            "ChartOfCharacteristicTypes",
        ),
        ("ПланыСчетов", "ChartsOfAccounts", "ChartOfAccounts"),
        (
            "ПланыВидовРасчета",
            "ChartsOfCalculationTypes",
            "ChartOfCalculationTypes",
        ),
        ("ПланыОбмена", "ExchangePlans", "ExchangePlan"),
        ("БизнесПроцессы", "BusinessProcesses", "BusinessProcess"),
        ("Задачи", "Tasks", "Task"),
        ("Перечисления", "Enums", "Enum"),
        ("ЖурналыДокументов", "DocumentJournals", "DocumentJournal"),
        ("Константы", "Constants", "Constant"),
        ("Последовательности", "Sequences", "Sequence"),
        ("ХранилищаНастроек", "SettingsStorages", "SettingsStorage"),
    ];
    collections.iter().find_map(|(russian, english, owner)| {
        (name::eq(collection, russian) || name::eq(collection, english)).then(|| format!("{owner}.{object}"))
    })
}

/// Use the stored target or resolve it in base, preferring the caller project.
pub fn removed_call_target(base: &Snapshot, call: &crate::RemovedCall) -> Option<ModuleKey> {
    if let Some(target) = &call.target {
        return Some(target.clone());
    }
    let project = call.from_module.project();
    let owner = manager_owner(&call.module);
    let target = base
        .modules
        .iter()
        .filter(|module| {
            (module.project == project || module.role == ProjectRole::Production)
                && (name::eq(&module.name, &call.module)
                    || (module.kind == crate::ModuleKind::ManagerModule
                        && owner.as_ref().is_some_and(|owner| name::eq(&module.owner, owner))))
        })
        .min_by_key(|module| (module.project != project, &module.key));
    target.map(|module| module.key.clone())
}

/// Wrap a label in inline code while preserving embedded backticks.
pub fn inline_code(value: &str) -> String {
    let fence = "`".repeat(value.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1);
    if value.starts_with('`') || value.ends_with('`') {
        format!("{fence} {value} {fence}")
    } else {
        format!("{fence}{value}{fence}")
    }
}

/// Split rule prose at matching code fences of arbitrary length.
pub fn prose_parts(mut value: &str) -> Vec<(bool, &str)> {
    let mut result = Vec::new();
    while let Some(start) = value.find('`') {
        let length = value[start..].bytes().take_while(|b| *b == b'`').count();
        let body_start = start + length;
        let mut search = body_start;
        let mut end = None;
        while let Some(offset) = value[search..].find('`') {
            let position = search + offset;
            let run = value[position..].bytes().take_while(|b| *b == b'`').count();
            if run == length {
                end = Some(position);
                break;
            }
            search = position + run;
        }
        let Some(end) = end else {
            result.push((false, &value[..body_start]));
            value = &value[body_start..];
            continue;
        };
        result.push((false, &value[..start]));
        let body = &value[body_start..end];
        let body = if body.starts_with(' ') && body.ends_with(' ') && body.len() >= 2 {
            &body[1..body.len() - 1]
        } else {
            body
        };
        result.push((true, body));
        value = &value[end + length..];
    }
    result.push((false, value));
    result
}

#[cfg(test)]
mod inline_tests {
    use super::{inline_code, prose_parts};

    #[test]
    fn removed_target_uses_explicit_key_and_falls_back_only_to_receiver_name() {
        use crate::*;
        let production = ModuleKey::new("Рабочий", "CommonModule.Сервис", None);
        let local = ModuleKey::new("Тесты", "CommonModule.Сервис", None);
        let base = Snapshot {
            modules: [
                (production.clone(), ProjectRole::Production),
                (local.clone(), ProjectRole::Test),
            ]
            .into_iter()
            .map(|(key, role)| Module {
                project: key.project().into(),
                name: "Сервис".into(),
                kind: ModuleKind::CommonModule,
                key,
                role,
                ..Default::default()
            })
            .collect(),
            ..Default::default()
        };
        let mut call = RemovedCall {
            module: "Сервис".into(),
            from_module: ModuleKey::new("Тесты", "CommonModule.Клиент", None),
            target: Some(production.clone()),
            ..Default::default()
        };
        assert_eq!(super::removed_call_target(&base, &call), Some(production.clone()));
        let labels = super::LabelContext::new(&base, None);
        assert_eq!(labels.module(&production), "Рабочий: Сервис");
        call.target = None;
        assert_eq!(super::removed_call_target(&base, &call), Some(local));
        call.module = production.0;
        assert_eq!(super::removed_call_target(&base, &call), None);
        call.module = "Неизвестный".into();
        assert_eq!(super::removed_call_target(&base, &call), None);
        call.target = Some(ModuleKey::new("База", "CommonModule.Удалённый", None));
        assert_eq!(
            super::removed_call_target(&Snapshot::default(), &call),
            call.target
        );
    }

    #[test]
    fn external_targets_translate_manager_without_extension_prefix() {
        let labels = super::LabelContext::new(&crate::Snapshot::default(), None);
        assert_eq!(labels.external_module("ХСлужебный"), "ХСлужебный");
        assert_eq!(
            labels.external_module("Документы.Заказ"),
            "Document.Заказ/Manager"
        );
        assert_eq!(
            labels.external_module("Documents.Order"),
            "Document.Order/Manager"
        );
    }

    #[test]
    fn inline_boundaries_preserve_backtick_runs_and_plain_unpaired_text() {
        for (label, expected) in [
            ("ERP: Модуль", "`ERP: Модуль`"),
            ("ERP`Тест: Модуль", "``ERP`Тест: Модуль``"),
            ("ERP``Тест: Модуль", "```ERP``Тест: Модуль```"),
            ("`ERP`", "`` `ERP` ``"),
        ] {
            let span = inline_code(label);
            assert_eq!(span, expected);
            let message = format!("Module {span} changed, method `Запуск`.");
            assert_eq!(
                prose_parts(&message),
                vec![
                    (false, "Module "),
                    (true, label),
                    (false, " changed, method "),
                    (true, "Запуск"),
                    (false, ".")
                ]
            );
        }
        assert_eq!(
            prose_parts("no fence `name"),
            vec![(false, "no fence `"), (false, "name")]
        );
        assert_eq!(
            prose_parts("``unmatched` fence"),
            vec![(false, "``"), (false, "unmatched`"), (false, " fence")]
        );
    }
}
