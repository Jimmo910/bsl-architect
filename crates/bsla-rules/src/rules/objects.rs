//! Shared object identity and owner renames across revisions.
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn object_key(key: &ModuleKey) -> String {
    format!("{}:{}", key.project(), key.owner())
}
pub(super) fn identity(value: &str) -> String {
    value.split_once(':').map_or_else(
        || name::nfc(value),
        |(project, item)| format!("{}:{}", name::nfc(project), name::fold(&name::nfc(item))),
    )
}
pub(super) fn renamed_objects(
    base: &Snapshot,
    head: &Snapshot,
    diff: &DiffResult,
) -> BTreeMap<String, String> {
    let before: BTreeSet<_> = base.object_belongings.keys().map(|o| identity(o)).collect();
    let after: BTreeSet<_> = head.object_belongings.keys().map(|o| identity(o)).collect();
    diff.modules_renamed
        .iter()
        .filter_map(|r| {
            let from = identity(&object_key(&r.from));
            let to = identity(&object_key(&r.to));
            // Any module can confirm a rename of a missing owner.
            // Moving a form or command away from a surviving owner cannot.
            (before.contains(&from) && !before.contains(&to) && !after.contains(&from)).then_some((to, from))
        })
        .collect()
}
