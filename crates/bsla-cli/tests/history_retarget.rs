#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! History rules ignore changes limited to call targets. Exclude a module when the base text matches the
//! head after case-insensitive substitutions of whole identifiers.
use bsla_core::{
    DiffResult, MethodChange, Module, ModuleKey, ModuleKind, MovedMethod, Renamed, Snapshot, fs,
};
use bsla_rules::HistoryModules;
use std::collections::BTreeSet;

const PARTNER: &str = "Партнёр";

fn module(kind: ModuleKind, name: &str) -> Module {
    let (owner, part) = match kind {
        ModuleKind::CommonModule => (format!("CommonModule.{name}"), None),
        _ => (format!("Document.{name}"), Some("ManagerModule")),
    };
    Module {
        key: ModuleKey::new("Проект", &owner, part),
        project: "Проект".into(),
        name: name.into(),
        owner,
        part: part.map(str::to_owned),
        kind,
        path: format!("{name}.bsl"),
        ..Default::default()
    }
}

/// Two directories and snapshots. Only the co-changed module varies across revisions.
struct Sample {
    base_root: tempfile::TempDir,
    head_root: tempfile::TempDir,
    base: Snapshot,
    head: Snapshot,
    diff: DiffResult,
}

impl Sample {
    /// base_others and head_others contain unchanged text. The co-changed module is a common module.
    fn new(base_others: &[Module], head_others: &[Module], base_text: &str, head_text: &str) -> Self {
        let partner = module(ModuleKind::CommonModule, PARTNER);
        let sample = Self {
            base_root: tempfile::tempdir().unwrap(),
            head_root: tempfile::tempdir().unwrap(),
            base: Snapshot {
                modules: [vec![partner.clone()], base_others.to_vec()].concat(),
                ..Default::default()
            },
            head: Snapshot {
                modules: [vec![partner], head_others.to_vec()].concat(),
                ..Default::default()
            },
            diff: DiffResult::default(),
        };
        let same = "Процедура Работа() Экспорт\nКонецПроцедуры\n";
        for (root, snapshot, text) in [
            (&sample.base_root, &sample.base, base_text),
            (&sample.head_root, &sample.head, head_text),
        ] {
            for m in &snapshot.modules {
                let body = if m.name == PARTNER { text } else { same };
                fs::write_text(root.path().join(&m.path), body).unwrap();
            }
        }
        sample
    }

    fn modules(&self) -> HistoryModules {
        bsla_cli::history::changed_modules(
            self.head_root.path(),
            self.base_root.path(),
            &self.head,
            &self.base,
            &self.diff,
        )
    }

    /// Modules with substantive changes for history rules.
    fn changed(&self) -> BTreeSet<ModuleKey> {
        self.modules().substantive
    }

    /// Membership of the co-changed module in the history set.
    fn partner_changed(&self) -> bool {
        self.changed()
            .contains(&module(ModuleKind::CommonModule, PARTNER).key)
    }

    /// Membership in the text change set, including changes limited to call targets.
    fn partner_touched(&self) -> bool {
        self.modules()
            .touched
            .contains(&module(ModuleKind::CommonModule, PARTNER).key)
    }

    fn move_method(mut self, from: &Module, to: &Module, method: &str) -> Self {
        self.diff.methods_moved.push(MovedMethod {
            method: method.into(),
            from: from.key.clone(),
            to: to.key.clone(),
            to_method: method.into(),
            base_line: 1,
            line: 1,
            ..Default::default()
        });
        self
    }
}

fn common(name: &str) -> Module {
    module(ModuleKind::CommonModule, name)
}

#[test]
fn moved_method_call_replacement_is_not_a_module_change() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let sample = Sample::new(
        &[donor.clone(), part.clone()],
        &[donor.clone(), part.clone()],
        "Донор.Метод(1);\n",
        "Часть.Метод(1);\n",
    )
    .move_method(&donor, &part, "Метод");
    assert_eq!(sample.changed(), BTreeSet::new());
}

#[test]
fn moved_method_call_replacement_with_another_edit_is_a_module_change() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let sample = Sample::new(
        &[donor.clone(), part.clone()],
        &[donor.clone(), part.clone()],
        "Донор.Метод(1);\n",
        "Часть.Метод(2);\n",
    )
    .move_method(&donor, &part, "Метод");
    assert!(sample.partner_changed());
    assert_eq!(sample.changed().len(), 1);
}

#[test]
fn replacement_ignores_name_case() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let sample = Sample::new(
        &[donor.clone(), part.clone()],
        &[donor.clone(), part.clone()],
        "донор.метод(1);\nДОНОР.МЕТОД(2);\n",
        // Use the declared spelling of the new module and the call site's spelling of the unchanged
        // method.
        "Часть.метод(1);\nЧасть.МЕТОД(2);\n",
    )
    .move_method(&donor, &part, "Метод");
    assert!(!sample.partner_changed());
}

#[test]
fn replacement_takes_whole_identifiers_only() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let others = [donor.clone(), part.clone(), common("ДонорX")];
    // Only one method moved. Reject partial matches in longer module or method names.
    let sample = Sample::new(
        &others,
        &others,
        "ДонорX.Метод(1);\nДонор.МетодY(1);\n",
        "ДонорX.Метод(1);\nЧасть.МетодY(1);\n",
    )
    .move_method(&donor, &part, "Метод");
    assert!(sample.partner_changed());
    // Substring replacement would falsely match these heads by module suffix, method prefix or a module
    // name following a digit.
    for (base_text, head_text) in [
        ("ВтороеДонор.Метод(1);\n", "Часть.Метод(1);\n"),
        ("Донор.МетодY(1);\n", "Часть.Метод(1);\n"),
        ("1Донор.Метод(1);\n", "1Часть.Метод(1);\n"),
    ] {
        let case = Sample::new(&others, &others, base_text, head_text).move_method(&donor, &part, "Метод");
        assert!(case.partner_changed(), "{base_text}");
    }
}

#[test]
fn renamed_common_module_replacement_is_not_a_module_change() {
    let (old, new) = (common("Старый"), common("Новый"));
    let mut sample = Sample::new(
        std::slice::from_ref(&old),
        std::slice::from_ref(&new),
        "Старый.Метод();\nстарый.Другой();\n",
        "Новый.Метод();\nНовый.Другой();\n",
    );
    sample.diff.modules_renamed.push(Renamed {
        from: old.key,
        to: new.key,
        uuid: "u".into(),
    });
    assert_eq!(sample.changed(), BTreeSet::new());
}

#[test]
fn renamed_method_replacement_is_not_a_module_change() {
    let module_a = common("Модуль");
    let mut sample = Sample::new(
        std::slice::from_ref(&module_a),
        std::slice::from_ref(&module_a),
        "Модуль.Старое();\n",
        "Модуль.Новое();\n",
    );
    sample.diff.methods_renamed.push(MethodChange {
        module: module_a.key.clone(),
        method: "Новое".into(),
        base_module: module_a.key.clone(),
        base_method: "Старое".into(),
        line: 1,
        base_line: 1,
    });
    assert_eq!(sample.changed(), BTreeSet::new());
    // Renaming one method leaves the other method in the same module untouched.
    let mut other = Sample::new(
        std::slice::from_ref(&module_a),
        std::slice::from_ref(&module_a),
        "Модуль.Старое();\nМодуль.Прочее();\n",
        "Модуль.Новое();\nМодуль.Иное();\n",
    );
    other.diff.methods_renamed = sample.diff.methods_renamed.clone();
    assert!(other.partner_changed());
}

#[test]
fn move_out_of_a_non_common_module_is_not_replaced() {
    let manager = module(ModuleKind::ManagerModule, "Донор");
    let part = common("Часть");
    let sample = Sample::new(
        &[manager.clone(), part.clone()],
        &[manager.clone(), part.clone()],
        "Донор.Метод(1);\n",
        "Часть.Метод(1);\n",
    )
    .move_method(&manager, &part, "Метод");
    assert!(sample.partner_changed());
}

#[test]
fn move_into_a_non_common_module_is_not_replaced() {
    let donor = common("Донор");
    let manager = module(ModuleKind::ManagerModule, "Часть");
    let sample = Sample::new(
        &[donor.clone(), manager.clone()],
        &[donor.clone(), manager.clone()],
        "Донор.Метод(1);\n",
        "Часть.Метод(1);\n",
    )
    .move_method(&donor, &manager, "Метод");
    assert!(sample.partner_changed());
}

#[test]
fn replacement_ignores_line_ending_differences() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let sample = Sample::new(
        &[donor.clone(), part.clone()],
        &[donor.clone(), part.clone()],
        "Донор.Метод(1);\nДонор.Метод(2);\n",
        "Часть.Метод(1);\r\nЧасть.Метод(2);\r\n",
    )
    .move_method(&donor, &part, "Метод");
    assert!(!sample.partner_changed());
}

#[test]
fn text_without_replacements_still_differs_by_content() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let sample = Sample::new(
        &[donor.clone(), part.clone()],
        &[donor.clone(), part.clone()],
        "Режим = 1;\n",
        "Режим = 2;\n",
    )
    .move_method(&donor, &part, "Метод");
    assert!(sample.partner_changed());
}

#[test]
fn call_split_by_whitespace_or_line_break_is_replaced() {
    let (donor, part) = (common("Донор"), common("Часть"));
    // Preserve line breaks on either side of the dot, spaces and tabs. Byte equality after replacement
    // means no substantive edit.
    for (base_text, head_text) in [
        ("Х = Донор\n\t.Метод(1);\n", "Х = Часть\n\t.Метод(1);\n"),
        ("Х = Донор .Метод(1);\n", "Х = Часть .Метод(1);\n"),
        ("Х = Донор.\n    Метод(1);\n", "Х = Часть.\n    Метод(1);\n"),
        (
            "Х = Донор \n . \t\n Метод(1);\n",
            "Х = Часть \n . \t\n Метод(1);\n",
        ),
        ("Х = донор\r\n.метод(1);\n", "Х = Часть\n.метод(1);\r\n"),
    ] {
        let sample = Sample::new(
            &[donor.clone(), part.clone()],
            &[donor.clone(), part.clone()],
            base_text,
            head_text,
        )
        .move_method(&donor, &part, "Метод");
        assert!(!sample.partner_changed(), "{base_text:?}");
    }
}

#[test]
fn whitespace_inside_a_call_is_kept_so_a_changed_break_is_an_edit() {
    let (donor, part) = (common("Донор"), common("Часть"));
    for head_text in [
        "Х = Часть.Метод(1);\n",
        "Х = Часть .Метод(1);\n",
        "Х = Часть\n\n.Метод(1);\n",
    ] {
        let sample = Sample::new(
            &[donor.clone(), part.clone()],
            &[donor.clone(), part.clone()],
            "Х = Донор\n.Метод(1);\n",
            head_text,
        )
        .move_method(&donor, &part, "Метод");
        assert!(sample.partner_changed(), "{head_text:?}");
    }
}

#[test]
fn module_name_without_a_following_dot_is_not_a_call() {
    let (donor, part) = (common("Донор"), common("Часть"));
    // Without a dot between module and method the text is not a call target. Leave it unchanged.
    let sample = Sample::new(
        &[donor.clone(), part.clone()],
        &[donor.clone(), part.clone()],
        "Донор Метод(1);\n",
        "Часть Метод(1);\n",
    )
    .move_method(&donor, &part, "Метод");
    assert!(sample.partner_changed());
}

#[test]
fn renamed_common_module_call_split_by_a_line_break_is_replaced() {
    let (old, new) = (common("Старый"), common("Новый"));
    let mut sample = Sample::new(
        std::slice::from_ref(&old),
        std::slice::from_ref(&new),
        "Х = Старый\n    .Метод();\n",
        "Х = Новый\n    .Метод();\n",
    );
    sample.diff.modules_renamed.push(Renamed {
        from: old.key,
        to: new.key,
        uuid: "u".into(),
    });
    assert_eq!(sample.changed(), BTreeSet::new());
}

#[test]
fn moved_method_keeps_the_spelling_of_the_call_site() {
    let (donor, part) = (common("Донор"), common("Часть"));
    // Preserve the unchanged method's spelling at the call site even when the declaration differs.
    for (base_text, head_text) in [
        ("Донор.метод(1);\n", "Часть.метод(1);\n"),
        (
            "Донор.МЕТОД(1);\nДонор.Метод(2);\n",
            "Часть.МЕТОД(1);\nЧасть.Метод(2);\n",
        ),
    ] {
        let sample = Sample::new(
            &[donor.clone(), part.clone()],
            &[donor.clone(), part.clone()],
            base_text,
            head_text,
        )
        .move_method(&donor, &part, "Метод");
        assert!(!sample.partner_changed(), "{base_text:?}");
    }
    // Different spelling in the head counts as an edit.
    let sample = Sample::new(
        &[donor.clone(), part.clone()],
        &[donor.clone(), part.clone()],
        "Донор.метод(1);\n",
        "Часть.Метод(1);\n",
    )
    .move_method(&donor, &part, "Метод");
    assert!(sample.partner_changed());
}

#[test]
fn moved_and_renamed_method_is_replaced_by_the_new_name() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let mut sample = Sample::new(
        &[donor.clone(), part.clone()],
        &[donor.clone(), part.clone()],
        "Донор.метод(1);\n",
        "Часть.НовоеИмя(1);\n",
    )
    .move_method(&donor, &part, "Метод");
    sample.diff.methods_moved[0].to_method = "НовоеИмя".into();
    assert!(!sample.partner_changed());
}

#[test]
fn replacement_only_module_is_touched_but_not_changed_in_substance() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let others = [donor.clone(), part.clone()];
    // Changing only the call target changes the text without a substantive edit.
    let replaced = Sample::new(&others, &others, "Донор.Метод(1);\n", "Часть.Метод(1);\n").move_method(
        &donor,
        &part,
        "Метод",
    );
    assert_eq!(
        (replaced.partner_touched(), replaced.partner_changed()),
        (true, false)
    );
    // A target change plus another edit belongs to both sets.
    let edited = Sample::new(&others, &others, "Донор.Метод(1);\n", "Часть.Метод(2);\n").move_method(
        &donor,
        &part,
        "Метод",
    );
    assert_eq!((edited.partner_touched(), edited.partner_changed()), (true, true));
    // Line endings alone affect neither set.
    let same = Sample::new(&others, &others, "Режим = 1;\n", "Режим = 1;\r\n");
    assert_eq!((same.partner_touched(), same.partner_changed()), (false, false));
    assert_eq!(same.modules(), HistoryModules::default());
}

#[test]
fn renamed_method_keeps_the_spelling_of_the_module_at_the_call_site() {
    let module_a = common("Модуль");
    let renamed = MethodChange {
        module: module_a.key.clone(),
        method: "Новое".into(),
        base_module: module_a.key.clone(),
        base_method: "Старое".into(),
        line: 1,
        base_line: 1,
    };
    // For a case-insensitive module match, preserve the call site's module spelling and whitespace and
    // use the head method name to match the head byte for byte.
    for (base_text, head_text) in [
        ("МОДУЛЬ.Старое();\n", "МОДУЛЬ.Новое();\n"),
        ("модуль . старое();\n", "модуль . Новое();\n"),
        ("МоДуЛь\n    .СТАРОЕ();\n", "МоДуЛь\n    .Новое();\n"),
        (
            "Модуль.Старое();\nМОДУЛЬ.Старое();\n",
            "Модуль.Новое();\nМОДУЛЬ.Новое();\n",
        ),
    ] {
        let mut sample = Sample::new(
            std::slice::from_ref(&module_a),
            std::slice::from_ref(&module_a),
            base_text,
            head_text,
        );
        sample.diff.methods_renamed.push(renamed.clone());
        assert_eq!(sample.changed(), BTreeSet::new(), "{base_text:?}");
        assert!(sample.partner_touched(), "{base_text:?}");
    }
    // Changing the module spelling in the head counts as an edit.
    let mut edited = Sample::new(
        std::slice::from_ref(&module_a),
        std::slice::from_ref(&module_a),
        "МОДУЛЬ.Старое();\n",
        "Модуль.Новое();\n",
    );
    edited.diff.methods_renamed.push(renamed);
    assert!(edited.partner_changed());
}

#[test]
fn moved_method_names_the_module_as_in_the_head_metadata() {
    let (donor, part) = (common("Донор"), common("Часть"));
    let others = [donor.clone(), part.clone()];
    // For a move to another common module use the head metadata spelling for the module and the call
    // site spelling for the method.
    let replaced = Sample::new(&others, &others, "ДОНОР.метод(1);\n", "Часть.метод(1);\n").move_method(
        &donor,
        &part,
        "Метод",
    );
    assert!(!replaced.partner_changed());
    let respelled = Sample::new(&others, &others, "ДОНОР.метод(1);\n", "ЧАСТЬ.метод(1);\n").move_method(
        &donor,
        &part,
        "Метод",
    );
    assert!(respelled.partner_changed());
}
