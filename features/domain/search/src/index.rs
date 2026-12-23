//! The words of the open documents, in memory only: filled unit by unit, searched at any time.
// Ported: $SRC packages/core/src/services/{indexing-service,hybrid-search-service}.ts

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use vd_contracts::{
    CancelToken, CellRange, CellView, ChunkLocation, ChunkPart, DocId, DocumentCoverage, DocumentKind, EngineDocument,
    EngineError, IndexState, SearchHit, SearchLimits, SearchRequest, SearchResponse, SearchScope, SharedHandle,
    SheetGeometry, SheetVisibility, TextRun,
};
use vd_search::{
    CellStart, ChunkMeta, ChunkSubject, DEFAULT_CANDIDATES, DEFAULT_PAGE_SIZE, HybridHit, HybridIndex,
    HybridSearchOptions, IndexedChunk, MAX_CHUNK_CHARS, RowCell, RowChunk, SNIPPET_CHARS, SlideContent,
    assemble_page_lines, build_snippet, cell_at_offset, highlight_ranges, make_chunk_filter, matched_signals,
    pack_text, parse_search_query, row_chunks, slide_chunks,
};

/// Rows of a sheet that are read at once, at most, so that a slice stays short.
const BAND_ROWS: u64 = 500;
/// Other spellings that are offered.
const MAX_SUGGESTIONS: usize = 3;

/// The document as its reader sees it.
#[derive(Clone)]
pub struct Source {
    pub doc: DocId,
    pub name: String,
    pub kind: DocumentKind,
    pub handle: SharedHandle,
}

/// What a reader keeps to.
pub struct Rules<'a> {
    pub limits: SearchLimits,
    /// Cells one question to the engine may cover.
    pub max_cell_window: u64,
    pub cancel: &'a CancelToken,
    /// Time that never goes backwards.
    pub now: &'a dyn Fn() -> Duration,
    /// Called between two slices: whoever waits for the document gets a turn.
    pub give_way: &'a dyn Fn(),
}

/// A document that search knows, for the coverage of an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub doc: DocId,
    pub name: String,
    pub state: IndexState,
}

/// How far a document was read, in pages, slides or rows.
#[derive(Clone, Copy, Debug, Default)]
struct Progress {
    done: u64,
    total: u64,
    failed: u64,
    chars: u64,
    truncated: bool,
}

#[derive(Default)]
struct Inner {
    index: HybridIndex<ChunkMeta>,
    progress: HashMap<DocId, Progress>,
}

/// Why reading ends before the document does.
enum Stop {
    /// A limit was reached; what was read stays.
    Limit,
    /// The document is closed or laid out again.
    Cancelled,
    Failed,
}

/// The index, shared by the jobs that fill it and those that search it.
#[derive(Default)]
pub struct SearchIndex(Mutex<Inner>);

fn segment(doc: DocId) -> String {
    doc.0.to_string()
}

impl SearchIndex {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Passages of all documents.
    #[must_use]
    pub fn size(&self) -> usize {
        self.lock().index.size()
    }

    /// Frees everything about a document. The job that reads it must have been cancelled before.
    pub fn forget(&self, doc: DocId) {
        let mut inner = self.lock();
        inner.index.remove_segment(&segment(doc));
        inner.progress.remove(&doc);
    }

    /// Reads a document from the beginning. `None` when it was cancelled.
    #[must_use]
    pub fn read(&self, source: &Source, rules: &Rules<'_>) -> Option<IndexState> {
        // What another layout left behind
        self.update(rules, |inner| {
            inner.index.remove_segment(&segment(source.doc));
            inner.progress.insert(source.doc, Progress::default());
        })
        .ok()?;
        let started = (rules.now)();
        let mut reader = Reader { index: self, source, rules, started, slice: started };
        // Every outcome is a state; nothing about it is logged, because it could only name the document
        let state = match reader.document() {
            Ok(()) => {
                let progress = self.lock().progress.get(&source.doc).copied().unwrap_or_default();
                // One bad page does not make the others unsearchable
                let is_lost = progress.total > 0 && progress.failed >= progress.total;
                if is_lost { IndexState::Failed } else { IndexState::Ready }
            }
            Err(Stop::Limit) => IndexState::Ready,
            Err(Stop::Failed) => IndexState::Failed,
            Err(Stop::Cancelled) => return None,
        };
        Some(state)
    }

    /// Changes the index for a reader, unless it was cancelled. Whoever cancels frees the document afterwards under the
    /// same lock, so nothing can be added behind their back.
    fn update<T>(&self, rules: &Rules<'_>, change: impl FnOnce(&mut Inner) -> T) -> Result<T, Stop> {
        let mut inner = self.lock();
        if rules.cancel.is_cancelled() { Err(Stop::Cancelled) } else { Ok(change(&mut inner)) }
    }

    /// Answers from what is indexed so far; the coverage of `documents` says how much that is.
    ///
    /// # Errors
    /// `Validation` for an offset past the results, `Cancelled` when the token is set.
    pub fn search(
        &self,
        request: &SearchRequest,
        documents: &[Known],
        limits: &SearchLimits,
        cancel: &CancelToken,
    ) -> Result<SearchResponse, EngineError> {
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        // 1. No request can widen the work beyond the limits
        let parsed = parse_search_query(&request.query);
        let within = |asked: Option<u32>, usual: usize, most: u32| {
            asked.map_or(usual, |n| n as usize).clamp(1, (most as usize).max(1))
        };
        let limit = within(request.limit, DEFAULT_PAGE_SIZE, limits.max_page_size);
        let candidates = within(request.candidate_limit, DEFAULT_CANDIDATES, limits.max_candidates);
        // 2. Scope and filters are one question that every signal asks of every passage. A document that was closed
        //    while its passages are still being freed is not asked either
        let filter = make_chunk_filter(&request.scope, &parsed.filters);
        let open: Vec<String> = documents.iter().map(|known| segment(known.doc)).collect();
        let accept = |meta: &ChunkMeta| open.contains(&meta.subject.doc_id) && filter(&meta.subject);
        let inner = self.lock();
        let result = inner.index.search(
            &parsed,
            &HybridSearchOptions {
                accept: Some(&accept),
                limit: Some(limit),
                offset: Some(request.offset.unwrap_or(0) as usize),
                candidate_limit: Some(candidates),
                cancel: Some(cancel),
                ..HybridSearchOptions::default()
            },
        )?;
        // Counted under the same lock, so that it fits the hits
        let coverage = inner.coverage(documents, &request.scope);
        // The rest needs only the hits of this page
        drop(inner);
        let is_pending = |c: &&DocumentCoverage| matches!(c.state, IndexState::Pending | IndexState::Indexing);
        Ok(SearchResponse {
            hits: result.hits.into_iter().map(|hit| to_hit(hit, &result.highlight, &result.typed)).collect(),
            total: result.total as u64,
            offset: result.offset as u64,
            pending: u32::try_from(coverage.iter().filter(is_pending).count()).unwrap_or(u32::MAX),
            coverage,
            query: parsed.raw,
            truncated_query: parsed.truncated,
            ignored: parsed.ignored,
        })
    }

    /// Other spellings of a query that found nothing, made of the document's own words.
    #[must_use]
    pub fn suggest(&self, doc: DocId, query: &str) -> Vec<String> {
        self.lock().index.suggest(query, Some(&segment(doc)), MAX_SUGGESTIONS)
    }
}

impl Inner {
    /// How far the documents of a scope were read, in the order they came.
    fn coverage(&self, documents: &[Known], scope: &SearchScope) -> Vec<DocumentCoverage> {
        // Only what was asked about
        let is_asked = |known: &&Known| match scope {
            SearchScope::All => true,
            SearchScope::Document { doc_id } => *doc_id == segment(known.doc),
        };
        let of = |known: &Known| {
            // One that waits for its turn has read nothing
            let progress = self.progress.get(&known.doc).copied().unwrap_or_default();
            DocumentCoverage {
                doc_id: segment(known.doc),
                name: known.name.clone(),
                state: known.state,
                done: progress.done,
                total: progress.total,
                chunks: self.index.segment_size(&segment(known.doc)) as u64,
                truncated: progress.truncated,
            }
        };
        // The order of the tabs
        documents.iter().filter(is_asked).map(of).collect()
    }
}

/// An index hit as the UI shows it. Marks are ranges, never markup.
fn to_hit(hit: HybridHit<ChunkMeta>, highlight: &HashSet<String>, typed: &HashSet<String>) -> SearchHit {
    // The excerpt is cut around the densest marks; the whole passage stays in the index
    let ranges = highlight_ranges(&hit.text, highlight, typed);
    let snippet = build_snippet(&hit.text, &ranges, SNIPPET_CHARS);
    let ChunkMeta { subject, part, title, cells } = hit.meta;
    let location = match (subject.location, cells, ranges.first()) {
        // A row holds many cells: the one with the first mark is where the hit is
        (ChunkLocation::Cell { sheet, row, col }, Some(cells), Some(mark)) => {
            let row_text = RowChunk { text: hit.text, col, cells };
            ChunkLocation::Cell { sheet, row, col: cell_at_offset(&row_text, mark.start) }
        }
        (location, ..) => location,
    };
    let matched_by = matched_signals(&hit.ranks);
    // Everything the list needs, so that it never asks the index again
    SearchHit {
        id: hit.id,
        doc_id: subject.doc_id,
        doc_name: subject.doc_name,
        doc_kind: subject.doc_kind,
        location,
        part,
        title,
        score: hit.score,
        ranks: hit.ranks,
        matched_by,
        snippet,
    }
}

/// Reads one document.
struct Reader<'a> {
    index: &'a SearchIndex,
    source: &'a Source,
    rules: &'a Rules<'a>,
    started: Duration,
    /// When this slice began.
    slice: Duration,
}

/// Where a passage comes from.
struct Place<'a> {
    location: ChunkLocation,
    part: ChunkPart,
    title: Option<String>,
    sheet: Option<&'a str>,
    cells: Option<Vec<CellStart>>,
}

impl Reader<'_> {
    fn document(&mut self) -> Result<(), Stop> {
        let count = match &*self.source.handle.lock() {
            EngineDocument::Word(handle) => handle.page_count(),
            EngineDocument::Pdf(handle) => handle.page_count(),
            // Artboards and screens
            EngineDocument::Vector(handle) => handle.page_count(),
            EngineDocument::Design(handle) => handle.page_count(),
            EngineDocument::Slides(handle) => handle.slide_count(),
            EngineDocument::Sheet(_) => 0,
        };
        // By kind: each has its own idea of a unit
        match self.source.kind {
            DocumentKind::Sheet => self.sheets(),
            DocumentKind::Slides => self.slides(count),
            _ => self.pages(count),
        }
    }

    /// Units that will be read, for the progress.
    fn expect(&self, total: u64) -> Result<(), Stop> {
        self.progress(|progress| progress.total = total)
    }

    fn progress(&self, change: impl FnOnce(&mut Progress)) -> Result<(), Stop> {
        let doc = self.source.doc;
        self.index.update(self.rules, |inner| change(inner.progress.entry(doc).or_default()))
    }

    /// Adds a passage; the one place where the limits on size are kept.
    fn add(&self, text: String, place: Place<'_>) -> Result<(), Stop> {
        let (source, limits) = (self.source, &self.rules.limits);
        let length = text.encode_utf16().count() as u64;
        self.index.update(self.rules, |inner| {
            // Counted and added under one lock
            let id = segment(source.doc);
            let progress = inner.progress.entry(source.doc).or_default();
            let is_full = inner.index.segment_size(&id) >= limits.max_chunks_per_document as usize;
            // What is indexed stays, and the answer says that something is missing
            if is_full || progress.chars.saturating_add(length) > limits.max_chars_per_document {
                progress.truncated = true;
                return Err(Stop::Limit);
            }
            progress.chars += length;
            // Everything a filter or a result needs is kept with the passage
            let Place { location, part, title, sheet, cells } = place;
            let subject = ChunkSubject {
                doc_id: id.clone(),
                doc_name: source.name.clone(),
                doc_kind: source.kind,
                location,
                sheet_name: sheet.map(str::to_owned),
            };
            let meta = ChunkMeta { subject, part, title: title.clone(), cells };
            inner.index.add(&id, IndexedChunk { text, title, meta });
            Ok(())
        })?
    }

    /// `units` more were read, or could not be. Then the limit on time, and the turn of others.
    fn tick(&mut self, units: u64, is_failed: bool) -> Result<(), Stop> {
        let failed = if is_failed { units } else { 0 };
        // Failed units count as read, or the progress would never end
        self.progress(|progress| {
            progress.done += units;
            progress.failed += failed;
        })?;
        let now = (self.rules.now)();
        if now.saturating_sub(self.started) > Duration::from_millis(self.rules.limits.max_index_millis) {
            self.progress(|progress| progress.truncated = true)?;
            return Err(Stop::Limit);
        }
        // The handle is free between two units, but a thread that waits for it may not be quick enough to take it
        if now.saturating_sub(self.slice) >= Duration::from_millis(self.rules.limits.slice_millis) {
            (self.rules.give_way)();
            self.slice = (self.rules.now)();
        }
        Ok(())
    }

    /// Pages of placed text: runs become lines, lines become passages.
    fn pages(&mut self, count: u32) -> Result<(), Stop> {
        // One unit is a page
        self.expect(u64::from(count))?;
        for index in 0..count {
            let runs = self.runs(index);
            // A long page is several passages, all with its number
            for text in pack_text(&assemble_page_lines(&runs), MAX_CHUNK_CHARS) {
                let location = ChunkLocation::Page { index };
                self.add(text, Place { location, part: ChunkPart::Body, title: None, sheet: None, cells: None })?;
            }
            self.tick(1, false)?;
        }
        Ok(())
    }

    /// The text of a page or slide; the handle is held no longer than this takes.
    fn runs(&self, index: u32) -> Vec<TextRun> {
        match &*self.source.handle.lock() {
            // Every kind with pages answers in the same way
            EngineDocument::Word(handle) => handle.text_runs(index),
            EngineDocument::Pdf(handle) => handle.text_runs(index),
            // Artboards and screens
            EngineDocument::Vector(handle) => handle.text_runs(index),
            EngineDocument::Design(handle) => handle.text_runs(index),
            EngineDocument::Slides(handle) => handle.text_runs(index),
            EngineDocument::Sheet(_) => Vec::new(),
        }
    }

    /// Slides with their notes and comments. Hidden ones too, as in the find of one document.
    fn slides(&mut self, count: u32) -> Result<(), Stop> {
        // One unit is a slide
        self.expect(u64::from(count))?;
        for index in 0..count {
            let info = match &*self.source.handle.lock() {
                EngineDocument::Slides(handle) => handle.slide_info(index).ok(),
                _ => None,
            };
            let is_failed = info.is_none();
            if let Some(info) = info {
                let content = SlideContent {
                    title: info.title.clone(),
                    lines: assemble_page_lines(&self.runs(index)),
                    notes: info.notes,
                    comments: info.comments.into_iter().map(|comment| comment.text).collect(),
                };
                // Every part is found on the slide itself; its name only labels the hit
                for chunk in slide_chunks(&content) {
                    let (location, title) = (ChunkLocation::Slide { index }, info.title.clone());
                    self.add(chunk.text, Place { location, part: chunk.part, title, sheet: None, cells: None })?;
                }
            }
            // A slide that cannot be read is skipped
            self.tick(1, is_failed)?;
        }
        Ok(())
    }

    /// The visible sheets: the name of each, then its rows in bands.
    fn sheets(&mut self) -> Result<(), Stop> {
        // A hidden sheet has no tab to go to, so nothing in it is offered
        let mut sheets = Vec::new();
        if let EngineDocument::Sheet(handle) = &*self.source.handle.lock() {
            let named = (0..).zip(handle.sheets());
            sheets = named
                .filter(|(_, sheet)| sheet.visibility == SheetVisibility::Visible)
                .map(|(index, sheet)| (index, sheet.name.clone()))
                .collect();
        }
        // The sizes first, so that the total is known before the first cell is read
        let mut sized = Vec::with_capacity(sheets.len());
        for (index, name) in sheets {
            let geometry = match &*self.source.handle.lock() {
                EngineDocument::Sheet(handle) => handle.geometry(index),
                _ => return Ok(()),
            };
            sized.push((index, name, geometry.map_err(|_| Stop::Failed)?));
        }
        self.expect(sized.iter().map(|(.., geometry)| u64::from(geometry.used_rows)).sum())?;
        // In the order of the tabs
        for (index, name, geometry) in &sized {
            self.sheet(*index, name, geometry)?;
        }
        Ok(())
    }

    fn sheet(&mut self, sheet: u32, name: &str, geometry: &SheetGeometry) -> Result<(), Stop> {
        // A passage of this sheet, at this cell
        let place = |row, col, cells| Place {
            location: ChunkLocation::Cell { sheet, row, col },
            part: ChunkPart::Body,
            title: Some(name.to_owned()),
            sheet: Some(name),
            cells,
        };
        // The name can be searched too, and leads to the first cell
        self.add(name.to_owned(), place(0, 0, None))?;
        let (rows, window) = (geometry.used_rows, self.rules.max_cell_window.max(1));
        if rows == 0 || geometry.used_cols == 0 {
            return Ok(());
        }
        // As many rows as one question may cover
        let cols = u64::from(geometry.used_cols).min(window);
        let band = u32::try_from((window / cols).clamp(1, BAND_ROWS)).unwrap_or(1);
        let last_col = u32::try_from(cols).unwrap_or(u32::MAX).saturating_sub(1);
        for first_row in (0..rows).step_by(band as usize) {
            let last_row = first_row.saturating_add(band).min(rows).saturating_sub(1);
            let range = CellRange { first_row, first_col: 0, last_row, last_col };
            // The document is free again after each band
            let cells = match &*self.source.handle.lock() {
                EngineDocument::Sheet(handle) => handle.window(sheet, range).ok(),
                _ => None,
            };
            let is_failed = cells.is_none();
            for (row, cells) in by_row(cells.unwrap_or_default(), geometry) {
                for chunk in row_chunks(&cells, MAX_CHUNK_CHARS) {
                    self.add(chunk.text, place(row, chunk.col, Some(chunk.cells)))?;
                }
            }
            self.tick(u64::from(last_row - first_row) + 1, is_failed)?;
        }
        Ok(())
    }
}

/// The cells that show something, row by row from the top. Hidden rows and columns have no place to go to.
fn by_row(cells: Vec<CellView>, geometry: &SheetGeometry) -> BTreeMap<u32, Vec<RowCell>> {
    // Sets, because a filter may hide very many rows
    let hidden = |list: &[u32]| list.iter().copied().collect::<HashSet<u32>>();
    let (hidden_rows, hidden_cols) = (hidden(&geometry.hidden_rows), hidden(&geometry.hidden_cols));
    let mut rows: BTreeMap<u32, Vec<RowCell>> = BTreeMap::new();
    for cell in cells {
        // Empty cells with a colour or a border come as well
        if cell.text.trim().is_empty() || hidden_rows.contains(&cell.row) || hidden_cols.contains(&cell.col) {
            continue;
        }
        rows.entry(cell.row).or_default().push(RowCell { col: cell.col, text: cell.text });
    }
    rows
}
