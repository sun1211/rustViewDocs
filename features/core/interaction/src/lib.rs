//! L3: questions and notices for the user. Features ask, the UI shows the oldest question and answers it, and the answer
//! goes back as a command. No UI code runs here.
// Ported: $SRC packages/core/src/services/viewer-dialogs.ts, packages/ui-dom/src/screens/viewer-app.tsx (panels)

#[cfg(feature = "ui")]
pub mod ui;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use vd_contracts::{Warning, WarningCode};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer};

/// What the UI must show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Dialog {
    /// `retry` after a wrong password.
    Password { file_name: String, retry: bool, attempt: u32 },
    /// The URL is shown to the user and never logged.
    ExternalLink { url: String },
    /// A file above the soft size limit.
    LargeFile { file_name: String, bytes: u64, soft_limit: u64 },
    /// Warnings of the reader and fonts that were replaced; opening does not wait for it.
    Warnings { file_name: String, warnings: Vec<Warning>, missing_fonts: Vec<String> },
}

impl Dialog {
    /// How many replaced fonts get a line of their own: none when a warning says it already.
    #[must_use]
    pub fn font_notice(&self) -> Option<usize> {
        // Only the warnings dialog knows fonts
        let Self::Warnings { warnings, missing_fonts, .. } = self else { return None };
        let is_told = warnings.iter().any(|w| w.code == WarningCode::FontsSubstituted);
        (!missing_fonts.is_empty() && !is_told).then_some(missing_fonts.len())
    }

    /// The answer as the asking feature gets it: an answer of the wrong type counts as "no".
    fn answer(&self, answer: Option<DialogAnswer>) -> Value {
        match (self, answer) {
            // Only a text is a password; anything else is a cancel
            (Self::Password { .. }, Some(DialogAnswer::Text(password))) => Value::String(password),
            (Self::Password { .. } | Self::Warnings { .. }, _) => Value::Null,
            (_, answer) => Value::Bool(matches!(answer, Some(DialogAnswer::Yes(true)))),
        }
    }
}

/// What the UI answers with; no answer is a cancel. Not `Debug`: a text is a password.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DialogAnswer {
    Yes(bool),
    Text(String),
}

/// The command that gets the answer: `params` with the field `answer` added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub command: String,
    #[serde(default)]
    pub params: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
struct Pending {
    id: String,
    dialog: Dialog,
    reply: Option<Reply>,
}

/// A window over the document that the user opened; it asks nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Panel {
    Properties,
    Shortcuts,
    /// The search over commands, files and text; its own feature draws it.
    Palette,
    /// The same, over the text of the open documents only.
    PaletteContent,
}

/// The waiting dialogs, first in, first out, and the open panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dialogs {
    queue: Vec<Pending>,
    pub panel: Option<Panel>,
    asked_so_far: u64,
}

impl Dialogs {
    /// The dialog to show now with its id: the oldest one without an answer.
    #[must_use]
    pub fn current(&self) -> Option<(&str, &Dialog)> {
        self.queue.first().map(|p| (p.id.as_str(), &p.dialog))
    }
}

/// Sends an answer to the feature that asked.
fn reply(ctx: &mut Ctx<'_>, pending: Pending, answer: Option<DialogAnswer>) {
    let Some(Reply { command, mut params }) = pending.reply else { return };
    params.insert("answer".to_owned(), pending.dialog.answer(answer));
    ctx.enqueue(CommandRequest::named(&command, Value::Object(params)));
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AskParams {
    pub dialog: Dialog,
    #[serde(default)]
    pub reply: Option<Reply>,
}

/// Queues a dialog; the output is its id.
pub struct Ask;

impl Command for Ask {
    const ID: &'static str = "interaction.ask";
    type Params = AskParams;
    type Output = String;

    fn run(ctx: &mut Ctx<'_>, AskParams { dialog, reply }: AskParams) -> Result<String, CommandError> {
        // Ids are never used twice, so a late answer cannot hit a newer dialog
        let dialogs = ctx.slice_mut::<Dialogs>()?;
        dialogs.asked_so_far += 1;
        let id = format!("dialog-{}", dialogs.asked_so_far);
        dialogs.queue.push(Pending { id: id.clone(), dialog, reply });
        Ok(id)
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerParams {
    pub id: String,
    #[serde(default)]
    pub answer: Option<DialogAnswer>,
}

/// Answers a dialog; an id that is unknown or already answered is ignored.
pub struct Answer;

impl Command for Answer {
    const ID: &'static str = "interaction.answer";
    type Params = AnswerParams;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, AnswerParams { id, answer }: AnswerParams) -> Result<(), CommandError> {
        // A stale or repeated answer finds nothing
        let queue = &mut ctx.slice_mut::<Dialogs>()?.queue;
        let Some(at) = queue.iter().position(|p| p.id == id) else { return Ok(()) };
        // Gone before the reply runs, so the next dialog shows at once
        let pending = queue.remove(at);
        reply(ctx, pending, answer);
        Ok(())
    }
}

/// Cancels every dialog (the window closes): everyone who waits gets "no".
pub struct CancelAll;

impl Command for CancelAll {
    const ID: &'static str = "interaction.cancelAll";
    type Params = ();
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, (): ()) -> Result<(), CommandError> {
        // The replies run later, so one that asks again meets an empty queue
        for pending in std::mem::take(&mut ctx.slice_mut::<Dialogs>()?.queue) {
            reply(ctx, pending, None);
        }
        Ok(())
    }
}

/// Opens a panel in place of the open one, or closes it.
pub struct ShowPanel;

impl Command for ShowPanel {
    const ID: &'static str = "interaction.showPanel";
    type Params = Option<Panel>;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, panel: Option<Panel>) -> Result<(), CommandError> {
        ctx.slice_mut::<Dialogs>()?.panel = panel;
        Ok(())
    }
}

pub struct InteractionFeature;

impl Feature for InteractionFeature {
    fn id(&self) -> &'static str {
        "interaction"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // One slice for the queue and the panel
        installer.slice(Dialogs::default())?;
        installer.command::<Ask>()?;
        installer.command::<Answer>()?;
        installer.command::<CancelAll>()?;
        installer.command::<ShowPanel>()
    }
}
