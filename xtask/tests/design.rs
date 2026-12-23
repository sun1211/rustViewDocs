//! The design sheet (card P5-03): which rows it has and what stands in them.
#![allow(clippy::unwrap_used)]

use xtask::design::{components, png_height, sheet, single_view};

/// A design file with one component.
const DESIGN: &str = "<div class=\"stage\" id=\"m-TopBar\"></div>";

#[test]
fn every_component_has_a_light_and_a_dark_row() {
    let files = ["TopBar-light.png", "TopBar-dark.png", "Palette-light.png", "design.html"].map(str::to_owned);
    let names = components(&files);
    assert_eq!(names, ["Palette", "TopBar"]);
    // Every picture is 60 px high here
    let html = sheet(DESIGN, &names, |_| 60);
    // The live part of the design next to the picture, in the same theme
    for theme in ["light", "dark"] {
        assert!(html.contains(&format!("src=\"design.html#TopBar/{theme}\" style=\"height:60px\"")));
        assert!(html.contains(&format!("src=\"TopBar-{theme}.png\"")));
        assert!(html.contains(&format!("<td>Palette<br>{theme}</td><td>not in the design file</td>")));
    }
    assert_eq!(html.matches("<tr><td>").count(), 4);
}

#[test]
fn the_copy_of_the_design_keeps_all_of_it() {
    let copy = single_view(DESIGN);
    assert!(copy.starts_with(DESIGN) && copy.contains("data-theme"));
}

#[test]
fn the_height_is_read_from_the_head_of_a_png() {
    let mut png = vec![0; 24];
    png[19] = 9;
    png[22] = 1;
    png[23] = 4;
    assert_eq!(png_height(&png), Some(260));
    // Cut short
    assert_eq!(png_height(&png[..23]), None);
}
