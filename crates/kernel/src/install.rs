//! Features and what they install: slices, commands and event handlers.

use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;

use crate::command::{Command, CommandInfo, CommandRequest, Entry};
use crate::error::InstallError;
use crate::store::{ReadView, Slice, State};

pub trait Feature: Send + Sync + 'static {
    fn id(&self) -> &'static str;
    fn install(&self, installer: &mut Installer) -> Result<(), InstallError>;
}

/// Something that happened, told to other features after the commit.
pub trait Event: Any + Send + Sync {}

// The events of ARCHITECTURE §5.2 that features share are declared in contracts
impl Event for vd_contracts::SettingsChanged {}
impl Event for vd_contracts::EngineRestarted {}
impl Event for vd_contracts::MemoryRelease {}
impl Event for vd_contracts::DocumentOpened {}
impl Event for vd_contracts::DocumentRevised {}
impl Event for vd_contracts::DocumentClosed {}

pub(crate) type EventBox = Box<dyn Any + Send + Sync>;

/// The follow-up commands of an event handler: it can ask for nothing else.
#[derive(Default)]
pub struct Enqueue(pub(crate) Vec<CommandRequest>);

impl Enqueue {
    pub fn push(&mut self, request: CommandRequest) {
        self.0.push(request);
    }
}

type Handler = Box<dyn Fn(&ReadView, &dyn Any, &mut Enqueue) + Send + Sync>;

/// Everything the features installed.
#[derive(Default)]
pub(crate) struct Registry {
    commands: HashMap<&'static str, Entry>,
    /// Ids in install order, for menus and lists.
    order: Vec<&'static str>,
    handlers: HashMap<TypeId, Vec<Handler>>,
}

impl Registry {
    pub(crate) fn command(&self, id: &str) -> Option<&Entry> {
        self.commands.get(id)
    }

    pub(crate) fn infos(&self) -> impl Iterator<Item = CommandInfo> + '_ {
        self.order.iter().filter_map(|id| self.commands.get(id)).map(|entry| entry.info)
    }

    /// Calls the handlers of one event, in install order.
    pub(crate) fn publish(&self, view: &ReadView, event: &EventBox, out: &mut Enqueue) {
        // `**`: the event inside the box
        let event: &dyn Any = &**event;
        for handler in self.handlers.get(&event.type_id()).into_iter().flatten() {
            handler(view, event, out);
        }
    }
}

/// Handed to one feature at a time while the kernel is built.
pub struct Installer {
    pub(crate) feature: &'static str,
    pub(crate) state: State,
    pub(crate) registry: Registry,
}

impl Installer {
    /// Adds an app slice with its first value; this feature owns it.
    pub fn slice<T: Slice>(&mut self, value: T) -> Result<(), InstallError> {
        self.state.app.insert(self.feature, value).map_err(|owner| self.duplicate::<T>(owner))
    }

    /// Adds a slice that every new document starts with.
    pub fn document_slice<T: Slice>(&mut self, value: T) -> Result<(), InstallError> {
        self.state.document_template.insert(self.feature, value).map_err(|owner| self.duplicate::<T>(owner))
    }

    /// Registers a command.
    pub fn command<C: Command>(&mut self) -> Result<(), InstallError> {
        // Namespaced ids keep two features from meeting by accident
        if !is_namespaced(C::ID) {
            return Err(InstallError::BadCommandId(C::ID));
        }
        // A second command with this id would silently replace the first
        if let Some(entry) = self.registry.commands.get(C::ID) {
            let owner = entry.info.feature;
            return Err(InstallError::DuplicateCommand { id: C::ID, feature: self.feature, owner });
        }
        self.registry.commands.insert(C::ID, Entry::of::<C>(self.feature));
        self.registry.order.push(C::ID);
        Ok(())
    }

    /// Listens to an event. The handler sees the state after the commit and can only enqueue commands.
    pub fn on<E: Event>(&mut self, handler: impl Fn(&ReadView, &E, &mut Enqueue) + Send + Sync + 'static) {
        let typed = move |view: &ReadView, event: &dyn Any, out: &mut Enqueue| {
            if let Some(event) = event.downcast_ref::<E>() {
                handler(view, event, out);
            }
        };
        // Install order is the order of delivery
        self.registry.handlers.entry(TypeId::of::<E>()).or_default().push(Box::new(typed));
    }

    fn duplicate<T>(&self, owner: &'static str) -> InstallError {
        InstallError::DuplicateSlice { slice: type_name::<T>(), feature: self.feature, owner }
    }
}

/// `<feature>.<verb>`: exactly two parts, neither empty.
fn is_namespaced(id: &str) -> bool {
    id.split_once('.').is_some_and(|(feature, verb)| !feature.is_empty() && !verb.is_empty() && !verb.contains('.'))
}
