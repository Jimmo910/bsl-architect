//! Adjacency lists for the condensed depth graph.

/// Route all neighbor reads through this point. Tests count each read before edge selection so quadratic scans
/// remain visible regardless of traversal strategy.
pub(super) struct Adjacency(Vec<Vec<usize>>);

impl Adjacency {
    pub(super) fn new(nodes: usize) -> Self {
        Self(vec![vec![]; nodes])
    }

    pub(super) fn add(&mut self, node: usize, neighbor: usize) {
        self.0[node].push(neighbor);
    }

    pub(super) fn neighbors(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        self.0[node].iter().map(|&neighbor| read(neighbor))
    }
}

/// Read one neighbor and count the read in tests.
fn read(neighbor: usize) -> usize {
    #[cfg(test)]
    READS.with(|reads| reads.set(reads.get() + 1));
    neighbor
}

#[cfg(test)]
thread_local! {
    static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Return the neighbor read count and reset it in tests.
#[cfg(test)]
pub(super) fn take_reads() -> usize {
    READS.with(std::cell::Cell::take)
}
