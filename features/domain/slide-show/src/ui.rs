//! The slide show over the whole window, and the strip of notes below a slide.
// Ported: $SRC packages/ui-dom/src/viewers/{slideshow-screen,slide-media}.tsx

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{CursorIcon, Event, Key, Rect, TextureHandle, Ui, UiBuilder, Vec2, vec2};
use vd_contracts::{DocId, MediaItem, OpenDocuments, Picture, SizePt};
use vd_kernel::{CommandRequest, ReadView};
use vd_paged_view::coordinates::plan_bitmap;
use vd_ui_kit::Intents;
use vd_ui_kit::painter::upload;
use vd_ui_kit::style::app::{MEDIA_MIN_HEIGHT, PIXEL_TOLERANCE, SHOW_IDLE};
use vd_ui_kit::widgets::{
    Look, NotesPanel, ShowBar, SlideShowEvent, render_above_notes, render_media_button, render_show_bar,
    render_show_frame, render_show_stage,
};

use crate::{
    GoTo, GoToParams, MAX_FRAME_SIDE, Media, MediaParams, Next, Play, PlayParams, Previous, Running, Show, Slides,
    Stage, StageParams, Stop,
};

/// What a key does in the show, as in `PowerPoint`.
const NEXT: [Key; 5] = [Key::ArrowRight, Key::ArrowDown, Key::PageDown, Key::Space, Key::Enter];
const PREVIOUS: [Key; 4] = [Key::ArrowLeft, Key::ArrowUp, Key::PageUp, Key::Backspace];

/// The running show.
#[derive(Clone, Debug)]
pub struct ShowVm {
    pub doc: DocId,
    pub slide: u32,
    pub count: u32,
    pub size: SizePt,
    /// `None` until the first one is drawn.
    pub frame: Option<Arc<Picture>>,
    /// Audio and video of this slide; `None` until they were read.
    pub media: Option<Arc<Vec<MediaItem>>>,
    /// When the show began: tells one show from the next.
    pub started_at: Duration,
}

/// What only the window remembers of a show.
#[derive(Clone, Debug, Default)]
pub struct ShowUi {
    /// When the pointer moved last, in seconds of the window. `None`: no show is on.
    woken_at: Option<f64>,
    /// What the feature was told: each once, or the window would never sleep.
    stage: Option<(Duration, f64)>,
    media: Option<(Duration, u32)>,
}

/// `None` while no show runs.
#[must_use]
pub fn show_vm(view: &ReadView) -> Option<ShowVm> {
    let Running { doc, step, frame, started_at, .. } = view.slice::<Show>()?.running.clone()?;
    let document = view.slice::<OpenDocuments>()?.get(doc)?;
    // Of the slide on screen, not of the one before
    let media = view.document::<Slides>(doc).and_then(|slides| slides.media.as_ref());
    let media = media.filter(|media| media.slide == step.slide).map(|media| media.items.clone());
    Some(ShowVm { doc, slide: step.slide, count: document.count, size: document.slide_size?, frame, media, started_at })
}

/// What the notes and the thumbnails need of the slides of a document.
#[must_use]
pub fn hidden_slides(view: &ReadView, doc: DocId) -> Vec<bool> {
    // Nothing is marked until they were read
    view.document::<Slides>(doc).map(|slides| slides.infos.iter().map(|info| info.hidden).collect()).unwrap_or_default()
}

/// The notes of the slide on screen.
#[derive(Clone, Copy, Debug)]
pub struct NotesAsk {
    pub doc: DocId,
    pub slide: u32,
    pub is_open: bool,
}

/// `stage` with the strip of notes below it. Answers whether the heading of the strip was clicked.
pub fn render_with_notes(ui: &mut Ui, look: Look, view: &ReadView, ask: NotesAsk, stage: impl FnOnce(&mut Ui)) -> bool {
    let infos = view.document::<Slides>(ask.doc).map(|slides| slides.infos.clone()).unwrap_or_default();
    // Without notes the strip says so
    let text = infos.get(ask.slide as usize).and_then(|info| info.notes.as_deref()).unwrap_or_default();
    render_above_notes(ui, look, &NotesPanel { open: ask.is_open, text }, stage)
}

/// Where the slide lies on the stage: as large as fits, in whole device pixels, so that a frame is never resampled.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    rect: Rect,
    /// Without the last column and row of pixels when the slide fills only a part of them: on black they are a light line.
    full: Rect,
    /// Device pixels per point.
    scale: f64,
}

fn fit(stage: Rect, size: SizePt, pixels_per_point: f64) -> Option<Fit> {
    let room = stage.size();
    // A slide or a window without a size shows nothing
    if size.w <= 0.0 || size.h <= 0.0 || !stage.is_positive() {
        return None;
    }
    let (across, down) = (f64::from(room.x) * pixels_per_point, f64::from(room.y) * pixels_per_point);
    // The largest scale that fits, made smaller until the width is a whole number of pixels
    let largest = (across / size.w).min(down / size.h);
    let whole = (size.w * largest).floor() / size.w;
    let plan = plan_bitmap(size.w, size.h, whole.min(MAX_FRAME_SIDE / size.w.max(size.h)));
    let shown = vec2((f64::from(plan.w) / pixels_per_point) as f32, (f64::from(plan.h) / pixels_per_point) as f32);
    let rect = Rect::from_center_size(stage.center(), shown);
    // The plan lies a hair below the scale that was asked for
    let full = |pt: f64| ((pt * plan.scale + PIXEL_TOLERANCE).floor() / pixels_per_point) as f32;
    let full = Rect::from_min_size(rect.min, vec2(full(size.w), full(size.h)));
    Some(Fit { rect, full, scale: plan.scale })
}

/// The show over the whole window. Its keys are taken here, before any button could take them.
pub fn render_show(ui: &mut Ui, look: Look, vm: &ShowVm, state: &mut ShowUi, out: &mut Intents) {
    let stage = ui.ctx().content_rect();
    // 1. The keys, all of them: nothing below the show answers one
    out.extend(take_keys(ui).into_iter().filter_map(|key| request_of(key, vm)));
    // 2. A child over the bars and the tabs too
    let mut show = ui.new_child(UiBuilder::new().id_salt("show").max_rect(stage));
    show.set_clip_rect(stage);
    show.spacing_mut().item_spacing = Vec2::ZERO;
    let is_idle = is_idle(&show, state);
    let is_clicked = render_show_stage(&show, look, stage);
    out.extend(is_clicked.then(|| CommandRequest::of::<Next>(vm.doc)));
    // 3. The slide, and what can be played on it
    if let Some(fit) = fit(stage, vm.size, f64::from(ui.pixels_per_point())) {
        render_slide(&mut show, look, fit, vm, state, out);
    }
    // 4. The controls last, so that a click on them is no click on the stage
    let bar = ShowBar { page: vm.slide + 1, total: vm.count, is_shown: !is_idle };
    let event = render_show_bar(&mut show, look, stage, &bar);
    out.extend(event.map(|event| request_of_button(event, vm)));
    // The pointer hides with the controls
    is_idle.then_some(CursorIcon::None).into_iter().for_each(|icon| ui.ctx().set_cursor_icon(icon));
}

fn request_of_button(event: SlideShowEvent, vm: &ShowVm) -> CommandRequest {
    // The same as their keys
    match event {
        SlideShowEvent::Next => CommandRequest::of::<Next>(vm.doc),
        SlideShowEvent::Previous => CommandRequest::of::<Previous>(vm.doc),
        SlideShowEvent::Exit => CommandRequest::of::<Stop>(vm.doc),
    }
}

/// After a frame without a show: the next one starts with its controls in view.
pub fn end_show(state: &mut ShowUi) {
    *state = ShowUi::default();
}

/// The keys that were pressed, taken out of the input.
fn take_keys(ui: &Ui) -> Vec<Key> {
    ui.input_mut(|input| {
        let mut keys = Vec::new();
        // Taken, so that no button and no shortcut answers them as well
        input.events.retain(|event| match event {
            Event::Key { key, pressed: true, .. } => {
                keys.push(*key);
                false
            }
            // Text that a key types is of no use here
            _ => !matches!(event, Event::Text(_)),
        });
        keys
    })
}

fn request_of(key: Key, vm: &ShowVm) -> Option<CommandRequest> {
    let go_to = |slide: u32| CommandRequest::of::<GoTo>(GoToParams { doc: vm.doc, slide });
    // Whatever is held down with it, as in v1.0
    match key {
        // Home and End are the ends of the deck, hidden slides or not
        key if NEXT.contains(&key) => Some(CommandRequest::of::<Next>(vm.doc)),
        key if PREVIOUS.contains(&key) => Some(CommandRequest::of::<Previous>(vm.doc)),
        Key::Home => Some(go_to(0)),
        Key::End => Some(go_to(vm.count.saturating_sub(1))),
        Key::Escape => Some(CommandRequest::of::<Stop>(vm.doc)),
        _ => None,
    }
}

/// Whether the pointer has rested so long that the controls and the pointer hide.
fn is_idle(ui: &Ui, state: &mut ShowUi) -> bool {
    let (now, has_moved) = ui.input(|input| {
        let has_moved = input.events.iter().any(|event| matches!(event, Event::PointerMoved(_)));
        (input.time, has_moved)
    });
    // The show begins awake
    let woken_at = state.woken_at.filter(|_| !has_moved).unwrap_or(now);
    state.woken_at = Some(woken_at);
    let left = SHOW_IDLE.as_secs_f64() - (now - woken_at);
    // One frame when the time is up; asked for in every frame, because a frame forgets it
    if left > 0.0 {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
    }
    left <= 0.0
}

/// Tells the feature the size of the slide and which slide is on screen.
fn tell(vm: &ShowVm, scale: f64, state: &mut ShowUi, out: &mut Intents) {
    let stage = Some((vm.started_at, scale));
    // With the first frame, and when the window changes
    if state.stage != stage {
        state.stage = stage;
        out.push(CommandRequest::of::<Stage>(StageParams { doc: vm.doc, scale }));
    }
    // Audio and video are read when their slide comes
    let media = Some((vm.started_at, vm.slide));
    if state.media != media {
        state.media = media;
        out.push(CommandRequest::of::<Media>(MediaParams { doc: vm.doc, slide: vm.slide }));
    }
}

fn render_slide(ui: &mut Ui, look: Look, fit: Fit, vm: &ShowVm, state: &mut ShowUi, out: &mut Intents) {
    tell(vm, fit.scale, state, out);
    render_frame(ui, fit, vm);
    // Over the picture that the engine has drawn of it
    render_media(ui, look, fit, vm, out);
}

fn render_frame(ui: &mut Ui, fit: Fit, vm: &ShowVm) {
    let upload = |bitmap| upload(ui.ctx(), "show", &bitmap);
    // Black until the engine has drawn it
    let texture: Option<Arc<TextureHandle>> = vm.frame.as_ref().and_then(|frame| frame.show(upload));
    if let Some(texture) = texture {
        render_full_pixels(ui, fit, &texture);
    }
}

fn render_full_pixels(ui: &mut Ui, fit: Fit, texture: &TextureHandle) {
    let mut frame = ui.new_child(UiBuilder::new().max_rect(fit.rect));
    frame.set_clip_rect(fit.full);
    render_show_frame(&frame, fit.rect, texture);
}

/// A play button over each audio and video. The engine draws its picture; the player of the system plays it (README D9).
fn render_media(ui: &mut Ui, look: Look, fit: Fit, vm: &ShowVm, out: &mut Intents) {
    let css_per_pt = fit.scale / f64::from(ui.pixels_per_point());
    for (item, media) in vm.media.iter().flat_map(|media| media.iter()).enumerate() {
        let at = |pt: f64| (pt * css_per_pt) as f32;
        let corner = fit.rect.min + vec2(at(media.rect.x), at(media.rect.y));
        // Audio is often no higher than a line
        let size = vec2(at(media.rect.w), at(media.rect.h).max(MEDIA_MIN_HEIGHT));
        let area = Rect::from_min_size(corner, size);
        // Two videos are two buttons
        if ui.push_id(item, |ui| render_media_button(ui, look, area, media.kind)).inner {
            out.push(CommandRequest::of::<Play>(PlayParams { doc: vm.doc, slide: vm.slide, item }));
        }
    }
}
