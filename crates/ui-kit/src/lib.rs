//! L4: widgets, theme, icons, texture painter.

use vd_kernel::CommandRequest;

/// What a screen asks for while it is drawn. The shell runs it after the frame (I7).
pub type Intents = Vec<CommandRequest>;

pub mod fonts;
pub mod grid_area;
pub mod icons;
pub mod paged_list;
pub mod painter;
pub mod repaint;
pub mod style;
pub mod theme;
pub mod thumbnails;
pub mod widgets;
