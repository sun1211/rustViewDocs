//! Typed errors (`$SRC` `errors/index.ts`), classified by variant, never by message text. Messages are for
//! developers; users see `describe()`, an i18n key with parameters that never holds document content.

/// Every error the engine and the app report.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum EngineError {
    /// Not a format the engine reads; `legacy` = a known old binary variant.
    #[error("unsupported format: {format}")]
    UnsupportedFormat { format: String, legacy: bool },
    #[error("password required")]
    NeedsPassword,
    #[error("wrong password")]
    WrongPassword,
    /// Damaged bytes; `reason` holds no content.
    #[error("corrupt document: {reason}")]
    CorruptDocument { reason: String },
    /// A named limit was exceeded.
    #[error("limit exceeded: {limit}")]
    Limit { limit: String, value: Option<u64>, max: Option<u64> },
    #[error("timed out: {operation}")]
    Timeout { operation: String },
    #[error("out of memory")]
    OutOfMemory,
    /// The engine crashed or hit an internal bug: the document is lost, the app is not.
    #[error("{message}")]
    Engine { message: String },
    #[error("engine unavailable: {engine}")]
    EngineUnavailable { engine: String },
    #[error("unsupported here: {feature}")]
    UnsupportedOnPlatform { feature: String },
    #[error("not found: {what}")]
    NotFound { what: String },
    #[error("permission denied")]
    Permission,
    #[error("invalid: {field}")]
    Validation { field: String },
    #[error("{message}")]
    Storage { message: String },
    /// The UI treats this as "no error".
    #[error("cancelled")]
    Cancelled,
}

impl EngineError {
    /// The document or the request ended while the call was on its way: nothing to show and nothing to log.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        matches!(self, Self::Cancelled | Self::NotFound { .. })
    }
}

/// A parameter of a translatable message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorParam {
    Text(String),
    Number(u64),
}

/// An i18n key with its parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorDescription {
    pub key: String,
    pub params: Vec<(&'static str, ErrorParam)>,
}

impl EngineError {
    /// The stable machine-readable kind, also the i18n key suffix.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        self.names().0
    }

    /// The `$SRC` class name, as the oracle records it.
    #[must_use]
    pub fn class_name(&self) -> &'static str {
        self.names().1
    }

    fn names(&self) -> (&'static str, &'static str) {
        // First name: the i18n key suffix; second: the `$SRC` class, which the oracle stores
        // Kept together so the two cannot drift apart
        // One arm per variant: a new error cannot be left without a name
        match self {
            Self::UnsupportedFormat { .. } => ("unsupported-format", "UnsupportedFormatError"),
            Self::NeedsPassword => ("needs-password", "NeedsPasswordError"),
            Self::WrongPassword => ("wrong-password", "WrongPasswordError"),
            Self::CorruptDocument { .. } => ("corrupt", "CorruptDocumentError"),
            Self::Limit { .. } => ("limit", "LimitError"),
            Self::Timeout { .. } => ("timeout", "TimeoutError"),
            Self::OutOfMemory => ("out-of-memory", "OutOfMemoryError"),
            Self::Engine { .. } => ("engine", "EngineError"),
            Self::EngineUnavailable { .. } => ("engine-unavailable", "EngineUnavailableError"),
            Self::UnsupportedOnPlatform { .. } => ("unsupported-on-platform", "UnsupportedOnPlatformError"),
            Self::NotFound { .. } => ("not-found", "NotFoundError"),
            Self::Permission => ("permission", "PermissionError"),
            Self::Validation { .. } => ("validation", "ValidationError"),
            Self::Storage { .. } => ("storage", "StorageError"),
            Self::Cancelled => ("cancelled", "CancelledError"),
        }
    }

    /// The message key and parameters shown to the user (`describeError`).
    #[must_use]
    pub fn describe(&self) -> ErrorDescription {
        match self {
            // Limits say which limit and its maximum
            Self::Limit { limit, max, .. } => ErrorDescription {
                key: "error.limit".into(),
                params: vec![("limit", ErrorParam::Text(limit.clone())), ("max", ErrorParam::Number(max.unwrap_or(0)))],
            },
            // A legacy format says that converting the file would help
            Self::UnsupportedFormat { format, legacy } => ErrorDescription {
                key: if *legacy { "error.legacy-format" } else { "error.unsupported-format" }.into(),
                params: vec![("format", ErrorParam::Text(format.clone()))],
            },
            _ => ErrorDescription { key: format!("error.{}", self.kind()), params: Vec::new() },
        }
    }
}
