//! Charts and number formats on empty, broken and oversized input.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used, clippy::panic)]

use vd_contracts::DrawItem;
use vd_engine_base::package::xml::{XNode, XmlLimits, parse_xml};
use vd_engine_office::chart::{MAX_CHART_ITEMS, MAX_CHART_POINTS, MAX_CHART_SERIES, chart_drawing};
use vd_engine_office::sheet::numfmt::{Value, format_value};

fn xml(source: &str) -> XNode {
    parse_xml(source, XmlLimits::default()).unwrap()
}

fn space(plot: &str) -> XNode {
    xml(&format!("<chartSpace><chart><plotArea>{plot}</plotArea></chart></chartSpace>"))
}

fn values(count: usize, points: &str) -> String {
    format!("<val><numRef><numCache><ptCount val=\"{count}\"/>{points}</numCache></numRef></val>")
}

fn point(i: usize, v: &str) -> String {
    format!("<pt idx=\"{i}\"><v>{v}</v></pt>")
}

/// The boxes drawn over the white background.
fn boxes(items: &[DrawItem]) -> usize {
    items.iter().skip(1).filter(|i| matches!(i, DrawItem::Rect { .. })).count()
}

#[test]
fn chart_without_series_says_that_it_is_not_drawn() {
    // No group, an empty group, and a kind that is not drawn
    for plot in ["", "<barChart/>", "<radarChart><ser/></radarChart>"] {
        let chart = chart_drawing(&space(plot), 200.0, 100.0);
        // The label takes the place of the plot
        let said = chart
            .drawing
            .items
            .iter()
            .any(|i| matches!(i, DrawItem::Text { text, .. } if text == "Chart type not drawn"));
        assert!(said, "{plot}: {:?}", chart.drawing.items);
    }
}

#[test]
fn chart_leaves_values_that_are_not_numbers_as_gaps() {
    let points = [point(0, "1"), point(1, "NaN"), point(2, "abc"), point(3, "2"), point(9, "7")].concat();
    let plot = format!("<barChart><ser>{}</ser></barChart>", values(4, &points));
    let chart = chart_drawing(&space(&plot), 200.0, 100.0);
    // One bar for each finite value inside the stated count
    assert_eq!(boxes(&chart.drawing.items), 2);
}

#[test]
fn chart_stops_at_its_point_series_and_item_limits() {
    // A count past the limit is cut, so the point after it is never read
    let points = [point(0, "1"), point(MAX_CHART_POINTS, "1")].concat();
    let plot = format!("<barChart><ser>{}</ser></barChart>", values(MAX_CHART_POINTS * 1000, &points));
    let chart = chart_drawing(&space(&plot), 200.0, 100.0);
    assert_eq!(boxes(&chart.drawing.items), 1);
    assert!(chart.drawing.items.len() <= MAX_CHART_ITEMS);
    // Many groups of many series
    let series = format!("<ser>{}</ser>", values(1, &point(0, "1")));
    let plot = format!("<barChart>{}</barChart>", series.repeat(64)).repeat(10);
    let chart = chart_drawing(&space(&plot), 200.0, 100.0);
    assert_eq!(boxes(&chart.drawing.items), MAX_CHART_SERIES);
}

#[test]
fn chart_axis_with_ends_too_close_to_step_between_still_finishes() {
    // The step is below the spacing of doubles here: adding it changes nothing
    let plot = format!(
        "<barChart><ser>{}</ser></barChart><valAx><scaling><min val=\"1e20\"/><max val=\"1.0000000000001e20\"/></scaling></valAx>",
        values(1, &point(0, "1"))
    );
    let chart = chart_drawing(&space(&plot), 200.0, 100.0);
    assert!(chart.drawing.items.len() < 3_000);
}

#[test]
fn chart_number_formats_bound_a_hostile_fraction() {
    // Nine denominator digits would mean a billion tries
    let started = std::time::Instant::now();
    let out = format_value(Value::Number(std::f64::consts::PI), "# ?????????/?????????");
    assert!(out.text.starts_with("3 "), "{out:?}");
    assert!(started.elapsed().as_secs() < 5);
}
