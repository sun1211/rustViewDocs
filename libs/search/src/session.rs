//! Search result navigation with wrap-around (`$SRC` `features/search/session.ts`).

/// The hits of one query and the current position.
#[derive(Clone, Debug)]
pub struct SearchSession<H> {
    pub query: String,
    pub hits: Vec<H>,
    cursor: Option<usize>,
}

impl<H> SearchSession<H> {
    #[must_use]
    pub fn new(query: String, hits: Vec<H>) -> Self {
        Self { query, hits, cursor: None }
    }

    /// The selected hit.
    #[must_use]
    pub fn current(&self) -> Option<&H> {
        self.cursor.and_then(|i| self.hits.get(i))
    }

    /// Index of the selected hit; `None` before the first step.
    #[must_use]
    pub fn position(&self) -> Option<usize> {
        self.cursor
    }

    /// Puts the cursor just before the first hit satisfying `is_start`.
    pub fn seek(&mut self, is_start: impl Fn(&H) -> bool) {
        // The cursor sits one before the wanted hit; before the very first hit that is "nothing selected"
        if let Some(i) = self.hits.iter().position(is_start) {
            self.cursor = i.checked_sub(1);
        }
    }

    /// Moves forward, wrapping (not an `Iterator`: it never ends).
    pub fn next_hit(&mut self) -> Option<&H> {
        if self.hits.is_empty() {
            return None;
        }
        // From "nothing selected" the first hit is next; past the last one it wraps
        self.cursor = Some(self.cursor.map_or(0, |i| (i + 1) % self.hits.len()));
        self.current()
    }

    /// Moves back, wrapping.
    pub fn previous_hit(&mut self) -> Option<&H> {
        let last = self.hits.len().checked_sub(1)?;
        // From "nothing selected" (and from the first hit) the last one is previous
        self.cursor = Some(self.cursor.and_then(|i| i.checked_sub(1)).unwrap_or(last));
        self.current()
    }
}
