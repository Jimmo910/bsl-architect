//! Test-only counters for comment section builds.

pub(super) fn record_build(section: &str) {
    #[cfg(test)]
    SECTION_BUILDS.with(|counts| *counts.borrow_mut().entry(section.to_string()).or_default() += 1);
    #[cfg(not(test))]
    let _ = section;
}

#[cfg(test)]
thread_local! {
    pub(super) static SECTION_BUILDS: std::cell::RefCell<std::collections::BTreeMap<String, usize>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}
