//! Word equations (Office Math, ECMA-376 Part 1 §22.1): `m:oMath` read into a node tree (`$SRC` `word/math.ts`).
//! `math_layout` lays the tree out as boxes of text, rules and paths.

use std::sync::{Arc, Mutex, PoisonError};

use vd_contracts::{RectPt, TextRun};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::js;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, text_of};
use vd_engine_base::scene::offset_item;

use super::math_layout::{Box_, layout_equation};
use crate::word::model::{AlignH, DrawAt, Fitted, Inline, RunStyle, VectorObject, VectorResult};

/// Deepest structure nesting read, and most nodes per equation (hostile input).
const MAX_DEPTH: u32 = 64;
pub(super) const MAX_NODES: u32 = 100_000;
/// Most characters of one run, and of an equation's plain text.
const MAX_RUN_CHARS: i64 = 10_000;
const MAX_TEXT: usize = 100_000;

/// A sequence of math nodes (`m:e`, `m:num`, `m:sub`, …).
pub(super) type Arg = Vec<Node>;

/// Which scripts a base carries.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Script {
    Sub,
    Sup,
    Both,
    Pre,
}

/// One equation node.
pub(super) enum Node {
    Run {
        text: String,
        style: Option<String>,
        normal: bool,
    },
    Frac {
        kind: String,
        num: Arg,
        den: Arg,
    },
    Script {
        kind: Script,
        base: Arg,
        sub: Arg,
        sup: Arg,
    },
    Rad {
        degree: Arg,
        hide: bool,
        body: Arg,
    },
    Nary {
        chr: String,
        under_over: Option<bool>,
        sub_hide: bool,
        sup_hide: bool,
        sub: Arg,
        sup: Arg,
        body: Arg,
    },
    Delim {
        beg: String,
        end: String,
        sep: String,
        elems: Vec<Arg>,
    },
    Func {
        name: Arg,
        body: Arg,
    },
    Lim {
        upper: bool,
        body: Arg,
        limit: Arg,
    },
    Accent {
        chr: String,
        body: Arg,
    },
    Bar {
        top: bool,
        body: Arg,
    },
    /// Hidden sides are top, bottom, left, right; strikes horizontal, vertical, ↗ and ↘.
    Boxed {
        border: bool,
        hide: [bool; 4],
        strike: [bool; 4],
        body: Arg,
    },
    Group {
        chr: String,
        top: bool,
        body: Arg,
    },
    EqArr {
        rows: Vec<Arg>,
    },
    Matrix {
        rows: Vec<Vec<Arg>>,
    },
    Phantom {
        show: bool,
        zero_w: bool,
        zero_a: bool,
        zero_d: bool,
        body: Arg,
    },
}

/// An on/off property: present without a value, or with on/1/true.
fn flag(node: Option<&XNode>) -> bool {
    node.is_some_and(|n| matches!(n.attr("val"), None | Some("1" | "on" | "true")))
}

/// A character property: absent is the default, an empty value is no character.
fn chr_of(pr: Option<&XNode>, name: &str, or: &str) -> String {
    let Some(node) = kid(pr, name) else { return or.to_owned() };
    node.attr("val").unwrap_or(or).chars().take(1).collect()
}

/// The reader of one equation and its node budget.
struct Reading {
    budget: u32,
}

impl Reading {
    /// The first child of `of` with this name, read as an argument.
    fn arg(&mut self, of: &XNode, name: &str, depth: u32) -> Arg {
        self.read(kid(Some(of), name), depth.saturating_add(1))
    }

    /// Up to `most` children with this name, each read as an argument.
    fn list(&mut self, of: &XNode, name: &str, most: usize, depth: u32) -> Vec<Arg> {
        let found = kids(Some(of), Some(name)).into_iter().take(most);
        found.map(|e| self.read(Some(e), depth.saturating_add(1))).collect()
    }

    /// The children of an argument element.
    fn read(&mut self, node: Option<&XNode>, depth: u32) -> Arg {
        let mut out = Vec::new();
        let Some(node) = node.filter(|_| depth <= MAX_DEPTH) else { return out };
        for c in node.elements() {
            // Every node counts, so a huge equation stops instead of exhausting memory
            if self.budget == 0 {
                break;
            }
            self.budget -= 1;
            match c.name.as_str() {
                // Containers whose content belongs to the equation
                "oMath" | "ins" | "sdt" | "sdtContent" | "customXml" | "smartTag" => {
                    out.extend(self.read(Some(c), depth.saturating_add(1)));
                }
                _ => out.extend(self.node(c, depth)),
            }
        }
        out
    }

    /// One structure; property and control elements draw nothing.
    fn node(&mut self, c: &XNode, depth: u32) -> Option<Node> {
        // Sub, superscript, both, or scripts before the base
        let script = |this: &mut Self, kind: Script| {
            let base = this.arg(c, "e", depth);
            let sub = if kind == Script::Sup { Vec::new() } else { this.arg(c, "sub", depth) };
            let sup = if kind == Script::Sub { Vec::new() } else { this.arg(c, "sup", depth) };
            Node::Script { kind, base, sub, sup }
        };
        // A property of one of the structure's property elements
        let property = |group: &str, name: &str| kid(kid(Some(c), group), name).and_then(|n| n.attr("val"));
        Some(match c.name.as_str() {
            // Runs (math m:r, and Word w:r inside an equation): text plus the math style
            "r" => {
                let pr = kid(Some(c), "rPr");
                let joined: String = kids(Some(c), Some("t")).iter().map(|t| text_of(Some(t))).collect();
                let text = js::slice(&joined, 0, Some(MAX_RUN_CHARS));
                if text.is_empty() {
                    return None;
                }
                // Stacked, linear, skewed or without a bar
                let style = attr(kid(pr, "sty"), "val").filter(|s| matches!(*s, "p" | "b" | "i" | "bi"));
                Node::Run { text, style: style.map(str::to_owned), normal: flag(kid(pr, "nor")) }
            }
            "f" => {
                let kind = property("fPr", "type").filter(|t| matches!(*t, "noBar" | "lin" | "skw"));
                let kind = kind.unwrap_or("bar").to_owned();
                Node::Frac { kind, num: self.arg(c, "num", depth), den: self.arg(c, "den", depth) }
            }
            // Radical: degree and body
            "sSub" => script(self, Script::Sub),
            "sSup" => script(self, Script::Sup),
            "sSubSup" => script(self, Script::Both),
            "sPre" => script(self, Script::Pre),
            "rad" => {
                let hide = flag(kid(kid(Some(c), "radPr"), "degHide"));
                // Operator, its limits and its operand
                Node::Rad { degree: self.arg(c, "deg", depth), hide, body: self.arg(c, "e", depth) }
            }
            "nary" => {
                // An integral unless stated; limits placed as the file says, else by the operator
                let pr = kid(Some(c), "naryPr");
                let under_over = match property("naryPr", "limLoc") {
                    Some("undOvr") => Some(true),
                    Some("subSup") => Some(false),
                    _ => None,
                };
                Node::Nary {
                    chr: chr_of(pr, "chr", "∫"),
                    under_over,
                    sub_hide: flag(kid(pr, "subHide")),
                    sup_hide: flag(kid(pr, "supHide")),
                    sub: self.arg(c, "sub", depth),
                    sup: self.arg(c, "sup", depth),
                    body: self.arg(c, "e", depth),
                }
            }
            "d" => {
                // Parentheses and a vertical bar unless stated
                let pr = kid(Some(c), "dPr");
                // Delimiters around a list of elements
                Node::Delim {
                    beg: chr_of(pr, "begChr", "("),
                    end: chr_of(pr, "endChr", ")"),
                    sep: chr_of(pr, "sepChr", "|"),
                    elems: self.list(c, "e", 256, depth),
                }
            }
            "func" => Node::Func { name: self.arg(c, "fName", depth), body: self.arg(c, "e", depth) },
            "limLow" | "limUpp" => {
                Node::Lim { upper: c.name == "limUpp", body: self.arg(c, "e", depth), limit: self.arg(c, "lim", depth) }
            }
            "acc" => {
                let chr = chr_of(kid(Some(c), "accPr"), "chr", "\u{302}");
                // Function name and argument
                Node::Accent { chr, body: self.arg(c, "e", depth) }
            }
            "bar" => Node::Bar { top: property("barPr", "pos") == Some("top"), body: self.arg(c, "e", depth) },
            "borderBox" => {
                let pr = kid(Some(c), "borderBoxPr");
                let on = |names: [&str; 4]| names.map(|n| flag(kid(pr, n)));
                Node::Boxed {
                    border: true,
                    hide: on(["hideTop", "hideBot", "hideLeft", "hideRight"]),
                    strike: on(["strikeH", "strikeV", "strikeBLTR", "strikeTLBR"]),
                    body: self.arg(c, "e", depth),
                }
            }
            // Accents, bars, boxes and group characters
            "box" => Node::Boxed { border: false, hide: [true; 4], strike: [false; 4], body: self.arg(c, "e", depth) },
            "groupChr" => {
                let chr = chr_of(kid(Some(c), "groupChrPr"), "chr", "⏟");
                let top = property("groupChrPr", "pos") == Some("top");
                Node::Group { chr, top, body: self.arg(c, "e", depth) }
            }
            "eqArr" => Node::EqArr { rows: self.list(c, "e", 1000, depth) },
            // Equation arrays and matrices
            "m" => {
                let rows = kids(Some(c), Some("mr")).into_iter().take(1000);
                Node::Matrix { rows: rows.map(|mr| self.list(mr, "e", 256, depth)).collect() }
            }
            "phant" => {
                // Shown unless m:show is off
                let pr = kid(Some(c), "phantPr");
                let show = kid(pr, "show");
                Node::Phantom {
                    show: show.is_none_or(|s| flag(Some(s))),
                    zero_w: flag(kid(pr, "zeroWid")),
                    zero_a: flag(kid(pr, "zeroAsc")),
                    zero_d: flag(kid(pr, "zeroDesc")),
                    body: self.arg(c, "e", depth),
                }
            }
            _ => return None,
        })
    }
}

/// Reads the children of an `m:oMath` element.
pub(super) fn read_equation(node: &XNode) -> Arg {
    Reading { budget: MAX_NODES }.read(Some(node), 0)
}

/// Adds an argument's text, structures in reading order.
fn walk(arg: &[Node], out: &mut String) {
    // The text is capped
    for n in arg {
        if out.len() > MAX_TEXT {
            // Fractions read as numerator, slash, denominator
            return;
        }
        match n {
            // Radicals and n-ary operators keep their sign
            Node::Run { text, .. } => *out += text,
            Node::Frac { num, den, .. } => {
                walk(num, out);
                *out += "/";
                walk(den, out);
            }
            // Pre-scripts are read before their base, other scripts after it
            Node::Script { kind: Script::Pre, base, sub, sup } => {
                [sub, sup, base].iter().for_each(|a| walk(a, out));
            }
            Node::Script { base, sub, sup, .. } => [base, sub, sup].iter().for_each(|a| walk(a, out)),
            // Delimiters keep their characters
            Node::Rad { degree, body, .. } => {
                *out += "√";
                walk(degree, out);
                walk(body, out);
            }
            Node::Nary { chr, sub, sup, body, .. } => {
                *out += chr;
                [sub, sup, body].iter().for_each(|a| walk(a, out));
            }
            // Functions and limits in reading order
            Node::Delim { beg, end, sep, elems } => {
                *out += beg;
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 {
                        *out += sep;
                    }
                    walk(e, out);
                }
                *out += end;
            }
            Node::Func { name, body } => {
                walk(name, out);
                *out += " ";
                walk(body, out);
            }
            // Everything else is its body
            Node::Lim { body, limit, .. } => {
                walk(body, out);
                walk(limit, out);
            }
            // Rows and cells are separated by spaces
            Node::EqArr { rows } => {
                for (i, r) in rows.iter().enumerate() {
                    if i > 0 {
                        *out += " ";
                    }
                    walk(r, out);
                }
            }
            Node::Matrix { rows } => rows.iter().flatten().for_each(|e| {
                *out += " ";
                walk(e, out);
            }),
            Node::Accent { body, .. }
            | Node::Bar { body, .. }
            | Node::Boxed { body, .. }
            | Node::Group { body, .. }
            | Node::Phantom { body, .. } => walk(body, out),
        }
    }
}

/// The plain text of an equation, for find and copy.
pub(super) fn math_text(arg: &[Node]) -> String {
    let mut out = String::new();
    walk(arg, &mut out);
    // Alignment marks are not text
    out.replace('&', "")
}

/// An `m:oMath` element as a Word inline: a vector object measured at layout time, standing on the baseline with its
/// descent below it. Display equations (inside `m:oMathPara`) are aligned on their own line by `display`.
pub(super) fn equation_inline(node: &XNode, style: &Arc<RunStyle>, display: Option<AlignH>) -> Option<Inline> {
    // An equation with nothing readable draws nothing
    let arg = read_equation(node);
    if arg.is_empty() {
        return None;
    }
    let text = math_text(&arg);
    let shared = Arc::new((arg, style.clone(), Mutex::new(None::<(usize, Arc<Box_>)>)));
    // Measuring and drawing use the same layout while the fonts are the same
    let lay = move |fonts: &FontDb| -> Arc<Box_> {
        let (arg, style, cache) = &*shared;
        let key = std::ptr::from_ref(fonts).addr();
        let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, laid)) = cache.as_ref().filter(|(k, _)| *k == key) {
            return laid.clone();
        }
        // The last layout, with the address of the fonts it used
        let laid = Arc::new(layout_equation(arg, fonts, style, display.is_some()));
        *cache = Some((key, laid.clone()));
        laid
    };
    let fit = lay.clone();
    let draw = move |fonts: &FontDb, _: Option<&DrawAt>| {
        // Items move so the box's top is at y = 0; the text layer gets the plain text across its width
        let laid = lay(fonts);
        let items = laid.items.iter().map(|i| offset_item(i, 0.0, laid.ascent)).collect();
        let mut out = VectorResult { items, ..VectorResult::default() };
        if !text.is_empty() {
            let length = js::utf16_len(&text);
            let edges_pt = (0..=length).map(|i| (laid.width * i as f64) / length.max(1) as f64).collect();
            let rect = RectPt { x: 0.0, y: 0.0, w: laid.width, h: laid.ascent + laid.descent };
            out.runs.push(TextRun { rect, text: text.clone(), edges_pt, turn: None });
        }
        // The size the line breaker sees
        out
    };
    Some(Inline::Vector(VectorObject {
        w: 0.0,
        h: 0.0,
        draw: Arc::new(draw),
        link: None,
        float: None,
        fit: Some(Arc::new(move |fonts: &FontDb| {
            let laid = fit(fonts);
            Fitted { w: laid.width, h: laid.ascent + laid.descent, dx: 0.0, descent: laid.descent }
        })),
        display,
    }))
}
