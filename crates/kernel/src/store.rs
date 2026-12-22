//! The store: app slices and per-document slices, each owned by one feature (ARCHITECTURE §6).
//!
//! A state is a map of `Arc`s. A command works on a draft, which shares every slice with the store until it writes
//! one; dropping the draft is therefore all it takes to undo a failed command (I2).

use std::any::{Any, TypeId, type_name};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use vd_contracts::{DocId, EngineError};

use crate::error::CommandError;

/// State a feature keeps. A write clones it, so large data belongs behind an `Arc` inside.
pub trait Slice: Any + Clone + Send + Sync {}
impl<T: Any + Clone + Send + Sync> Slice for T {}

/// The object-safe side of `Slice`.
trait AnySlice: Any + Send + Sync {
    fn copy(&self) -> Arc<dyn AnySlice>;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Slice> AnySlice for T {
    fn copy(&self) -> Arc<dyn AnySlice> {
        Arc::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[derive(Clone)]
struct Cell {
    owner: &'static str,
    value: Arc<dyn AnySlice>,
}

/// Slices by type.
#[derive(Clone, Default)]
pub(crate) struct Slices(HashMap<TypeId, Cell>);

impl Slices {
    /// Adds a slice; the error is the owner of the one that is already there.
    pub(crate) fn insert<T: Slice>(&mut self, owner: &'static str, value: T) -> Result<(), &'static str> {
        // A type is one slice, so it can have only one owner
        if let Some(cell) = self.0.get(&TypeId::of::<T>()) {
            return Err(cell.owner);
        }
        self.0.insert(TypeId::of::<T>(), Cell { owner, value: Arc::new(value) });
        Ok(())
    }

    fn get<T: Slice>(&self) -> Option<&T> {
        // `*`: the value inside the Arc, not the Arc, which is a slice type too
        self.0.get(&TypeId::of::<T>()).and_then(|cell| (*cell.value).as_any().downcast_ref())
    }

    pub(crate) fn require<T: Slice>(&self) -> Result<&T, CommandError> {
        self.get().ok_or_else(not_installed::<T>)
    }

    pub(crate) fn get_mut<T: Slice>(&mut self, feature: &'static str) -> Result<&mut T, CommandError> {
        let cell = self.0.get_mut(&TypeId::of::<T>()).ok_or_else(not_installed::<T>)?;
        // Only the owner writes a slice, also a shared one that others can name (§6)
        if cell.owner != feature {
            return Err(CommandError::internal(format!("{feature} may not write a slice of {}", cell.owner)));
        }
        // Copy on the first write: the store and every read view keep the value they have
        if Arc::get_mut(&mut cell.value).is_none() {
            cell.value = (*cell.value).copy();
        }
        Arc::get_mut(&mut cell.value).and_then(|value| value.as_any_mut().downcast_mut()).ok_or_else(not_installed::<T>)
    }
}

fn not_installed<T>() -> CommandError {
    CommandError::internal(format!("slice {} is not installed", type_name::<T>()))
}

/// A closed document is a normal case for a late command, not a bug: the user sees "not found".
fn closed() -> EngineError {
    EngineError::NotFound { what: "document".into() }
}

/// One version of the whole state.
#[derive(Clone, Default)]
pub(crate) struct State {
    pub version: u64,
    pub app: Slices,
    /// What every new document starts with.
    pub document_template: Slices,
    documents: BTreeMap<DocId, Arc<Slices>>,
    last_doc: u64,
}

impl State {
    pub(crate) fn create_document(&mut self) -> DocId {
        // Ids only grow, so a late message about a closed document cannot hit a new one
        self.last_doc += 1;
        let id = DocId(self.last_doc);
        self.documents.insert(id, Arc::new(self.document_template.clone()));
        id
    }

    pub(crate) fn close_document(&mut self, id: DocId) -> bool {
        self.documents.remove(&id).is_some()
    }

    pub(crate) fn document<T: Slice>(&self, id: DocId) -> Result<&T, CommandError> {
        self.documents.get(&id).ok_or_else(closed)?.require()
    }

    pub(crate) fn document_mut<T: Slice>(&mut self, id: DocId, feature: &'static str) -> Result<&mut T, CommandError> {
        // The map of this document is copied once per command; its slices stay shared until written
        let slices = self.documents.get_mut(&id).ok_or_else(closed)?;
        Arc::make_mut(slices).get_mut(feature)
    }
}

/// An unchangeable picture of the store at one version, for drawing, events and tests. Cheap to clone.
#[derive(Clone)]
pub struct ReadView(pub(crate) Arc<State>);

impl ReadView {
    /// Grows by one with every successful command.
    #[must_use]
    pub fn version(&self) -> u64 {
        self.0.version
    }

    /// An app slice; `None` when no feature installed it.
    #[must_use]
    pub fn slice<T: Slice>(&self) -> Option<&T> {
        self.0.app.get()
    }

    /// Open documents, oldest first.
    pub fn documents(&self) -> impl Iterator<Item = DocId> + '_ {
        self.0.documents.keys().copied()
    }

    /// A slice of one document; `None` when the document is closed or the slice is not installed.
    #[must_use]
    pub fn document<T: Slice>(&self, id: DocId) -> Option<&T> {
        self.0.documents.get(&id).and_then(|slices| slices.get())
    }
}
