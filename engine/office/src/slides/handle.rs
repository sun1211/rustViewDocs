//! `SlidesHandle` (`$SRC` `slides/handle.ts`): bitmaps per click step, links, text layer, hit test, media, find,
//! outline and the show controller.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use vd_contracts::{
    Bitmap, CancelToken, DocumentInfo, DocumentKind, EngineError, FindHit, FindOptions, HandleBase, Hit, LinkRegion,
    MediaItem, OutlineItem, OutlineKind, OutlineTarget, PointPt, RectPt, ShowStartOptions, ShowStep, SizePt, SlideInfo,
    SlideRenderRequest, SlideShow, SlidesHandle, TextRun, Warning, WarningCode,
};
use vd_doc_rules::find::{find_in_text, normalize_query};
use vd_doc_rules::outline::{FlatHeading, build_outline_tree};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::opc::{Media, OpcPackage};
use vd_engine_base::scene::{BoxPt, ImageCache, RenderError, RenderOptions, Scene, ShapeState, rasterise_scene};

use super::anim::shape_states;
use super::deck::{Deck, add_warning, read_pptx};
use super::morph::morph_scene;
use super::render::{SlideRender, draw_slide};
use super::transition::composite_transition;
use crate::drawing::color_of;
use crate::word::handle::units;

/// Rendered slide scenes kept; the oldest goes first.
const MAX_CACHED: usize = 64;

/// What a handle shares with its engine.
pub struct SlidesDeps {
    pub fonts: Arc<FontDb>,
    pub images: ImageCache,
    pub max_media_bytes: u64,
    pub max_search_results: u32,
    pub encrypted: bool,
}

/// The package of an open deck, so the engine can drop the media it keeps.
pub type SharedPackage = Arc<Mutex<OpcPackage>>;

/// What rendering adds to: the scenes and what was skipped or asked for on the way.
struct Rendered {
    scenes: VecDeque<(usize, Arc<SlideRender>)>,
    warnings: Vec<(WarningCode, u32)>,
    fonts: Vec<String>,
}

/// The two bitmaps of the transition in progress. Only their mix changes with time, so they are drawn once.
struct Pair {
    previous: usize,
    slide: usize,
    scale: f64,
    from: Bitmap,
    to: Bitmap,
}

/// Where the show is.
#[derive(Default)]
struct Show {
    order: Vec<usize>,
    position: usize,
    click: u32,
    current: Option<ShowStep>,
    repeat: bool,
    previous: Option<usize>,
}

struct Handle {
    deck: Deck,
    package: SharedPackage,
    deps: SlidesDeps,
    /// The engine's fonts, with this deck's embedded ones in front.
    fonts: Arc<FontDb>,
    info: DocumentInfo,
    rendered: Mutex<Rendered>,
    show: Show,
    pair: Mutex<Option<Pair>>,
}

/// An open deck: the handle, and a weak hold on the pictures its package keeps.
pub type Opened = (Box<dyn SlidesHandle>, Weak<Media>);

/// Reads a `.pptx` package and opens a handle over it; also returns a weak hold on its kept pictures.
///
/// # Errors
/// A presentation that cannot be read.
pub fn open_slides(package: OpcPackage, deps: SlidesDeps) -> Result<Opened, EngineError> {
    // Boxed here: the engine only knows the trait
    let (handle, held) = build(package, deps)?;
    Ok((Box::new(handle), held))
}

fn build(mut package: OpcPackage, deps: SlidesDeps) -> Result<(Handle, Weak<Media>), EngineError> {
    // Embedded fonts are seen by this deck only
    let deck = read_pptx(&mut package)?;
    let fonts = if deck.embedded_fonts.is_empty() {
        deps.fonts.clone()
    } else {
        deps.fonts.with_document_fonts(&deck.embedded_fonts)
    };
    let info = DocumentInfo {
        kind: DocumentKind::Slides,
        source_format: "pptx".to_owned(),
        // Decryption happened before, so this is only reported
        encrypted: deps.encrypted,
        title: deck.title.clone(),
        author: deck.author.clone(),
    };
    let rendered = Rendered { scenes: VecDeque::new(), warnings: deck.warnings.clone(), fonts: Vec::new() };
    let held = Arc::downgrade(package.media());
    let package = Arc::new(Mutex::new(package));
    let handle = Handle {
        deck,
        // The handle owns the package; the engine holds its pictures weakly
        package,
        deps,
        fonts,
        info,
        rendered: Mutex::new(rendered),
        show: Show::default(),
        pair: Mutex::default(),
    };
    // Both the handle and the weak hold go to the caller
    Ok((handle, held))
}

fn invalid(field: &str) -> EngineError {
    EngineError::Validation { field: field.into() }
}

fn index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn number(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl Handle {
    /// The scene of a slide, drawn on first use; scenes, links, hit tests and text share it.
    fn scene(&self, slide: usize) -> Result<Arc<SlideRender>, EngineError> {
        // An index from outside is checked first
        if slide >= self.deck.slides.len() {
            return Err(invalid("slide"));
        }
        let mut rendered = self.rendered.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, held)) = rendered.scenes.iter().find(|(i, _)| *i == slide) {
            return Ok(held.clone());
        }
        let mut package = self.package.lock().unwrap_or_else(PoisonError::into_inner);
        let drawn = draw_slide(&mut package, &self.deck, slide, &self.fonts, self.deps.max_media_bytes)?;
        // What the drawing skipped and the families it asked for belong to the document
        for &(code, count) in &drawn.drawn.warnings {
            add_warning(&mut rendered.warnings, code, count);
        }
        // Families asked for while drawing, for the missing-font list
        for family in &drawn.drawn.fonts {
            if !rendered.fonts.contains(family) {
                rendered.fonts.push(family.clone());
            }
        }
        let drawn = Arc::new(drawn);
        rendered.scenes.push_back((slide, drawn.clone()));
        if rendered.scenes.len() > MAX_CACHED {
            rendered.scenes.pop_front();
        }
        Ok(drawn)
    }

    fn paint(
        &self,
        scene: &Scene,
        scale: f64,
        states: Option<&HashMap<u32, ShapeState>>,
        cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        // Shapes without a state are fully visible
        let state = |id: u32| states.and_then(|s| s.get(&id).cloned());
        let options = RenderOptions { state: Some(&state), cancel: Some(cancel), ..RenderOptions::at(scale) };
        rasterise_scene(scene, &options, &self.fonts, &self.deps.images).map_err(|e| match e {
            RenderError::Cancelled => EngineError::Cancelled,
            RenderError::TooLarge => EngineError::OutOfMemory,
        })
    }

    /// Click steps: every group but the first, which plays by itself.
    fn click_steps(&self, slide: usize) -> u32 {
        self.deck.slides.get(slide).map_or(0, |s| number(s.groups.len().saturating_sub(1)))
    }

    /// Draws a slide at a click step and a time within that step's group; no step is the fully built view.
    fn raster(
        &self,
        slide: usize,
        scale: f64,
        step: Option<u32>,
        t: f64,
        cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        // Cancelled before any work
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let render = self.scene(slide)?;
        let states = step.zip(self.deck.slides.get(slide)).map(|(step, def)| {
            // Shape boxes are the pivots of animations and the reference of clips and masks
            let boxes: HashMap<u32, BoxPt> = render
                .drawn
                .shapes
                .iter()
                .map(|s| (s.shape_id, BoxPt { x: s.rect.x, y: s.rect.y, w: s.rect.w, h: s.rect.h }))
                .collect();
            let color_to =
                |e: &super::deck::Effect| e.color_to.as_ref().and_then(|n| color_of(Some(n), &render.theme, None));
            shape_states(&def.groups, step, t, self.deck.size, &boxes, &color_to)
        });
        // No step means no animation states
        self.paint(&render.scene, scale, states.as_ref(), cancel)
    }

    /// The show's place as a step; `None` when the order names no slide.
    fn step(&self) -> Option<ShowStep> {
        // The transition plays only on arrival
        let slide = *self.show.order.get(self.show.position)?;
        let def = self.deck.slides.get(slide)?;
        let click = self.show.click;
        let clicks = self.click_steps(slide);
        let transition = def.transition.clone().filter(|_| click == 0);
        // Entering time plus the group's animations; auto-advance only after the last click
        let group = def.groups.get(index(click)).map_or(0.0, |g| g.duration_ms);
        let duration_ms = transition.as_ref().map_or(0.0, |t| t.duration_ms) + group;
        let auto_advance_ms = def.transition.as_ref().and_then(|t| t.advance_after_ms).filter(|_| click >= clicks);
        Some(ShowStep { slide: number(slide), click, clicks, transition, duration_ms, auto_advance_ms })
    }

    fn arrive(&mut self) -> Option<ShowStep> {
        self.show.current = self.step();
        self.show.current.clone()
    }

    fn drop_pair(&self) {
        *self.pair.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// A frame of the transition into `slide`.
    fn transition_frame(
        &self,
        previous: usize,
        slide: usize,
        scale: f64,
        progress: f64,
        cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        // Only a step with a transition reaches this
        let Some(step) = self.show.current.as_ref().and_then(|s| s.transition.as_ref()) else {
            return Err(invalid("show"));
        };
        // Morph builds one scene from both slides; other transitions composite two bitmaps
        if step.kind == "morph" {
            let (a, b) = (self.scene(previous)?, self.scene(slide)?);
            let (scene, states) = morph_scene(&a, &b, progress);
            return self.paint(&scene, scale, Some(&states), cancel);
        }
        let mut pair = self.pair.lock().unwrap_or_else(PoisonError::into_inner);
        let held = pair.as_ref().filter(|p| p.previous == previous && p.slide == slide && p.scale == scale);
        if held.is_none() {
            // The previous slide fully built, the new one at its first step; a cancelled draw keeps the old pair
            let from = self.raster(previous, scale, None, 0.0, cancel)?;
            let to = self.raster(slide, scale, Some(0), 0.0, cancel)?;
            *pair = Some(Pair { previous, slide, scale, from, to });
        }
        let Some(pair) = pair.as_ref() else { return Err(invalid("show")) };
        Ok(composite_transition(&step.kind, &pair.from, &pair.to, progress, step.option.as_deref()))
    }
}

impl SlideShow for Handle {
    fn start(&mut self, options: &ShowStartOptions) -> Result<ShowStep, EngineError> {
        // A custom show, or every slide; hidden ones only when asked for
        let custom = options
            .custom_show
            .as_deref()
            .and_then(|name| self.deck.custom_shows.iter().find(|(n, _)| n == name).map(|(_, slides)| slides.clone()));
        // A custom show keeps its hidden slides
        let listed = custom.is_some();
        let all = custom.unwrap_or_else(|| (0..self.deck.slides.len()).collect());
        let kept = |i: &usize| options.show_hidden || listed || self.deck.slides.get(*i).is_some_and(|s| !s.hidden);
        let order: Vec<usize> = all.into_iter().filter(kept).collect();
        if order.is_empty() {
            return Err(invalid("slide"));
        }
        let from = index(options.from_slide.unwrap_or(0));
        let position = order.iter().position(|&s| s >= from).unwrap_or(0);
        self.show = Show { order, position, click: 0, current: None, repeat: options.repeat, previous: None };
        self.drop_pair();
        // The first slide at or after the one asked for, already in place
        self.arrive().ok_or_else(|| invalid("slide"))
    }

    fn current(&self) -> Option<ShowStep> {
        self.show.current.clone()
    }

    fn next(&mut self) -> Option<ShowStep> {
        // Nothing to do before start or after the end
        self.show.current.as_ref()?;
        // Any step change ends the transition in progress
        self.drop_pair();
        let slide = self.show.order.get(self.show.position).copied();
        // The clicks of this slide first, then the next slide, the start again, or the end
        if self.show.click < slide.map_or(0, |s| self.click_steps(s)) {
            self.show.click = self.show.click.saturating_add(1);
            return self.arrive();
        }
        let following = self.show.position.saturating_add(1);
        if following >= self.show.order.len() {
            if !self.show.repeat {
                self.show.current = None;
                return None;
            }
            self.show.position = 0;
        } else {
            self.show.position = following;
        }
        self.show.previous = slide;
        self.show.click = 0;
        self.arrive()
    }

    fn previous(&mut self) -> Option<ShowStep> {
        // At the very start nothing changes
        self.show.current.as_ref()?;
        self.drop_pair();
        // Clicks are undone first; the previous slide arrives fully built
        if self.show.click > 0 {
            self.show.click = self.show.click.saturating_sub(1);
        } else {
            let Some(before) = self.show.position.checked_sub(1) else { return self.show.current.clone() };
            self.show.position = before;
            self.show.click = self.show.order.get(before).map_or(0, |&s| self.click_steps(s));
        }
        self.show.previous = None;
        self.arrive()
    }

    fn goto(&mut self, slide: u32) -> Result<ShowStep, EngineError> {
        // Slides outside the play order are refused
        let position = self.show.order.iter().position(|&s| s == index(slide)).ok_or_else(|| invalid("slide"))?;
        self.drop_pair();
        self.show.previous = self.show.order.get(self.show.position).copied();
        self.show.position = position;
        self.show.click = 0;
        self.arrive().ok_or_else(|| invalid("slide"))
    }

    fn frame(&self, time_ms: f64, scale: f64, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        // While the transition lasts the two slides are mixed
        let step = self.show.current.as_ref().ok_or_else(|| invalid("show"))?;
        let slide = index(step.slide);
        let entering = step.transition.as_ref().zip(self.show.previous);
        if let Some((transition, previous)) = entering
            && time_ms < transition.duration_ms
        {
            let progress = time_ms / transition.duration_ms.max(1.0);
            return self.transition_frame(previous, slide, scale, progress, cancel);
        }
        // The animations of this step's group, timed after the transition
        self.drop_pair();
        let spent = entering.map_or(0.0, |(t, _)| t.duration_ms);
        self.raster(slide, scale, Some(step.click), time_ms - spent, cancel)
    }

    fn custom_shows(&self) -> Vec<String> {
        self.deck.custom_shows.iter().map(|(name, _)| name.clone()).collect()
    }
}

impl HandleBase for Handle {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Slides
    }

    fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn warnings(&self) -> Vec<Warning> {
        // Substituted fonts are counted as of now
        let rendered = self.rendered.lock().unwrap_or_else(PoisonError::into_inner);
        let mut out: Vec<Warning> = rendered.warnings.iter().map(|&(code, count)| Warning { code, count }).collect();
        let missing = self.fonts.missing(rendered.fonts.iter().map(String::as_str)).len();
        if missing > 0 {
            out.push(Warning { code: WarningCode::FontsSubstituted, count: number(missing) });
        }
        // Reading warnings first, the font count last
        out
    }

    fn missing_fonts(&self) -> Vec<String> {
        let rendered = self.rendered.lock().unwrap_or_else(PoisonError::into_inner);
        self.fonts.missing(rendered.fonts.iter().map(String::as_str))
    }
}

impl SlidesHandle for Handle {
    fn slide_count(&self) -> u32 {
        number(self.deck.slides.len())
    }

    fn slide_size(&self) -> SizePt {
        let [w, h] = self.deck.size;
        SizePt { w, h }
    }

    fn slide_info(&self, slide: u32) -> Result<SlideInfo, EngineError> {
        // Out of range is an error
        let def = self.deck.slides.get(index(slide)).ok_or_else(|| invalid("slide"))?;
        Ok(SlideInfo {
            title: def.title.clone(),
            hidden: def.hidden,
            // Everything here was read at open
            notes: def.notes.clone(),
            section: def.section.clone(),
            transition: def.transition.clone(),
            click_steps: self.click_steps(index(slide)),
            comments: def.comments.clone(),
        })
    }

    fn render(&self, request: &SlideRenderRequest, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        self.raster(index(request.slide), request.scale, request.step, f64::INFINITY, cancel)
    }

    fn links(&self, slide: u32) -> Vec<LinkRegion> {
        self.scene(index(slide)).map(|s| s.drawn.links.clone()).unwrap_or_default()
    }

    fn text_runs(&self, slide: u32) -> Vec<TextRun> {
        self.scene(index(slide)).map(|s| s.drawn.runs.clone()).unwrap_or_default()
    }

    fn hit_test(&self, slide: u32, point: PointPt) -> Option<Hit> {
        let render = self.scene(index(slide)).ok()?;
        // The top-most shape first
        let found = render.drawn.shapes.iter().rev().find(|s| {
            let r = s.rect;
            point.x >= r.x && point.x <= r.x + r.w && point.y >= r.y && point.y <= r.y + r.h
        })?;
        Some(Hit { pos: None, link: found.link.clone(), shape_id: Some(found.shape_id) })
    }

    fn media(&self, slide: u32) -> Vec<MediaItem> {
        self.scene(index(slide)).map(|s| s.drawn.media.clone()).unwrap_or_default()
    }

    fn find(&self, query: &str, options: &FindOptions, cancel: &CancelToken) -> Result<Vec<FindHit>, EngineError> {
        // Slide-ordered hits up to the limit
        let mut hits = Vec::new();
        // The caller's limit, within the engine's
        let max = index(options.max_results.unwrap_or(u32::MAX).min(self.deps.max_search_results));
        let length = normalize_query(query).encode_utf16().count();
        for slide in 0..self.deck.slides.len() {
            if hits.len() >= max {
                break;
            }
            if cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            for run in &self.scene(slide)?.drawn.runs {
                for at in find_in_text(&run.text, query, options) {
                    if hits.len() >= max {
                        break;
                    }
                    // Exact rectangles from the character edges of each line
                    let end = at.saturating_add(length);
                    let x0 = run.edges_pt.get(at).copied().unwrap_or(run.rect.x);
                    let last = run.text.encode_utf16().count();
                    let x1 = run.edges_pt.get(end.min(last)).copied().unwrap_or(run.rect.x + run.rect.w);
                    let rect = RectPt { x: x0, y: run.rect.y, w: x1 - x0, h: run.rect.h };
                    hits.push(FindHit::Paged { index: number(slide), rect, text: units(&run.text, at, end) });
                }
            }
        }
        // Hits are in slide order
        Ok(hits)
    }

    fn outline(&self) -> Vec<OutlineItem> {
        // Untitled slides are numbered
        let title = |i: usize| {
            let own = self.deck.slides.get(i).and_then(|s| s.title.clone());
            own.unwrap_or_else(|| format!("Slide {}", i.saturating_add(1)))
        };
        let target = |i: usize| OutlineTarget { kind: OutlineKind::Slide, index: number(i) };
        // With sections, slides are grouped under their section names
        if !self.deck.sections.is_empty() {
            let item = |&i: &usize| OutlineItem { title: title(i), level: 2, target: target(i), children: Vec::new() };
            let sections = self.deck.sections.iter().map(|s| OutlineItem {
                // A section points at its first slide
                title: s.name.clone(),
                level: 1,
                target: target(s.slides.first().copied().unwrap_or(0)),
                children: s.slides.iter().map(item).collect(),
            });
            return sections.collect();
        }
        let flat: Vec<FlatHeading> =
            (0..self.deck.slides.len()).map(|i| FlatHeading { title: title(i), level: 1, target: target(i) }).collect();
        build_outline_tree(&flat)
    }

    fn show(&mut self) -> &mut dyn SlideShow {
        self
    }
}

#[cfg(test)]
#[path = "handle_tests.rs"]
mod tests;
