//! Method body sketches for comparing moved code.
use std::collections::BTreeSet;

const SKETCH_SIZE: usize = 32;

/// Take the low 32 bits of trigram hashes and retain the 32 smallest distinct values.
pub fn build(token_hashes: &[u64]) -> Vec<u32> {
    token_hashes
        .iter()
        .map(|hash| *hash as u32)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(SKETCH_SIZE)
        .collect()
}

/// Fraction shared among the smallest 32 values in the union.
/// An empty union gives 0.0. Order and duplicates do not affect the result.
pub fn similarity(a: &[u32], b: &[u32]) -> f64 {
    let a: BTreeSet<_> = a.iter().copied().collect();
    let b: BTreeSet<_> = b.iter().copied().collect();
    let sample: Vec<_> = a.union(&b).take(SKETCH_SIZE).collect();
    if sample.is_empty() {
        return 0.0;
    }
    let common = sample
        .iter()
        .filter(|value| a.contains(value) && b.contains(value))
        .count();
    common as f64 / sample.len() as f64
}
