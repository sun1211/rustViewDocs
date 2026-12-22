//! Conditional formats (`$SRC` `sheet/cf.ts`): cell value, text, colour scales, data bars, icon sets, ranks, averages,
//! duplicates, blanks, errors and expressions.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::OnceLock;

use vd_contracts::{CfBar, CfIcon, CfLook, CivilDateTime};
use vd_doc_rules::find::is_js_space;
use vd_engine_base::color::mix;
use vd_engine_base::js;

use super::formula::ast::{Node, parse_formula, shift_node};
use super::formula::eval::{Ctx, Grid, evaluate_at, raw_to_scalar, truthy};
use super::formula::recalc::used_area;
use super::formula::value::{Scalar, Stop};
use super::model::{Cell, Raw, Rng, SheetModel, Workbook};

/// The colour of a data bar that names none.
pub const DEFAULT_BAR: &str = "#638ec6";
/// The icons of a set that is not named.
pub const DEFAULT_ICONS: &str = "3TrafficLights1";
/// The time in a rule's formula: `$SRC` evaluates them at the start of 1970, so that a sheet looks the same every day.
const EPOCH: CivilDateTime = CivilDateTime { year: 1970, month: 1, day: 1, hour: 0, minute: 0, second: 0 };

/// What a rule tests or draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CfKind {
    CellIs,
    Text,
    ColorScale,
    DataBar,
    IconSet,
    Top10,
    AboveAverage,
    Duplicates,
    Uniques,
    Blanks,
    NotBlanks,
    Errors,
    NoErrors,
    Expression,
    #[default]
    Unsupported,
}

/// A threshold: its type, its value, and whether reaching it is enough.
#[derive(Clone, Debug, PartialEq)]
pub struct Threshold {
    pub kind: String,
    pub value: Option<String>,
    pub gte: bool,
}

/// One rule over its ranges.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CfRule {
    pub kind: CfKind,
    pub ranges: Vec<Rng>,
    /// A lower number goes first.
    pub priority: f64,
    pub operator: String,
    pub formulas: Vec<String>,
    pub text: String,
    pub colors: Vec<String>,
    pub thresholds: Vec<Threshold>,
    pub bar_color: String,
    pub icon_set: String,
    pub reverse: bool,
    pub rank: f64,
    pub bottom: bool,
    pub percent: bool,
    pub below: bool,
    /// Bars and icons may stand alone, without the value.
    pub hide_value: bool,
    /// Fill, font colour, bold and italic of a match.
    pub look: Option<CfLook>,
}

impl CfRule {
    fn covers(&self, r: u32, c: u32) -> bool {
        self.ranges.iter().any(|x| (x.r0..=x.r1).contains(&r) && (x.c0..=x.c1).contains(&c))
    }
}

/// Figures over the cells of a rule.
struct Stats {
    sorted: Vec<f64>,
    average: f64,
    /// How often each text is shown, without regard to case.
    counts: HashMap<String, u32>,
}

impl Stats {
    fn min(&self) -> f64 {
        self.sorted.first().copied().unwrap_or(0.0)
    }

    fn max(&self) -> f64 {
        self.sorted.last().copied().unwrap_or(0.0)
    }

    /// The number at a whole index.
    fn at(&self, i: f64) -> Option<f64> {
        (i >= 0.0 && i.fract() == 0.0).then(|| self.sorted.get(i as usize)).flatten().copied()
    }
}

/// What is computed once per rule: its figures and its parsed formula.
#[derive(Default)]
struct RuleCache {
    stats: OnceLock<Stats>,
    /// One per rule, as in `$SRC`: a second formula of a rule is evaluated as the first.
    formula: OnceLock<Option<Node>>,
}

/// The caches of one sheet; a recalculation starts them afresh.
#[derive(Default)]
pub struct CfCache {
    rules: OnceLock<Vec<RuleCache>>,
}

/// The conditional formats of a sheet, with the workbook their formulas read.
pub struct CfEvaluator<'a> {
    pub book: &'a Workbook,
    pub sheet: usize,
    pub model: &'a SheetModel,
    pub cache: &'a CfCache,
    /// The text a cell shows.
    pub display: &'a dyn Fn(&Cell) -> String,
}

/// Formulas of rules read the stored values; nothing is recalculated for them.
impl Grid for CfEvaluator<'_> {
    fn sheet(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.book.sheets.iter().position(|s| s.summary.name.to_lowercase() == name)
    }

    fn used(&self, sheet: usize) -> (i64, i64) {
        self.book.model(sheet).map_or((-1, -1), used_area)
    }

    fn cell(&self, sheet: usize, row: i64, col: i64, _depth: u32) -> Result<Scalar, Stop> {
        let at = u32::try_from(row).ok().zip(u32::try_from(col).ok());
        let cell = at.and_then(|(r, c)| self.book.model(sheet)?.rows.get(&r)?.get(&c));
        Ok(cell.map_or(Scalar::Blank, |cell| raw_to_scalar(&cell.raw)))
    }

    fn name(&self, sheet: usize, name: &str) -> Option<String> {
        self.book.defined_name(sheet, name)
    }

    fn date1904(&self) -> bool {
        self.book.date1904
    }

    fn poll(&self) -> Result<(), Stop> {
        Ok(())
    }
}

/// How many icons a set has: its name starts with the number.
fn icon_count(set: &str) -> u32 {
    // Any other name has three, as `$SRC` has it
    match set.as_bytes().first() {
        Some(b'5') => 5,
        Some(b'4') => 4,
        _ => 3,
    }
}

/// Orders two operands: numbers by value, text without regard to case; there is no order between the two kinds.
fn order(x: &Scalar, y: &Scalar) -> Option<Ordering> {
    // By code point, where `$SRC` used the language of the system
    match (x, y) {
        (Scalar::Num(a), Scalar::Num(b)) => a.partial_cmp(b),
        (Scalar::Text(a), Scalar::Text(b)) => Some(a.to_lowercase().cmp(&b.to_lowercase())),
        _ => None,
    }
}

/// Whether a comparison of the operands holds. Without an order only the negated operators do, as with NaN.
fn compares(operator: &str, value: &Scalar, a: &Scalar, b: Option<&Scalar>) -> bool {
    let d = order(value, a);
    let to_b = b.map(|b| order(value, b));
    // An unknown operator compares for equality
    match operator {
        "lessThan" => d.is_some_and(Ordering::is_lt),
        "lessThanOrEqual" => d.is_some_and(Ordering::is_le),
        "greaterThan" => d.is_some_and(Ordering::is_gt),
        "greaterThanOrEqual" => d.is_some_and(Ordering::is_ge),
        "notEqual" => d != Some(Ordering::Equal),
        // A range needs its second end
        "between" => d.is_some_and(Ordering::is_ge) && to_b.flatten().is_some_and(Ordering::is_le),
        "notBetween" => to_b.is_some_and(|b| d.is_some_and(Ordering::is_lt) || b.is_some_and(Ordering::is_gt)),
        _ => d == Some(Ordering::Equal),
    }
}

/// Fills what the rules before did not set.
fn add(look: &mut CfLook, more: CfLook) {
    // The colours and font styles
    look.fill = look.fill.take().or(more.fill);
    look.font_color = look.font_color.take().or(more.font_color);
    look.bold = look.bold.or(more.bold);
    look.italic = look.italic.or(more.italic);
    // What the drawing rules add
    look.scale_fill = look.scale_fill.take().or(more.scale_fill);
    look.bar = look.bar.take().or(more.bar);
    look.icon = look.icon.take().or(more.icon);
    look.hide_value = look.hide_value.or(more.hide_value);
}

impl CfEvaluator<'_> {
    /// The look of every matching rule together; for each property the first rule wins.
    #[must_use]
    pub fn evaluate(&self, r: u32, c: u32, cell: &Cell) -> Option<CfLook> {
        // Most sheets have no conditional formats
        if self.model.cf.is_empty() {
            return None;
        }
        let caches = self.cache.rules.get_or_init(|| self.model.cf.iter().map(|_| RuleCache::default()).collect());
        let mut out: Option<CfLook> = None;
        // The rules are in order of priority
        for (rule, cache) in self.model.cf.iter().zip(caches) {
            if rule.covers(r, c)
                && let Some(hit) = self.apply(rule, cache, (r, c), cell)
            {
                add(out.get_or_insert_default(), hit);
            }
        }
        out
    }

    /// The numbers and texts of a rule's cells.
    fn stats<'c>(&self, rule: &CfRule, cache: &'c RuleCache) -> &'c Stats {
        cache.stats.get_or_init(|| {
            let (mut sorted, mut counts) = (Vec::new(), HashMap::new());
            let rows = rule.ranges.iter().map(|r| r.r0).min().zip(rule.ranges.iter().map(|r| r.r1).max());
            let rows = rows.into_iter().flat_map(|(first, last)| self.model.rows.range(first..=last.max(first)));
            // A cell in two of the ranges counts once
            for (r, cells) in rows {
                let inside = cells.iter().filter(|(c, cell)| cell.raw != Raw::Blank && rule.covers(*r, **c));
                for (_, cell) in inside {
                    if let Raw::Number(v) = cell.raw {
                        sorted.push(v);
                    }
                    // Only these two rules look at the texts
                    if matches!(rule.kind, CfKind::Duplicates | CfKind::Uniques) {
                        let count: &mut u32 = counts.entry((self.display)(cell).to_lowercase()).or_default();
                        *count = count.saturating_add(1);
                    }
                }
            }
            // The average of no numbers is 0
            let sum = sorted.iter().fold(0.0, |a, b| a + b);
            let average = if sorted.is_empty() { 0.0 } else { sum / sorted.len() as f64 };
            sorted.sort_by(f64::total_cmp);
            Stats { sorted, average, counts }
        })
    }

    /// The value of a rule's formula at a cell. Relative references move with the cell, from the top left of the
    /// first range.
    fn expression(&self, text: &str, rule: &CfRule, cache: &RuleCache, (r, c): (u32, u32)) -> Option<Scalar> {
        // A formula that cannot be parsed switches the rule off
        let node = cache.formula.get_or_init(|| parse_formula(text).ok()).as_ref()?;
        let top = rule.ranges.first()?;
        let away = |at: u32, from: u32| i64::from(at).saturating_sub(from.into());
        let moved = shift_node(node, away(r, top.r0), away(c, top.c0));
        evaluate_at(&moved, &Ctx::new(self, self.sheet, (r.into(), c.into()), 0, EPOCH)).ok()
    }

    /// An operand: quoted text, a number, or a formula that gives one of the two.
    fn operand(&self, i: usize, rule: &CfRule, cache: &RuleCache, at: (u32, u32)) -> Option<Scalar> {
        let text = rule.formulas.get(i)?.trim_matches(is_js_space);
        let quoted = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).filter(|t| !t.contains(['\n', '\r']));
        if let Some(quoted) = quoted {
            return Some(Scalar::Text(quoted.replace("\"\"", "\"").into()));
        }
        // Nothing at all is not the number 0
        let number = js::to_number(text);
        if !text.is_empty() && number.is_finite() {
            return Some(Scalar::Num(number));
        }
        // A formula that gives anything else is no operand
        self.expression(text, rule, cache, at).filter(|v| matches!(v, Scalar::Num(_) | Scalar::Text(_)))
    }

    /// One rule at one cell; `None` when it does not match.
    fn apply(&self, rule: &CfRule, cache: &RuleCache, at: (u32, u32), cell: &Cell) -> Option<CfLook> {
        let number = match cell.raw {
            Raw::Number(v) => Some(v),
            _ => None,
        };
        let stats = || self.stats(rule, cache);
        let shown = || (self.display)(cell).to_lowercase();
        // The drawing rules need a number and bring their own look
        let hit = match rule.kind {
            CfKind::ColorScale => return color_scale(rule, stats(), number?),
            CfKind::DataBar => return Some(data_bar(rule, stats(), number?)),
            CfKind::IconSet => return Some(icon(rule, stats(), number?)),
            CfKind::CellIs => {
                let a = self.operand(0, rule, cache, at)?;
                let b = self.operand(1, rule, cache, at);
                // Booleans, errors and blanks do not take part
                let value = match &cell.raw {
                    Raw::Number(_) | Raw::Text(_) => raw_to_scalar(&cell.raw),
                    _ => return None,
                };
                compares(&rule.operator, &value, &a, b.as_ref())
            }
            CfKind::Text => {
                let text = rule.text.to_lowercase();
                // A rule without a text matches nothing
                !text.is_empty()
                    && match rule.operator.as_str() {
                        "containsText" => shown().contains(&text),
                        "notContainsText" => !shown().contains(&text),
                        "beginsWith" => shown().starts_with(&text),
                        _ => shown().ends_with(&text),
                    }
            }
            // Ranks and averages compare numbers only
            CfKind::Top10 => ranks(rule, stats(), number?),
            CfKind::AboveAverage if rule.below => number? < stats().average,
            CfKind::AboveAverage => number? > stats().average,
            // Blanks are neither duplicates nor unique
            CfKind::Duplicates | CfKind::Uniques if cell.raw == Raw::Blank => false,
            CfKind::Duplicates => stats().counts.get(&shown()).is_some_and(|n| *n > 1),
            CfKind::Uniques => stats().counts.get(&shown()) == Some(&1),
            CfKind::Blanks => match &cell.raw {
                Raw::Text(text) => text.trim_matches(is_js_space).is_empty(),
                other => *other == Raw::Blank,
            },
            CfKind::NotBlanks => cell.raw != Raw::Blank,
            CfKind::Errors => matches!(cell.raw, Raw::Error(_)),
            CfKind::NoErrors => !matches!(cell.raw, Raw::Error(_)),
            CfKind::Expression => {
                let text = rule.formulas.first().map_or("", String::as_str);
                self.expression(text, rule, cache, at).is_some_and(|v| truthy(&v))
            }
            CfKind::Unsupported => false,
        };
        // A match without a style changes nothing
        rule.look.clone().filter(|_| hit)
    }
}

/// The value of a threshold, `fallback` where it has none.
fn threshold(t: Option<&Threshold>, s: &Stats, fallback: f64) -> f64 {
    let Some(t) = t else { return fallback };
    let value = t.value.as_deref().map(js::to_number).filter(|v| v.is_finite());
    // A type that is not known, such as a formula, uses the fallback
    match t.kind.as_str() {
        "min" => s.min(),
        "max" => s.max(),
        "num" => value.unwrap_or(fallback),
        "percent" => s.min() + (s.max() - s.min()) * value.unwrap_or(0.0) / 100.0,
        // Between two neighbours of the sorted numbers; outside 0 to 100 there are none, and nothing reaches NaN
        "percentile" => {
            let place = value.unwrap_or(0.0) / 100.0 * s.sorted.len().saturating_sub(1) as f64;
            let ends = s.at(place.floor()).zip(s.at(place.ceil()));
            ends.map_or(f64::NAN, |(lo, hi)| lo + (hi - lo) * (place - place.floor()))
        }
        _ => fallback,
    }
}

/// A colour between the two or three of a scale.
fn color_scale(rule: &CfRule, s: &Stats, value: f64) -> Option<CfLook> {
    let at = |i: usize, fallback| threshold(rule.thresholds.get(i), s, fallback);
    let (low, mid, high) = (at(0, s.min()), at(1, s.max()), at(2, s.max()));
    // Outside the thresholds the end colours stay
    let blend = |a: f64, b: f64, x: f64, from: &str, to: &str| {
        let place = if a == b { 1.0 } else { (x - a) / (b - a) };
        // `$SRC` gives a colour of NaNs for a threshold that is no number, which no painter can use
        place.is_finite().then(|| CfLook { scale_fill: Some(mix(from, to, place)), ..CfLook::default() })
    };
    match rule.colors.as_slice() {
        [first, second, third] => {
            let x = value.max(low).min(high);
            if x <= mid { blend(low, mid, x, first, second) } else { blend(mid, high, x, second, third) }
        }
        [first, second, ..] => blend(low, mid, value.max(low).min(mid), first, second),
        _ => None,
    }
}

/// A bar as long as the value's place between the two thresholds.
fn data_bar(rule: &CfRule, s: &Stats, value: f64) -> CfLook {
    let low = threshold(rule.thresholds.first(), s, s.min());
    let high = threshold(rule.thresholds.get(1), s, s.max());
    // Without a distance between them every bar is full
    let place = (value - low) / (high - low);
    // No length without a usable threshold
    let frac = if high == low { 1.0 } else { place.clamp(0.0, 1.0) };
    let frac = if frac.is_nan() { 0.0 } else { frac };
    let bar = CfBar { frac, color: rule.bar_color.clone(), gradient: true };
    CfLook { bar: Some(bar), hide_value: rule.hide_value.then_some(true), ..CfLook::default() }
}

/// The icon of the highest threshold the value reaches.
fn icon(rule: &CfRule, s: &Stats, value: f64) -> CfLook {
    let count = icon_count(&rule.icon_set);
    let mut index = 0;
    for k in 1..count {
        let stated = usize::try_from(k).ok().and_then(|k| rule.thresholds.get(k));
        // Thresholds not stated split the range evenly, in whole percent
        let share = js::round(f64::from(k) * 100.0 / f64::from(count));
        let even = Threshold { kind: "percent".into(), value: Some(js::number_to_string(share)), gte: true };
        let t = stated.unwrap_or(&even);
        let limit = threshold(Some(t), s, s.min());
        if if t.gte { value >= limit } else { value > limit } {
            index = k;
        }
    }
    // The set may run the other way
    let index = if rule.reverse { count.saturating_sub(1).saturating_sub(index) } else { index };
    let icon = CfIcon { set: rule.icon_set.clone(), index };
    CfLook { icon: Some(icon), hide_value: rule.hide_value.then_some(true), ..CfLook::default() }
}

/// Whether a value is among the first or last ones, by number or by share.
fn ranks(rule: &CfRule, s: &Stats, value: f64) -> bool {
    let count = s.sorted.len() as f64;
    // At least one value counts
    let n = if rule.percent { (count * rule.rank / 100.0).floor().max(1.0) } else { rule.rank };
    // Equal values at the edge all count
    if rule.bottom {
        s.at(n.min(count) - 1.0).is_some_and(|edge| value <= edge)
    } else {
        s.at((count - n).max(0.0)).is_some_and(|edge| value >= edge)
    }
}
