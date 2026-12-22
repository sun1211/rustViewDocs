//! Chart XML to drawing primitives (`$SRC` `chart/chart.ts`): bar and column (clustered, stacked), line, area, pie
//! and doughnut, scatter. Values come from the chart's cached points; live ranges are never evaluated.

use std::f64::consts::PI;
use std::sync::LazyLock;

use vd_contracts::{DrawFont, DrawItem, Drawing, TextAnchor};
use vd_engine_base::color::mix;
use vd_engine_base::fonts::db::heuristic_advance;
use vd_engine_base::js;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, path, text_of};

use crate::drawing::{Theme, color_of};
use crate::sheet::numfmt::{Value, format_value};

/// Points read per series.
pub const MAX_CHART_POINTS: usize = 100_000;
/// Series read per chart group.
const MAX_GROUP_SERIES: usize = 64;
/// Series read per chart, over all groups.
pub const MAX_CHART_SERIES: usize = 256;
/// Primitives one chart may produce.
pub const MAX_CHART_ITEMS: usize = 100_000;
/// Axis ticks: a huge range with a tiny step would not advance at all.
const MAX_TICKS: u32 = 1_000;

/// The Office default theme, for charts without one of their own.
static THEME: LazyLock<Theme> = LazyLock::new(|| Theme::parse(None, None));

/// A drawn chart and its title.
#[derive(Clone, Debug)]
pub struct ChartDrawing {
    pub drawing: Drawing,
    pub title: Option<String>,
}

struct Series {
    name: String,
    cats: Vec<String>,
    vals: Vec<Option<f64>>,
    xs: Vec<Option<f64>>,
    color: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
}

struct Group<'x> {
    kind: Kind,
    horizontal: bool,
    grouping: &'x str,
    series: Vec<Series>,
    marker: bool,
}

fn float(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// Text width estimate for chart labels.
fn measure(text: &str, font: &DrawFont) -> f64 {
    text.chars().fold(0.0, |w, c| w + heuristic_advance(c)) * font.size
}

fn font(size: f64, bold: bool) -> DrawFont {
    DrawFont { family: "Calibri".to_owned(), size, bold, italic: false }
}

/// The cached points of a reference or a literal list: index and text.
fn cache(node: Option<&XNode>) -> Vec<(f64, String)> {
    // A reference keeps a cache beside its formula; literal lists hold points directly
    let list = kid(kid(node, "strRef"), "strCache")
        .or_else(|| kid(kid(node, "numRef"), "numCache"))
        .or_else(|| kid(node, "strLit"))
        .or_else(|| kid(node, "numLit"))
        .or_else(|| kid(node, "strCache"))
        .or_else(|| kid(node, "numCache"));
    // A point without an index takes its position
    kids(list, Some("pt"))
        .into_iter()
        .enumerate()
        .map(|(i, p)| (num_attr(Some(p), "idx").unwrap_or_else(|| float(i)), text_of(kid(Some(p), "v"))))
        .collect()
}

/// The list position a point index names, if it names one.
fn position(idx: f64, len: usize) -> Option<usize> {
    let whole = idx >= 0.0 && idx.fract() == 0.0 && idx < float(len);
    whole.then(|| usize::try_from(js::to_u32(idx)).ok()).flatten()
}

/// The numbers of a list; missing points stay empty.
fn numbers(node: Option<&XNode>) -> Vec<Option<f64>> {
    let list = kid(kid(node, "numRef"), "numCache").or_else(|| kid(node, "numLit"));
    // The point count is stated by the file, so it is capped before allocating
    let count = num_attr(kid(list, "ptCount"), "val").unwrap_or(0.0).clamp(0.0, float(MAX_CHART_POINTS));
    let mut out = vec![None; usize::try_from(js::to_u32(count)).unwrap_or(0)];
    let len = out.len();
    // Only finite numbers at a stated position are kept; the rest stay gaps
    for (idx, text) in cache(node) {
        let x = js::to_number(&text);
        if let Some(slot) = position(idx, len).and_then(|i| out.get_mut(i))
            && x.is_finite()
        {
            *slot = Some(x);
        }
    }
    out
}

fn read_series(group: &XNode, kind: Kind, budget: &mut usize) -> Vec<Series> {
    // The group and the chart each cap their series
    let take = (*budget).min(MAX_GROUP_SERIES);
    let out: Vec<Series> = kids(Some(group), Some("ser"))
        .into_iter()
        .take(take)
        .map(|s| {
            let s = Some(s);
            // The name is the first cached point of the series text
            let name = cache(kid(s, "tx")).into_iter().next().map(|(_, v)| v).unwrap_or_default();
            let sp_pr = kid(s, "spPr");
            let line = kid(sp_pr, "ln");
            // A colour stated straight on the shape or line, else the solid fill's
            let direct = color_of(sp_pr.filter(|_| kid(sp_pr, "solidFill").is_some()), &THEME, None)
                .or_else(|| color_of(line, &THEME, None));
            let color = match kid(sp_pr, "solidFill") {
                Some(fill) => color_of(Some(fill), &THEME, None),
                None => direct,
            };
            if kind == Kind::Scatter {
                let (xs, vals) = (numbers(kid(s, "xVal")), numbers(kid(s, "yVal")));
                return Series { name, cats: Vec::new(), vals, xs, color };
            }
            let vals = numbers(kid(s, "val"));
            // Category labels line up with the values by point index
            let mut cats = vec![String::new(); vals.len()];
            let len = cats.len();
            for (idx, text) in cache(kid(s, "cat")) {
                if let Some(slot) = position(idx, len).and_then(|i| cats.get_mut(i)) {
                    *slot = text;
                }
            }
            Series { name, cats, vals, xs: Vec::new(), color }
        })
        .collect();
    *budget = budget.saturating_sub(out.len());
    out
}

fn read_groups(plot: Option<&XNode>) -> Vec<Group<'_>> {
    let mut budget = MAX_CHART_SERIES;
    let mut groups = Vec::new();
    // Several groups make a combination chart
    for n in kids(plot, None) {
        let val = |name: &str| attr(kid(Some(n), name), "val");
        // Other plot-area children (axes, layout) are not groups
        let (kind, grouping) = match n.name.as_str() {
            "barChart" | "bar3DChart" => (Kind::Bar, val("grouping").unwrap_or("clustered")),
            "lineChart" | "line3DChart" => (Kind::Line, val("grouping").unwrap_or("standard")),
            "areaChart" | "area3DChart" => (Kind::Area, val("grouping").unwrap_or("standard")),
            "pieChart" | "pie3DChart" | "ofPieChart" => (Kind::Pie, ""),
            "doughnutChart" => (Kind::Doughnut, ""),
            "scatterChart" | "bubbleChart" => (Kind::Scatter, val("scatterStyle").unwrap_or("")),
            _ => continue,
        };
        // Lines show markers unless the group turns them off
        groups.push(Group {
            kind,
            horizontal: kind == Kind::Bar && val("barDir") == Some("bar"),
            grouping,
            series: read_series(n, kind, &mut budget),
            marker: kind == Kind::Line && val("marker") != Some("0"),
        });
    }
    groups
}

/// A "nice" axis: steps of 1, 2, 5 or 10 times a power of ten.
struct Scale {
    lo: f64,
    hi: f64,
    step: f64,
}

fn nice_scale(min: f64, max: f64) -> Scale {
    #[expect(clippy::float_cmp, reason = "an empty range is exactly equal ends")]
    let max = if min == max { min + 1.0 } else { max };
    // About five steps, rounded up to the next 1, 2, 5 or 10
    let raw = (max - min) / 5.0;
    // The power of ten below the raw step
    let magnitude = js::pow(10.0, js::log10(raw).floor());
    let norm = raw / magnitude;
    let step = magnitude
        * if norm < 1.5 {
            1.0
        } else if norm < 3.0 {
            2.0
        } else if norm < 7.0 {
            5.0
        } else {
            10.0
        };
    // The ends snap outwards to whole steps
    Scale { lo: (min / step).floor() * step, hi: (max / step).ceil() * step, step }
}

impl Scale {
    fn ticks(&self) -> impl Iterator<Item = f64> {
        // Half a step of slack keeps the last tick despite rounding
        let (end, step) = (self.hi + self.step / 2.0, self.step);
        std::iter::successors(Some(self.lo), move |v| Some(v + step))
            .take_while(move |&v| v <= end)
            .take(usize::try_from(MAX_TICKS).unwrap_or(0))
    }
}

/// The primitives under construction.
#[derive(Default)]
struct Out(Vec<DrawItem>);

impl Out {
    fn push(&mut self, item: DrawItem) {
        if self.0.len() < MAX_CHART_ITEMS {
            self.0.push(item);
        }
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: &str, radius: Option<f64>) {
        let fill = Some(fill.to_owned());
        self.push(DrawItem::Rect { x, y, w, h, fill, stroke: None, stroke_width: None, radius, dash: false, xf: None });
    }

    fn line(&mut self, from: (f64, f64), to: (f64, f64), color: &str, width: f64) {
        let color = color.to_owned();
        self.push(DrawItem::Line { x1: from.0, y1: from.1, x2: to.0, y2: to.1, color, width, dash: false });
    }

    fn path(&mut self, d: String, fill: Option<String>, stroke: &str, width: f64) {
        let stroke = Some(stroke.to_owned());
        self.push(DrawItem::Path { d, fill, stroke, stroke_width: Some(width), dash: false, xf: None });
    }

    fn text(&mut self, at: (f64, f64), text: &str, font: DrawFont, color: &str, width: f64, anchor: TextAnchor) {
        let (text, color) = (text.to_owned(), color.to_owned());
        self.push(DrawItem::Text { x: at.0, y: at.1, text, font, color, width, anchor });
    }
}

/// The palette colour of a series or slice, lightened once the six accents are used up.
fn palette(i: usize, lighten: f64) -> String {
    // Six accents in order, then the same six mixed with white
    let names = ["accent1", "accent2", "accent3", "accent4", "accent5", "accent6"];
    let name = names.get(i.checked_rem(names.len()).unwrap_or(0)).copied().unwrap_or("accent1");
    let color = THEME.colors.get(name).cloned().unwrap_or_default();
    if i < names.len() { color } else { mix(&color, "#ffffff", lighten) }
}

/// The plot area as the title and legend leave it.
struct Area {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

struct Entry {
    name: String,
    color: String,
}

fn legend(out: &mut Out, at: &str, entries: &[Entry], area: &mut Area, height: f64) {
    let label = font(10.0, false);
    // A legend above or below flows left to right until the width runs out
    if at == "b" || at == "t" {
        let mut x = area.left + 8.0;
        let y = if at == "b" { height - 14.0 } else { area.top + 10.0 };
        for e in entries {
            // Entries that would not fit are left out
            let width = measure(&e.name, &label);
            if x + width + 24.0 > area.right {
                break;
            }
            out.rect(x, y - 8.0, 9.0, 9.0, &e.color, None);
            out.text((x + 13.0, y), &e.name, label.clone(), "#404040", width, TextAnchor::Start);
            x += width + 26.0;
        }
        if at == "b" {
            area.bottom -= 22.0;
        } else {
            area.top += 20.0;
        }
        return;
    }
    // Else a column on the right, as wide as the longest label
    let longest = entries.iter().map(|e| measure(&e.name, &label)).fold(f64::NEG_INFINITY, f64::max);
    let width = (longest + 28.0).min(140.0);
    // Rows that would pass the plot bottom are left out
    let mut y = area.top + 16.0;
    for e in entries {
        if y > area.bottom {
            break;
        }
        out.rect(area.right - width + 4.0, y - 8.0, 9.0, 9.0, &e.color, None);
        let at = (area.right - width + 17.0, y);
        out.text(at, &e.name, label.clone(), "#404040", measure(&e.name, &label), TextAnchor::Start);
        y += 16.0;
    }
    area.right -= width + 4.0;
}

/// Pie and doughnut slices, clockwise from 12 o'clock.
fn pie(out: &mut Out, series: &Series, hole: f64, area: &Area) {
    // Negative and missing values take no slice
    let vals: Vec<f64> = series.vals.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
    let total = vals.iter().fold(0.0, |a, b| a + b);
    let total = if total == 0.0 || total.is_nan() { 1.0 } else { total };
    // The circle fits the smaller side of the plot area
    let cx = (area.left + area.right) / 2.0;
    let cy = (area.top + area.bottom) / 2.0;
    let r = ((area.right - area.left).min(area.bottom - area.top) / 2.0 - 6.0).max(10.0);
    let inner = r * hole;
    let n = js::number_to_string;
    let two = |v: f64| n(js::round(v * 100.0) / 100.0);
    let mut start = -PI / 2.0;
    for (i, &v) in vals.iter().enumerate() {
        let end_angle = start + (v / total) * PI * 2.0;
        let point =
            |radius: f64, a: f64| format!("{} {}", two(cx + radius * js::cos(a)), two(cy + radius * js::sin(a)));
        // The long way round for more than half the circle
        let large = u8::from(end_angle - start > PI);
        if v > 0.0 {
            // A whole circle would have no length: stop just short of it
            let end = if v / total > 0.9999 { start + PI * 2.0 - 0.0001 } else { end_angle };
            // A doughnut slice goes out along the rim and back along the hole
            let d = if inner != 0.0 {
                format!(
                    "M{} A{r_} {r_} 0 {large} 1 {} L{} A{i_} {i_} 0 {large} 0 {} Z",
                    point(r, start),
                    point(r, end),
                    point(inner, end),
                    point(inner, start),
                    r_ = n(r),
                    i_ = n(inner),
                )
            } else {
                format!(
                    "M{} {} L{} A{r_} {r_} 0 {large} 1 {} Z",
                    two(cx),
                    two(cy),
                    point(r, start),
                    point(r, end),
                    r_ = n(r),
                )
            };
            out.path(d, Some(palette(i, 0.4)), "#ffffff", 1.0);
        }
        start = end_angle;
    }
}

/// The value axis: its scale and the plot rectangle.
struct Frame {
    scale: Scale,
    horizontal: bool,
    px0: f64,
    px1: f64,
    py0: f64,
    py1: f64,
}

impl Frame {
    fn width(&self) -> f64 {
        (self.px1 - self.px0).max(10.0)
    }

    fn height(&self) -> f64 {
        (self.py1 - self.py0).max(10.0)
    }

    /// The position of a value along the value axis.
    fn at(&self, v: f64) -> f64 {
        let share = (v - self.scale.lo) / (self.scale.hi - self.scale.lo);
        if self.horizontal { self.px0 + share * self.width() } else { self.py1 - share * self.height() }
    }

    /// The category axis: zero, or the lowest tick when every value is positive.
    fn zero(&self) -> f64 {
        self.at(self.scale.lo.max(0.0).min(self.scale.hi))
    }
}

/// The smallest and largest value the axis must hold.
fn value_range(groups: &[Group<'_>], categories: usize) -> (f64, f64) {
    let Some(first) = groups.first() else { return (0.0, 0.0) };
    // Without stacking the axis holds every value and zero
    let all = || groups.iter().flat_map(|g| g.series.iter()).flat_map(|s| s.vals.iter().flatten().copied());
    // Scatter sizes this axis from its y values
    if first.kind == Kind::Scatter {
        return (all().fold(0.0, f64::min), all().fold(1.0, f64::max));
    }
    let percent = first.grouping == "percentStacked";
    if first.grouping != "stacked" && !percent {
        return (all().fold(0.0, f64::min), all().fold(0.0, f64::max));
    }
    // Stacked bars need the sum of each category
    let (mut low, mut high) = (0.0_f64, 0.0_f64);
    for i in 0..categories {
        let (mut pos, mut neg) = (0.0, 0.0);
        for s in &first.series {
            let v = s.vals.get(i).copied().flatten().unwrap_or(0.0);
            if v >= 0.0 {
                pos += v;
            } else {
                neg += v;
            }
        }
        high = high.max(if percent { 1.0 } else { pos });
        low = low.min(if percent { 0.0 } else { neg });
    }
    (low, high)
}

/// Draws the gridlines, tick labels and category axis.
fn axes(out: &mut Out, plot: Option<&XNode>, groups: &[Group<'_>], categories: usize, area: &Area) -> Frame {
    let first = groups.first();
    let horizontal = first.is_some_and(|g| g.horizontal);
    let percent = first.is_some_and(|g| g.grouping == "percentStacked");
    let (low, high) = value_range(groups, categories);
    let value_axis = kid(plot, "valAx");
    let scaling = kid(value_axis, "scaling");
    let user = |name: &str| num_attr(kid(scaling, name), "val");
    // The file may fix either end of the axis
    let top = user("max").unwrap_or(if high == 0.0 && low == 0.0 { 1.0 } else { high });
    let scale = nice_scale(user("min").unwrap_or(low), top);
    // Tick labels use the axis' number format
    let code = attr(kid(value_axis, "numFmt"), "formatCode").unwrap_or("General");
    let code = match code {
        _ if percent => "0%",
        "" => "General",
        other => other,
    };
    // Ticks and their widths are formatted the same way
    let label = |v: f64| format_value(Value::Number(v), code).text;
    let tick = font(9.0, false);
    // Room is left for the wider of the two end labels
    let widest = measure(&label(scale.lo), &tick).max(measure(&label(scale.hi), &tick)) + 8.0;
    let frame = Frame {
        horizontal,
        px0: area.left + if horizontal { 8.0 } else { widest },
        px1: area.right - 10.0,
        py0: area.top + 6.0,
        py1: area.bottom - if horizontal { 18.0 } else { 22.0 },
        scale,
    };
    // One gridline and label per tick, turned for horizontal bars
    for v in frame.scale.ticks() {
        let p = frame.at(v);
        let text = label(v);
        let width = measure(&text, &tick);
        if horizontal {
            out.line((p, frame.py0), (p, frame.py1), "#e0e0e0", 0.5);
            out.text((p, frame.py1 + 12.0), &text, tick.clone(), "#595959", width, TextAnchor::Middle);
        } else {
            out.line((frame.px0, p), (frame.px1, p), "#e0e0e0", 0.5);
            out.text((frame.px0 - 4.0, p + 3.0), &text, tick.clone(), "#595959", width, TextAnchor::End);
        }
    }
    // The category axis crosses at zero when zero is in range
    let zero = frame.zero();
    if horizontal {
        out.line((zero, frame.py0), (zero, frame.py1), "#808080", 0.75);
    } else {
        out.line((frame.px0, zero), (frame.px1, zero), "#808080", 0.75);
    }
    frame
}

/// Scatter points, joined when the style says so, over their own x axis.
fn scatter(out: &mut Out, group: &Group<'_>, series: &[&Series], colors: &[String], frame: &Frame) {
    // The x axis has its own scale, starting no higher than zero
    let xs_all = || series.iter().flat_map(|s| s.xs.iter().flatten().copied());
    let xs = nice_scale(xs_all().fold(0.0, f64::min), xs_all().fold(1.0, f64::max));
    let x_at = |v: f64| frame.px0 + ((v - xs.lo) / (xs.hi - xs.lo)) * frame.width();
    // Tick labels are rounded to three decimals
    for v in xs.ticks() {
        let text = js::number_to_string(js::round(v * 1000.0) / 1000.0);
        out.text((x_at(v), frame.py1 + 14.0), &text, font(9.0, false), "#595959", 10.0, TextAnchor::Middle);
    }
    // A point needs both coordinates
    for (s, color) in series.iter().zip(colors) {
        let points: Vec<(f64, f64)> =
            s.vals.iter().enumerate().filter_map(|(i, y)| Some((s.xs.get(i).copied().flatten()?, (*y)?))).collect();
        // The join is drawn under the markers
        if group.grouping.contains("line") && points.len() > 1 {
            let d: Vec<String> = points
                .iter()
                .enumerate()
                .map(|(i, &(x, y))| {
                    let pen = if i == 0 { "M" } else { "L" };
                    format!("{pen}{} {}", js::to_fixed(x_at(x), 2), js::to_fixed(frame.at(y), 2))
                })
                .collect();
            out.path(d.join(" "), None, color, 1.75);
        }
        for (x, y) in points {
            out.rect(x_at(x) - 3.0, frame.at(y) - 3.0, 6.0, 6.0, color, Some(3.0));
        }
    }
}

/// Equal bands along the category axis.
struct Bands {
    band: f64,
    count: usize,
}

impl Bands {
    fn start(&self, frame: &Frame, i: usize) -> f64 {
        // Horizontal categories run from the bottom up
        if frame.horizontal {
            frame.py0 + self.band * (float(self.count) - 1.0 - float(i))
        } else {
            frame.px0 + self.band * float(i)
        }
    }
}

fn category_labels(out: &mut Out, cats: &[String], bands: &Bands, frame: &Frame) {
    let tick = font(9.0, false);
    // Labels that would overlap are skipped
    let widest = cats.iter().map(|c| measure(c, &tick)).fold(1.0, f64::max);
    let skip = (widest / bands.band.max(1.0)).ceil().max(1.0);
    // Under the axis, or to its left for horizontal bars
    for (i, c) in cats.iter().enumerate() {
        if float(i) % skip != 0.0 {
            continue;
        }
        let width = measure(c, &tick);
        // Centred in its band
        let start = bands.start(frame, i);
        if frame.horizontal {
            let at = (frame.px0 - 4.0, start + bands.band / 2.0 + 3.0);
            out.text(at, c, tick.clone(), "#595959", width, TextAnchor::End);
        } else {
            let at = (start + bands.band / 2.0, frame.py1 + 14.0);
            out.text(at, c, tick.clone(), "#595959", width, TextAnchor::Middle);
        }
    }
}

/// Clustered bars sit side by side; stacked ones pile up in one bar.
fn bars(out: &mut Out, group: &Group<'_>, colors: &[String], gap: f64, bands: &Bands, frame: &Frame, percent: bool) {
    // The gap is a multiple of one bar width
    let n = float(group.series.len());
    let stack = group.grouping == "stacked" || group.grouping == "percentStacked";
    let width = if stack { bands.band / (1.0 + gap) } else { bands.band / (n + gap) };
    for i in 0..bands.count {
        if out.0.len() >= MAX_CHART_ITEMS {
            break;
        }
        let (mut pos, mut neg) = (0.0, 0.0);
        let value = |s: &Series| s.vals.get(i).copied().flatten();
        // 100% stacked: each category is normalised to its total
        let total = if percent {
            let sum = group.series.iter().fold(0.0, |a, s| a + value(s).unwrap_or(0.0).abs());
            if sum == 0.0 || sum.is_nan() { 1.0 } else { sum }
        } else {
            1.0
        };
        // A missing value leaves its slot empty
        for (si, (s, color)) in group.series.iter().zip(colors).enumerate() {
            let Some(raw) = value(s) else { continue };
            let v = if percent { raw / total } else { raw };
            // Positive and negative values stack away from zero
            let from = match () {
                () if !stack => 0.0,
                () if v >= 0.0 => pos,
                () => neg,
            };
            let to = from + v;
            if stack && v >= 0.0 {
                pos = to;
            } else if stack {
                neg = to;
            }
            let (a, b) = (frame.at(from), frame.at(to));
            // Stacked bars sit centred, clustered ones side by side
            let offset =
                if stack { (bands.band - width) / 2.0 } else { (bands.band - width * n) / 2.0 + width * float(si) };
            let start = bands.start(frame, i) + offset;
            if frame.horizontal {
                out.rect(a.min(b), start, (b - a).abs(), width, color, None);
            } else {
                out.rect(start, a.min(b), width, (b - a).abs(), color, None);
            }
        }
    }
}

/// Lines and areas through the category centres; a missing value breaks a line.
fn lines(out: &mut Out, group: &Group<'_>, colors: &[String], bands: &Bands, frame: &Frame) {
    let n = js::number_to_string;
    let zero = frame.zero();
    // Each series is one path over the band centres
    for (s, color) in group.series.iter().zip(colors) {
        let points: Vec<Option<(f64, f64)>> = s
            .vals
            .iter()
            .enumerate()
            .map(|(i, v)| v.map(|v| (frame.px0 + bands.band * float(i) + bands.band / 2.0, frame.at(v))))
            .collect();
        let fixed = |(x, y): (f64, f64)| format!("{} {}", js::to_fixed(x, 2), js::to_fixed(y, 2));
        if group.kind == Kind::Area {
            // Filled down to the axis, semi-transparent so that overlaps stay visible
            let real: Vec<(f64, f64)> = points.iter().flatten().copied().collect();
            if let (Some(&(first, _)), Some(&(last, _)), true) = (real.first(), real.last(), real.len() > 1) {
                let through: Vec<String> = real.iter().map(|&p| format!("L{}", fixed(p))).collect();
                let d = format!("M{} {} {} L{} {} Z", n(first), n(zero), through.join(" "), n(last), n(zero));
                out.path(d, Some(format!("{color}99")), color, 1.0);
            }
            continue;
        }
        // The pen is lifted over a gap so that it is not bridged
        let (mut d, mut pen) = (String::new(), false);
        for point in &points {
            let Some(p) = *point else {
                pen = false;
                continue;
            };
            d.push_str(&format!("{}{} ", if pen { "L" } else { "M" }, fixed(p)));
            pen = true;
        }
        // A series with no values draws nothing
        if !d.is_empty() {
            out.path(d.trim().to_owned(), None, color, 2.0);
        }
        // Markers sit on the points that exist
        if group.marker {
            for &(x, y) in points.iter().flatten() {
                out.rect(x - 2.5, y - 2.5, 5.0, 5.0, color, Some(2.5));
            }
        }
    }
}

/// Renders a chart part (`c:chartSpace`) to drawing primitives at `w` × `h`.
#[must_use]
pub fn chart_drawing(chart_space: &XNode, w: f64, h: f64) -> ChartDrawing {
    // White background with a light border
    let chart = kid(Some(chart_space), "chart");
    let plot = kid(chart, "plotArea");
    let mut out = Out::default();
    out.push(DrawItem::Rect {
        x: 0.0,
        y: 0.0,
        w,
        h,
        fill: Some("#ffffff".to_owned()),
        stroke: Some("#d9d9d9".to_owned()),
        stroke_width: Some(0.75),
        radius: None,
        dash: false,
        xf: None,
    });
    // Groups are read before the title so that both see the whole chart
    let groups = read_groups(plot);
    // The title is the text of its rich paragraphs
    let title_parts: Vec<String> =
        kids(path(kid(chart, "title"), &["tx", "rich"]), Some("p")).iter().map(|p| text_of(Some(p))).collect();
    let title = Some(title_parts.join(" ").trim().to_owned()).filter(|t| !t.is_empty());
    let mut area = Area { left: 8.0, top: 8.0, right: w - 8.0, bottom: h - 8.0 };
    // A deleted automatic title keeps its name but takes no room
    if let Some(title) = &title
        && attr(kid(chart, "autoTitleDeleted"), "val") != Some("1")
    {
        let bold = font(14.0, true);
        let width = measure(title, &bold);
        out.text((w / 2.0, 22.0), title, bold, "#404040", width, TextAnchor::Middle);
        area.top = 34.0;
    }
    plot_groups(&mut out, chart, plot, &groups, &mut area, (w, h));
    ChartDrawing { drawing: Drawing { width: w, height: h, items: out.0 }, title }
}

/// The legend and the series of every group.
fn plot_groups(
    out: &mut Out,
    chart: Option<&XNode>,
    plot: Option<&XNode>,
    groups: &[Group<'_>],
    area: &mut Area,
    (w, h): (f64, f64),
) {
    let all: Vec<&Series> = groups.iter().flat_map(|g| g.series.iter()).collect();
    let Some(first) = groups.first().filter(|_| !all.is_empty()) else {
        // An unsupported chart type is labelled, not left blank
        let (text, small) = ("Chart type not drawn", font(11.0, false));
        let width = measure(text, &small);
        out.text((w / 2.0, h / 2.0), text, small, "#808080", width, TextAnchor::Middle);
        return;
    };
    // A series' own colour, else the palette
    let colors: Vec<String> =
        all.iter().enumerate().map(|(i, s)| s.color.clone().unwrap_or_else(|| palette(i, 0.35))).collect();
    // The legend takes its side of the plot before the axes are sized
    let position = attr(path(chart, &["legend", "legendPos"]), "val").or_else(|| kid(chart, "legend").map(|_| "r"));
    let pie_like = matches!(first.kind, Kind::Pie | Kind::Doughnut);
    // A pie's legend names its slices, other legends their series
    let entries: Vec<Entry> = if pie_like {
        let cats = first.series.first().map(|s| s.cats.as_slice()).unwrap_or_default();
        cats.iter().enumerate().map(|(i, c)| Entry { name: c.clone(), color: palette(i, 0.4) }).collect()
    } else {
        all.iter()
            .zip(&colors)
            .enumerate()
            .map(|(i, (s, color))| {
                let name = if s.name.is_empty() { format!("Series {}", i.saturating_add(1)) } else { s.name.clone() };
                Entry { name, color: color.clone() }
            })
            .collect()
    };
    if let Some(position) = position.filter(|p| !p.is_empty())
        && !entries.is_empty()
    {
        legend(out, position, &entries, area, h);
    }
    if pie_like {
        if let Some(series) = first.series.first() {
            // The doughnut hole is a percentage of the radius
            let hole = if first.kind == Kind::Doughnut {
                num_attr(kid(kids(plot, Some("doughnutChart")).first().copied(), "holeSize"), "val").unwrap_or(50.0)
                    / 100.0
            } else {
                0.0
            };
            pie(out, series, hole, area);
        }
        return;
    }
    // Scatter has no categories
    let count = if first.kind == Kind::Scatter { 0 } else { all.iter().map(|s| s.vals.len()).max().unwrap_or(0) };
    let count = count.max(1);
    let frame = axes(out, plot, groups, count, area);
    if first.kind == Kind::Scatter {
        scatter(out, first, &all, &colors, &frame);
        return;
    }
    // Category labels from the first series that has any, else 1..N
    let cats = all
        .iter()
        .find(|s| s.cats.iter().any(|c| !c.is_empty()))
        .map_or_else(|| (1..=count).map(|i| i.to_string()).collect(), |s| s.cats.clone());
    // Categories share the axis equally
    let span = if frame.horizontal { frame.height() } else { frame.width() };
    let bands = Bands { band: span / float(count), count };
    category_labels(out, &cats, &bands, &frame);
    let percent = first.grouping == "percentStacked";
    // Combination charts continue the colour sequence
    let mut used = 0usize;
    for group in groups {
        let own = colors.get(used..).unwrap_or_default();
        match group.kind {
            Kind::Bar => {
                let element = kids(plot, None).into_iter().find(|k| k.name.starts_with("bar"));
                let gap = num_attr(kid(element, "gapWidth"), "val").unwrap_or(150.0) / 100.0;
                bars(out, group, own, gap, &bands, &frame, percent);
            }
            Kind::Line | Kind::Area => lines(out, group, own, &bands, &frame),
            _ => {}
        }
        used = used.saturating_add(group.series.len());
    }
}
