//! Puts the app together: the kernel with every feature, the engine process and the shell.

use std::sync::Arc;

use eframe::egui::Context;
use vd_contracts::Origin;
use vd_feature_documents::{DocumentsFeature, Open, OpenParams};
use vd_feature_engine::{EngineFeature, RemoteEngine};
use vd_feature_find::FindFeature;
use vd_feature_interaction::InteractionFeature;
use vd_feature_links::LinksFeature;
use vd_feature_notifications::NotificationsFeature;
use vd_feature_outline::OutlineFeature;
use vd_feature_recents::RecentsFeature;
use vd_feature_render::{RenderFeature, watch_power};
use vd_feature_search::SearchFeature;
use vd_feature_selection::SelectionFeature;
use vd_feature_settings::SettingsFeature;
use vd_feature_sheet::SheetFeature;
use vd_feature_slide_show::SlideShowFeature;
use vd_feature_view::ViewFeature;
use vd_formats::{LimitsProfile, limits_for, search_limits_for};
use vd_kernel::{CommandRequest, Feature, Kernel, KernelParts};
use vd_platform::{LogLevel, Platform};
use vd_shell::{Shell, ShellParts, waker};
use vd_ui_kit::fonts;

use crate::screen::Screen;

/// Why the app cannot start.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// The whole app, ready for its first frame.
pub type App = Shell<Screen>;

/// Every feature: first the core ones, then those of documents (§9.1 step 4).
fn features(engine: &Arc<RemoteEngine>, documents: DocumentsFeature) -> Vec<Box<dyn Feature>> {
    // The limits of the desktop, the same for everyone
    let limits = limits_for(LimitsProfile::Desktop);
    vec![
        Box::new(SettingsFeature),
        Box::new(RecentsFeature),
        Box::new(InteractionFeature),
        Box::new(NotificationsFeature),
        // Events reach the features in this order
        Box::new(EngineFeature { engine: engine.clone() }),
        Box::new(documents),
        Box::new(RenderFeature::new(limits)),
        Box::new(ViewFeature),
        // What a screen shows on top of its pages
        Box::new(SheetFeature::new(limits)),
        Box::new(SelectionFeature),
        Box::new(FindFeature::new(limits)),
        Box::new(SearchFeature::new(search_limits_for(LimitsProfile::Desktop), &limits)),
        Box::new(OutlineFeature),
        Box::new(LinksFeature),
        Box::new(SlideShowFeature),
    ]
}

/// Builds the app for a window. `files` are opened when the engine is ready; `smoke_exit` closes after the first frame.
pub fn build(ctx: &Context, platform: Platform, files: Vec<String>, smoke_exit: bool) -> Result<App, Error> {
    // The bundled face for now: finding an installed one is platform code
    let (_, faces) = fonts::choose(None, None);
    ctx.set_fonts(fonts::definitions(faces));
    let engine = Arc::new(RemoteEngine::new(platform.engine_host.clone(), platform.clock.clone()));
    let documents = DocumentsFeature::new(limits_for(LimitsProfile::Desktop));
    let changes = documents.changes();
    // The kernel wakes this window
    let kernel = Kernel::new(KernelParts {
        platform: platform.clone(),
        engine: engine.clone(),
        features: features(&engine, documents),
        wake: waker(ctx),
    })?;
    // Whoever reports from another thread could not know the kernel before
    engine.report_to(kernel.inbox());
    changes.report_to(kernel.inbox());
    if let Err(error) = watch_power(&platform, kernel.inbox()) {
        // The app works without: it only keeps its pictures while the computer sleeps
        platform.log.write(LogLevel::Info, &format!("no power events: {}", error.kind()));
    }
    // Settings and engine start side by side, and the window does not wait for either
    kernel.inbox().post(CommandRequest::of::<vd_feature_settings::Load>(()), Origin::Launch);
    kernel.inbox().post(CommandRequest::of::<vd_feature_engine::Start>(()), Origin::Launch);
    let when_ready = open_files(files).into_iter().collect();
    let clock = platform.clock.clone();
    Ok(Shell::new(ctx, ShellParts { kernel, clock, root: Screen::new(platform, smoke_exit), when_ready }))
}

fn open_files(paths: Vec<String>) -> Option<CommandRequest> {
    // Without files the home screen stays
    (!paths.is_empty()).then(|| CommandRequest::of::<Open>(OpenParams { paths }))
}
