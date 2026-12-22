//! Formula tokenizer, parser and printer (`$SRC` `sheet/formula/ast.ts`). Excel precedence, lowest first:
//! comparisons, `&`, `+ -`, `* /`, `^`, `%`, sign.

use vd_engine_base::js;

/// Longest formula accepted, in UTF-16 units.
const MAX_LEN: usize = 8192;
/// Deepest nesting of parentheses, signs and calls: twice what Excel allows, and within a thread's stack.
const MAX_DEPTH: u32 = 128;
/// Operators and percent signs in one formula.
const MAX_LINKS: u32 = 1024;

const ERRORS: [&str; 10] =
    ["#DIV/0!", "#N/A", "#NAME?", "#NULL!", "#NUM!", "#REF!", "#VALUE!", "#GETTING_DATA", "#SPILL!", "#CALC!"];

/// A cell reference: 0-based row and column with their `$` anchors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub r: i64,
    pub c: i64,
    pub r_abs: bool,
    pub c_abs: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whole {
    Columns,
    Rows,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Num(f64),
    Str(String),
    Bool(bool),
    Err(String),
    Ref { sheet: Option<String>, at: Point },
    Range { sheet: Option<String>, from: Point, to: Point, whole: Option<Whole> },
    Name(String),
    Unary(char, Box<Node>),
    Percent(Box<Node>),
    Binary(&'static str, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
    Array(Vec<Vec<Node>>),
    Missing,
}

/// The text cannot be parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxError;

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Err(&'static str),
    Ref(String),
    Id(String),
    Op(&'static str),
    Punct(char),
}

fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A scanning position over characters.
struct Scan<'a>(&'a [char]);

impl Scan<'_> {
    fn at(&self, i: usize) -> Option<char> {
        self.0.get(i).copied()
    }

    /// The end of the run of characters passing `test` from `i`, at most `max` of them.
    fn run(&self, i: usize, max: usize, test: impl Fn(char) -> bool) -> usize {
        // Stops at the first character that fails
        let mut end = i;
        while end.saturating_sub(i) < max && self.at(end).is_some_and(&test) {
            end = end.saturating_add(1);
        }
        end
    }

    /// `$?letters$?digits` from `i`: the end, when there is one.
    fn cell(&self, i: usize) -> Option<usize> {
        // One to three letters, then at least one digit
        let letters = i.saturating_add(usize::from(self.at(i) == Some('$')));
        let after = self.run(letters, 3, |c| c.is_ascii_alphabetic());
        let digits = after.saturating_add(usize::from(self.at(after) == Some('$')));
        let end = self.run(digits, usize::MAX, |c| c.is_ascii_digit());
        (after > letters && end > digits).then_some(end)
    }

    /// `$?x:$?x` where `x` passes `test`.
    fn span(&self, i: usize, max: usize, test: impl Fn(char) -> bool + Copy) -> Option<usize> {
        // Each side is an optional "$" and one or more of the class
        let side = |at: usize| {
            let from = at.saturating_add(usize::from(self.at(at) == Some('$')));
            let end = self.run(from, max, test);
            (end > from).then_some(end)
        };
        // The two sides are joined by ":"
        let colon = side(i)?;
        side(colon.saturating_add(1)).filter(|_| self.at(colon) == Some(':'))
    }

    /// The optional sheet prefix: `'My Sheet'!` or `Sheet1!`.
    fn sheet(&self, i: usize) -> usize {
        // A quoted name may hold anything
        if self.at(i) == Some('\'') {
            let mut end = i.saturating_add(1);
            // A doubled quote is part of the name
            while let Some(c) = self.at(end) {
                if c == '\'' {
                    if self.at(end.saturating_add(1)) == Some('\'') {
                        end = end.saturating_add(2);
                        continue;
                    }
                    let bang = end.saturating_add(1);
                    let named = end > i.saturating_add(1) && self.at(bang) == Some('!');
                    return if named { bang.saturating_add(1) } else { i };
                }
                end = end.saturating_add(1);
            }
            return i;
        }
        // A plain name starts with a letter or underscore
        if !self.at(i).is_some_and(|c| c.is_ascii_alphabetic() || c == '_') {
            return i;
        }
        let end = self.run(i, usize::MAX, |c| word(c) || c == '.');
        if self.at(end) == Some('!') { end.saturating_add(1) } else { i }
    }

    /// A reference from `i`: a cell, a cell range, whole columns or whole rows, not followed by a word or "(".
    fn reference(&self, i: usize) -> Option<usize> {
        let body = self.sheet(i);
        let free = |end: &usize| !self.at(*end).is_some_and(|c| word(c) || c == '(');
        // A second cell is taken only when the whole range is a reference
        let cells = self.cell(body).map(|one| {
            let second = (self.at(one) == Some(':')).then(|| self.cell(one.saturating_add(1))).flatten();
            second.filter(free).unwrap_or(one)
        });
        // Cells first, then whole columns, then whole rows
        cells
            .filter(free)
            .or_else(|| self.span(body, 3, |c| c.is_ascii_alphabetic()).filter(free))
            .or_else(|| self.span(body, usize::MAX, |c| c.is_ascii_digit()).filter(free))
    }

    /// `digits.digits` or `.digits` with an optional exponent.
    fn number(&self, i: usize) -> Option<usize> {
        let digit = |c: char| c.is_ascii_digit();
        // Digits with an optional fraction, or a fraction alone
        let whole = self.run(i, usize::MAX, digit);
        let mut end = if whole > i {
            let dot = whole.saturating_add(usize::from(self.at(whole) == Some('.')));
            self.run(dot, usize::MAX, digit)
        } else {
            // A lone dot is not a number
            let from = i.saturating_add(1);
            let end = self.run(from, usize::MAX, digit);
            if self.at(i) != Some('.') || end == from {
                return None;
            }
            end
        };
        // An exponent counts only with its digits
        if self.at(end).is_some_and(|c| c.eq_ignore_ascii_case(&'e')) {
            let sign = end.saturating_add(1);
            let from = sign.saturating_add(usize::from(matches!(self.at(sign), Some('+' | '-'))));
            let past = self.run(from, usize::MAX, digit);
            if past > from {
                end = past;
            }
        }
        Some(end)
    }

    fn text(&self, from: usize, to: usize) -> String {
        // A range past the end is cut there
        self.0.get(from..to.min(self.0.len())).unwrap_or_default().iter().collect()
    }
}

fn tokenize(src: &[char]) -> Result<Vec<Tok>, SyntaxError> {
    let scan = Scan(src);
    let (mut out, mut i) = (Vec::new(), 0);
    while let Some(c) = scan.at(i) {
        // White space only separates
        if c.is_whitespace() {
            i = i.saturating_add(1);
            continue;
        }
        if c == '"' {
            // Strings double their quotes; an unclosed one runs to the end
            let (mut j, mut s) = (i.saturating_add(1), String::new());
            while let Some(c) = scan.at(j) {
                if c == '"' {
                    if scan.at(j.saturating_add(1)) != Some('"') {
                        break;
                    }
                    j = j.saturating_add(1);
                }
                s.push(c);
                j = j.saturating_add(1);
            }
            out.push(Tok::Str(s));
            i = j.saturating_add(1);
            continue;
        }
        // Error literals, matched without case
        if c == '#' {
            let starts = |e: &&&str| {
                e.chars()
                    .enumerate()
                    .all(|(k, w)| scan.at(i.saturating_add(k)).is_some_and(|c| c.to_ascii_uppercase() == w))
            };
            let found = ERRORS.iter().find(starts).ok_or(SyntaxError)?;
            out.push(Tok::Err(found));
            i = i.saturating_add(found.len());
            continue;
        }
        // References win over numbers unless the text is a bare number
        if let Some(end) = scan.reference(i)
            && !(c.is_ascii_digit() && !src.get(i..).unwrap_or_default().contains(&':'))
        {
            out.push(Tok::Ref(scan.text(i, end)));
            i = end;
            continue;
        }
        // Numbers
        if let Some(end) = scan.number(i) {
            out.push(Tok::Num(js::to_number(&scan.text(i, end))));
            i = end;
            continue;
        }
        // Function names and defined names
        if c.is_ascii_alphabetic() || c == '_' || c == '\\' {
            let end = scan.run(i.saturating_add(1), usize::MAX, |c| word(c) || c == '.');
            out.push(Tok::Id(scan.text(i, end)));
            i = end;
            continue;
        }
        // Two-character operators are tried first
        let two = scan.text(i, i.saturating_add(2));
        let ops = ["<>", "<=", ">=", "-", "+", "*", "/", "^", "&", "=", "<", ">", "%", ":"];
        if let Some(op) = ops.iter().find(|op| two.starts_with(**op)) {
            out.push(Tok::Op(op));
            i = i.saturating_add(op.len());
            continue;
        }
        // Anything else is not a formula
        if !"(),;{}".contains(c) {
            return Err(SyntaxError);
        }
        out.push(Tok::Punct(c));
        i = i.saturating_add(1);
    }
    Ok(out)
}

fn column(letters: &str) -> i64 {
    // Base 26 without a zero digit
    let value = letters.chars().fold(0_i64, |n, c| {
        let digit = i64::from(u32::from(c.to_ascii_uppercase())).saturating_sub(64);
        n.saturating_mul(26).saturating_add(digit)
    });
    value.saturating_sub(1)
}

/// One side of a reference; a missing row or column is `None`.
struct Part {
    r: Option<i64>,
    c: Option<i64>,
    r_abs: bool,
    c_abs: bool,
}

fn part(text: &str) -> Result<Part, SyntaxError> {
    let (c_abs, rest) = text.strip_prefix('$').map_or((false, text), |r| (true, r));
    let letters: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
    let rest = rest.get(letters.len()..).unwrap_or_default();
    let (second, rest) = rest.strip_prefix('$').map_or((false, rest), |r| (true, r));
    if letters.len() > 3 || !rest.chars().all(|c| c.is_ascii_digit()) {
        return Err(SyntaxError);
    }
    // A row too large to hold stays out of the grid
    let row = rest.parse::<i64>().ok().or_else(|| (!rest.is_empty()).then_some(i64::MAX));
    // In "$5" the dollar belongs to the row
    Ok(Part {
        r: row.map(|r| r.saturating_sub(1)),
        c: (!letters.is_empty()).then(|| column(&letters)),
        r_abs: second || (letters.is_empty() && c_abs),
        c_abs,
    })
}

fn reference(text: &str) -> Result<Node, SyntaxError> {
    // An optional sheet prefix; a quoted name has its quotes doubled
    let (sheet, body) = match text.rsplit_once('!') {
        Some((name, body)) => {
            let bare = name.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')).unwrap_or(name);
            (Some(bare.replace("''", "'")), body)
        }
        None => (None, text),
    };
    // One side is a cell, two are a range
    let mut sides = body.split(':');
    let a = part(sides.next().unwrap_or_default())?;
    let Some(second) = sides.next() else {
        let at = Point { r: a.r.unwrap_or(0), c: a.c.unwrap_or(0), r_abs: a.r_abs, c_abs: a.c_abs };
        return Ok(Node::Ref { sheet, at });
    };
    let b = part(second)?;
    // Whole columns or rows when both sides lack the other part
    let point = |r, c, r_abs, c_abs| Point { r, c, r_abs, c_abs };
    let (from, to, whole) = if a.r.is_none() && b.r.is_none() {
        let from = point(0, a.c.unwrap_or(0), true, a.c_abs);
        (from, point(1_048_575, b.c.unwrap_or(0), true, b.c_abs), Some(Whole::Columns))
    } else if a.c.is_none() && b.c.is_none() {
        let from = point(a.r.unwrap_or(0), 0, a.r_abs, true);
        (from, point(b.r.unwrap_or(0), 16_383, b.r_abs, true), Some(Whole::Rows))
    } else {
        // The corners are ordered; each anchor stays on the side it was written
        let (r0, r1) = (a.r.unwrap_or(0), b.r.unwrap_or(0));
        let (c0, c1) = (a.c.unwrap_or(0), b.c.unwrap_or(0));
        let from = point(r0.min(r1), c0.min(c1), a.r_abs, a.c_abs);
        (from, point(r0.max(r1), c0.max(c1), b.r_abs, b.c_abs), None)
    };
    Ok(Node::Range { sheet, from, to, whole })
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
    depth: u32,
    links: u32,
}

/// Binary operators by level, loosest first.
const LEVELS: [&[&str]; 5] = [&["=", "<>", "<", ">", "<=", ">="], &["&"], &["+", "-"], &["*", "/"], &["^"]];

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn bump(&mut self) -> Option<Tok> {
        let tok = self.toks.get(self.at).cloned();
        self.at = self.at.saturating_add(1);
        tok
    }

    fn eat(&mut self, punct: char) -> bool {
        // Consumes only on a match
        let found = self.peek() == Some(&Tok::Punct(punct));
        if found {
            self.at = self.at.saturating_add(1);
        }
        found
    }

    /// The operator here, when it is one of `wanted`.
    fn operator(&mut self, wanted: &[&str]) -> Option<&'static str> {
        // Consumes only when it is wanted at this level
        let Some(Tok::Op(op)) = self.peek() else { return None };
        let op = *op;
        wanted.contains(&op).then(|| {
            self.at = self.at.saturating_add(1);
            op
        })
    }

    /// Operators of `floor` and tighter. Only a tighter operator recurses, so a level of nesting costs few frames.
    fn binary(&mut self, floor: usize) -> Result<Node, SyntaxError> {
        let mut left = self.percent()?;
        // Operators of one level group to the left
        while let Some((level, op)) = self.binding(floor) {
            self.link()?;
            let right = self.binary(level.saturating_add(1))?;
            left = Node::Binary(op, Box::new(left), Box::new(right));
        }
        // The operator that stopped the loop belongs to a looser level
        Ok(left)
    }

    /// The operator here and its level, when it binds at `floor` or tighter.
    fn binding(&mut self, floor: usize) -> Option<(usize, &'static str)> {
        LEVELS.iter().enumerate().skip(floor).find_map(|(level, ops)| self.operator(ops).map(|op| (level, op)))
    }

    /// Each operator deepens the tree that printing and shifting walk: their number is bounded over the whole formula.
    fn link(&mut self) -> Result<(), SyntaxError> {
        self.links = self.links.saturating_add(1);
        if self.links > MAX_LINKS { Err(SyntaxError) } else { Ok(()) }
    }

    fn percent(&mut self) -> Result<Node, SyntaxError> {
        let mut node = self.unary()?;
        // Percent signs follow their operand
        while self.operator(&["%"]).is_some() {
            self.link()?;
            node = Node::Percent(Box::new(node));
        }
        Ok(node)
    }

    /// Every way of nesting passes through here, so this one guard bounds the recursion.
    fn unary(&mut self) -> Result<Node, SyntaxError> {
        self.depth = self.depth.saturating_add(1);
        if self.depth > MAX_DEPTH {
            return Err(SyntaxError);
        }
        // A sign binds tighter than any operator
        let node = match self.operator(&["-", "+"]) {
            Some(op) => self.unary().map(|a| Node::Unary(if op == "-" { '-' } else { '+' }, Box::new(a))),
            None => self.primary(),
        };
        // Leaving the level
        self.depth = self.depth.saturating_sub(1);
        node
    }

    fn primary(&mut self) -> Result<Node, SyntaxError> {
        // Literals, references, parentheses, arrays and names
        match self.bump().ok_or(SyntaxError)? {
            Tok::Num(v) => Ok(Node::Num(v)),
            Tok::Str(v) => Ok(Node::Str(v)),
            Tok::Err(v) => Ok(Node::Err(v.to_owned())),
            Tok::Ref(text) => reference(&text),
            // Parentheses start again from the loosest level
            Tok::Punct('(') => {
                let inner = self.binary(0)?;
                if self.eat(')') { Ok(inner) } else { Err(SyntaxError) }
            }
            Tok::Punct('{') => self.array(),
            Tok::Id(name) => self.identifier(name),
            _ => Err(SyntaxError),
        }
    }

    /// An array constant: rows split by ";", items by ",".
    fn array(&mut self) -> Result<Node, SyntaxError> {
        // Items are collected into the current row
        let (mut rows, mut row) = (Vec::new(), Vec::new());
        while self.peek().is_some_and(|t| *t != Tok::Punct('}')) {
            if self.eat(',') {
                continue;
            }
            if self.eat(';') {
                rows.push(std::mem::take(&mut row));
                continue;
            }
            row.push(self.unary()?);
        }
        // The last row is not closed by a ";"
        rows.push(row);
        if self.eat('}') { Ok(Node::Array(rows)) } else { Err(SyntaxError) }
    }

    /// A function call, a boolean or a defined name.
    fn identifier(&mut self, name: String) -> Result<Node, SyntaxError> {
        // Newer function names carry a prefix in the file
        let mut upper = name.to_uppercase();
        if let Some(rest) = upper.strip_prefix("_XLFN.").or_else(|| upper.strip_prefix("_XLWS.")) {
            upper = rest.to_owned();
        }
        if !self.eat('(') {
            return Ok(match upper.as_str() {
                "TRUE" => Node::Bool(true),
                "FALSE" => Node::Bool(false),
                _ => Node::Name(name),
            });
        }
        // An empty call
        let mut args = Vec::new();
        if self.eat(')') {
            return Ok(Node::Call(upper, args));
        }
        // An argument may be left out
        loop {
            let empty = matches!(self.peek(), Some(Tok::Punct(',' | ')')));
            args.push(if empty { Node::Missing } else { self.binary(0)? });
            if self.eat(',') {
                continue;
            }
            return if self.eat(')') { Ok(Node::Call(upper, args)) } else { Err(SyntaxError) };
        }
    }
}

/// Parses formula text, with or without the leading "=".
///
/// # Errors
/// Text that is not a formula, too long or nested too deeply.
pub fn parse_formula(text: &str) -> Result<Node, SyntaxError> {
    if js::utf16_len(text) > MAX_LEN {
        return Err(SyntaxError);
    }
    // The leading "=" is optional
    let chars: Vec<char> = text.strip_prefix('=').unwrap_or(text).chars().collect();
    let mut parser = Parser { toks: tokenize(&chars)?, at: 0, depth: 0, links: 0 };
    let node = parser.binary(0)?;
    // The whole text is used
    if parser.at < parser.toks.len() { Err(SyntaxError) } else { Ok(node) }
}

/// One operator of a chain, seen from its left operand.
pub(super) enum Link<'a> {
    Binary(&'static str, &'a Node),
    Percent,
}

/// A chain of operators is as deep as it is long: it is taken apart in a loop, the operand innermost first.
pub(super) fn chain(node: &Node) -> (&Node, Vec<Link<'_>>) {
    // Walk down the left operands
    let (mut at, mut links) = (node, Vec::new());
    loop {
        match at {
            Node::Binary(op, a, b) => {
                links.push(Link::Binary(op, b));
                at = a;
            }
            Node::Percent(a) => {
                links.push(Link::Percent);
                at = a;
            }
            _ => break,
        }
    }
    // Collected outermost first
    links.reverse();
    // The operand, then its operators from the inside out
    (at, links)
}

/// Moves the relative references of a formula by (dr, dc), as a shared formula's children need.
#[must_use]
pub fn shift_node(node: &Node, dr: i64, dc: i64) -> Node {
    // Anchored parts stay where they are
    let shift = |p: Point| Point {
        r: if p.r_abs { p.r } else { p.r.saturating_add(dr) },
        c: if p.c_abs { p.c } else { p.c.saturating_add(dc) },
        ..p
    };
    let child = |n: &Node| Box::new(shift_node(n, dr, dc));
    match node {
        // Only references move; other nodes move through their children
        Node::Ref { sheet, at } => Node::Ref { sheet: sheet.clone(), at: shift(*at) },
        // Whole rows and columns stay
        Node::Range { sheet, from, to, whole: None } => {
            Node::Range { sheet: sheet.clone(), from: shift(*from), to: shift(*to), whole: None }
        }
        Node::Unary(op, a) => Node::Unary(*op, child(a)),
        Node::Percent(_) | Node::Binary(..) => {
            let (operand, links) = chain(node);
            links.into_iter().fold(shift_node(operand, dr, dc), |left, link| match link {
                Link::Binary(op, b) => Node::Binary(op, Box::new(left), child(b)),
                Link::Percent => Node::Percent(Box::new(left)),
            })
        }
        Node::Call(name, args) => Node::Call(name.clone(), args.iter().map(|a| shift_node(a, dr, dc)).collect()),
        other => other.clone(),
    }
}

fn column_text(column: i64) -> String {
    // Letters come out last first
    let (mut n, mut out) = (column.saturating_add(1), Vec::new());
    // Bijective base 26: one is subtracted before each digit
    while n > 0 {
        let m = n.saturating_sub(1).rem_euclid(26);
        out.push(char::from(b'A'.saturating_add(u8::try_from(m).unwrap_or(0))));
        n = n.saturating_sub(1).div_euclid(26);
    }
    out.iter().rev().collect()
}

fn dollar(on: bool) -> &'static str {
    if on { "$" } else { "" }
}

fn cell_text(p: Point) -> String {
    format!("{}{}{}{}", dollar(p.c_abs), column_text(p.c), dollar(p.r_abs), p.r.saturating_add(1))
}

/// A sheet prefix, quoted when the name is not a plain identifier.
fn sheet_text(sheet: Option<&String>) -> String {
    let Some(name) = sheet else { return String::new() };
    // Quotes inside a quoted name are doubled
    let plain = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| word(c) || c == '.');
    if plain { format!("{name}!") } else { format!("'{}'!", name.replace('\'', "''")) }
}

fn precedence(op: &str) -> u32 {
    let found = LEVELS.iter().position(|ops| ops.contains(&op));
    found.and_then(|i| u32::try_from(i.saturating_add(1)).ok()).unwrap_or(1)
}

/// How tightly a node holds together.
fn strength(node: &Node) -> u32 {
    // Operands and calls never need parentheses
    match node {
        Node::Binary(op, ..) => precedence(op),
        Node::Percent(_) => 6,
        Node::Unary(..) => 7,
        _ => 9,
    }
}

fn parenthesised(text: String, own: u32, least: u32) -> String {
    // Parentheses only where they change the meaning
    if own < least { format!("({text})") } else { text }
}

/// A child, in parentheses when it binds looser than its place needs.
fn wrapped(node: &Node, least: u32) -> String {
    parenthesised(print_node(node), strength(node), least)
}

fn print_chain(node: &Node) -> String {
    let (operand, links) = chain(node);
    // Start from the innermost operand
    let mut own = strength(operand);
    let mut out = print_node(operand);
    // Add one operator at a time, outwards
    for link in links {
        match link {
            Link::Percent => {
                out = parenthesised(out, own, 6) + "%";
                own = 6;
            }
            Link::Binary(op, b) => {
                // The right side also gets them on a tie: operators group to the left
                let p = precedence(op);
                let right = if op == "^" { p } else { p.saturating_add(1) };
                out = parenthesised(out, own, p);
                out.push_str(op);
                out.push_str(&wrapped(b, right));
                own = p;
            }
        }
    }
    out
}

/// The formula text of a tree.
#[must_use]
pub fn print_node(node: &Node) -> String {
    // Arguments and array rows are comma lists
    let list = |items: &[Node]| items.iter().map(print_node).collect::<Vec<_>>().join(",");
    match node {
        Node::Num(v) => js::number_to_string(*v),
        Node::Str(v) => format!("\"{}\"", v.replace('"', "\"\"")),
        Node::Bool(v) => if *v { "TRUE" } else { "FALSE" }.to_owned(),
        Node::Err(v) | Node::Name(v) => v.clone(),
        Node::Missing => String::new(),
        // References keep their sheet and anchors
        Node::Ref { sheet, at } => sheet_text(sheet.as_ref()) + &cell_text(*at),
        // Ranges: whole columns, whole rows or two cells
        Node::Range { sheet, from, to, whole } => {
            let body = match whole {
                Some(Whole::Columns) => {
                    let side = |p: &Point| format!("{}{}", dollar(p.c_abs), column_text(p.c));
                    format!("{}:{}", side(from), side(to))
                }
                Some(Whole::Rows) => {
                    let side = |p: &Point| format!("{}{}", dollar(p.r_abs), p.r.saturating_add(1));
                    format!("{}:{}", side(from), side(to))
                }
                None => format!("{}:{}", cell_text(*from), cell_text(*to)),
            };
            sheet_text(sheet.as_ref()) + &body
        }
        // Signs and percent wrap looser operands
        Node::Unary(op, a) => format!("{op}{}", wrapped(a, 7)),
        Node::Percent(_) | Node::Binary(..) => print_chain(node),
        Node::Call(name, args) => format!("{name}({})", list(args)),
        Node::Array(rows) => format!("{{{}}}", rows.iter().map(|r| list(r)).collect::<Vec<_>>().join(";")),
    }
}
