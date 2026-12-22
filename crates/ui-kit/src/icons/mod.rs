//! The icon glyphs (port of `$SRC` `packages/tokens/src/icons.ts` and `ui-dom/src/icons/icon.tsx`): line icons on a
//! 24-unit grid with a round stroke, never filled. The path data is `assets/icons/icons.json`.

mod path;

use std::collections::HashMap;
use std::sync::OnceLock;

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke};
pub use path::outline;
use vd_contracts::DocumentKind;

use crate::theme::{ICON_DOT_RADIUS, ICON_DOTS_X, ICON_GRID, ICON_STROKE};

/// The icons of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    Menu,
    File,
    Pdf,
    Vector,
    Design,
    Sheet,
    Slides,
    Left,
    Right,
    Up,
    Down,
    Minus,
    Plus,
    Search,
    Full,
    Play,
    More,
    Close,
    Layout,
    Status,
    Theme,
    Info,
    Keyboard,
    Thumbs,
    List,
    Folder,
    Upload,
    Alert,
    Lock,
    Notes,
    Grid,
    Check,
    Eye,
    EyeOff,
    Stop,
    Rotate,
    Refresh,
    Copy,
    Settings,
    Trash,
    Moon,
}

impl IconName {
    /// Every icon.
    pub const ALL: [IconName; 41] = [
        IconName::Menu,
        IconName::File,
        IconName::Pdf,
        IconName::Vector,
        IconName::Design,
        IconName::Sheet,
        IconName::Slides,
        IconName::Left,
        IconName::Right,
        IconName::Up,
        IconName::Down,
        IconName::Minus,
        IconName::Plus,
        IconName::Search,
        IconName::Full,
        IconName::Play,
        IconName::More,
        IconName::Close,
        IconName::Layout,
        IconName::Status,
        IconName::Theme,
        IconName::Info,
        IconName::Keyboard,
        IconName::Thumbs,
        IconName::List,
        IconName::Folder,
        IconName::Upload,
        IconName::Alert,
        IconName::Lock,
        IconName::Notes,
        IconName::Grid,
        IconName::Check,
        IconName::Eye,
        IconName::EyeOff,
        IconName::Stop,
        IconName::Rotate,
        IconName::Refresh,
        IconName::Copy,
        IconName::Settings,
        IconName::Trash,
        IconName::Moon,
    ];

    /// The `$SRC` name.
    pub const fn name(self) -> &'static str {
        // The names of `$SRC` `IconName`, in its order: files and kinds,
        match self {
            // The match is total, so a new icon cannot miss its name
            IconName::Menu => "menu",
            IconName::File => "file",
            IconName::Pdf => "pdf",
            IconName::Vector => "vector",
            IconName::Design => "design",
            IconName::Sheet => "sheet",
            IconName::Slides => "slides",
            // arrows and zoom,
            IconName::Left => "left",
            IconName::Right => "right",
            IconName::Up => "up",
            IconName::Down => "down",
            IconName::Minus => "minus",
            IconName::Plus => "plus",
            IconName::Search => "search",
            IconName::Full => "full",
            IconName::Play => "play",
            IconName::More => "more",
            // window, view and panel commands,
            IconName::Close => "close",
            IconName::Layout => "layout",
            IconName::Status => "status",
            IconName::Theme => "theme",
            IconName::Info => "info",
            IconName::Keyboard => "keyboard",
            IconName::Thumbs => "thumbs",
            IconName::List => "list",
            IconName::Folder => "folder",
            IconName::Upload => "upload",
            IconName::Alert => "alert",
            IconName::Lock => "lock",
            // slides, visibility and actions,
            IconName::Notes => "notes",
            IconName::Grid => "grid",
            IconName::Check => "check",
            IconName::Eye => "eye",
            IconName::EyeOff => "eyeoff",
            IconName::Stop => "stop",
            IconName::Rotate => "rotate",
            IconName::Refresh => "refresh",
            IconName::Copy => "copy",
            // and the phone settings sheet glyphs
            IconName::Settings => "settings",
            IconName::Trash => "trash",
            IconName::Moon => "moon",
        }
    }
}

/// The path data of a named icon.
pub fn path_data(name: &str) -> Option<&'static str> {
    static PATHS: OnceLock<HashMap<String, String>> = OnceLock::new();
    let paths = PATHS.get_or_init(|| {
        // Compiled in; a damaged file gives no icons, which the icon tests report
        serde_json::from_str(include_str!("../../../../assets/icons/icons.json")).unwrap_or_default()
    });
    paths.get(name).map(String::as_str)
}

/// The icon of a document kind (file chip, recents, open-file list).
pub const fn kind_icon(kind: DocumentKind) -> IconName {
    // Each kind has its own glyph; Word is the plain file
    match kind {
        DocumentKind::Word => IconName::File,
        // The other kinds are named after their glyph
        DocumentKind::Sheet => IconName::Sheet,
        DocumentKind::Slides => IconName::Slides,
        DocumentKind::Pdf => IconName::Pdf,
        DocumentKind::Vector => IconName::Vector,
        DocumentKind::Design => IconName::Design,
    }
}

/// Draws an icon centred in `rect` at `size` (the design's is `theme::ICON`), in one colour.
pub fn paint(painter: &Painter, rect: Rect, size: f32, color: Color32, name: IconName) {
    // Grid units to screen: the stroke and the dots scale with the glyph, as an SVG view box does
    let scale = size / ICON_GRID;
    let origin = rect.center() - eframe::egui::Vec2::splat(size / 2.0);
    let at = |[x, y]: [f32; 2]| Pos2::new(origin.x + x * scale, origin.y + y * scale);
    // "more" is three filled dots, so they stay round at any size
    if name == IconName::More {
        let dot = |x: f32| Shape::circle_filled(at([x, ICON_GRID / 2.0]), ICON_DOT_RADIUS * scale, color);
        painter.extend(ICON_DOTS_X.into_iter().map(dot));
        return;
    }
    let width = ICON_STROKE * scale;
    for line in path_data(name.name()).and_then(outline).unwrap_or_default() {
        let points: Vec<Pos2> = line.into_iter().map(at).collect();
        // WORKAROUND: egui strokes have flat ends; a dot on each end gives the round cap (and draws `h.01` dots)
        let caps = [points.first(), points.last()].into_iter().flatten();
        painter.extend(caps.map(|end| Shape::circle_filled(*end, width / 2.0, color)).collect::<Vec<_>>());
        painter.add(Shape::line(points, Stroke::new(width, color)));
    }
}
