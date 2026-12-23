//! L3: the view preferences and the file they live in. The file also holds the recent files; the `recents` feature owns
//! that list and sends it here to be stored.
// Ported: $SRC packages/core/src/services/settings-service.ts, packages/ui-dom/src/screens/viewer-app.tsx (first launch)

pub mod codec;

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{AppTheme, Origin, RecentFile, SettingsChanged, ViewSettings};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Effect, Feature, InstallError, Installer, JobEnv, JobKey,
    JobSpec, Origins, Pool,
};
use vd_viewer_model::view_settings::{DEFAULT_VIEW_SETTINGS, ViewSettingsPatch, update_view_settings};

use crate::codec::{SETTINGS_KEY, SettingsDocument, decode_settings, encode_settings};

/// What is known of the file. Private: others read `ViewSettings`.
#[derive(Clone)]
enum File {
    /// Not read yet. Writing now would lose what is in it, so changes wait here.
    Unread(Vec<ViewSettingsPatch>),
    Read(SettingsDocument),
}

/// What the start-up job found.
#[derive(Serialize, Deserialize)]
pub struct Found {
    raw: Option<String>,
    /// The system's theme, when no theme was chosen before.
    theme: Option<AppTheme>,
}

/// Reads the settings, once, at start-up.
pub struct Load;

impl Command for Load {
    const ID: &'static str = "settings.load";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        let run = |env: &JobEnv<'_>| {
            let raw = env.platform.store.get(SETTINGS_KEY);
            // The system is asked only as long as no theme was chosen; without an answer the UI decides for itself
            let is_chosen = raw.as_deref().and_then(decode_settings).is_some_and(|d| d.view.app_theme.is_some());
            let theme = if is_chosen { None } else { env.platform.theme.theme().ok() };
            CommandRequest::of::<Loaded>(Found { raw, theme })
        };
        // One key: a second request replaces the first
        let key = Some(JobKey(Self::ID.to_owned()));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "read settings", run: Box::new(run) });
        Ok(())
    }
}

/// Takes the settings that were read.
pub struct Loaded;

impl Command for Loaded {
    const ID: &'static str = "settings.loaded";
    type Params = Found;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Job]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, Found { raw, theme }: Found) -> Result<(), CommandError> {
        // Read once: a second read must not undo later changes
        let File::Unread(waiting) = ctx.slice::<File>()?.clone() else { return Ok(()) };
        let decoded = raw.as_deref().map(decode_settings);
        // A damaged file is left alone until the user changes something: it may still be repaired by hand
        let is_damaged = matches!(decoded, Some(None));
        let mut document = decoded.flatten().unwrap_or_default();
        // First launch: the system's theme becomes the choice
        let is_first = document.view.app_theme.is_none() && theme.is_some();
        document.view =
            update_view_settings(&document.view, &ViewSettingsPatch { app_theme: theme, ..Default::default() });
        // What the user changed while the file was read wins over it
        for patch in &waiting {
            document.view = update_view_settings(&document.view, patch);
        }
        // The other owner of the file gets its part
        ctx.enqueue(CommandRequest::named("recents.restore", json!(document.recents)));
        let must_write = !waiting.is_empty() || (is_first && !is_damaged);
        store(ctx, document, must_write)
    }
}

/// Keeps the document, shows its preferences and, when asked, writes the file.
fn store(ctx: &mut Ctx<'_>, document: SettingsDocument, must_write: bool) -> Result<(), CommandError> {
    show(ctx, document.view.clone())?;
    // The write runs after the commit, on the Io pool
    if must_write {
        ctx.effect(Effect::WriteValue { key: SETTINGS_KEY.to_owned(), value: encode_settings(&document) });
    }
    *ctx.slice_mut::<File>()? = File::Read(document);
    Ok(())
}

/// Publishes the preferences when they differ.
fn show(ctx: &mut Ctx<'_>, view: ViewSettings) -> Result<(), CommandError> {
    // An event without a change would make every listener work for nothing
    if *ctx.slice::<ViewSettings>()? != view {
        *ctx.slice_mut::<ViewSettings>()? = view;
        ctx.emit(SettingsChanged);
    }
    Ok(())
}

/// Changes preferences and stores them.
pub struct Update;

impl Command for Update {
    const ID: &'static str = "settings.update";
    type Params = ViewSettingsPatch;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, patch: ViewSettingsPatch) -> Result<(), CommandError> {
        match ctx.slice::<File>()?.clone() {
            // Shown at once, stored after the file was read
            File::Unread(mut waiting) => {
                let view = update_view_settings(ctx.slice::<ViewSettings>()?, &patch);
                show(ctx, view)?;
                waiting.push(patch);
                *ctx.slice_mut::<File>()? = File::Unread(waiting);
                Ok(())
            }
            // Written each time, as `$SRC` does
            File::Read(mut document) => {
                document.view = update_view_settings(&document.view, &patch);
                store(ctx, document, true)
            }
        }
    }
}

/// Stores the list of the `recents` feature.
pub struct SaveRecents;

impl Command for SaveRecents {
    const ID: &'static str = "settings.saveRecents";
    type Params = Vec<RecentFile>;
    type Output = ();

    fn metadata() -> CommandMeta {
        CommandMeta { origins: Origins::Only(&[Origin::Command]), ..CommandMeta::default() }
    }

    fn run(ctx: &mut Ctx<'_>, recents: Vec<RecentFile>) -> Result<(), CommandError> {
        match ctx.slice::<File>()?.clone() {
            // `recents.restore` sends the merged list again after the file was read
            File::Unread(_) => Ok(()),
            File::Read(document) => store(ctx, SettingsDocument { recents, ..document }, true),
        }
    }
}

pub struct SettingsFeature;

impl Feature for SettingsFeature {
    fn id(&self) -> &'static str {
        "settings"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // The shared preferences and the private state of the file
        installer.slice(DEFAULT_VIEW_SETTINGS)?;
        installer.slice(File::Unread(Vec::new()))?;
        installer.command::<Load>()?;
        installer.command::<Loaded>()?;
        installer.command::<Update>()?;
        installer.command::<SaveRecents>()
    }
}
