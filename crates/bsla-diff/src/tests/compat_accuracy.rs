use super::compat::{compare_signature, param, signature};
use super::*;

#[test]
fn empty_receiver_is_never_resolved_as_a_qualified_module() {
    let snapshot = snapshot(vec![module("", vec![])], vec![]);
    assert_eq!(
        crate::matching::resolve_receiver(&snapshot, &key("Клиент"), ""),
        None
    );
}

macro_rules! case {
    ($test:ident, $base:expr, $head:expr, $class:ident, $details:expr) => {
        #[test]
        fn $test() {
            let change = compare_signature(signature($base), signature($head));
            assert_eq!(change.compatibility, Compatibility::$class);
            let mut actual = change.details;
            let mut expected: Vec<SignatureChange> = $details;
            actual.sort();
            expected.sort();
            assert_eq!(actual, expected);
        }
    };
}
case!(
    parameter_anchors_ignore_case,
    vec![param("А", None, false), param("Б", None, false)],
    vec![param("б", None, false), param("а", None, false)],
    Incompatible,
    vec![SignatureChange::ParamsReordered]
);
case!(
    parameter_case_with_optional_tail_is_compatible,
    vec![param("Склад", None, false), param("Дата", None, false)],
    vec![
        param("склад", None, false),
        param("Дата", None, false),
        param("Отбор", Some("неопределено"), false)
    ],
    Compatible,
    vec![SignatureChange::ParamAdded {
        name: "Отбор".into(),
        index: 2,
        optional: true
    }]
);
case!(
    parameter_yo_is_not_e,
    vec![param("Счет", None, false), param("Дата", None, false)],
    vec![param("Счёт", None, false), param("Дата", None, false)],
    Compatible,
    vec![SignatureChange::ParamRenamed {
        from: "Счет".into(),
        to: "Счёт".into(),
        index: 0
    }]
);
case!(
    reorder_with_replacement,
    vec![
        param("Склад", None, false),
        param("Номенклатура", None, false),
        param("Дата", None, false)
    ],
    vec![
        param("Номенклатура", None, false),
        param("Склад", None, false),
        param("Характеристика", Some("неопределено"), false)
    ],
    Incompatible,
    vec![
        SignatureChange::ParamsReordered,
        SignatureChange::ParamRenamed {
            from: "Дата".into(),
            to: "Характеристика".into(),
            index: 2
        },
        SignatureChange::DefaultAdded {
            name: "Характеристика".into()
        }
    ]
);
case!(
    removal_with_optional_tail,
    vec![param("Парам1", None, false), param("Парам2", None, false)],
    vec![
        param("Парам2", None, false),
        param("Новый", Some("неопределено"), false)
    ],
    Incompatible,
    vec![
        SignatureChange::ParamRemoved {
            name: "Парам1".into(),
            index: 0
        },
        SignatureChange::ParamAdded {
            name: "Новый".into(),
            index: 1,
            optional: true
        }
    ]
);
case!(
    reorder_keeps_defaults_with_their_names,
    vec![param("А", None, false), param("Б", Some("0"), false)],
    vec![param("Б", Some("0"), false), param("А", None, false)],
    Incompatible,
    vec![SignatureChange::ParamsReordered]
);
case!(
    reorder_and_tail,
    vec![param("А", None, false), param("Б", None, false)],
    vec![
        param("Б", None, false),
        param("А", None, false),
        param("В", Some("1"), false)
    ],
    Incompatible,
    vec![
        SignatureChange::ParamsReordered,
        SignatureChange::ParamAdded {
            name: "В".into(),
            index: 2,
            optional: true
        }
    ]
);
case!(
    two_renames,
    vec![param("А", None, false), param("Б", None, false)],
    vec![param("В", None, false), param("Г", None, false)],
    Compatible,
    vec![
        SignatureChange::ParamRenamed {
            from: "А".into(),
            to: "В".into(),
            index: 0
        },
        SignatureChange::ParamRenamed {
            from: "Б".into(),
            to: "Г".into(),
            index: 1
        }
    ]
);
case!(
    rename_and_remove,
    vec![
        param("А", None, false),
        param("Б", None, false),
        param("В", None, false)
    ],
    vec![param("А", None, false), param("Г", None, false)],
    Incompatible,
    vec![
        SignatureChange::ParamRenamed {
            from: "Б".into(),
            to: "Г".into(),
            index: 1
        },
        SignatureChange::ParamRemoved {
            name: "В".into(),
            index: 2
        }
    ]
);

#[test]
fn exhaustive_short_signatures_keep_positions_and_only_optional_tails() {
    fn visit(base: &Method, names: &[String], sequence: &mut Vec<usize>, count: &mut usize) {
        for optional in 0..(1usize << sequence.len()) {
            let head = signature(
                sequence
                    .iter()
                    .enumerate()
                    .map(|(i, n)| param(&names[*n], (optional & (1 << i) != 0).then_some("0"), false))
                    .collect(),
            );
            // Independent check. Retained names keep their slots and new trailing slots are optional. Names
            // without anchors represent renamed slots.
            let n = base.parameters.len();
            let expected = head.parameters.len() >= n
                && (0..n).all(|old| {
                    sequence
                        .iter()
                        .position(|index| *index == old)
                        .is_none_or(|new| new == old)
                })
                && (n..head.parameters.len()).all(|i| optional & (1 << i) != 0);
            let (actual, _) = crate::compat::classify(&ExportChangeKind::SignatureChanged, base, Some(&head));
            assert_eq!(
                actual == Compatibility::Compatible,
                expected,
                "{:?} -> {:?}",
                base.parameters,
                head.parameters
            );
            *count += 1;
        }
        if sequence.len() > base.parameters.len() {
            return;
        }
        for next in 0..names.len() {
            if !sequence.contains(&next) {
                sequence.push(next);
                visit(base, names, sequence, count);
                sequence.pop();
            }
        }
    }
    let mut count = 0;
    for n in 0..=3 {
        let names: Vec<_> = (0..n)
            .map(|i| format!("Парам{i}"))
            .chain((0..=n).map(|i| format!("Новый{i}")))
            .collect();
        let base = signature(names[..n].iter().map(|name| param(name, None, false)).collect());
        visit(&base, &names, &mut vec![], &mut count);
    }
    // Sum P(2n+1,k) * 2^k over 0 <= k <= n+1.
    let expected: usize = (0..=3)
        .map(|n| {
            (0..=n + 1)
                .map(|k| ((2 * n + 2 - k)..=(2 * n + 1)).product::<usize>() * (1 << k))
                .sum::<usize>()
        })
        .sum();
    assert_eq!(count, expected);
}
