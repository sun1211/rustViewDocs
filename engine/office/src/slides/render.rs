//! One slide as a scene (`$SRC` `slides/render.ts` `renderSlide`): master → layout → slide, decorations underneath,
//! then the slide's own shapes. The shape drawing itself is the shared drawing core.

use vd_contracts::EngineError;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{Child, XNode, attr, kid, kids, path};
use vd_engine_base::scene::Scene;

use super::deck::Deck;
use crate::drawing::{DrawContext, Drawn, GroupMap, Theme, all_desc, background, ph_of};

/// Placeholders of one layout or master used as templates.
const MAX_PLACEHOLDERS: usize = 500;

/// Everything a slide render produces.
#[derive(Debug)]
pub struct SlideRender {
    pub scene: Scene,
    /// Links, text runs, shapes and media of the slide itself; its items are in `scene`.
    pub drawn: Drawn,
    /// Items before this one are master and layout decorations.
    pub first_shape_item: usize,
    /// Animation colours are resolved against it.
    pub theme: Theme,
}

fn is_placeholder(shape: &XNode) -> bool {
    matches!(shape.name.as_str(), "sp" | "pic") && ph_of(shape).is_some()
}

/// The shapes of a layout or master that are not placeholders: logos, bars.
fn decorations(part: &XNode) -> XNode {
    let shapes = kids(path(Some(part), &["cSld", "spTree"]), None);
    let children = shapes.into_iter().filter(|s| !is_placeholder(s)).cloned().map(Child::Element).collect();
    XNode { name: "spTree".to_owned(), attrs: Vec::new(), children }
}

/// The placeholders of a layout or master, which slides inherit from.
fn templates(part: Option<&XNode>) -> Vec<&XNode> {
    all_desc(path(part, &["cSld", "spTree"]), is_placeholder, MAX_PLACEHOLDERS)
}

/// Draws slide `index`.
///
/// # Errors
/// A part the slide needs that is corrupt or over a limit.
pub fn render_slide(
    pkg: &mut OpcPackage,
    deck: &Deck,
    index: usize,
    fonts: &FontDb,
    max_media_bytes: u64,
) -> Result<SlideRender, EngineError> {
    // Slide, layout and master parts, each optional but the slide
    let def = deck.slides.get(index).ok_or_else(|| EngineError::Validation { field: "slide".into() })?;
    let slide = pkg.xml(&def.part)?;
    let layout = match &def.layout {
        Some(part) => pkg.xml(part)?,
        None => None,
    };
    let master = match &def.master {
        Some(part) => pkg.xml(part)?,
        None => None,
    };
    // The master's theme gives colours and fonts; a layout may remap colours
    let theme_part = match &def.master {
        // The background comes from the nearest part that states one
        Some(part) => pkg.rels(part)?.into_iter().find(|r| r.kind == "theme"),
        None => None,
    };
    let theme_xml = match theme_part {
        Some(rel) => pkg.xml(&rel.target)?,
        None => None,
    };
    let mut theme = Theme::parse(theme_xml.as_deref(), kid(master.as_deref(), "clrMap"));
    if let Some(remap) = path(layout.as_deref(), &["clrMapOvr", "overrideClrMapping"]) {
        theme.clr_map.extend(remap.attrs.iter().cloned());
    }
    let ground = [&slide, &layout, &master]
        .into_iter()
        .find_map(|part| background(part.as_deref(), &theme))
        .unwrap_or_else(|| "#ffffff".to_owned());
    // Placeholders are templates for the slide's shapes
    let mut c = DrawContext::new(pkg, &def.part, &theme, fonts);
    c.slide_index = index;
    c.layout_ph = templates(layout.as_deref());
    c.master_ph = templates(master.as_deref());
    c.master_styles = kid(master.as_deref(), "txStyles");
    c.slide_parts = &deck.parts;
    c.max_media_bytes = max_media_bytes;
    // Master and layout decorations go underneath
    let hidden = |part: Option<&XNode>| attr(part, "showMasterSp") == Some("0");
    let master_shown = !hidden(slide.as_deref()) && !hidden(layout.as_deref());
    // The slide's own shapes on top
    let under = [
        (master.as_deref().filter(|_| master_shown), def.master.as_ref()),
        (layout.as_deref().filter(|_| !hidden(slide.as_deref())), def.layout.as_ref()),
    ];
    for (part, name) in under {
        if let (Some(part), Some(name)) = (part, name) {
            c.part.clone_from(name);
            c.draw_tree(Some(&decorations(part)), GroupMap::IDENTITY, 0)?;
        }
    }
    // They are not interactive and not animated: no hit areas, text or shape ids
    c.out.shapes.clear();
    c.out.links.clear();
    c.out.runs.clear();
    c.out.media.clear();
    // Items move into the scene
    c.out.items.iter_mut().for_each(|item| item.shape = None);
    let first_shape_item = c.out.items.len();
    c.part.clone_from(&def.part);
    c.draw_tree(path(slide.as_deref(), &["cSld", "spTree"]), GroupMap::IDENTITY, 0)?;
    let mut drawn = c.out;
    let items = std::mem::take(&mut drawn.items);
    let [width, height] = deck.size;
    let scene = Scene { width, height, background: Some(ground), items };
    Ok(SlideRender { scene, drawn, first_shape_item, theme })
}
