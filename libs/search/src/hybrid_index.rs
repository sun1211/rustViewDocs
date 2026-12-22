//! The hybrid index: passages per document, BM25, typo and prefix tolerance, three signals fused by weighted RRF
//! (`$SRC` `features/search/hybrid-index.ts`).

use crate::fold::{count_phrase, phrase_text};
use crate::fusion::{FusedEntry, RRF_K, RankedSignal, compare_ids, fuse_ranks};
use crate::fuzzy::{MIN_PREFIX_LENGTH, edit_distance, max_edits_for};
use crate::ordered::OrderedMap;
use crate::query_parser::{ParsedQuery, PhraseQuery};
use crate::tokenizer::terms_of;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;
use vd_contracts::{CancelToken, EngineError, SearchSignal};
use vd_doc_rules::find::is_js_space;

/// BM25 term-frequency saturation.
pub const BM25_K1: f64 = 1.2;
/// BM25 length normalisation.
pub const BM25_B: f64 = 0.75;
/// A title counts this many times as much as the body.
pub const TITLE_BOOST: u32 = 3;
/// Default candidates per signal.
pub const DEFAULT_CANDIDATES: usize = 100;
/// Default page size.
pub const DEFAULT_PAGE_SIZE: usize = 20;
/// Highest candidate pool accepted.
pub const MAX_CANDIDATES: usize = 5000;
/// Vocabulary entries compared against one query term.
pub const MAX_VOCABULARY_SCAN: usize = 500_000;
/// Near words one query term may expand to.
pub const MAX_EXPANSIONS: usize = 16;
/// Passages whose text is checked for one phrase.
pub const MAX_PHRASE_VERIFY: usize = 5000;

/// Weight of a near word by edit distance (index = distance), relative to an exact one.
const EDIT_WEIGHTS: [f64; 3] = [1.0, 0.7, 0.45];
/// Weight of a word that continues the term being typed.
const PREFIX_WEIGHT: f64 = 0.6;

/// Default weight of each signal's vote.
pub(crate) fn default_weight(signal: SearchSignal) -> f64 {
    // The approximate signal counts half: it is the noisiest
    match signal {
        SearchSignal::Exact | SearchSignal::Lexical => 1.0,
        SearchSignal::Approximate => 0.5,
    }
}

/// What is added to the index.
#[derive(Clone, Debug)]
pub struct IndexedChunk<M> {
    pub text: String,
    pub title: Option<String>,
    pub meta: M,
}

/// Weights of the signals; `None` keeps the default (exact 1, lexical 1, approximate 0.5).
#[derive(Clone, Copy, Debug, Default)]
pub struct SignalWeights {
    pub exact: Option<f64>,
    pub lexical: Option<f64>,
    pub approximate: Option<f64>,
}

/// Options of one search.
pub struct HybridSearchOptions<'a, M> {
    pub accept: Option<&'a dyn Fn(&M) -> bool>,
    pub candidate_limit: Option<usize>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    pub weights: SignalWeights,
    pub rrf_k: Option<f64>,
    pub cancel: Option<&'a CancelToken>,
}

impl<M> Default for HybridSearchOptions<'_, M> {
    fn default() -> Self {
        Self {
            // No filter and no cancel token: every passage is eligible and the search runs to the end
            accept: None,
            // `None` leaves each limit, the offset and `k` to the defaults `search` applies
            candidate_limit: None,
            limit: None,
            offset: None,
            weights: SignalWeights::default(),
            rrf_k: None,
            cancel: None,
        }
    }
}

/// One fused result.
#[derive(Clone, Debug, PartialEq)]
pub struct HybridHit<M> {
    pub id: String,
    pub segment: String,
    pub text: String,
    pub title: Option<String>,
    pub meta: M,
    pub score: f64,
    pub ranks: BTreeMap<SearchSignal, u32>,
    pub contributions: BTreeMap<SearchSignal, f64>,
}

/// The answer of one search.
#[derive(Clone, Debug, PartialEq)]
pub struct HybridResult<M> {
    pub hits: Vec<HybridHit<M>>,
    pub total: usize,
    pub offset: usize,
    pub highlight: HashSet<String>,
    pub typed: HashSet<String>,
}

/// An indexed passage.
struct Chunk<M> {
    id: String,
    text: String,
    title: Option<String>,
    length: u32,
    meta: M,
    /// `phrase_text` of title + text, computed the first time a phrase is checked against it
    phrase: OnceLock<String>,
}

/// One document's passages and postings. A posting list is flat `[chunk, tf, chunk, tf, …]`, chunks ascending.
struct Segment<M> {
    chunks: Vec<Chunk<M>>,
    postings: OrderedMap<Vec<u32>>,
    total_length: u64,
}

impl<M> Default for Segment<M> {
    fn default() -> Self {
        Self { chunks: Vec::new(), postings: OrderedMap::default(), total_length: 0 }
    }
}

/// A passage during one search: the segment's slot and the position in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct At {
    segment: usize,
    local: usize,
}

/// In-memory hybrid index over passages with metadata `M`.
pub struct HybridIndex<M> {
    segments: OrderedMap<Segment<M>>,
    /// Term → number of passages containing it, across all segments
    vocabulary: OrderedMap<u32>,
    total_chunks: usize,
    total_length: u64,
}

impl<M> Default for HybridIndex<M> {
    fn default() -> Self {
        Self { segments: OrderedMap::default(), vocabulary: OrderedMap::default(), total_chunks: 0, total_length: 0 }
    }
}

impl<M: Clone> HybridIndex<M> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Passages indexed.
    #[must_use]
    pub fn size(&self) -> usize {
        self.total_chunks
    }

    /// Distinct terms.
    #[must_use]
    pub fn vocabulary_size(&self) -> usize {
        self.vocabulary.len()
    }

    /// Segment ids in insertion order.
    #[must_use]
    pub fn segment_ids(&self) -> Vec<String> {
        self.segments.iter().map(|(id, _)| id.to_owned()).collect()
    }

    /// Passages in one segment.
    #[must_use]
    pub fn segment_size(&self, segment_id: &str) -> usize {
        self.segments.get(segment_id).map_or(0, |s| s.chunks.len())
    }

    /// Adds a passage and returns its id `<segment>#<n>`.
    pub fn add(&mut self, segment_id: &str, chunk: IndexedChunk<M>) -> String {
        // 1. Term frequencies: the title is counted extra so title matches rise
        let mut tf: OrderedMap<u32> = OrderedMap::default();
        let mut length = 0u32;
        let title = terms_of(chunk.title.as_deref().unwrap_or_default()).into_iter().map(|t| (t, TITLE_BOOST));
        for (term, weight) in title.chain(terms_of(&chunk.text).into_iter().map(|t| (t, 1))) {
            // Frequency and passage length both count the weight, so a title word counts for more
            if let Some(count) = tf.entry(&term) {
                *count = count.saturating_add(weight);
            }
            length = length.saturating_add(weight);
        }
        let Some(segment) = self.segments.entry(segment_id) else { return String::new() };
        // 2. The passage record and its place in the segment
        let local = segment.chunks.len();
        let id = format!("{segment_id}#{local}");
        let IndexedChunk { text, title, meta } = chunk;
        segment.chunks.push(Chunk { id: id.clone(), text, title, length, meta, phrase: OnceLock::new() });
        // 3. Postings and the global vocabulary (document frequency is the number of passages with the term)
        for (term, &count) in tf.iter() {
            if let Some(list) = segment.postings.entry(term) {
                list.extend([u32::try_from(local).unwrap_or(u32::MAX), count]);
            }
            if let Some(df) = self.vocabulary.entry(term) {
                *df = df.saturating_add(1);
            }
        }
        segment.total_length += u64::from(length);
        self.total_chunks += 1;
        self.total_length += u64::from(length);
        id
    }

    /// Removes a whole segment.
    pub fn remove_segment(&mut self, segment_id: &str) {
        let Some(segment) = self.segments.remove(segment_id) else { return };
        // Each term loses one document frequency per passage of this segment that held it
        for (term, list) in segment.postings.iter() {
            let held = u32::try_from(list.len() / 2).unwrap_or(u32::MAX);
            let left = self.vocabulary.get(term).map_or(0, |df| df.saturating_sub(held));
            if left == 0 {
                self.vocabulary.remove(term);
            } else if let Some(df) = self.vocabulary.entry(term) {
                *df = left;
            }
        }
        // The segment leaves the shared statistics: its passage count and its length
        self.total_chunks = self.total_chunks.saturating_sub(segment.chunks.len());
        self.total_length = self.total_length.saturating_sub(segment.total_length);
    }

    /// The text of a passage.
    #[must_use]
    pub fn text_of(&self, id: &str) -> Option<&str> {
        // Ids look like "<segment>#<n>": the segment is everything before the last #
        let (segment, local) = id.rsplit_once('#')?;
        self.segments.get(segment)?.chunks.get(local.parse::<usize>().ok()?).map(|c| c.text.as_str())
    }

    /// Terms with their document frequency in one segment or the whole index.
    #[must_use]
    pub fn vocabulary_of(&self, segment_id: Option<&str>) -> Vec<(String, u32)> {
        let Some(segment_id) = segment_id else {
            return self.vocabulary.iter().map(|(term, &df)| (term.to_owned(), df)).collect();
        };
        // Document frequency inside a segment is the number of passages in the posting list
        let lists = self.segments.get(segment_id).into_iter().flat_map(|s| s.postings.iter());
        lists.map(|(term, list)| (term.to_owned(), u32::try_from(list.len() / 2).unwrap_or(u32::MAX))).collect()
    }

    /// The three signals fused, one page of the fixed pool.
    ///
    /// # Errors
    /// `Cancelled` when the token is set; `Validation` for an offset past the pool.
    pub fn search(
        &self,
        query: &ParsedQuery,
        options: &HybridSearchOptions<'_, M>,
    ) -> Result<HybridResult<M>, EngineError> {
        let offset = options.offset.unwrap_or(0);
        let limit = options.limit.unwrap_or(DEFAULT_PAGE_SIZE).max(1);
        let candidates = options.candidate_limit.unwrap_or(DEFAULT_CANDIDATES).clamp(1, MAX_CANDIDATES);
        // Nothing to match positively (empty, or only exclusions) returns nothing, never "everything"
        if !query.has_positive || self.total_chunks == 0 {
            return self.page(&[], offset, limit, HashSet::new(), HashSet::new());
        }
        let mut run = Run { index: self, query, options, required: None, excluded: HashSet::new() };
        // 1. Eligible passages: scope and filters, every quoted phrase, no excluded one (before any signal ranks)
        run.prepare()?;
        // 2. The three signals, each limited to the same candidate count
        let typed_terms: Vec<(&str, f64)> = query.terms.iter().map(|t| (t.as_str(), 1.0)).collect();
        let lexical_scores = run.score(&typed_terms)?;
        let lexical = run.top(&lexical_scores, candidates);
        let near = run.expand()?;
        let near_terms: Vec<(&str, f64)> = near.iter().map(|(term, &weight)| (term, weight)).collect();
        let approximate = run.top(&run.score(&near_terms)?, candidates);
        let exact = run.exact(&lexical_scores, candidates);
        // 3. Fuse by rank: union of the lists, weights applied, ties by id
        let mut by_id: HashMap<&str, At> = HashMap::new();
        let weights = options.weights;
        let signals: Vec<RankedSignal> = [
            (SearchSignal::Exact, weights.exact, &exact),
            (SearchSignal::Lexical, weights.lexical, &lexical),
            (SearchSignal::Approximate, weights.approximate, &approximate),
        ]
        .into_iter()
        .map(|(name, weight, list)| {
            let mut ranked = Vec::with_capacity(list.len());
            for &at in list {
                if let Some(chunk) = self.chunk(at) {
                    by_id.insert(&chunk.id, at);
                    ranked.push(chunk.id.clone());
                }
            }
            RankedSignal { name, weight: weight.unwrap_or_else(|| default_weight(name)), ranked }
        })
        .collect();
        run.check_cancelled()?;
        let fused = fuse_ranks(&signals, options.rrf_k.unwrap_or(RRF_K));
        // 4. The page, with the terms worth highlighting
        let typed: HashSet<String> = query.terms.iter().cloned().collect();
        let mut highlight = typed.clone();
        highlight.extend(self.present(&near, &approximate));
        let pool: Vec<_> = fused.into_iter().filter_map(|f| by_id.get(f.id.as_str()).map(|&at| (f, at))).collect();
        self.page(&pool, offset, limit, highlight, typed)
    }

    /// Up to `limit` corrected query strings for words that match no term.
    #[must_use]
    pub fn suggest(&self, raw: &str, segment_id: Option<&str>, limit: usize) -> Vec<String> {
        // Naming a segment limits the corrections to the words of that document
        let vocabulary = self.vocabulary_of(segment_id);
        let words: Vec<&str> = raw.split(is_js_space).filter(|w| !w.is_empty()).collect();
        // 1. Which words are unknown, and what could each be
        let options: Vec<Vec<&str>> = words.iter().map(|w| corrections_for(w, &vocabulary)).collect();
        let unknown: Vec<usize> =
            (0..options.len()).filter(|&i| options.get(i).is_some_and(|o| !o.is_empty())).collect();
        // 2. One unknown word: its best alternatives each make a suggestion. Several: each gets its best one
        match *unknown.as_slice() {
            [] => Vec::new(),
            [at] => options
                .get(at)
                .into_iter()
                .flatten()
                .take(limit)
                .map(|fix| rewrite(&words, |i| (i == at).then_some(*fix)))
                .collect(),
            _ => vec![rewrite(&words, |i| options.get(i).and_then(|o| o.first().copied()))],
        }
    }
}

impl<M: Clone> HybridIndex<M> {
    fn chunk(&self, at: At) -> Option<&Chunk<M>> {
        self.segments.slot(at.segment)?.1.chunks.get(at.local)
    }

    /// The near words that occur in one of the chosen passages: those are worth highlighting.
    fn present(&self, near: &OrderedMap<f64>, chunks: &[At]) -> HashSet<String> {
        let mut present = HashSet::new();
        // Collected once each, however many of the chosen passages hold the word
        for &at in chunks {
            let Some((_, segment)) = self.segments.slot(at.segment) else { continue };
            // A binary search of the posting list tells whether the passage holds the word
            for (term, _) in near.iter() {
                if !present.contains(term) && segment.postings.get(term).is_some_and(|l| has_chunk(l, at.local)) {
                    present.insert(term.to_owned());
                }
            }
        }
        present
    }

    /// Cuts the fused pool into the requested page; an offset past the pool is an error, not an empty page.
    fn page(
        &self,
        pool: &[(FusedEntry, At)],
        offset: usize,
        limit: usize,
        highlight: HashSet<String>,
        typed: HashSet<String>,
    ) -> Result<HybridResult<M>, EngineError> {
        // Paging reads the same fixed pool: asking beyond it means the caller must raise `candidate_limit`
        if offset > 0 && offset >= pool.len() {
            return Err(EngineError::Validation { field: "offset".into() });
        }
        // Take the slice of the pool, then copy out what each hit shows
        let hits = pool
            .iter()
            .skip(offset)
            .take(limit)
            .filter_map(|(entry, at)| {
                // A passage that can no longer be found is left out instead of failing the page
                let segment = self.segments.slot(at.segment)?.0.to_owned();
                let chunk = self.chunk(*at)?;
                Some(HybridHit {
                    id: chunk.id.clone(),
                    segment,
                    text: chunk.text.clone(),
                    title: chunk.title.clone(),
                    meta: chunk.meta.clone(),
                    score: entry.score,
                    ranks: entry.ranks.clone(),
                    contributions: entry.contributions.clone(),
                })
            })
            .collect();
        Ok(HybridResult { hits, total: pool.len(), offset, highlight, typed })
    }
}

/// The words joined again, with those `pick` answers for replaced.
fn rewrite<'w>(words: &[&'w str], pick: impl Fn(usize) -> Option<&'w str>) -> String {
    words.iter().enumerate().map(|(i, w)| pick(i).unwrap_or(w)).collect::<Vec<_>>().join(" ")
}

/// Near words for a query word that is not in the vocabulary, best first; empty when it is known or not correctable.
fn corrections_for<'v>(word: &str, vocabulary: &'v [(String, u32)]) -> Vec<&'v str> {
    // Operators and quoted parts are not words to correct
    if word.starts_with('-') || word.contains(['"', ':']) {
        return Vec::new();
    }
    // Fold as the index does; a known or uncorrectable word gets no suggestions
    let Some(folded) = terms_of(word).into_iter().next() else { return Vec::new() };
    let max = max_edits_for(&folded);
    if max == 0 || vocabulary.iter().any(|(term, df)| *term == folded && *df > 0) {
        return Vec::new();
    }
    let mut found: Vec<(&str, usize, u32)> = vocabulary
        .iter()
        .take(MAX_VOCABULARY_SCAN)
        .map(|(term, df)| (term.as_str(), edit_distance(&folded, term, max), *df))
        .filter(|&(_, distance, _)| distance <= max)
        .collect();
    // Closest first, then the more common word, then alphabetical so the list never reorders between runs
    found.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.cmp(&a.2)).then_with(|| compare_ids(a.0, b.0)));
    found.into_iter().map(|(term, _, _)| term).collect()
}

/// The state of one query: eligibility sets and scoring. Created per search, so the index holds no query state.
struct Run<'a, 'o, M> {
    index: &'a HybridIndex<M>,
    query: &'a ParsedQuery,
    options: &'a HybridSearchOptions<'o, M>,
    required: Option<HashSet<At>>,
    excluded: HashSet<At>,
}

impl<M: Clone> Run<'_, '_, M> {
    /// An error when the caller gave up.
    fn check_cancelled(&self) -> Result<(), EngineError> {
        let cancelled = self.options.cancel.is_some_and(CancelToken::is_cancelled);
        if cancelled { Err(EngineError::Cancelled) } else { Ok(()) }
    }

    /// Computes the required and excluded sets (verified on folded text, among passages that pass the filters).
    fn prepare(&mut self) -> Result<(), EngineError> {
        let query = self.query;
        // Required: the intersection over the quoted phrases
        for phrase in &query.phrases {
            self.check_cancelled()?;
            let hits: HashSet<At> = self.phrase_matches(phrase, None).into_iter().map(|(at, _)| at).collect();
            self.required = Some(match self.required.take() {
                Some(required) => required.intersection(&hits).copied().collect(),
                None => hits,
            });
        }
        // Excluded: the union over the excluded phrases (every signal asks `is_eligible`)
        for phrase in &query.excludes {
            self.check_cancelled()?;
            let hits = self.phrase_matches(phrase, None);
            self.excluded.extend(hits.into_iter().map(|(at, _)| at));
        }
        self.check_cancelled()
    }

    /// The phrase sets: present when required, absent when excluded.
    fn is_allowed_by_phrases(&self, at: At) -> bool {
        self.required.as_ref().is_none_or(|r| r.contains(&at)) && !self.excluded.contains(&at)
    }

    /// Scope and filters only.
    fn passes_filters(&self, chunk: &Chunk<M>) -> bool {
        self.options.accept.is_none_or(|accept| accept(&chunk.meta))
    }

    /// BM25 over weighted terms with statistics shared by every segment (so scores compare across documents).
    fn score(&self, terms: &[(&str, f64)]) -> Result<HashMap<At, f64>, EngineError> {
        let mut scores = HashMap::new();
        let n = self.index.total_chunks as f64;
        // Average passage length of the whole index, used to normalise each passage
        let average = self.index.total_length as f64 / n;
        for &(term, weight) in terms {
            self.check_cancelled()?;
            let Some(&df) = self.index.vocabulary.get(term) else { continue };
            let df = f64::from(df);
            // idf stays positive even for terms in most passages (the "1 +" form)
            let idf = libm::log(1.0 + (n - df + 0.5) / (df + 0.5));
            // Every segment is read with the same idf, so a score means the same in every document
            for (slot, _, segment) in self.index.segments.slots() {
                let Some(list) = segment.postings.get(term) else { continue };
                for &[local, tf] in list.as_chunks::<2>().0 {
                    let at = At { segment: slot, local: local as usize };
                    let Some(chunk) = segment.chunks.get(at.local) else { continue };
                    if !self.passes_filters(chunk) || !self.is_allowed_by_phrases(at) {
                        continue;
                    }
                    // Term frequency saturates (k1) and is divided by the passage length against the average (b)
                    let tf = f64::from(tf);
                    let norm = 1.0 - BM25_B + (BM25_B * f64::from(chunk.length)) / average;
                    let part = (idf * weight * tf * (BM25_K1 + 1.0)) / (tf + BM25_K1 * norm);
                    *scores.entry(at).or_insert(0.0) += part;
                }
            }
        }
        self.check_cancelled()?;
        Ok(scores)
    }

    fn id(&self, at: At) -> &str {
        self.index.chunk(at).map_or("", |c| c.id.as_str())
    }

    /// The best `limit` passages by score; equal scores order by id.
    fn top(&self, scores: &HashMap<At, f64>, limit: usize) -> Vec<At> {
        select_top(scores.iter().map(|(&at, &score)| (at, score)), limit, |&at| self.id(at))
    }

    /// Near words of the query terms: typos within the allowed edits and words continuing the term being typed.
    fn expand(&self) -> Result<OrderedMap<f64>, EngineError> {
        let mut weights: OrderedMap<f64> = OrderedMap::default();
        let exact: HashSet<&str> = self.query.terms.iter().map(String::as_str).collect();
        // Per query term: candidates from one pass over the vocabulary, best kept
        for term in &self.query.terms {
            self.check_cancelled()?;
            let max = max_edits_for(term);
            let prefix = self.query.prefix_terms.contains(term) && term.chars().count() >= MIN_PREFIX_LENGTH;
            if max == 0 && !prefix {
                continue;
            }
            // (word, distance, document frequency, weight)
            let mut found: Vec<(&str, usize, u32, f64)> = Vec::new();
            for (candidate, &df) in self.index.vocabulary.iter().take(MAX_VOCABULARY_SCAN) {
                // Exact terms are the lexical signal's job; this signal only adds what it cannot find
                if exact.contains(candidate) {
                    continue;
                }
                let distance = if max > 0 { edit_distance(term, candidate, max) } else { max + 1 };
                if distance <= max {
                    let weight = EDIT_WEIGHTS.get(distance).copied().unwrap_or(0.4);
                    found.push((candidate, distance, df, weight));
                } else if prefix && candidate.starts_with(term.as_str()) {
                    found.push((candidate, max + 1, df, PREFIX_WEIGHT));
                }
            }
            // Closest first, then the more common word, then alphabetical (a deterministic cut at the cap)
            found.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.cmp(&a.2)).then_with(|| compare_ids(a.0, b.0)));
            for &(near, _, _, weight) in found.iter().take(MAX_EXPANSIONS) {
                if let Some(kept) = weights.entry(near) {
                    *kept = f64::max(*kept, weight);
                }
            }
        }
        self.check_cancelled()?;
        Ok(weights)
    }

    /// The exact signal: passages containing the free text or a quoted phrase as whole words, most occurrences first.
    fn exact(&self, lexical: &HashMap<At, f64>, limit: usize) -> Vec<At> {
        // Sum the occurrences of every exact phrase per passage
        let mut counts: HashMap<At, usize> = HashMap::new();
        for phrase in self.query.phrases.iter().chain(&self.query.free_phrase) {
            for (at, count) in self.phrase_matches(phrase, Some(lexical)) {
                *counts.entry(at).or_insert(0) += count;
            }
        }
        let score = |at: At| lexical.get(&at).copied().unwrap_or(0.0);
        let mut entries: Vec<(At, usize)> = counts.into_iter().collect();
        // More occurrences first; then the better BM25 passage; then id
        entries.sort_by(|a, b| {
            let by_score = score(b.0).partial_cmp(&score(a.0)).unwrap_or(Ordering::Equal);
            b.1.cmp(&a.1).then(by_score).then_with(|| compare_ids(self.id(a.0), self.id(b.0)))
        });
        entries.into_iter().take(limit).map(|(at, _)| at).collect()
    }

    /// Passages that contain `phrase` as whole words, with the number of occurrences. Candidates come from intersecting
    /// the posting lists of its terms; only those (at most `MAX_PHRASE_VERIFY`) have their text checked.
    fn phrase_matches(&self, phrase: &PhraseQuery, bm25: Option<&HashMap<At, f64>>) -> Vec<(At, usize)> {
        let mut candidates: Vec<At> = Vec::new();
        for (slot, _, segment) in self.index.segments.slots() {
            // A segment lacking any term of the phrase cannot hold the phrase
            let lists: Option<Vec<&Vec<u32>>> = phrase.terms.iter().map(|t| segment.postings.get(t)).collect();
            let Some(lists) = lists else { continue };
            // Walk the shortest list and test membership in the others (posting lists are sorted by chunk)
            let Some(base) = lists.iter().min_by_key(|l| l.len()) else { continue };
            for &[local, _] in base.as_chunks::<2>().0 {
                let local = local as usize;
                let held = lists.iter().all(|l| has_chunk(l, local));
                if held && segment.chunks.get(local).is_some_and(|c| self.passes_filters(c)) {
                    candidates.push(At { segment: slot, local });
                }
            }
        }
        // Too many candidates (a very common word): verify the passages that score best for the query
        if candidates.len() > MAX_PHRASE_VERIFY {
            let score = |at: At| bm25.and_then(|m| m.get(&at)).copied().unwrap_or(0.0);
            candidates.sort_by(|&a, &b| {
                let by_score = score(b).partial_cmp(&score(a)).unwrap_or(Ordering::Equal);
                by_score.then_with(|| compare_ids(self.id(a), self.id(b)))
            });
            candidates.truncate(MAX_PHRASE_VERIFY);
        }
        let mut out = Vec::new();
        for at in candidates {
            let Some(chunk) = self.index.chunk(at) else { continue };
            // The comparison key of a passage is computed once and kept (title and body together)
            let text = chunk
                .phrase
                .get_or_init(|| phrase_text(&format!("{} {}", chunk.title.as_deref().unwrap_or_default(), chunk.text)));
            let count = count_phrase(text, &phrase.key);
            if count > 0 && self.is_allowed_by_phrases(at) {
                out.push((at, count));
            }
        }
        out
    }
}

/// True when the flat posting list `[chunk, tf, …]` (chunks ascending) holds `chunk`: a binary search of the pairs.
fn has_chunk(list: &[u32], chunk: usize) -> bool {
    list.as_chunks::<2>().0.binary_search_by_key(&chunk, |&[local, _]| local as usize).is_ok()
}

/// The `limit` best items by score, ties by smaller id.
pub fn select_top<'i, T>(
    items: impl IntoIterator<Item = (T, f64)>,
    limit: usize,
    id_of: impl Fn(&T) -> &'i str,
) -> Vec<T> {
    let mut all: Vec<(T, f64)> = items.into_iter().collect();
    if limit == 0 {
        return Vec::new();
    }
    // Higher score first, then the smaller id: a total order, so the cut is deterministic
    let best_first = |a: &(T, f64), b: &(T, f64)| {
        b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal).then_with(|| compare_ids(id_of(&a.0), id_of(&b.0)))
    };
    // Why: partition first, so a common word matching most of the index costs O(n), not a full sort
    if all.len() > limit {
        all.select_nth_unstable_by(limit - 1, best_first);
        all.truncate(limit);
    }
    all.sort_by(best_first);
    all.into_iter().map(|(item, _)| item).collect()
}
