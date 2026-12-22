//! Weighted Reciprocal Rank Fusion (`$SRC` `features/search/fusion.ts`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use vd_contracts::SearchSignal;

/// Cuts an id into runs that are all ASCII digits or all not.
fn parts(id: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = id;
    // Digit runs are kept whole so that `compare_ids` can order them as numbers
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        // The run ends where the class changes
        let end = rest.find(|c: char| c.is_ascii_digit() != digits).unwrap_or(rest.len());
        let (run, tail) = rest.split_at(end);
        out.push(run);
        rest = tail;
    }
    out
}

/// Order by UTF-16 units, as `<` in JavaScript.
fn code_unit_order(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// The standard RRF constant.
pub const RRF_K: f64 = 60.0;
/// The signals in their fixed order (`SEARCH_SIGNALS`).
pub const SEARCH_SIGNALS: [SearchSignal; 3] = [SearchSignal::Exact, SearchSignal::Lexical, SearchSignal::Approximate];

/// One retriever's output: ids best first, with the weight of its vote.
#[derive(Clone, Debug, PartialEq)]
pub struct RankedSignal {
    pub name: SearchSignal,
    pub weight: f64,
    pub ranked: Vec<String>,
}

/// A fused entry with the evidence behind its score.
#[derive(Clone, Debug, PartialEq)]
pub struct FusedEntry {
    pub id: String,
    pub score: f64,
    pub ranks: BTreeMap<SearchSignal, u32>,
    pub contributions: BTreeMap<SearchSignal, f64>,
}

/// Natural order of two ids: digit runs compare as numbers.
#[must_use]
pub fn compare_ids(a: &str, b: &str) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    let (pa, pb) = (parts(a), parts(b));
    if let Some((x, y)) = pa.iter().zip(&pb).find(|(x, y)| x != y) {
        let digits = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
        if !digits(x) || !digits(y) {
            return code_unit_order(x, y);
        }
        // Digit runs compare without leading zeros: longer is bigger, then digit by digit (no precision loss)
        let (nx, ny) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
        // Same value with different leading zeros: the shorter spelling first
        return nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny)).then_with(|| x.len().cmp(&y.len()));
    }
    // One is a prefix of the other in parts: the shorter first
    pa.len().cmp(&pb.len()).then_with(|| code_unit_order(a, b))
}

/// Fuses ranked lists, best first.
#[must_use]
pub fn fuse_ranks(signals: &[RankedSignal], k: f64) -> Vec<FusedEntry> {
    let mut fused: Vec<FusedEntry> = Vec::new();
    let mut slot: HashMap<&str, usize> = HashMap::new();
    // A signal with no weight casts no vote
    for signal in signals.iter().filter(|s| s.weight > 0.0) {
        for (i, id) in signal.ranked.iter().enumerate() {
            let at = *slot.entry(id).or_insert_with(|| {
                let (ranks, contributions) = (BTreeMap::new(), BTreeMap::new());
                fused.push(FusedEntry { id: id.clone(), score: 0.0, ranks, contributions });
                fused.len() - 1
            });
            // Rank is 1-based: the best item of a list contributes weight / (k + 1)
            let rank = u32::try_from(i + 1).unwrap_or(u32::MAX);
            let vote = signal.weight / (k + f64::from(rank));
            if let Some(entry) = fused.get_mut(at) {
                entry.score += vote;
                // A repeated id inside one list keeps its best (first) rank
                if let std::collections::btree_map::Entry::Vacant(free) = entry.ranks.entry(signal.name) {
                    free.insert(rank);
                    entry.contributions.insert(signal.name, vote);
                }
            }
        }
    }
    // Highest score first; identical scores order by id so two runs give the same page
    fused.sort_by(|a, b| {
        b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal).then_with(|| compare_ids(&a.id, &b.id))
    });
    fused
}

/// The signals present in `ranks`, in `SEARCH_SIGNALS` order.
#[must_use]
pub fn matched_signals(ranks: &BTreeMap<SearchSignal, u32>) -> Vec<SearchSignal> {
    SEARCH_SIGNALS.into_iter().filter(|s| ranks.contains_key(s)).collect()
}
