//! Module metric index for reconstructing depth chains.
use bsla_core::{ModuleKey, ModuleMetrics};

/// Search module metrics by key using binary search.
/// Tests count row reads as "index-probe" and builds as "index-build"
/// to detect linear scans and repeated builds.
/// Keep one row per key, using the last occurrence
/// as sequential insertion into a `BTreeMap` would.
pub(super) struct MetricsIndex<'a> {
    rows: Vec<(&'a ModuleKey, &'a ModuleMetrics)>,
}

impl<'a> MetricsIndex<'a> {
    pub(super) fn new(metrics: impl IntoIterator<Item = &'a ModuleMetrics>) -> Self {
        #[cfg(test)]
        counts::record("index-build");
        let mut rows: Vec<_> = metrics
            .into_iter()
            .map(|metric| (&metric.module, metric))
            .collect();
        // Stable sorting preserves input order among equal keys.
        // Retain the last row in each run.
        rows.sort_by(|a, b| a.0.cmp(b.0));
        rows.dedup_by(|later, kept| {
            let same = later.0 == kept.0;
            if same {
                *kept = *later;
            }
            same
        });
        Self { rows }
    }

    pub(super) fn get(&self, key: &ModuleKey) -> Option<&'a ModuleMetrics> {
        #[cfg(test)]
        counts::record("index-lookup");
        let (mut low, mut high) = (0, self.rows.len());
        while low < high {
            let middle = low + (high - low) / 2;
            let (probe, metric) = self.row(middle);
            match probe.cmp(key) {
                std::cmp::Ordering::Equal => return Some(metric),
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Greater => high = middle,
            }
        }
        None
    }

    fn row(&self, position: usize) -> (&'a ModuleKey, &'a ModuleMetrics) {
        #[cfg(test)]
        counts::record("index-probe");
        self.rows[position]
    }
}

/// Test-only index operation counters.
#[cfg(test)]
pub(super) mod counts {
    use std::{cell::RefCell, collections::BTreeMap};

    thread_local! {
        static COUNTS: RefCell<BTreeMap<&'static str, usize>> = const { RefCell::new(BTreeMap::new()) };
    }

    pub(super) fn record(name: &'static str) {
        COUNTS.with(|counts| *counts.borrow_mut().entry(name).or_default() += 1);
    }

    /// Read and reset the counters.
    pub(in super::super) fn take() -> BTreeMap<&'static str, usize> {
        COUNTS.with(|counts| std::mem::take(&mut *counts.borrow_mut()))
    }
}

#[cfg(test)]
mod tests {
    use super::MetricsIndex;
    use bsla_core::{ModuleKey, ModuleMetrics};
    use std::collections::BTreeMap;

    fn metric(name: &str, depth: u32) -> ModuleMetrics {
        ModuleMetrics {
            module: ModuleKey::new("П", &format!("CommonModule.{name}"), None),
            depth,
            ..Default::default()
        }
    }

    /// Look up depths for each input key and a missing key.
    fn answers(rows: &[ModuleMetrics]) -> Vec<Option<u32>> {
        let index = MetricsIndex::new(rows);
        let missing = metric("Нет", 0);
        rows.iter()
            .chain([&missing])
            .map(|row| index.get(&row.module).map(|found| found.depth))
            .collect()
    }

    /// Reference map built by inserting input rows in order.
    fn btree_answers(rows: &[ModuleMetrics]) -> Vec<Option<u32>> {
        let before: BTreeMap<&ModuleKey, &ModuleMetrics> =
            rows.iter().map(|row| (&row.module, row)).collect();
        let missing = metric("Нет", 0);
        rows.iter()
            .chain([&missing])
            .map(|row| before.get(&row.module).map(|found| found.depth))
            .collect()
    }

    /// For duplicate keys in malformed reports, always return the last row,
    /// matching `BTreeMap` insertion regardless of duplicate count or position.
    #[test]
    fn repeated_module_key_keeps_the_last_row_like_btree_map_insert() {
        let rows = [
            metric("Б", 1),
            metric("А", 2),
            metric("Б", 3),
            metric("В", 4),
            metric("Б", 5),
            metric("А", 6),
        ];
        // The last depths for the second and first keys are 5 and 6. The third is unique.
        assert_eq!(
            answers(&rows),
            [Some(5), Some(6), Some(5), Some(4), Some(5), Some(6), None]
        );
        assert_eq!(answers(&rows), btree_answers(&rows));
        assert_eq!(MetricsIndex::new(&rows).rows.len(), 3);

        // Reversing the input changes which rows come last.
        let reversed: Vec<_> = rows.iter().rev().cloned().collect();
        assert_eq!(
            answers(&reversed),
            [Some(2), Some(1), Some(4), Some(1), Some(2), Some(1), None]
        );
        assert_eq!(answers(&reversed), btree_answers(&reversed));

        // Return every row when keys are unique.
        let unique = [metric("А", 7), metric("В", 8), metric("Б", 9)];
        assert_eq!(answers(&unique), [Some(7), Some(8), Some(9), None]);
    }
}
