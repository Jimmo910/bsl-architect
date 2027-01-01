//! Share object keys, call graphs, ratios and name tokens between `components_quality` and `suggestions` to avoid
//! a circular dependency.
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn canonical(value: &str) -> String {
    value.split_once(':').map_or_else(
        || name::nfc(value),
        |(project, item)| format!("{}:{}", name::nfc(project), name::fold(&name::nfc(item))),
    )
}
pub(crate) fn object_key(key: &ModuleKey) -> String {
    format!("{}:{}", key.project(), key.owner())
}
/// Compare the exact fraction to the decimal setting. Round only for display.
pub fn ratio_at_least(n: u64, d: u64, threshold: f64) -> bool {
    if d == 0 || !threshold.is_finite() || threshold > 1.0 {
        return false;
    }
    if threshold <= 0.0 {
        return true;
    }
    if n == 0 {
        return false;
    }
    let text = threshold.to_string();
    let (decimal, exponent) = text
        .split_once(['e', 'E'])
        .map_or((text.as_str(), 0), |(a, b)| (a, b.parse::<i32>().unwrap_or(0)));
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
    let Ok(scale) = u32::try_from(scale - exponent) else {
        return false;
    };
    let right = u128::from(d) * mantissa;
    10_u128
        .checked_pow(scale)
        .and_then(|p| p.checked_mul(u128::from(n)))
        .is_none_or(|left| left >= right)
}
#[derive(Default)]
pub(crate) struct Object {
    pub key: String,
    pub project: String,
    pub name: String,
    pub words: Vec<String>,
    pub modules: u32,
    pub own: bool,
    pub families: BTreeSet<String>,
    pub data: BTreeSet<String>,
}
pub(crate) struct QualityGraph {
    pub objects: BTreeMap<String, Object>,
    pub calls: BTreeMap<(String, String), u32>,
    pub callers: BTreeMap<String, BTreeSet<String>>,
    pub directed: BTreeMap<(String, String), u64>,
    pub totals: BTreeMap<String, u64>,
    pub links: BTreeMap<String, BTreeSet<String>>,
}
impl QualityGraph {
    pub fn new(snapshot: &Snapshot) -> Self {
        let known: BTreeMap<_, _> = snapshot
            .object_belongings
            .iter()
            .map(|(k, b)| (canonical(k), *b == Belonging::Own))
            .collect();
        let mut objects = BTreeMap::<String, Object>::new();
        let prefixes: BTreeMap<_, _> = snapshot
            .projects
            .iter()
            .map(|p| (p.name.as_str(), p.name_prefix.as_deref().unwrap_or("")))
            .collect();
        for m in snapshot
            .modules
            .iter()
            .filter(|m| m.role == ProjectRole::Production)
        {
            let key = object_key(&m.key);
            let id = canonical(&key);
            if !known.contains_key(&id) {
                continue;
            }
            let own = known.get(&id).copied().unwrap_or(false);
            let short = m
                .key
                .owner()
                .split_once('.')
                .map_or_else(|| m.key.owner(), |(_, n)| n);
            let prefix = prefixes.get(m.project.as_str()).copied().unwrap_or("");
            let o = objects.entry(id).or_insert_with(|| Object {
                own,
                key,
                project: m.project.clone(),
                name: without_prefix(short, prefix),
                words: words(short, prefix),
                ..Default::default()
            });
            o.modules += u32::from(m.belonging == Belonging::Own);
            o.families.insert(name::fold(&name::nfc(family::of(m))));
            o.data
                .extend(m.data_objects.iter().map(|d| name::fold(&name::nfc(d))));
        }
        let mut calls = BTreeMap::new();
        let mut directed = BTreeMap::new();
        let mut callers = BTreeMap::<String, BTreeSet<String>>::new();
        let mut totals = BTreeMap::<String, u64>::new();
        let mut links = BTreeMap::<String, BTreeSet<String>>::new();
        let working: BTreeMap<_, _> = snapshot
            .modules
            .iter()
            .filter(|m| m.role == ProjectRole::Production)
            .map(|m| (&m.key, canonical(&object_key(&m.key))))
            .collect();
        for e in &snapshot.edges {
            let (Some(from), Target::Internal { module: to, .. }) = (&e.from_module, &e.to) else {
                continue;
            };
            if !matches!(e.kind, EdgeKind::Call | EdgeKind::ByName) {
                continue;
            }
            let (Some(a), Some(b)) = (working.get(from), working.get(to)) else {
                continue;
            };
            if a == b || !objects.contains_key(a) || !objects.contains_key(b) {
                continue;
            }
            links.entry(a.clone()).or_default().insert(b.clone());
            links.entry(b.clone()).or_default().insert(a.clone());
            if e.kind != EdgeKind::Call {
                continue;
            }
            callers.entry(b.clone()).or_default().insert(a.clone());
            *directed.entry((a.clone(), b.clone())).or_default() += 1;
            if objects[a].own && objects[b].own {
                *totals.entry(a.clone()).or_default() += 1;
                *totals.entry(b.clone()).or_default() += 1;
            }
            let pair = if a < b {
                (a.clone(), b.clone())
            } else {
                (b.clone(), a.clone())
            };
            *calls.entry(pair).or_default() += 1;
        }
        Self {
            objects,
            calls,
            callers,
            directed,
            totals,
            links,
        }
    }
}
pub(crate) fn connected(
    members: &BTreeSet<String>,
    links: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<Vec<String>> {
    let mut seen = BTreeSet::new();
    let mut groups = Vec::new();
    for root in members {
        if seen.contains(root) {
            continue;
        }
        let mut group = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(node) = stack.pop() {
            if seen.insert(node.clone()) {
                group.push(node.clone());
                stack.extend(
                    links
                        .get(&node)
                        .into_iter()
                        .flatten()
                        .filter(|n| members.contains(*n))
                        .cloned(),
                );
            }
        }
        group.sort();
        groups.push(group);
    }
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    groups
}
/// Original name without the extension prefix, preserving separators and suffixes.
pub fn without_prefix(value: &str, prefix: &str) -> String {
    let value = name::nfc(value);
    let prefix = name::nfc(prefix);
    let length = prefix.chars().count();
    let skip = if !prefix.is_empty() && name::eq(&value.chars().take(length).collect::<String>(), &prefix) {
        length
    } else {
        0
    };
    value.chars().skip(skip).collect()
}
/// Name tokens after stripping the prefix and contextual suffixes.
pub fn words(value: &str, prefix: &str) -> Vec<String> {
    let value = without_prefix(value, prefix);
    let chars: Vec<_> = family::stem(&value).chars().collect();
    let mut words = Vec::new();
    let mut word = String::new();
    let letter_or_digit = |c| c != '_' && name::identifier_continue(c);
    let lowercase = |c| c != '_' && name::identifier_start(c) && !name::is_uppercase(c);
    for (i, &ch) in chars.iter().enumerate() {
        let boundary = name::is_uppercase(ch)
            && i > 0
            && (lowercase(chars[i - 1]) || chars.get(i + 1).is_some_and(|&c| lowercase(c)));
        if (!letter_or_digit(ch) || boundary) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if letter_or_digit(ch) {
            word.push(ch);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}
/// Cap the reported call site count at `u32::MAX`.
pub(crate) fn saturating_u32(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
