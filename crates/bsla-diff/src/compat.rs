use crate::{RevisionMatch, ordered_methods};
use bsla_core::*;
use std::collections::BTreeMap;

pub(crate) fn is_public(module: &Module, method: &Method, masks: &[String]) -> bool {
    method.visibility == Visibility::Public
        || masks
            .iter()
            .any(|pattern| mask::Mask::new(pattern).matches(&format!("{}.{}", module.name, method.name)))
}

pub(crate) fn classify(
    change: &ExportChangeKind,
    base: &Method,
    head: Option<&Method>,
) -> (Compatibility, Vec<SignatureChange>) {
    match change {
        ExportChangeKind::Added => return (Compatibility::Compatible, vec![]),
        ExportChangeKind::Removed | ExportChangeKind::ExportRemoved => {
            return (Compatibility::Incompatible, vec![]);
        }
        ExportChangeKind::Moved => return (Compatibility::NotApplicable, vec![]),
        ExportChangeKind::BodyChanged => return (Compatibility::BodyOnly, vec![]),
        ExportChangeKind::SignatureChanged => {}
    }
    let Some(head) = head else {
        return (Compatibility::Incompatible, vec![]);
    };
    let details = signature_changes(base, head);
    let incompatible = details.iter().any(|detail| match detail {
        SignatureChange::ParamAdded { index, optional, .. } => {
            !optional
                || head.parameters[index + 1..]
                    .iter()
                    .any(|p| base.parameters.iter().any(|old| name::eq(&p.name, &old.name)))
        }
        SignatureChange::ParamRenamed { .. }
        | SignatureChange::DefaultAdded { .. }
        | SignatureChange::DefaultChanged { .. } => false,
        _ => true,
    });
    (
        if incompatible {
            Compatibility::Incompatible
        } else {
            Compatibility::Compatible
        },
        details,
    )
}

fn signature_changes(base: &Method, head: &Method) -> Vec<SignatureChange> {
    let mut result = vec![];
    if base.kind != head.kind {
        result.push(SignatureChange::KindChanged);
    }
    if base.is_async != head.is_async {
        result.push(SignatureChange::AsyncChanged);
    }
    let a = &base.parameters;
    let b = &head.parameters;
    // Use shared names as anchors regardless of list length.
    let anchors: Vec<_> = a
        .iter()
        .enumerate()
        .filter_map(|(i, p)| b.iter().position(|q| name::eq(&p.name, &q.name)).map(|j| (i, j)))
        .collect();
    let reordered = anchors.windows(2).any(|w| w[0].1 > w[1].1);
    if reordered {
        result.push(SignatureChange::ParamsReordered);
    }
    let mut pairs = anchors.clone();
    let mut removed = vec![];
    let mut added = vec![];
    let mut segment = |old: Vec<usize>, new: Vec<usize>| {
        let common = old.len().min(new.len());
        pairs.extend(old.iter().copied().zip(new.iter().copied()));
        removed.extend_from_slice(&old[common..]);
        added.extend_from_slice(&new[common..]);
    };
    if reordered {
        // Anchor flags stay with their names after reordering.
        segment(
            (0..a.len())
                .filter(|i| !anchors.iter().any(|p| p.0 == *i))
                .collect(),
            (0..b.len())
                .filter(|j| !anchors.iter().any(|p| p.1 == *j))
                .collect(),
        );
    } else {
        let (mut i, mut j) = (0, 0);
        for &(ai, bj) in &anchors {
            segment((i..ai).collect(), (j..bj).collect());
            i = ai + 1;
            j = bj + 1;
        }
        segment((i..a.len()).collect(), (j..b.len()).collect());
    }
    for i in removed {
        result.push(SignatureChange::ParamRemoved {
            name: a[i].name.clone(),
            index: i,
        });
    }
    for j in added {
        result.push(SignatureChange::ParamAdded {
            name: b[j].name.clone(),
            index: j,
            optional: b[j].default.is_some(),
        });
    }
    pairs.sort();
    for (i, j) in pairs {
        let (a, b) = (&a[i], &b[j]);
        if !name::eq(&a.name, &b.name) {
            result.push(SignatureChange::ParamRenamed {
                from: a.name.clone(),
                to: b.name.clone(),
                index: j,
            });
        }
        match (&a.default, &b.default) {
            (None, Some(_)) => result.push(SignatureChange::DefaultAdded { name: b.name.clone() }),
            (Some(_), None) => result.push(SignatureChange::DefaultRemoved { name: b.name.clone() }),
            (Some(a), Some(value)) if a != value => {
                result.push(SignatureChange::DefaultChanged { name: b.name.clone() })
            }
            _ => {}
        }
        if a.by_value != b.by_value {
            result.push(SignatureChange::ByValueChanged { name: b.name.clone() });
        }
    }
    result
}

pub(crate) fn added_exports(
    matched: &RevisionMatch,
    base: &Snapshot,
    head: &Snapshot,
    masks: &[String],
) -> Vec<ExportChange> {
    let old: BTreeMap<_, _> = base
        .modules
        .iter()
        .map(|m| (&m.key, ordered_methods(m)))
        .collect();
    let paired: BTreeMap<_, _> = matched
        .methods_matched
        .iter()
        .map(|p| ((&p.head_module, p.head_index), p))
        .collect();
    let mapping = matched.mapping();
    let mut result = vec![];
    for module in head.modules.iter().filter(|m| {
        m.role == ProjectRole::Production
            && matches!(m.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule)
    }) {
        for (index, method) in ordered_methods(module)
            .into_iter()
            .enumerate()
            .filter(|(_, m)| m.export)
        {
            let previous = paired
                .get(&(&module.key, index))
                .filter(|p| {
                    mapping.get(&p.base_module) == Some(&p.head_module)
                        && old
                            .get(&p.base_module)
                            .and_then(|m| m.get(p.base_index))
                            .is_some_and(|m| name::eq(&m.name, &method.name))
                })
                .and_then(|p| old.get(&p.base_module)?.get(p.base_index));
            if previous.is_some_and(|m| m.export) {
                continue;
            }
            // A new branch does not extend the interface of an existing name.
            let original = matched
                .modules_matched
                .iter()
                .find(|p| p.head == module.key)
                .and_then(|p| base.modules.iter().find(|m| m.key == p.base));
            if let Some((old_module, old_method)) =
                original.and_then(|m| retained_export(method, &ordered_methods(m)).map(|old| (m, old)))
            {
                // The paired private branch only gained Export. Another branch cannot change its signature.
                if previous.is_none() && !signature_changes(old_method, method).is_empty() {
                    let public = is_public(old_module, old_method, masks);
                    let (compatibility, details) =
                        classify(&ExportChangeKind::SignatureChanged, old_method, Some(method));
                    let callers_base = crate::changes::callers(base, &old_module.key, &old_method.name);
                    let callers_head = crate::changes::callers(head, &module.key, &method.name);
                    if !callers_base.is_empty()
                        || !callers_head.is_empty()
                        || (public && compatibility == Compatibility::Incompatible)
                    {
                        result.push(ExportChange {
                            module: old_module.key.clone(),
                            method: old_method.name.clone(),
                            change: ExportChangeKind::SignatureChanged,
                            base_line: Some(old_method.name_line),
                            head_line: Some(method.name_line),
                            compatibility,
                            public,
                            details,
                            callers_base,
                            callers_head,
                        });
                    }
                }
                continue;
            }

            if paired
                .get(&(&module.key, index))
                .filter(|p| mapping.get(&p.base_module) != Some(&p.head_module))
                .and_then(|p| old.get(&p.base_module)?.get(p.base_index))
                .is_some_and(|m| m.export)
            {
                continue;
            }
            let public = is_public(module, method, masks);
            let callers_head = crate::changes::callers(head, &module.key, &method.name);
            let callers_base = paired.get(&(&module.key, index)).map_or_else(Vec::new, |p| {
                crate::changes::callers(base, &p.base_module, &method.name)
            });
            if public || !callers_base.is_empty() || !callers_head.is_empty() {
                result.push(ExportChange {
                    module: module.key.clone(),
                    method: method.name.clone(),
                    change: ExportChangeKind::Added,
                    base_line: previous.map(|m| m.name_line),
                    head_line: Some(method.name_line),
                    compatibility: Compatibility::Compatible,
                    public,
                    callers_base,
                    callers_head,

                    ..Default::default()
                });
            }
        }
    }
    result
}

/// An unpaired branch retains its interface if any exported branch keeps the signature.
pub(crate) fn retained_export<'a>(method: &Method, methods: &[&'a Method]) -> Option<&'a Method> {
    let mut candidates = methods
        .iter()
        .copied()
        .filter(|m| m.export && name::eq(&m.name, &method.name));
    let first = candidates.next()?;
    if signature_changes(method, first).is_empty() {
        return Some(first);
    }
    Some(
        candidates
            .find(|m| signature_changes(method, m).is_empty())
            .unwrap_or(first),
    )
}

pub(crate) fn hooks_changed(matched: &RevisionMatch, base: &Snapshot, head: &Snapshot) -> Vec<HookChange> {
    let old: BTreeMap<_, _> = base
        .modules
        .iter()
        .map(|m| (&m.key, ordered_methods(m)))
        .collect();
    let paired: BTreeMap<_, _> = matched
        .methods_matched
        .iter()
        .map(|p| ((&p.head_module, p.head_index), p))
        .collect();
    let mut result = vec![];
    for module in &head.modules {
        for (index, method) in ordered_methods(module).into_iter().enumerate() {
            let Some(state) = HookState::of(method) else {
                continue;
            };
            let previous = paired
                .get(&(&module.key, index))
                .and_then(|p| old.get(&p.base_module)?.get(p.base_index))
                .and_then(|m| HookState::of(m));
            if previous.as_ref().is_none_or(|old| {
                old.kind != state.kind || old.proceeds != state.proceeds || !old.same_target(&state)
            }) {
                result.push(HookChange {
                    module: module.key.clone(),
                    method: method.name.clone(),
                    line: method.name_line,
                    base: previous,
                    head: state,
                });
            }
        }
    }
    result
}

/// Removing Export leaves a resolved edge. Check more than unbound calls.
pub(crate) fn export_removed_calls(
    matched: &RevisionMatch,
    base: &Snapshot,
    head: &Snapshot,
    unbound: &[UnboundCall],
) -> Vec<RemovedCall> {
    let mut result = vec![];
    let mapping = matched.mapping();
    let mut removed = BTreeMap::new();
    // Check for removed exports even when the only caller is a test.
    let before: BTreeMap<_, _> = base
        .modules
        .iter()
        .map(|module| (&module.key, (module, ordered_methods(module))))
        .collect();
    let after: BTreeMap<_, _> = head
        .modules
        .iter()
        .map(|module| (&module.key, ordered_methods(module)))
        .collect();
    for (module, methods) in before.values() {
        if !matches!(module.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule) {
            continue;
        }
        let Some(target) = mapping.get(&module.key) else {
            continue;
        };
        let Some(current) = after.get(target) else {
            continue;
        };
        for old in methods.iter().filter(|m| m.export) {
            // An exported branch may disappear without a match while a private namesake remains.
            if current.iter().any(|m| !m.export && name::eq(&m.name, &old.name)) {
                removed.insert((target.clone(), name::fold(&old.name)), &module.key);
            }
        }
    }
    for edge in &head.edges {
        let (Some(from), Target::Internal { module, method }) = (&edge.from_module, &edge.to) else {
            continue;
        };
        let Some(original) = removed.get(&(module.clone(), name::fold(method))) else {
            continue;
        };
        if from == module || exported_for_site(&after, module, method, from, edge.method_line) {
            continue;
        }
        let Some(target) = base.modules.iter().find(|m| &m.key == *original) else {
            continue;
        };
        result.push(RemovedCall {
            kind: RemovedKind::ExportRemoved,
            module: head
                .modules
                .iter()
                .find(|current| &current.key == module)
                .map_or_else(|| receiver_name(target), receiver_name),
            target: Some(target.key.clone()),
            method: method.clone(),
            file: edge.file.clone(),
            line: edge.line,
            from_module: from.clone(),
            from_method: edge.from_method.clone(),
        });
    }
    // For a bare name, a base edge confirms the target and a head token confirms the reference. Share an index to
    // avoid scanning the graph for each unknown name.
    let pairs: BTreeMap<_, _> = matched
        .methods_matched
        .iter()
        .map(|p| ((&p.base_module, p.base_index), p))
        .collect();
    let mut global_targets: BTreeMap<_, std::collections::BTreeSet<_>> = BTreeMap::new();
    let mut module_targets: BTreeMap<_, std::collections::BTreeSet<_>> = BTreeMap::new();
    for edge in base
        .edges
        .iter()
        .filter(|edge| edge.form == CallForm::GlobalUnqualified)
    {
        let (Some(from), Target::Internal { module, method }) = (&edge.from_module, &edge.to) else {
            continue;
        };
        let Some((_, methods)) = before.get(from) else {
            continue;
        };
        // For new caller declarations, retain the confirmed target of their module.
        module_targets
            .entry((mapping.get(from).unwrap_or(from), name::fold(method)))
            .or_default()
            .insert(module);
        let caller = methods
            .iter()
            .position(|m| m.line_start <= edge.method_line && edge.method_line <= m.line_end);
        let destination = if let Some(index) = caller {
            let Some(pair) = pairs.get(&(from, index)) else {
                continue;
            };
            (&pair.head_module, Some(pair.head_index))
        } else {
            (mapping.get(from).unwrap_or(from), None)
        };
        global_targets
            .entry((destination.0, destination.1, name::fold(method)))
            .or_default()
            .insert(module);
    }
    let resolved: std::collections::BTreeSet<_> = head
        .edges
        .iter()
        .filter(|edge| edge.kind == EdgeKind::Call)
        .filter_map(|edge| {
            let (Some(from), Target::Internal { module, method }) = (&edge.from_module, &edge.to) else {
                return None;
            };
            exported_for_site(&after, module, method, from, edge.method_line).then_some((
                from,
                &edge.file,
                edge.method_line,
                edge.method_col,
                name::fold(method),
            ))
        })
        .collect();
    for call in unbound.iter().filter(|c| c.receiver.is_empty()) {
        if resolved.contains(&(
            &call.from_module,
            &call.file,
            call.line,
            call.col,
            name::fold(&call.method),
        )) {
            continue;
        }
        let caller = after.get(&call.from_module).and_then(|methods| {
            methods
                .iter()
                .position(|m| m.line_start <= call.line && call.line <= m.line_end)
        });
        let method = name::fold(&call.method);
        let Some(targets) = global_targets
            .get(&(&call.from_module, caller, method.clone()))
            .or_else(|| module_targets.get(&(&call.from_module, method)))
        else {
            continue;
        };
        if targets.len() != 1 {
            continue;
        }
        let Some(original) = targets.iter().copied().next() else {
            continue;
        };
        let target = mapping.get(original).unwrap_or(original);
        if exported_for_site(&after, target, &call.method, &call.from_module, call.line) {
            continue;
        }
        let Some(module) = base.modules.iter().find(|m| &m.key == original) else {
            continue;
        };
        let kind = if removed.contains_key(&(target.clone(), name::fold(&call.method))) {
            RemovedKind::ExportRemoved
        } else if !head.modules.iter().any(|m| &m.key == target) {
            RemovedKind::Module
        } else {
            RemovedKind::Method
        };
        result.push(RemovedCall {
            kind,
            module: module.name.clone(),
            target: Some(module.key.clone()),
            method: call.method.clone(),
            file: call.file.clone(),
            line: call.line,
            from_module: call.from_module.clone(),
            from_method: call.from_method.clone(),
        });
    }
    result
}

fn receiver_name(module: &Module) -> String {
    if module.kind == ModuleKind::CommonModule {
        return module.name.clone();
    }
    let (kind, object) = module.owner.split_once('.').unwrap_or(("", &module.owner));
    let collection = match kind {
        "Document" => "Документы",
        "Catalog" => "Справочники",
        "DataProcessor" => "Обработки",
        "Report" => "Отчеты",
        "InformationRegister" => "РегистрыСведений",
        "AccumulationRegister" => "РегистрыНакопления",
        "AccountingRegister" => "РегистрыБухгалтерии",
        "CalculationRegister" => "РегистрыРасчета",
        "ChartOfCharacteristicTypes" => "ПланыВидовХарактеристик",
        "ChartOfAccounts" => "ПланыСчетов",
        "ChartOfCalculationTypes" => "ПланыВидовРасчета",
        "ExchangePlan" => "ПланыОбмена",
        "BusinessProcess" => "БизнесПроцессы",
        "Task" => "Задачи",
        "Enum" => "Перечисления",
        "DocumentJournal" => "ЖурналыДокументов",
        "Constant" => "Константы",
        "Sequence" => "Последовательности",
        "SettingsStorage" => "ХранилищаНастроек",
        _ => "",
    };
    format!("{collection}.{object}")
}

/// Treat a call as valid while the export remains accessible in its known context.
fn exported_for_site(
    modules: &BTreeMap<&ModuleKey, Vec<&Method>>,
    target: &ModuleKey,
    method: &str,
    caller: &ModuleKey,
    line: u32,
) -> bool {
    let context = modules
        .get(caller)
        .and_then(|methods| {
            methods
                .iter()
                .find(|m| m.line_start <= line && line <= m.line_end)
        })
        .map(|m| &m.context);
    let compatible = |target: &MethodContext| {
        !matches!(
            (context, target),
            (
                Some(MethodContext::Client),
                MethodContext::Server | MethodContext::ServerNoContext
            ) | (
                Some(MethodContext::Server | MethodContext::ServerNoContext),
                MethodContext::Client
            )
        )
    };
    modules.get(target).is_some_and(|methods| {
        methods
            .iter()
            .any(|m| m.export && name::eq(&m.name, method) && compatible(&m.context))
    })
}
