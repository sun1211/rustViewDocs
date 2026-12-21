//! `cargo xtask comments`: the step-comment floor of convention §7.1, the rule of `$SRC` `tools/check-comments.mjs`:
//! every function whose body spans 6 or more lines has at least `lines / 10 + 1` comment lines inside it.

use syn::spanned::Spanned;
use syn::visit::Visit;

/// Bodies shorter than this need no comment.
const MIN_BODY_LINES: usize = 6;
/// One more comment line is required per this many body lines.
const LINES_PER_COMMENT: usize = 10;

/// Whether the line carries a `//` comment that is not a doc comment (a `//` inside a string does not count).
fn has_comment(line: &str) -> bool {
    let bytes = line.as_bytes();
    let (mut in_string, mut i) = (false, 0);
    while let Some(&byte) = bytes.get(i) {
        match byte {
            // An escaped character inside a string can never end it
            b'\\' if in_string => i += 1,
            b'"' => in_string = !in_string,
            // The first `//` outside a string starts the comment; `///` and `//!` document a symbol, not a step
            b'/' if !in_string && bytes.get(i + 1) == Some(&b'/') => {
                return !matches!(bytes.get(i + 2), Some(b'/' | b'!'));
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Collects the functions of one file that have too few comments.
struct Visitor<'a> {
    lines: Vec<&'a str>,
    findings: Vec<String>,
}

impl Visitor<'_> {
    /// Checks one function body, given by the lines of its braces.
    fn judge(&mut self, name: &syn::Ident, block: &syn::Block) {
        let (start, end) = (block.span().start().line, block.span().end().line);
        let length = end - start + 1;
        // Short bodies are readable without a comment
        if length < MIN_BODY_LINES {
            return;
        }
        // Count the lines of the body, braces included, that carry a step comment
        let found = self.lines.iter().skip(start - 1).take(length).filter(|line| has_comment(line)).count();
        let needed = length / LINES_PER_COMMENT + 1;
        if found < needed {
            self.findings.push(format!("{start}: fn {name}: {found} comment lines, needs {needed} ({length} lines)"));
        }
    }
}

impl<'ast> Visit<'ast> for Visitor<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.judge(&node.sig.ident, &node.block);
        syn::visit::visit_item_fn(self, node);
    }
    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.judge(&node.sig.ident, &node.block);
        syn::visit::visit_impl_item_fn(self, node);
    }
    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        // A trait method without a default body has nothing to explain
        if let Some(block) = &node.default {
            self.judge(&node.sig.ident, block);
        }
        syn::visit::visit_trait_item_fn(self, node);
    }
}

/// The findings of one source file, each as `line: message`.
pub fn check(source: &str) -> Result<Vec<String>, String> {
    // A file that does not parse cannot be judged, so it fails the check
    let file = syn::parse_file(source).map_err(|e| format!("cannot parse: {e}"))?;
    let mut visitor = Visitor { lines: source.lines().collect(), findings: Vec::new() };
    visitor.visit_file(&file);
    Ok(visitor.findings)
}
