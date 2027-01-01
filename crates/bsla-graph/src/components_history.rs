//! Collect component co-changes across all mapped commits before filtering for strong module pairs.
use crate::components::ComponentIndex;
use crate::components_quality::fraction;
use crate::quality_graph::{canonical, object_key, ratio_at_least};
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};
pub(crate) fn enrich(
    info: &mut HistoryInfo,
    snapshot: &Snapshot,
    commits: &[(u32, Vec<ModuleKey>, usize)],
    settings: &HistorySettings,
) {
    let index = ComponentIndex::new(snapshot);
    let working: BTreeSet<_> = info.modules.iter().map(|m| &m.module).collect();
    let mut counts = BTreeMap::<ComponentKey, u64>::new();
    let mut shared = BTreeMap::<(ComponentKey, ComponentKey), u32>::new();
    for (files, keys, objects) in commits {
        if !settings.includes_commit(*files, *objects) {
            continue;
        }
        let components: Vec<_> = keys
            .iter()
            .filter(|k| working.contains(k))
            .flat_map(|k| index.object_components(&object_key(k)).iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for (i, a) in components.iter().enumerate() {
            *counts.entry(a.clone()).or_default() += 1;
            for b in &components[i + 1..] {
                *shared.entry((a.clone(), b.clone())).or_default() += 1;
            }
        }
    }
    let mut pairs: Vec<_> = shared
        .into_iter()
        .filter_map(|((a, b), shared)| {
            let denominator = counts[&a] + counts[&b];
            (shared >= settings.coupling_min_shared
                && ratio_at_least(2 * u64::from(shared), denominator, settings.coupling_min_degree))
            .then(|| {
                (
                    ComponentChangePair {
                        a,
                        b,
                        shared,
                        degree: fraction(2 * u64::from(shared), denominator),
                    },
                    denominator,
                )
            })
        })
        .collect();
    pairs.sort_by(|(a, da), (b, db)| {
        b.shared
            .cmp(&a.shared)
            .then_with(|| {
                (u128::from(b.shared) * u128::from(*da)).cmp(&(u128::from(a.shared) * u128::from(*db)))
            })
            .then(a.a.cmp(&b.a))
            .then(a.b.cmp(&b.b))
    });
    info.component_pairs = pairs.into_iter().map(|(p, _)| p).collect();
    let mut total = 0;
    let mut inside = 0;
    for pair in &mut info.pairs {
        let a = object_key(&pair.a);
        let b = object_key(&pair.b);
        pair.same_component = index.share_component(&a, &b);
        if canonical(&a) != canonical(&b) {
            total += 1;
            inside += u64::from(pair.same_component || pair.same_family);
        }
    }
    info.ccp_inside_share = (total > 0).then(|| fraction(inside, total));
}
