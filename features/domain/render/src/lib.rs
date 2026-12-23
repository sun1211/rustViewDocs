//! L3: pictures of pages: what is on screen is drawn first, everything drawn is kept within a budget of bytes.
//!
//! Nobody asks for one picture. The page list, the sidebar and the slide grid each say which pictures they want now
//! (`render.plan`), and everything else follows from that set: what is queued, what is cancelled because it scrolled
//! away, what two lists share, and what must stay because it is on screen.
// Ported: $SRC packages/core/src/services/render-service.ts, packages/react/src/{load-queue,runtime,use-resource}.ts*

mod draw;
mod memory;
mod plan;
pub mod queue;
#[cfg(feature = "ui")]
pub mod ui;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use vd_contracts::{
    DocumentClosed, DocumentOpened, DocumentRevised, ErrorDescription, MemoryRelease, OpenDocument, OpenLimits,
    Picture, PictureItem,
};
use vd_doc_rules::lru::LruCache;
use vd_kernel::{CommandRequest, Feature, InstallError, Installer};
use vd_paged_view::cache_key::cache_key;

pub use memory::{HIDDEN_DELAY, IDLE_POLL, IDLE_RELEASE, Suspended, Window, watch_power};
pub use plan::{Plan, PlanParams};

const MIB: u64 = 1024 * 1024;
/// Pages and tiles (ARCHITECTURE §16). A page of a retina screen takes 13 to 19 MiB.
pub const PAGE_BUDGET: u64 = 192 * MIB;
/// Thumbnails and other small items.
pub const SMALL_BUDGET: u64 = 24 * MIB;

/// The revision stands for everything that changes pixels: view, paper and layout.
fn key_of(document: &OpenDocument, item: &PictureItem) -> String {
    let hash = format!("r{}", document.revision);
    cache_key(&document.id.0.to_string(), item.index, item.scale, &hash, item.area.as_ref(), item.step)
}

/// What has been drawn, for the UI to show.
#[derive(Clone)]
pub struct Pictures {
    pages: LruCache<Arc<Picture>>,
    small: LruCache<Arc<Picture>>,
    /// Wanted pictures that could not be drawn.
    failed: BTreeMap<String, ErrorDescription>,
}

impl Pictures {
    fn new(page_budget: u64) -> Self {
        let size_of = |picture: &Arc<Picture>| picture.bytes();
        // Two caches, so a long list of thumbnails never pushes a page out
        let (pages, small) = (LruCache::new(page_budget, size_of), LruCache::new(SMALL_BUDGET, size_of));
        Self { pages, small, failed: BTreeMap::new() }
    }

    /// The picture of this very scale, once it is there. Hold it until its successor comes: a page shows the old one
    /// stretched meanwhile.
    #[must_use]
    pub fn get(&self, document: &OpenDocument, item: &PictureItem) -> Option<&Arc<Picture>> {
        let key = key_of(document, item);
        self.pages.peek(&key).or_else(|| self.small.peek(&key))
    }

    /// Why a wanted picture could not be drawn.
    #[must_use]
    pub fn failure(&self, document: &OpenDocument, item: &PictureItem) -> Option<&ErrorDescription> {
        self.failed.get(&key_of(document, item))
    }

    /// Bytes of all pictures, as pixels or as textures.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.pages.bytes() + self.small.bytes()
    }

    /// How many pictures there are.
    #[must_use]
    pub fn count(&self) -> usize {
        self.pages.len() + self.small.len()
    }
}

pub struct RenderFeature {
    limits: OpenLimits,
    page_budget: u64,
    hidden_delay: Duration,
}

impl RenderFeature {
    /// With the budget of the desktop app.
    #[must_use]
    pub fn new(limits: OpenLimits) -> Self {
        Self::with_budget(limits, PAGE_BUDGET)
    }

    #[must_use]
    pub fn with_budget(limits: OpenLimits, page_budget: u64) -> Self {
        Self { limits, page_budget, hidden_delay: HIDDEN_DELAY }
    }

    /// With another waiting time than `HIDDEN_DELAY`, for tests of the whole app.
    #[must_use]
    pub fn with_hidden_delay(self, hidden_delay: Duration) -> Self {
        Self { hidden_delay, ..self }
    }
}

impl Feature for RenderFeature {
    fn id(&self) -> &'static str {
        "render"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.slice(Pictures::new(self.page_budget))?;
        plan::install(installer, self.limits, self.page_budget)?;
        memory::install(installer, self.hidden_delay)?;
        // Another layout: every picture is out of date, and the same places want new ones
        installer.on(|_view, event: &DocumentRevised, out| out.push(CommandRequest::of::<plan::Forget>(event.0)));
        installer.on(|_view, event: &DocumentClosed, out| out.push(CommandRequest::of::<plan::Forget>(event.0)));
        // An app without documents has nothing to give back
        installer.on(|_view, _event: &DocumentOpened, out| out.push(CommandRequest::of::<memory::WatchIdle>(())));
        installer.on(|_view, _event: &MemoryRelease, out| out.push(CommandRequest::of::<plan::Release>(())));
        Ok(())
    }
}
