//! The one place that asks for a frame right away. A frame needs a reason (ARCHITECTURE §16.1 RS3), so the reason is part
//! of the call, and `cargo xtask ui-rule` rejects a bare `request_repaint()` everywhere else. What waits for a moment
//! uses `request_repaint_after`.

use eframe::egui::Context;

/// Why another frame must be drawn now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Another thread has something for the app: a result, a watcher, a power event.
    Message,
    /// The state changed after it was drawn.
    Changed,
    /// Something is moving, and stops by itself.
    Moving,
}

/// Draws again as soon as possible. Any thread may call it.
pub fn repaint(ctx: &Context, _reason: Reason) {
    ctx.request_repaint();
}
