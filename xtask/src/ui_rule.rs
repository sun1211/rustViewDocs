//! `cargo xtask ui-rule`: RULES §2.1 rule 5. In a `render_*` function every `if` branch and `match` arm only calls one
//! `render_*` function or pushes one intent; decisions live in named view-model functions.
//! A widget or screen file also holds no colour or size literal: those come from `ui-kit::theme` and `ui-kit::style`
//! (ARCHITECTURE §21.2). It asks for a frame only with a reason (§16.1 RS3): through `ui-kit::repaint` or after a time.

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

/// Files of `ui-kit` that are neither a widget nor a table.
const SPECIAL: &[&str] = &["icons/path.rs", "repaint.rs"];

/// Whether a file (path from the workspace root, `/` separated) is a widget or screen: the `ui-kit` and `shell` crates
/// and the `ui` module of a feature. The token and style tables hold the literals, `icons/path.rs` is curve maths, and
/// `repaint.rs` is the one place that asks for a frame at once.
pub fn is_widget_or_screen(path: &str) -> bool {
    // The two UI crates, without the places that define the values
    let in_ui_kit = path
        .strip_prefix("crates/ui-kit/src/")
        .is_some_and(|file| !file.starts_with("theme/") && !file.starts_with("style/") && !SPECIAL.contains(&file));
    let in_shell = path.starts_with("crates/shell/src/");
    // A feature draws only in its `ui` module (§5.2)
    let in_feature_ui = path.starts_with("features/") && (path.ends_with("/src/ui.rs") || path.contains("/src/ui/"));
    in_ui_kit || in_shell || in_feature_ui
}

/// Types whose integer arguments are sizes (`egui` takes whole points for these).
const SIZE_TYPES: &[&str] = &["Margin", "CornerRadius", "Shadow", "Stroke"];
/// Methods whose integer argument is a size.
const SIZE_METHODS: &[&str] = &["corner_radius", "inner_margin", "outer_margin", "rounding"];

/// Walks a widget or screen file for colour and size literals and for frames without a reason.
struct Literals {
    findings: Vec<String>,
}

impl Literals {
    /// Records one literal.
    fn report(&mut self, line: usize, what: &str) {
        self.findings.push(format!("{line}: {what}: take it from ui-kit::theme or ui-kit::style"));
    }

    /// Reports the non-zero integers among the arguments of something that takes a size.
    fn integers(&mut self, expr: &syn::Expr) {
        // Look through signs and lists for the number itself
        match expr {
            syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(int), .. }) if int.base10_digits() != "0" => {
                self.report(int.span().start().line, "a size literal");
            }
            // `-4`, `[4, 8]` and `(4, 8)` are still literals
            syn::Expr::Unary(unary) => self.integers(&unary.expr),
            syn::Expr::Array(array) => array.elems.iter().for_each(|e| self.integers(e)),
            syn::Expr::Tuple(tuple) => tuple.elems.iter().for_each(|e| self.integers(e)),
            _ => {}
        }
    }
}

/// The path segments of an expression path, as text.
fn segments(path: &syn::Path) -> Vec<String> {
    path.segments.iter().map(|s| s.ident.to_string()).collect()
}

/// Whether an expression is a number, with or without a sign.
fn is_number(expr: &syn::Expr) -> bool {
    // A float or an integer literal
    match expr {
        syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(_) | syn::Lit::Float(_), .. }) => true,
        syn::Expr::Unary(unary) => is_number(&unary.expr),
        _ => false,
    }
}

/// Whether a float only scales another value (halve, double, keep), so it is not a size.
fn is_factor(expr: &syn::Expr) -> bool {
    matches!(expr, syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Float(float), .. })
        if matches!(float.base10_parse::<f64>(), Ok(v) if v == 0.5 || v == 1.0 || v == 2.0))
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`.
fn is_hex_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()))
}

impl<'ast> Visit<'ast> for Literals {
    // Attributes are not drawing code; `#[cfg(test)]` modules are skipped below
    fn visit_attribute(&mut self, _node: &'ast syn::Attribute) {}

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        // Tests state expected values as literals on purpose
        let is_test = node.attrs.iter().any(|a| {
            a.path().is_ident("cfg") && a.parse_args::<syn::Ident>().is_ok_and(|condition| condition == "test")
        });
        if !is_test {
            syn::visit::visit_item_mod(self, node);
        }
    }

    fn visit_expr_binary(&mut self, node: &'ast syn::ExprBinary) {
        // `width / 2.0` and `2.0 * pad` scale; any other operand is judged as usual
        let scales = matches!(node.op, syn::BinOp::Mul(_) | syn::BinOp::Div(_));
        for side in [&node.left, &node.right] {
            if !(scales && is_factor(side)) {
                self.visit_expr(side);
            }
        }
    }

    fn visit_lit_float(&mut self, node: &'ast syn::LitFloat) {
        // Every size in egui is a float; zero is no size
        if node.base10_parse::<f64>().is_ok_and(|value| value != 0.0) {
            self.report(node.span().start().line, "a size literal");
        }
    }

    fn visit_lit_str(&mut self, node: &'ast syn::LitStr) {
        if is_hex_color(&node.value()) {
            self.report(node.span().start().line, "a colour literal");
        }
    }

    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        // `Color32::RED` and friends; the two "no colour" constants are allowed
        let names = segments(&node.path);
        // Only a SCREAMING_CASE name is a colour constant
        if let [.., kind, name] = names.as_slice()
            && kind == "Color32"
            && name.chars().all(|c| c.is_ascii_uppercase() || c == '_')
            && name != "TRANSPARENT"
            && name != "PLACEHOLDER"
        {
            self.report(node.span().start().line, "a colour literal");
        }
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        // Constructors are told apart by the type in their path
        if let syn::Expr::Path(path) = &*node.func {
            let names = segments(&path.path);
            // `Color32::from_rgb(1, 2, 3)` and `Rgba(0x…)` write a colour out; from variables they do not
            if names.iter().any(|n| n == "Color32" || n == "Rgba") && node.args.iter().any(is_number) {
                self.report(node.span().start().line, "a colour literal");
                return;
            }
            if names.iter().any(|n| SIZE_TYPES.contains(&n.as_str())) {
                node.args.iter().for_each(|arg| self.integers(arg));
            }
        }
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        // A frame needs a reason (§16.1 RS3)
        if node.method == "request_repaint" || node.method == "request_repaint_of" {
            let line = node.method.span().start().line;
            self.findings
                .push(format!("{line}: a bare {}(): use ui-kit::repaint, which names the reason", node.method));
        }
        // `inner_margin(8)` converts the integer into points
        if SIZE_METHODS.iter().any(|m| node.method == m) {
            node.args.iter().for_each(|arg| self.integers(arg));
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_struct(&mut self, node: &'ast syn::ExprStruct) {
        // `Margin { left: 8, .. }` is the same size written out
        if segments(&node.path).iter().any(|n| SIZE_TYPES.contains(&n.as_str())) {
            node.fields.iter().for_each(|field| self.integers(&field.expr));
        }
        syn::visit::visit_expr_struct(self, node);
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        // `hex_color!` is a colour by definition
        if node.path.segments.last().is_some_and(|s| s.ident == "hex_color") {
            self.report(node.span().start().line, "a colour literal");
            return;
        }
        // Macros such as `vec!` hold expressions; one that does not parse as a list is left alone
        let list = syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated;
        if let Ok(expressions) = node.parse_body_with(list) {
            expressions.iter().for_each(|expr| self.visit_expr(expr));
        }
    }
}

/// The colour and size literals of one widget or screen file, each as `line: message`.
pub fn check_literals(source: &str) -> Result<Vec<String>, String> {
    // A file that does not parse cannot be judged
    let file = syn::parse_file(source).map_err(|e| format!("cannot parse: {e}"))?;
    let mut literals = Literals { findings: Vec::new() };
    literals.visit_file(&file);
    Ok(literals.findings)
}

/// Both halves of the rule for the file at `path`: the branches everywhere, the literals in widgets and screens.
pub fn check_file(path: &str, source: &str) -> Result<Vec<String>, String> {
    let mut findings = check(source)?;
    // Engine and library code computes with numbers; only drawing code is held to the tokens
    if is_widget_or_screen(path) {
        findings.extend(check_literals(source)?);
    }
    Ok(findings)
}
