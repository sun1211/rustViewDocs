//! L3: following a link: inside the document it navigates, a web or mail address asks first, anything else is blocked.
//! Nothing a link leads to is ever loaded by the app.
// Ported: $SRC packages/core/src/services/link-service.ts, packages/ui-dom/src/screens/links.ts

#[cfg(feature = "ui")]
pub mod ui;

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{
    DocId, DocumentKind, EngineDocument, LinkTarget, OpenDocument, OpenDocuments, Origin, OutlineItem, OutlineKind,
};
use vd_formats::{LinkClass, classify_link};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Effect, Feature, InstallError, Installer, JobEnv, JobKey,
    JobSpec, Origins, Pool, i18n::t,
};
use vd_viewer_model::links::{NavigationTarget, resolve_navigation};

/// "Don't ask again for this document". It ends with the document and is never saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinkTrust(pub bool);

/// For commands that only this feature's own jobs and questions may run.
fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivateParams {
    pub doc: DocId,
    pub target: LinkTarget,
}

/// Follows a link of a document. One that was closed in the meantime does nothing.
pub struct Activate;

impl Command for Activate {
    const ID: &'static str = "links.activate";
    type Params = ActivateParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, ActivateParams { doc, target }: ActivateParams) -> Result<(), CommandError> {
        let LinkTarget::Url { url } = target else { return follow(ctx, doc, target) };
        match classify_link(&url) {
            // "#anchor" is a bookmark
            LinkClass::Internal { anchor } => follow(ctx, doc, LinkTarget::Bookmark { name: anchor }),
            // Never reaches the dialog or the system
            LinkClass::Blocked { .. } => {
                if is_open(ctx, doc)? {
                    notify(ctx, "ui.link.blocked", "warning");
                }
                Ok(())
            }
            LinkClass::External { url, .. } => {
                let Ok(LinkTrust(is_trusted)) = ctx.document::<LinkTrust>(doc).copied() else { return Ok(()) };
                if is_trusted {
                    ctx.effect(Effect::OpenUrl(url.as_str().to_owned()));
                    return Ok(());
                }
                // The answer comes to `links.answered`
                let reply = json!({ "command": Answered::ID, "params": { "doc": doc, "url": url.as_str() } });
                let dialog = json!({ "kind": "external-link", "url": url.as_str() });
                ctx.enqueue(CommandRequest::named("interaction.ask", json!({ "dialog": dialog, "reply": reply })));
                Ok(())
            }
        }
    }
}

fn is_open(ctx: &Ctx<'_>, doc: DocId) -> Result<bool, CommandError> {
    Ok(ctx.slice::<OpenDocuments>()?.get(doc).is_some())
}

fn notify(ctx: &mut Ctx<'_>, key: &str, level: &str) {
    ctx.enqueue(CommandRequest::named("notifications.show", json!({ "message": t(key, &[]), "level": level })));
}

/// A link that stays in the document.
fn follow(ctx: &mut Ctx<'_>, doc: DocId, target: LinkTarget) -> Result<(), CommandError> {
    let Some(document) = ctx.slice::<OpenDocuments>()?.get(doc).cloned() else { return Ok(()) };
    let LinkTarget::Bookmark { name } = target else {
        // The target itself says where
        let to = resolve_navigation(&target, |_| None);
        return arrive(ctx, &document, to);
    };
    // Only the engine knows where a bookmark is; a newer link replaces the search for this one
    let key = Some(JobKey(format!("links/{}", doc.0)));
    let run = move |_: &JobEnv<'_>| {
        let page = page_of(&read_outline(&document.handle.lock()), &name);
        CommandRequest::of::<Found>(FoundParams { doc, page })
    };
    ctx.start_job(JobSpec { pool: Pool::Io, key, name: "find bookmark", run: Box::new(run) });
    Ok(())
}

/// The outline of the kinds that have pages; a bookmark leads to a page and nowhere else.
fn read_outline(document: &EngineDocument) -> Vec<OutlineItem> {
    match document {
        // Headings and bookmarks
        EngineDocument::Word(handle) => handle.outline(),
        EngineDocument::Pdf(handle) => handle.outline(),
        // Artboards and screens count as pages
        EngineDocument::Vector(handle) => handle.outline(),
        EngineDocument::Design(handle) => handle.outline(),
        EngineDocument::Slides(_) | EngineDocument::Sheet(_) => Vec::new(),
    }
}

/// The page of the first entry with this title, an entry before those below it.
fn page_of(items: &[OutlineItem], name: &str) -> Option<u32> {
    items.iter().find_map(|item| {
        let is_it = item.title == name && item.target.kind == OutlineKind::Page;
        // As deep as the outline, whose depth the engine limits
        if is_it { Some(item.target.index) } else { page_of(&item.children, name) }
    })
}

/// Goes where the link leads, as far as this kind of document has such a place.
fn arrive(ctx: &mut Ctx<'_>, document: &OpenDocument, to: Option<NavigationTarget>) -> Result<(), CommandError> {
    let (doc, kind) = (document.id, document.kind);
    // A bookmark that is not there, or not a cell
    let Some(to) = to else {
        notify(ctx, "ui.link.dead", "info");
        return Ok(());
    };
    let request = match (to, kind) {
        (NavigationTarget::Cell { sheet, row, col }, DocumentKind::Sheet) => {
            // A sheet that is not there stands for the first one, as in v1.0
            let sheet = document.sheets.iter().position(|s| s.name == sheet).unwrap_or(0);
            CommandRequest::named("sheet.goTo", json!({ "doc": doc, "sheet": sheet, "row": row, "col": col }))
        }
        // Pages glide, slides change at once
        (NavigationTarget::Slide { slide }, DocumentKind::Slides) => {
            CommandRequest::named("view.goTo", json!({ "doc": doc, "page": slide }))
        }
        (
            NavigationTarget::Slide { .. } | NavigationTarget::Page { .. },
            DocumentKind::Slides | DocumentKind::Sheet,
        ) => {
            return Ok(());
        }
        (NavigationTarget::Slide { slide: page } | NavigationTarget::Page { page }, _) => {
            CommandRequest::named("view.goTo", json!({ "doc": doc, "page": page, "isSmooth": true }))
        }
        // Cells of a page, and the actions of a show, which is driven by its own keys
        (NavigationTarget::Cell { .. } | NavigationTarget::ShowAction { .. }, _) => return Ok(()),
    };
    ctx.enqueue(request);
    Ok(())
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct FoundParams {
    doc: DocId,
    page: Option<u32>,
}

/// The engine was asked for a bookmark.
struct Found;

impl Command for Found {
    const ID: &'static str = "links.found";
    type Params = FoundParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, FoundParams { doc, page }: FoundParams) -> Result<(), CommandError> {
        // Closed while the engine looked
        let Some(document) = ctx.slice::<OpenDocuments>()?.get(doc).cloned() else { return Ok(()) };
        arrive(ctx, &document, page.map(|page| NavigationTarget::Page { page }))
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct AnsweredParams {
    doc: DocId,
    url: String,
    answer: bool,
}

/// The user said whether to open the address.
struct Answered;

impl Command for Answered {
    const ID: &'static str = "links.answered";
    type Params = AnsweredParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Command])
    }

    fn run(ctx: &mut Ctx<'_>, AnsweredParams { doc, url, answer }: AnsweredParams) -> Result<(), CommandError> {
        // Closed while the question was on screen
        if !answer || !is_open(ctx, doc)? {
            return Ok(());
        }
        // Classified again: only an address that passed the policy reaches the system
        if let LinkClass::External { url, .. } = classify_link(&url) {
            ctx.effect(Effect::OpenUrl(url.as_str().to_owned()));
        }
        Ok(())
    }
}

/// Opens the web and mail links of this document without asking, until it is closed.
pub struct Trust;

impl Command for Trust {
    const ID: &'static str = "links.trust";
    type Params = DocId;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
        ctx.document_mut::<LinkTrust>(doc)?.0 = true;
        Ok(())
    }
}

pub struct LinksFeature;

impl Feature for LinksFeature {
    fn id(&self) -> &'static str {
        "links"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // Gone with its document
        installer.document_slice(LinkTrust::default())?;
        installer.command::<Activate>()?;
        installer.command::<Found>()?;
        installer.command::<Answered>()?;
        installer.command::<Trust>()
    }
}
