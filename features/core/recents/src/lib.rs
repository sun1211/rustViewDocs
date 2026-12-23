//! L3: recent files: name, source id, kind and time; 20 kept, 5 shown. The `settings` feature stores them, because v1.0
//! keeps both in one file. Everyone else sees a token in place of the path.
// Ported: $SRC packages/core/src/services/recent-files-service.ts, apps/desktop/src/engine/masked-viewer.ts

use serde_json::json;
use vd_contracts::{EngineError, Origin, RecentFile, RecentFiles};
use vd_doc_rules::find::is_js_space;
use vd_kernel::{Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, InstallError, Installer, Origins};
use vd_viewer_model::recents::{MAX_RECENTS, add_recent, filter_recent_files};

/// How many the home screen lists.
pub const HOME_RECENT_LIMIT: usize = 5;
/// How many it lists while the user filters: a filter reaches the files the short list hides.
pub const FILTERED_RECENT_LIMIT: usize = 8;

/// The recent files the home screen lists for the text in its filter field.
#[must_use]
pub fn home_recents(recents: &RecentFiles, filter: &str) -> Vec<RecentFile> {
    let is_blank = filter.trim_matches(is_js_space).is_empty();
    let limit = if is_blank { HOME_RECENT_LIMIT } else { FILTERED_RECENT_LIMIT };
    filter_recent_files(&recents.0, filter).into_iter().take(limit).collect()
}

/// The list with the real source ids (paths) and the token of each. Private: it stays in this feature.
#[derive(Clone, Default)]
struct Sources {
    /// Newest first.
    files: Vec<RecentFile>,
    /// Path and token, for the files in the list.
    tokens: Vec<(String, String)>,
    tokens_so_far: u64,
}

impl Sources {
    /// Replaces the list; a file that stays keeps its token.
    fn set(&mut self, files: Vec<RecentFile>) {
        self.files = files;
        // A file that left the list can no longer be opened by its token
        self.tokens.retain(|(path, _)| self.files.iter().any(|f| f.source_id == *path));
        for file in &self.files {
            if self.tokens.iter().all(|(path, _)| *path != file.source_id) {
                // A number says nothing about the file and is never used twice
                self.tokens_so_far += 1;
                self.tokens.push((file.source_id.clone(), format!("recent-{}", self.tokens_so_far)));
            }
        }
    }

    /// The list as others may see it.
    fn masked(&self) -> RecentFiles {
        let token = |path: &str| self.tokens.iter().find(|(p, _)| p == path).map(|(_, token)| token.clone());
        let mask = |f: &RecentFile| Some(RecentFile { source_id: token(&f.source_id)?, ..f.clone() });
        RecentFiles(self.files.iter().filter_map(mask).collect())
    }
}

/// Takes a new list and shows it.
fn update(ctx: &mut Ctx<'_>, files: Vec<RecentFile>) -> Result<(), CommandError> {
    let sources = ctx.slice_mut::<Sources>()?;
    sources.set(files);
    // The shared slice never holds a path
    let masked = sources.masked();
    *ctx.slice_mut::<RecentFiles>()? = masked;
    Ok(())
}

/// Hands the list to the feature that owns the file.
fn save(ctx: &mut Ctx<'_>) -> Result<(), CommandError> {
    let files = json!(ctx.slice::<Sources>()?.files);
    ctx.enqueue(CommandRequest::named("settings.saveRecents", files));
    Ok(())
}

/// Takes the stored list at start-up. Files opened before that stay on top.
pub struct Restore;

impl Command for Restore {
    const ID: &'static str = "recents.restore";
    type Params = Vec<RecentFile>;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Command]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, stored: Vec<RecentFile>) -> Result<(), CommandError> {
        let opened = ctx.slice::<Sources>()?.files.clone();
        // Oldest first, so the newest ends on top
        let merged = opened.iter().rev().fold(stored, |list, file| add_recent(&list, file.clone(), MAX_RECENTS));
        update(ctx, merged.into_iter().take(MAX_RECENTS).collect())?;
        // What was opened early is not in the file yet
        if opened.is_empty() { Ok(()) } else { save(ctx) }
    }
}

/// Records an opened file: display name, path, kind and time of opening.
pub struct Add;

impl Command for Add {
    const ID: &'static str = "recents.add";
    type Params = RecentFile;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, file: RecentFile) -> Result<(), CommandError> {
        let files = add_recent(&ctx.slice::<Sources>()?.files, file, MAX_RECENTS);
        update(ctx, files)?;
        save(ctx)
    }
}

/// Empties the list.
pub struct Clear;

impl Command for Clear {
    const ID: &'static str = "recents.clear";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        update(ctx, Vec::new())?;
        save(ctx)
    }
}

/// Opens a recent file by its token. The file may have moved since: `documents` looks again and reports it.
pub struct Open;

impl Command for Open {
    const ID: &'static str = "recents.open";
    type Params = String;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, token: String) -> Result<(), CommandError> {
        // Only a file of the list can be opened this way, so nobody can name a path
        let found = ctx.slice::<Sources>()?.tokens.iter().find(|(_, t)| *t == token).map(|(path, _)| path.clone());
        let path = found.ok_or_else(|| EngineError::NotFound { what: "recent file".into() })?;
        ctx.enqueue(CommandRequest::named("documents.open", json!({ "paths": [path] })));
        Ok(())
    }
}

pub struct RecentsFeature;

impl Feature for RecentsFeature {
    fn id(&self) -> &'static str {
        "recents"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // The shared list and the private one behind it
        installer.slice(RecentFiles::default())?;
        installer.slice(Sources::default())?;
        installer.command::<Restore>()?;
        installer.command::<Add>()?;
        installer.command::<Clear>()?;
        installer.command::<Open>()
    }
}
