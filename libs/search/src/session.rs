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
        todo!()
    }

    /// The selected hit.
    #[must_use]
    pub fn current(&self) -> Option<&H> {
        todo!()
    }

    /// Index of the selected hit; `None` before the first step.
    #[must_use]
    pub fn position(&self) -> Option<usize> {
        todo!()
    }

    /// Puts the cursor just before the first hit satisfying `is_start`.
    pub fn seek(&mut self, is_start: impl Fn(&H) -> bool) {
        todo!()
    }

    /// Moves forward, wrapping (not an `Iterator`: it never ends).
    pub fn next_hit(&mut self) -> Option<&H> {
        todo!()
    }

    /// Moves back, wrapping.
    pub fn previous_hit(&mut self) -> Option<&H> {
        todo!()
    }
}
