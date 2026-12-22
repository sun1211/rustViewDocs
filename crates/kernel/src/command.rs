//! Commands: the only way to change state (ARCHITECTURE §7.1, §7.2).

use std::any::Any;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use vd_contracts::Origin;

use crate::ctx::Ctx;
use crate::error::{CommandError, Message};
use crate::store::ReadView;

/// Who may ask for a command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origins {
    #[default]
    Any,
    /// For example `&[Origin::Job]` for a completion that no user, menu or test may forge.
    Only(&'static [Origin]),
}

impl Origins {
    fn allows(self, origin: Origin) -> bool {
        match self {
            // The default: every door is open, the checks after it are the same
            Self::Any => true,
            Self::Only(list) => list.contains(&origin),
        }
    }
}

/// Where a menu shows the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuPlace {
    /// i18n key of the menu.
    pub menu: &'static str,
    /// Entries of one group stand together, groups are separated.
    pub group: u8,
    pub order: u16,
}

/// What menus, the palette and shortcuts need to know; metadata only, never behaviour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandMeta {
    /// i18n key; empty for a command the user never sees by name.
    pub label: &'static str,
    pub icon: Option<&'static str>,
    pub shortcut: Option<&'static str>,
    pub menu: Option<MenuPlace>,
    pub origins: Origins,
}

pub trait Command: Send + Sync + 'static {
    /// `<feature>.<verb>`.
    const ID: &'static str;
    /// Serialisable, so the control channel can send them. A field that cannot be (a bitmap, a document handle)
    /// is `#[serde(skip)]`; inside the app parameters are handed over as they are.
    type Params: DeserializeOwned + Serialize + Send + 'static;
    type Output: Serialize;

    #[must_use]
    fn metadata() -> CommandMeta {
        CommandMeta::default()
    }

    /// Whether the command can run now; the reason is shown to the user.
    fn enabled(_view: &ReadView, _params: &Self::Params) -> Result<(), Message> {
        Ok(())
    }

    /// Writes the feature's own slices and records events, effects, jobs and follow-ups. No I/O (I6): `Ctx` offers none.
    fn run(ctx: &mut Ctx<'_>, params: Self::Params) -> Result<Self::Output, CommandError>;
}

pub(crate) enum Params {
    Json(Value),
    Typed(Box<dyn Any + Send>),
}

/// A command id with its parameters.
pub struct CommandRequest {
    pub(crate) id: String,
    pub(crate) params: Params,
}

impl CommandRequest {
    /// A request to a command of the same feature. The parameters are moved, never serialised.
    #[must_use]
    pub fn of<C: Command>(params: C::Params) -> Self {
        Self { id: C::ID.to_owned(), params: Params::Typed(Box::new(params)) }
    }

    /// A request by id: to a command of another feature, or from outside.
    #[must_use]
    pub fn named(id: &str, params: Value) -> Self {
        Self { id: id.to_owned(), params: Params::Json(params) }
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// One registered command, as contributed to menus, the palette, shortcuts and the control channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandInfo {
    pub id: &'static str,
    pub feature: &'static str,
    pub meta: CommandMeta,
}

type Checked = Box<dyn Any + Send>;

/// A command without its types.
pub(crate) struct Entry {
    pub info: CommandInfo,
    parse: fn(Params) -> Option<Checked>,
    enabled: fn(&ReadView, &Checked) -> Result<(), CommandError>,
    run: fn(&mut Ctx<'_>, Checked) -> Result<Value, CommandError>,
}

impl Entry {
    pub(crate) fn of<C: Command>(feature: &'static str) -> Self {
        // The three functions know the types; the registry holds only their addresses
        Self {
            info: CommandInfo { id: C::ID, feature, meta: C::metadata() },
            parse: parse::<C>,
            enabled: enabled::<C>,
            run: run::<C>,
        }
    }

    /// Policy, parameters and `enabled`: everything that must hold before a command runs, for every origin (I3).
    pub(crate) fn check(&self, view: &ReadView, params: Params, origin: Origin) -> Result<Checked, CommandError> {
        // Origin first: a forbidden caller learns nothing about the parameters
        if !self.info.meta.origins.allows(origin) {
            return Err(CommandError::Forbidden { id: self.info.id.to_owned(), origin });
        }
        let params = (self.parse)(params).ok_or_else(|| self.bad_params())?;
        (self.enabled)(view, &params)?;
        Ok(params)
    }

    pub(crate) fn run(&self, ctx: &mut Ctx<'_>, params: Checked) -> Result<Value, CommandError> {
        (self.run)(ctx, params)
    }

    fn bad_params(&self) -> CommandError {
        CommandError::InvalidParams { id: self.info.id.to_owned() }
    }
}

fn parse<C: Command>(params: Params) -> Option<Checked> {
    match params {
        // The serde error is dropped: it can quote a value (I15)
        Params::Json(value) => serde_json::from_value::<C::Params>(value).ok().map(|p| Box::new(p) as Checked),
        // The right type is certain unless two commands share an id, which the registry refuses
        Params::Typed(params) => params.is::<C::Params>().then_some(params),
    }
}

fn enabled<C: Command>(view: &ReadView, params: &Checked) -> Result<(), CommandError> {
    let params = params.downcast_ref::<C::Params>().ok_or_else(mismatch)?;
    C::enabled(view, params).map_err(CommandError::Disabled)
}

fn run<C: Command>(ctx: &mut Ctx<'_>, params: Checked) -> Result<Value, CommandError> {
    let params = params.downcast::<C::Params>().map_err(|_| mismatch())?;
    let output = C::run(ctx, *params)?;
    // Before the commit, so an output that cannot be written fails the whole command
    serde_json::to_value(output).map_err(|_| CommandError::internal("output is not serialisable"))
}

fn mismatch() -> CommandError {
    CommandError::internal("parameters of another type")
}
