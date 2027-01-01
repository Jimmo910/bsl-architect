//! RevisionMatch::from_diff sorts each module's methods once.
use super::*;
use crate::matching::sort_count;
use std::collections::BTreeSet;

const METHODS: usize = 900;
const MOVED: usize = 300;

/// Each method has a distinct name and declaration line.
fn numbered(prefix: &str, i: usize) -> Method {
    let mut item = method(&format!("{prefix}{i}"), &format!("тело{i}"));
    let line = u32::try_from(10 + i).unwrap();
    item.line_start = line;
    item.name_line = line;
    item.line_end = line;
    item
}

fn range(prefix: &str, numbers: std::ops::Range<usize>) -> Vec<Method> {
    numbers.map(|i| numbered(prefix, i)).collect()
}

/// Of 900 methods, the first 300 move, the next 300 stay and the last 300 change names.
fn revisions() -> (Snapshot, Snapshot, DiffResult) {
    let base_source = module("Источник", range("Метод", 0..METHODS));
    let base_target = module("Приёмник", Vec::new());
    let mut source_methods = range("Метод", MOVED..2 * MOVED);
    source_methods.extend(range("Новый", 2 * MOVED..METHODS));
    let head_source = module("Источник", source_methods);
    let head_target = module("Приёмник", range("Метод", 0..MOVED));
    let moved = (0..MOVED)
        .map(|i| {
            let line = u32::try_from(10 + i).unwrap();
            MovedMethod {
                method: format!("Метод{i}"),
                from: key("Источник"),
                to: key("Приёмник"),
                to_method: format!("Метод{i}"),
                basis: MoveBasis::NameAndBody,
                base_line: line,
                line,
            }
        })
        .collect();
    let renamed = (2 * MOVED..METHODS)
        .map(|i| {
            let line = u32::try_from(10 + i).unwrap();
            MethodChange {
                module: key("Источник"),
                method: format!("Новый{i}"),
                base_module: key("Источник"),
                base_method: format!("Метод{i}"),
                line,
                base_line: line,
            }
        })
        .collect();
    let diff = DiffResult {
        methods_moved: moved,
        methods_renamed: renamed,
        ..Default::default()
    };
    (
        snapshot(vec![base_source, base_target], Vec::new()),
        snapshot(vec![head_source, head_target], Vec::new()),
        diff,
    )
}

/// Derive the count from the input. paired_methods sorts both modules of each matched pair. Moves and
/// renames add one sort per affected module on each side.
fn expected_sorts(base: &Snapshot, head: &Snapshot, diff: &DiffResult) -> usize {
    let matched = base
        .modules
        .iter()
        .filter(|module| head.modules.iter().any(|other| other.key == module.key))
        .count();
    let moved = diff.methods_moved.iter().map(|m| (&m.from, &m.to));
    let renamed = diff.methods_renamed.iter().map(|m| (&m.base_module, &m.module));
    let touched_base: BTreeSet<_> = moved
        .clone()
        .chain(renamed.clone())
        .map(|(from, _)| from)
        .collect();
    let touched_head: BTreeSet<_> = moved.chain(renamed).map(|(_, to)| to).collect();
    2 * matched + touched_base.len() + touched_head.len()
}

#[test]
fn from_diff_sorts_each_touched_module_once_for_many_moves_and_renames() {
    let (base, head, diff) = revisions();
    assert_eq!((diff.methods_moved.len(), diff.methods_renamed.len()), (300, 300));
    sort_count::take();
    let restored = RevisionMatch::from_diff(&base, &head, &diff);
    let sorts = sort_count::take();
    // Four sorts for two common modules plus one in base and two in head give seven in total.
    assert_eq!(expected_sorts(&base, &head, &diff), 7);
    assert_eq!(sorts, 7);

    // Each pair points to declarations with the expected names.
    let source = &base.modules[0];
    let target = &head.modules[1];
    let old_methods = ordered_methods(source);
    let head_source = ordered_methods(&head.modules[0]);
    let new_methods = ordered_methods(target);
    let across: Vec<_> = restored
        .methods_matched
        .iter()
        .filter(|pair| pair.head_module == key("Приёмник"))
        .collect();
    assert_eq!(across.len(), MOVED);
    for pair in across {
        assert_eq!(
            old_methods[pair.base_index].name,
            new_methods[pair.head_index].name
        );
    }
    let renamed: Vec<_> = restored
        .methods_matched
        .iter()
        .filter(|pair| {
            pair.base_module == key("Источник")
                && pair.head_module == key("Источник")
                && old_methods[pair.base_index].name != head_source[pair.head_index].name
        })
        .collect();
    assert_eq!(renamed.len(), METHODS - 2 * MOVED);
    for pair in renamed {
        let number = &old_methods[pair.base_index].name["Метод".len()..];
        assert_eq!(head_source[pair.head_index].name, format!("Новый{number}"));
    }
    // All 900 declarations match, with 300 unchanged, 300 renamed and 300 moved.
    assert_eq!(restored.methods_matched.len(), METHODS);
}
