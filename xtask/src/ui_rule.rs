//! `cargo xtask ui-rule`: RULES §2.1 rule 5. In a `render_*` function every `if` branch and `match` arm only calls one
//! `render_*` function or pushes one intent; decisions live in named view-model functions.

use syn::spanned::Spanned;
use syn::visit::Visit;

/// Whether an expression is the one thing a branch may do.
fn is_allowed(expr: &syn::Expr) -> bool {
    match expr {
        // `render_row(ui, vm)` or `parts::render_row(ui, vm)`
        syn::Expr::Call(call) => match &*call.func {
            syn::Expr::Path(path) => {
                path.path.segments.last().is_some_and(|s| s.ident.to_string().starts_with("render_"))
            }
            _ => false,
        },
        // `self.render_row(ui)` or `out.push(intent)`
        syn::Expr::MethodCall(call) => call.method == "push" || call.method.to_string().starts_with("render_"),
        // `else if` chains and `{ … }` arms are judged by their own content
        syn::Expr::Block(block) => is_allowed_block(&block.block),
        syn::Expr::If(_) => true,
        // `()` draws nothing
        syn::Expr::Tuple(tuple) => tuple.elems.is_empty(),
        _ => false,
    }
}

/// A branch block holds at most one allowed statement.
fn is_allowed_block(block: &syn::Block) -> bool {
    // An empty branch draws nothing; one statement must be an allowed one
    match block.stmts.as_slice() {
        [] => true,
        [syn::Stmt::Expr(expr, _)] => is_allowed(expr),
        _ => false,
    }
}

/// Walks the body of one `render_*` function, closures included.
struct Branches<'a> {
    function: String,
    findings: &'a mut Vec<String>,
}

impl Branches<'_> {
    /// Records a branch that decides or draws more than one thing.
    fn report(&mut self, line: usize, what: &str) {
        self.findings
            .push(format!("{line}: fn {}: {what} must only call one render_* or push one intent", self.function));
    }
}

impl<'ast> Visit<'ast> for Branches<'_> {
    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        // The branch taken when true
        if !is_allowed_block(&node.then_branch) {
            self.report(node.then_branch.span().start().line, "an if branch");
        }
        // A plain `else { }` is judged here; `else if` is visited as its own `if`
        if let Some((_, otherwise)) = &node.else_branch
            && !is_allowed(otherwise)
        {
            self.report(otherwise.span().start().line, "an else branch");
        }
        syn::visit::visit_expr_if(self, node);
    }
    fn visit_arm(&mut self, node: &'ast syn::Arm) {
        // Arm bodies follow the same rule as if branches
        if !is_allowed(&node.body) {
            self.report(node.body.span().start().line, "a match arm");
        }
        syn::visit::visit_arm(self, node);
    }
}

/// Finds the `render_*` functions of a file.
struct Functions {
    findings: Vec<String>,
}

impl Functions {
    /// Judges the body when the function draws.
    fn judge(&mut self, name: &syn::Ident, block: &syn::Block) {
        // The name marks a drawing function (RULES §2.1 rule 5)
        let function = name.to_string();
        if function.starts_with("render_") {
            Branches { function, findings: &mut self.findings }.visit_block(block);
        }
    }
}

impl<'ast> Visit<'ast> for Functions {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.judge(&node.sig.ident, &node.block);
        syn::visit::visit_item_fn(self, node);
    }
    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.judge(&node.sig.ident, &node.block);
        syn::visit::visit_impl_item_fn(self, node);
    }
}

/// The findings of one source file, each as `line: message`.
pub fn check(source: &str) -> Result<Vec<String>, String> {
    // A file that does not parse cannot be judged, so it fails the check
    let file = syn::parse_file(source).map_err(|e| format!("cannot parse: {e}"))?;
    let mut functions = Functions { findings: Vec::new() };
    functions.visit_file(&file);
    Ok(functions.findings)
}
