//! Test-only counters for expensive chain reconstruction operations.
use std::{cell::RefCell, collections::BTreeMap};

thread_local! {
    static COUNTS: RefCell<BTreeMap<&'static str, usize>> = const { RefCell::new(BTreeMap::new()) };
}

pub(super) fn record(name: &'static str) {
    COUNTS.with(|counts| *counts.borrow_mut().entry(name).or_default() += 1);
}

/// Read and reset the counters.
pub(super) fn take() -> BTreeMap<&'static str, usize> {
    COUNTS.with(|counts| std::mem::take(&mut *counts.borrow_mut()))
}
