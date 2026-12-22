//! A stack of character styles producing inlines, for the HTML and Markdown readers (`$SRC`
//! `formats/inline-builder.ts`).

use std::sync::Arc;

use crate::word::model::{BreakKind, Inline, RunStyle};

/// Deepest style nesting kept (hostile input); deeper levels are only counted, so closing tags stay balanced.
const MAX_STYLE_DEPTH: usize = 1024;

/// Collects inlines while tracking nested formatting and links.
pub(super) struct InlineBuilder {
    out: Vec<Inline>,
    /// The base style is the first entry and is never popped.
    stack: Vec<(Arc<RunStyle>, Option<Arc<str>>)>,
    overflow: usize,
}

impl InlineBuilder {
    pub fn new() -> Self {
        Self { out: Vec::new(), stack: vec![(Arc::default(), None)], overflow: 0 }
    }

    /// The current style and link.
    fn top(&self) -> (Arc<RunStyle>, Option<Arc<str>>) {
        self.stack.last().cloned().unwrap_or_default()
    }

    pub fn style(&self) -> Arc<RunStyle> {
        self.top().0
    }

    /// Opens a nested style: a copy of the current one changed by `patch`, with `link` or the current link.
    pub fn push(&mut self, patch: impl FnOnce(&mut RunStyle), link: Option<&str>) {
        // Past the cap only the count grows
        if self.stack.len() >= MAX_STYLE_DEPTH {
            self.overflow = self.overflow.saturating_add(1);
            return;
        }
        // An empty address does not replace the one being carried
        let (style, current) = self.top();
        let mut next = (*style).clone();
        patch(&mut next);
        let link = link.filter(|l| !l.is_empty()).map(Arc::from).or(current);
        self.stack.push((Arc::new(next), link));
    }

    /// Closes the innermost style.
    pub fn pop(&mut self) {
        // The base style stays
        if self.overflow > 0 {
            self.overflow = self.overflow.saturating_sub(1);
        } else if self.stack.len() > 1 {
            self.stack.pop();
        }
    }

    /// Appends text in the current style.
    pub fn text(&mut self, text: &str) {
        // Nothing to add for empty text
        if text.is_empty() {
            return;
        }
        let (style, link) = self.top();
        self.out.push(Inline::Text { text: text.to_owned(), style, link });
    }

    /// Appends a line break.
    pub fn br(&mut self) {
        self.out.push(Inline::Br { kind: BreakKind::Line, style: self.style() });
    }

    /// Takes the collected inlines; styles stay open.
    pub fn take(&mut self) -> Vec<Inline> {
        std::mem::take(&mut self.out)
    }
}
