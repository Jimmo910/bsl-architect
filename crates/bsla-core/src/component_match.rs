//! Match subsystems across revisions.
use crate::{ComponentKey, Snapshot, name};
use std::collections::{BTreeMap, BTreeSet};

/// Match the project exactly and ignore case and Unicode form in the path.
pub fn identity(key: &ComponentKey) -> ComponentKey {
    let (project, path) = key.0.split_once(':').unwrap_or(("", &key.0));
    ComponentKey::new(project, &name::fold(&name::nfc(path)))
}

/// Match unique UUIDs within each project first, then match remaining keys.
pub fn matching(base: &Snapshot, head: &Snapshot) -> BTreeMap<ComponentKey, ComponentKey> {
    let mut old = BTreeMap::<_, Vec<_>>::new();
    let mut new = BTreeMap::<_, Vec<_>>::new();
    for (snapshot, index) in [(base, &mut old), (head, &mut new)] {
        for s in &snapshot.subsystems {
            if !s.uuid.is_empty() {
                index
                    .entry((s.project.clone(), s.uuid.to_ascii_lowercase()))
                    .or_default()
                    .push(ComponentKey::new(&s.project, &s.path));
            }
        }
    }
    let mut pairs = BTreeMap::new();
    for (uuid, before) in old {
        if let Some(after) = new.get(&uuid) {
            if before.len() == 1 && after.len() == 1 {
                pairs.insert(before[0].clone(), after[0].clone());
            }
        }
    }
    let mut used: BTreeSet<_> = pairs.values().cloned().collect();
    let remaining: BTreeMap<_, _> = head
        .subsystems
        .iter()
        .map(|s| {
            let key = ComponentKey::new(&s.project, &s.path);
            (identity(&key), key)
        })
        .collect();
    for s in &base.subsystems {
        let key = ComponentKey::new(&s.project, &s.path);
        let canonical = identity(&key);
        if let std::collections::btree_map::Entry::Vacant(entry) = pairs.entry(key) {
            if let Some(target) = remaining.get(&canonical) {
                if used.insert(target.clone()) {
                    entry.insert(target.clone());
                }
            }
        }
    }
    pairs
}

/// A strongly connected component is new unless one base component contains it.
pub fn is_new_cycle<T: Ord>(head: &BTreeSet<T>, base: &BTreeSet<BTreeSet<T>>) -> bool {
    !base.iter().any(|old| head.is_subset(old))
}
