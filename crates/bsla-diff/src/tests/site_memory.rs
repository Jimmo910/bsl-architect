//! Each pass indexes distinct base keys once and discards head keys after each lookup. Peak live keys equal
//! the distinct base keys plus the keys for a single head site. Each site here has one caller and one
//! target, so each lookup adds just one key.
use super::*;
use crate::sites::live_keys;

const SITES: u32 = 40;

/// The caller spans all sites, giving each the identity of its declaration.
fn client() -> Module {
    let mut caller = method("Вызвать", "вызов");
    caller.line_end = 10 + SITES;
    module("Клиент", vec![caller])
}

/// Measure peak live keys and matched pairs for identical snapshots.
fn measured(modules: Vec<Module>, edges: Vec<Edge>) -> (usize, Vec<Option<usize>>) {
    let base = snapshot(modules.clone(), edges.clone());
    let head = snapshot(modules, edges);
    let diff = compare(&base, &head);
    live_keys::take_peak();
    let partners = crate::site_partners(&base, &head, &diff);
    (live_keys::take_peak(), partners)
}

/// Each head site matches its base site at the same coordinates.
fn identity_pairs() -> Vec<Option<usize>> {
    (0..SITES).map(|i| Some(i as usize)).collect()
}

#[test]
fn site_pairs_keep_one_key_per_distinct_base_key_when_all_sites_share_a_key() {
    let (client, target) = (client(), module("Цель", vec![method("Метод", "тело")]));
    let edges: Vec<_> = (0..SITES)
        .map(|i| edge(&client, &target, "Метод", 2 + i))
        .collect();
    let (peak, partners) = measured(vec![client, target], edges);
    // Each pass has one distinct base key and one head key. Peak usage is 1 + 1 instead of 4 * 40 keys
    // across both passes.
    assert_eq!(peak, 2);
    assert_eq!(partners, identity_pairs());
}

#[test]
fn site_pairs_keep_one_key_per_distinct_base_key_when_every_site_has_its_own_target() {
    let client = client();
    let target = module(
        "Цель",
        (0..SITES)
            .map(|i| method(&format!("Метод{i}"), &format!("тело{i}")))
            .collect(),
    );
    let edges: Vec<_> = (0..SITES)
        .map(|i| edge(&client, &target, &format!("Метод{i}"), 2 + i))
        .collect();
    let (peak, partners) = measured(vec![client, target], edges);
    // Each site has a distinct target, giving 40 base keys plus one head key.
    assert_eq!(peak, SITES as usize + 1);
    assert_eq!(partners, identity_pairs());
}
