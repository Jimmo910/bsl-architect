//! Derive metrics from mapped regular commits in the history source.
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};

/// Enrich history using BSL file counts, module keys and object counts per commit. Keep path mappings and task
/// numbers from the history source.
pub fn enrich(
    info: &mut HistoryInfo,
    snapshot: &Snapshot,
    metrics: &GraphMetrics,
    commits: impl IntoIterator<Item = (u32, Vec<ModuleKey>, usize)>,
    settings: &HistorySettings,
) {
    let commits: Vec<_> = commits.into_iter().collect();
    let modules: BTreeMap<_, _> = snapshot.modules.iter().map(|m| (&m.key, m)).collect();
    let counts: BTreeMap<_, _> = info
        .modules
        .iter()
        .map(|m| (m.module.clone(), m.commits))
        .collect();
    let mut wide: BTreeMap<ModuleKey, u32> = BTreeMap::new();
    let mut shared: BTreeMap<(ModuleKey, ModuleKey), u32> = BTreeMap::new();
    for (files, keys, objects) in commits.iter().cloned() {
        if !settings.includes_commit(files, objects) {
            continue;
        }
        let keys: Vec<_> = keys
            .into_iter()
            .filter(|k| counts.contains_key(k))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for (i, a) in keys.iter().enumerate() {
            if objects as u64 >= u64::from(settings.wide_commit_objects) {
                *wide.entry(a.clone()).or_default() += 1;
            }
            for b in &keys[i + 1..] {
                *shared.entry((a.clone(), b.clone())).or_default() += 1;
            }
        }
    }
    let callers: BTreeMap<_, _> = metrics.modules.iter().map(|m| (&m.module, m.ca_files)).collect();
    for m in &mut info.modules {
        m.wide_commit_share = if m.commits == 0 {
            0.0
        } else {
            f64::from(*wide.get(&m.module).unwrap_or(&0)) / f64::from(m.commits)
        };
        m.hotspot = modules.get(&m.module).is_some_and(|module| {
            m.commits >= settings.hotspot_min_commits && module.lines >= settings.hotspot_min_lines
        });
        m.pain = m.commits >= settings.pain_min_commits
            && callers.get(&m.module).copied().unwrap_or(0) >= settings.pain_min_callers;
    }
    let links: BTreeSet<_> = snapshot
        .edges
        .iter()
        .filter_map(|e| {
            let (Some(from), Target::Internal { module: to, .. }) = (&e.from_module, &e.to) else {
                return None;
            };
            Some(if from <= to {
                (from.clone(), to.clone())
            } else {
                (to.clone(), from.clone())
            })
        })
        .collect();
    let mut pairs: Vec<_> = shared
        .into_iter()
        .filter_map(|((a, b), shared)| {
            let total = u64::from(counts[&a]) + u64::from(counts[&b]);
            if shared < settings.coupling_min_shared
                || !degree_at_least(2 * u64::from(shared), total, settings.coupling_min_degree)
            {
                return None;
            }
            let same_family = modules.get(&a).zip(modules.get(&b)).is_some_and(|(a, b)| {
                if a.kind == ModuleKind::CommonModule && b.kind == ModuleKind::CommonModule {
                    name::eq(family::of(a), family::of(b))
                } else {
                    a.kind != ModuleKind::CommonModule
                        && b.kind != ModuleKind::CommonModule
                        && a.project == b.project
                        && name::eq(&a.owner, &b.owner)
                }
            });
            let static_link = links.contains(&(a.clone(), b.clone()));
            Some((
                ChangePair {
                    a,
                    b,
                    shared,
                    degree: rounded_degree(2 * u64::from(shared), total),
                    same_family,
                    static_link,
                    ..Default::default()
                },
                total,
            ))
        })
        .collect();
    pairs.sort_by(|(a, ta), (b, tb)| {
        b.shared
            .cmp(&a.shared)
            .then_with(|| {
                (u128::from(b.shared) * u128::from(*ta)).cmp(&(u128::from(a.shared) * u128::from(*tb)))
            })
            .then(a.a.cmp(&b.a))
            .then(a.b.cmp(&b.b))
    });
    info.pairs = pairs.into_iter().map(|(pair, _)| pair).collect();
    crate::components_history::enrich(info, snapshot, &commits, settings);
    info.modules.sort_by(|a, b| a.module.cmp(&b.module));
}

fn rounded_degree(numerator: u64, denominator: u64) -> f64 {
    // Round to four places with integer arithmetic to avoid floating-point error, e.g. 427/800 becomes 0.5338.
    let scaled = u128::from(numerator) * 10_000;
    let denominator = u128::from(denominator);
    let rounded = scaled / denominator + u128::from(2 * (scaled % denominator) >= denominator);
    rounded as f64 / 10_000.0
}

/// Compare the exact fraction to the shortest decimal representation of the threshold. This lets 1/10 meet 0.1
/// despite binary storage.
fn degree_at_least(numerator: u64, denominator: u64, threshold: f64) -> bool {
    if denominator == 0 || !threshold.is_finite() || threshold > 1.0 {
        return false;
    }
    if threshold <= 0.0 {
        return true;
    }
    if numerator == 0 {
        return false;
    }
    let text = threshold.to_string();
    let (decimal, exponent) = if let Some((decimal, exponent)) = text.split_once(['e', 'E']) {
        let Ok(exponent) = exponent.parse::<i32>() else {
            return false;
        };
        (decimal, exponent)
    } else {
        (text.as_str(), 0)
    };
    let mut mantissa = 0_u128;
    let mut scale = 0_i32;
    let mut fractional = false;
    for ch in decimal.chars() {
        if ch == '.' {
            fractional = true;
            continue;
        }
        let Some(digit) = ch.to_digit(10) else {
            return false;
        };
        mantissa = mantissa * 10 + u128::from(digit);
        scale += i32::from(fractional);
    }
    let scale = scale - exponent;
    let right = u128::from(denominator) * mantissa;
    // A finite f64 threshold needs at most 17 significant digits, so the right side fits in u128. A positive
    // overflow on the left must exceed it.
    let Ok(scale) = u32::try_from(scale) else {
        return false;
    };
    10_u128
        .checked_pow(scale)
        .and_then(|power| power.checked_mul(u128::from(numerator)))
        .is_none_or(|left| left >= right)
}

#[cfg(test)]
mod tests;
