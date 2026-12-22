//! The error kinds of a command (ARCHITECTURE §11) and of installing a feature.

use vd_contracts::{EngineError, ErrorDescription, Origin};

/// A translatable text for the user: an i18n key with parameters.
pub type Message = ErrorDescription;

/// Why a command did not run or did not succeed. Nothing was changed in any of these cases (I2).
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum CommandError {
    #[error("unknown command")]
    Unknown { id: String },
    /// The parameters do not fit; no value is quoted, because it may be document content (I15).
    #[error("invalid parameters")]
    InvalidParams { id: String },
    #[error("not allowed from this origin")]
    Forbidden { id: String, origin: Origin },
    #[error("needs confirmation")]
    NeedsConfirm(Message),
    #[error("disabled")]
    Disabled(Message),
    /// The user sees `message`; `detail` is for developers and holds no content, path or password.
    #[error("failed: {detail}")]
    Failed { message: Message, detail: String },
    /// A bug in the app.
    #[error("internal: {detail}")]
    Internal { detail: String },
}

impl CommandError {
    /// The name of the kind, for the dispatcher log.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        // One name per variant of ARCHITECTURE §11
        match self {
            // The text of a message or detail is never part of the name
            Self::Unknown { .. } => "unknown",
            Self::InvalidParams { .. } => "invalid-params",
            Self::Forbidden { .. } => "forbidden",
            Self::NeedsConfirm(_) => "needs-confirm",
            Self::Disabled(_) => "disabled",
            Self::Failed { .. } => "failed",
            Self::Internal { .. } => "internal",
        }
    }

    pub(crate) fn internal(detail: impl Into<String>) -> Self {
        Self::Internal { detail: detail.into() }
    }
}

/// Engine and platform errors become `Failed` with the text of `describe()`; the kind is safe to log.
impl From<EngineError> for CommandError {
    fn from(error: EngineError) -> Self {
        Self::Failed { message: error.describe(), detail: error.kind().to_owned() }
    }
}

/// Why the kernel could not be built. Each is a mistake in the code, except `Threads`.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("feature {0} is installed twice")]
    DuplicateFeature(&'static str),
    #[error("command {id} of {feature} already belongs to {owner}")]
    DuplicateCommand { id: &'static str, feature: &'static str, owner: &'static str },
    #[error("command id {0:?} is not `<feature>.<verb>`")]
    BadCommandId(&'static str),
    #[error("slice {slice} of {feature} already belongs to {owner}")]
    DuplicateSlice { slice: &'static str, feature: &'static str, owner: &'static str },
    #[error("worker threads: {0}")]
    Threads(std::io::Error),
}
