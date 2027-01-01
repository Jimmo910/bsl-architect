use super::*;

#[test]
fn callers_reject_old_unbound_calls_and_keep_removed_calls() {
    // A caller retaining the old reference has not switched targets. A second exact move would turn a false
    // Callers match into a spurious split and topics.
    for manager in [false, true] {
        for removed in [false, true] {
            let mut donor = if manager {
                object_module("Донор", ModuleKind::ManagerModule)
            } else {
                module("Донор", vec![])
            };
            donor.methods = vec![method("Удаляемый", "до"), method("Точный", "то же")];
            let caller = module("Клиент", vec![method("Вызвать", "вызов")]);
            let destination = module("Назначение", vec![method("СовсемДругоеИмя", "после")]);
            let exact = module("Часть", vec![donor.methods[1].clone()]);
            let base = snapshot(
                vec![donor.clone(), caller.clone()],
                vec![edge(&caller, &donor, "Удаляемый", 2)],
            );
            let mut head = snapshot(
                vec![caller.clone(), destination.clone(), exact.clone()],
                vec![edge(&caller, &destination, "СовсемДругоеИмя", 3)],
            );
            if !removed {
                let mut retained = donor.clone();
                retained.methods.clear();
                head.modules.push(retained);
            }
            let exact_move = MovedMethod {
                method: "Точный".into(),
                from: donor.key.clone(),
                to: exact.key.clone(),
                to_method: "Точный".into(),
                basis: MoveBasis::NameAndBody,
                base_line: 1,
                line: 1,
            };
            let mut moves = vec![
                exact_move.clone(),
                MovedMethod {
                    method: "Удаляемый".into(),
                    from: donor.key.clone(),
                    to: destination.key.clone(),
                    to_method: "СовсемДругоеИмя".into(),
                    basis: MoveBasis::Callers,
                    base_line: 1,
                    line: 1,
                },
            ];
            moves.sort();
            assert_eq!(match_revisions(&base, &head, &[]).methods_moved, moves);
            let receivers = if manager {
                vec!["документы.ДОНОР", "documents.ДОНОР"]
            } else {
                vec!["дОНОР"]
            };
            for receiver in receivers {
                let call = UnboundCall {
                    from_module: caller.key.clone(),
                    from_method: Some("вЫЗВАТЬ".into()),
                    receiver: receiver.into(),
                    method: "уДАЛЯЕМЫЙ".into(),
                    file: caller.path.clone(),
                    line: 4,
                    col: 0,
                    missing_method: !removed,
                };
                let unbound = [call.clone()];
                let matched = match_revisions(&base, &head, &unbound);
                assert_eq!(matched.methods_moved, vec![exact_move.clone()]);
                assert_eq!(matched.modules_split, vec![]);
                assert_eq!(split_topic_hints(&matched), BTreeMap::new());
                let result = diff(&base, &metrics(vec![]), &head, &metrics(vec![]), &unbound);
                assert_eq!(
                    result,
                    diff_with_match(
                        &matched,
                        &base,
                        &metrics(vec![]),
                        &head,
                        &metrics(vec![]),
                        &unbound,
                    )
                );
                assert_eq!(result.methods_moved, vec![exact_move.clone()]);
                assert_eq!(
                    result.removed_calls,
                    vec![RemovedCall {
                        kind: if removed {
                            RemovedKind::Module
                        } else {
                            RemovedKind::Method
                        },
                        module: call.receiver.clone(),
                        target: Some(donor.key.clone()),
                        method: call.method.clone(),
                        file: caller.path.clone(),
                        line: 4,
                        from_module: caller.key.clone(),
                        from_method: call.from_method.clone(),
                    }]
                );
                assert_eq!(
                    result
                        .exports_changed
                        .iter()
                        .find(|e| e.method == "Удаляемый")
                        .unwrap()
                        .change,
                    ExportChangeKind::Removed
                );
                // Changes to the target, receiver, caller name or module body cannot establish that the
                // same production method still makes the old call.
                for unrelated in 0..6 {
                    let mut other = call.clone();
                    match unrelated {
                        0 => other.receiver = "Посторонний".into(),
                        1 => other.method = "ДругойМетод".into(),
                        2 => other.from_method = Some("ДругойМетод".into()),
                        3 => other.from_method = None,
                        4 => other.from_module = key("НетВСнимке"),
                        _ => {
                            let mut test = module("Тест", vec![method("Вызвать", "тест")]);
                            test.role = ProjectRole::Test;
                            other.from_module = test.key.clone();
                            head.modules.push(test);
                        }
                    }
                    assert_eq!(match_revisions(&base, &head, &[other]).methods_moved, moves);
                }
                head.modules.retain(|m| m.role != ProjectRole::Test);
            }
        }
    }
}

#[test]
fn callers_check_unbound_after_donor_and_caller_renames() {
    let mut donor = module("Донор", vec![method("Удаляемый", "до")]);
    donor.uuid = Some("донор".into());
    let mut caller = module("Клиент", vec![method("Вызвать", "вызов")]);
    caller.uuid = Some("клиент".into());
    let mut renamed_donor = module("НовоеИмя", vec![]);
    renamed_donor.uuid = donor.uuid.clone();
    let mut renamed_caller = module("НовыйКлиент", caller.methods.clone());
    renamed_caller.uuid = caller.uuid.clone();
    let destination = module("Назначение", vec![method("СовсемДругоеИмя", "после")]);
    let base = snapshot(
        vec![donor.clone(), caller.clone()],
        vec![edge(&caller, &donor, "Удаляемый", 2)],
    );
    let head = snapshot(
        vec![renamed_donor, renamed_caller.clone(), destination.clone()],
        vec![edge(&renamed_caller, &destination, "СовсемДругоеИмя", 3)],
    );
    assert_eq!(
        match_revisions(&base, &head, &[]).methods_moved,
        vec![MovedMethod {
            method: "Удаляемый".into(),
            from: donor.key,
            to: destination.key,
            to_method: "СовсемДругоеИмя".into(),
            basis: MoveBasis::Callers,
            base_line: 1,
            line: 1,
        }]
    );
    let call = UnboundCall {
        from_module: renamed_caller.key,
        from_method: Some("Вызвать".into()),
        receiver: "нОВОЕиМЯ".into(),
        method: "Удаляемый".into(),
        file: renamed_caller.path,
        line: 4,
        col: 0,
        missing_method: true,
    };
    assert_eq!(match_revisions(&base, &head, &[call]).methods_moved, vec![]);
}
