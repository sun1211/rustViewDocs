//! The scene of a Figma file as a node source. The message lists node changes (id, parent, position among siblings);
//! design nodes are made the first time they are asked for. Component instances store only their overrides: their
//! layers are expanded from the main component, with the override rows and the saved layout rows matched by id path.
// Ported: $SRC packages/engine-ts/src/design/figma/scene.ts
// Engine: $FIGCRAFT format (fig/map, fig/map/layer, fig/map/component: Mapper, View, instance, override_scope, layer)

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use indexmap::{IndexMap, IndexSet};
use vd_contracts::{CancelToken, EngineError};
use vd_engine_pdf::display::{BlendMode, BooleanOp};
use vd_engine_pdf::geometry::{IDENTITY, Matrix, PdfPath, multiply};

use super::geometry::{outlines_of, path_from_blob};
use super::kiwi::{Obj, Value};
use super::paints::{Embedded, PaintEnv, blend_of, effects_of, paints_of, stroke_of};
use super::text::{stored_text_of, text_style_of};
use super::values::{View, color_of, flag, guid_key, is_rec, list, matrix_of, num, short_lower, size_of, str_of};
use crate::model::{DColor, DNode, DPaint, DText, MAX_DEPTH, NodeSource};

/// A node's key: `"session:local"`.
type Key = Arc<str>;

/// Most design nodes made from one file, instance expansion included.
const MAX_MADE: u32 = 400_000;
/// Most rows of overrides one instance may bring.
const MAX_ROWS: usize = 200_000;
/// Most entries looked at while instances are expanded: rows, path steps, main layers, property values.
// Why: nested instances multiply every list; a real file of 100,000 instances with 200 rows each stays below
const MAX_WORK: u64 = 200_000_000;
/// Most rows and property values kept at one time for instances whose layers are not all made yet.
// Why: a top-level instance keeps its rows until its screen is drawn, and nested instances copy them
const MAX_LIVE_ROWS: usize = 2_000_000;
/// Most list entries (paints, stops, children, outlines, eighths of characters) all made nodes may hold.
const MAX_HELD: u64 = 16_000_000;
/// Most path verbs of stored text all made nodes may hold; text past it is laid out by the engine.
const MAX_HELD_VERBS: u64 = 32_000_000;
/// Most property references of one layer and property values of one instance.
const MAX_REFS: usize = 64;
const MAX_PROPS: usize = 10_000;
/// Cells of made nodes are allocated in blocks of this many.
const BLOCK: usize = 1024;

/// What a row restates.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Override,
    Derived,
    /// Derived layout of a nested instance for a size it no longer has: its size and place do not hold.
    Stale,
}

/// An override or derived-layout row addressed to a layer of an instance.
#[derive(Clone)]
struct Row {
    row: Arc<Obj>,
    kind: Kind,
    /// How many mains are expanded around the instance that wrote the row: the rows of outer instances win.
    depth: usize,
    /// How many levels below the writing instance the row restates.
    level: usize,
    /// Position among the writing instance's rows; later wins.
    ordinal: usize,
}

/// Where an instance's expanded layers are.
struct Inst {
    /// The path of the instance below the outermost one.
    path: Vec<Key>,
    /// The rows by id path.
    overrides: IndexMap<Vec<Key>, Vec<Row>>,
    /// The mains on the way.
    symbols: Vec<Key>,
    /// Component property values by the root definition's key; outer instances' values win.
    props: HashMap<Key, Value>,
    /// What this context adds to the count of rows kept, given back when the last layer is made.
    kept: usize,
    live: Arc<AtomicUsize>,
}

impl Drop for Inst {
    fn drop(&mut self) {
        // The count is only read by the scene that owns the context
        self.live.fetch_sub(self.kept, Ordering::Relaxed);
    }
}

/// What a node id stands for: the file node, the instance it is expanded in, and a section's transform.
struct Recipe {
    key: Key,
    inst: Option<Arc<Inst>>,
    extra: Option<Matrix>,
}

/// The layers of a main by current guid and by `overrideKey`; a key two layers claim names neither.
#[derive(Default)]
struct Scope {
    current: HashSet<Key>,
    aliases: HashMap<Key, Option<Key>>,
}

/// What grows as nodes are made.
#[derive(Default)]
struct State {
    recipes: HashMap<u32, Recipe>,
    next: u32,
    issued: u32,
    notes: IndexSet<String>,
    scopes: HashMap<Key, Arc<Scope>>,
    /// Decoded blobs: each is decoded once, so the memory follows the size of the message.
    glyphs: HashMap<usize, Option<Arc<PdfPath>>>,
    work: u64,
    held: u64,
    verbs: u64,
    /// Rows and property values of the instance contexts still alive.
    live: Arc<AtomicUsize>,
}

impl State {
    fn note(&mut self, what: &str) {
        if !self.notes.contains(what) {
            self.notes.insert(what.to_owned());
        }
    }

    /// Counts work; false (noted) once the budget is spent.
    fn work(&mut self, n: usize) -> bool {
        // Said once, as every note is
        self.work = self.work.saturating_add(n as u64);
        let paid = self.work <= MAX_WORK;
        if !paid {
            self.note("nodes-capped");
        }
        paid
    }

    /// A new node id for a recipe, or `None` once the node budget is spent.
    fn issue(&mut self, recipe: Recipe) -> Option<f64> {
        // Every id issued counts, whether or not its node is ever made
        if self.issued >= MAX_MADE {
            self.note("nodes-capped");
            return None;
        }
        self.issued = self.issued.saturating_add(1);
        // Remembered until the node is asked for
        let id = self.take_id();
        self.recipes.insert(id, recipe);
        Some(f64::from(id))
    }

    fn take_id(&mut self) -> u32 {
        self.next = self.next.saturating_add(1);
        self.next
    }
}

type Block = Box<[OnceCell<Option<Box<DNode>>>]>;

/// The scene: indexes of the file's nodes and the nodes made so far.
pub(crate) struct Scene {
    /// The live node changes in the order of a JavaScript `Map`: a removed one that comes back goes to the end.
    order: Vec<Option<(Key, Arc<Obj>)>>,
    index: HashMap<Key, usize>,
    /// Children by parent, back to front.
    kids: HashMap<Key, Vec<Key>>,
    /// Copies of component property definitions by the definition they copy.
    prop_parents: HashMap<Key, Key>,
    blobs: Vec<Arc<[u8]>>,
    embedded: Embedded,
    cells: Vec<OnceCell<Block>>,
    state: RefCell<State>,
}

/// Design node types by Figma type.
fn design_type(figma: &str) -> Option<&'static str> {
    // The file's names
    Some(match figma {
        "FRAME" => "frame",
        "SYMBOL" => "component",
        "INSTANCE" => "instance",
        "RECTANGLE" | "ROUNDED_RECTANGLE" => "rectangle",
        "ELLIPSE" => "ellipse",
        "LINE" => "line",
        "STAR" => "star",
        "REGULAR_POLYGON" => "polygon",
        "VECTOR" => "vector",
        // Booleans, text and the rest keep their kind
        "BOOLEAN_OPERATION" => "booleanOp",
        "TEXT" => "text",
        "SECTION" => "section",
        "SLICE" => "slice",
        "GROUP" => "group",
        // Any other type is noted, or drawn from its outlines
        _ => return None,
    })
}

fn kind_of(node: &Obj) -> &str {
    str_of(node.get("type"), "")
}

/// The guid of the parent a node change names.
fn parent_of(node: &Obj) -> Option<Key> {
    guid_key(node.get("parentIndex").and_then(|p| p.get("guid")))
}

/// A record's fields, when it is an object.
fn obj(v: Option<&Value>) -> Option<&Arc<Obj>> {
    // Only an object has fields
    match v {
        Some(Value::Obj(o)) => Some(o),
        _ => None,
    }
}

/// An object of one field, as a property value makes a row.
fn single(name: &str, value: Value) -> Arc<Obj> {
    Arc::new(Obj::new(vec![(name.into(), value)]))
}

fn check(at: usize, cancel: &CancelToken) -> Result<(), EngineError> {
    // The token is looked at now and then
    if at.is_multiple_of(4096) && cancel.is_cancelled() {
        return Err(EngineError::Cancelled);
    }
    Ok(())
}

impl Scene {
    pub(crate) fn new(
        blobs: Vec<Arc<[u8]>>,
        changes: &[Value],
        embedded: Embedded,
        cancel: &CancelToken,
    ) -> Result<Self, EngineError> {
        let mut scene = Self {
            order: Vec::new(),
            index: HashMap::new(),
            kids: HashMap::new(),
            prop_parents: HashMap::new(),
            blobs,
            embedded,
            cells: Vec::new(),
            state: RefCell::default(),
        };
        // 1. The last change of a guid wins; a removal deletes it
        for (at, change) in changes.iter().enumerate() {
            check(at, cancel)?;
            let Value::Obj(change) = change else { continue };
            let Some(id) = guid_key(change.get("guid")) else { continue };
            scene.store(id, change);
        }
        scene.index_definitions(cancel)?;
        scene.index_children(cancel)?;
        // Every id issued and one page for each canvas fit
        // Cells are made in blocks, only where ids are used
        let ids = (MAX_MADE as usize).saturating_add(scene.order.len()).saturating_add(2);
        scene.cells.resize_with(ids.div_ceil(BLOCK), OnceCell::new);
        Ok(scene)
    }

    fn store(&mut self, id: Key, change: &Arc<Obj>) {
        // A removal forgets the node
        if str_of(change.get("phase"), "") == "REMOVED" {
            if let Some(slot) = self.index.remove(&id).and_then(|at| self.order.get_mut(at)) {
                *slot = None;
            }
            return;
        }
        // A later change keeps the place of the first
        match self.index.get(&id).and_then(|&at| self.order.get_mut(at)) {
            Some(slot) => *slot = Some((id, change.clone())),
            None => {
                self.index.insert(id.clone(), self.order.len());
                self.order.push(Some((id, change.clone())));
            }
        }
    }

    /// The live nodes in order.
    fn live(&self) -> impl Iterator<Item = &(Key, Arc<Obj>)> {
        self.order.iter().flatten()
    }

    fn node_of(&self, key: &str) -> Option<&Arc<Obj>> {
        let at = *self.index.get(key)?;
        self.order.get(at)?.as_ref().map(|n| &n.1)
    }

    fn kids_of(&self, key: &str) -> &[Key] {
        self.kids.get(key).map_or(&[], Vec::as_slice)
    }

    /// A property definition without a name is a variant's copy of its set's definition.
    fn index_definitions(&mut self, cancel: &CancelToken) -> Result<(), EngineError> {
        // Only copies have a parent definition
        let mut parents = HashMap::new();
        for (at, (_, node)) in self.live().enumerate() {
            check(at, cancel)?;
            // Each definition of each node
            for d in list(node.get("componentPropDefs")) {
                if !is_rec(Some(d)) || matches!(d.get("name"), Some(Value::Str(_))) {
                    continue;
                }
                if let Some((id, parent)) = guid_key(d.get("id")).zip(guid_key(d.get("parentPropDefId"))) {
                    parents.insert(id, parent);
                }
            }
        }
        self.prop_parents = parents;
        Ok(())
    }

    /// Children by parent, in the order of their position strings.
    fn index_children(&mut self, cancel: &CancelToken) -> Result<(), EngineError> {
        let mut order: HashMap<Key, Vec<(Vec<u16>, Key)>> = HashMap::new();
        for (at, (key, node)) in self.live().enumerate() {
            check(at, cancel)?;
            // Variables are not layers
            let Some(parent) = parent_of(node) else { continue };
            if matches!(kind_of(node), "VARIABLE" | "VARIABLE_SET" | "VARIABLE_COLLECTION") {
                continue;
            }
            let position = str_of(node.get("parentIndex").and_then(|p| p.get("position")), "");
            // Compared in UTF-16 units, as JavaScript compares strings
            order.entry(parent).or_default().push((position.encode_utf16().collect(), key.clone()));
        }
        for (parent, mut children) in order {
            check(0, cancel)?;
            // By position, then by key
            children.sort();
            self.kids.insert(parent, children.into_iter().map(|c| c.1).collect());
        }
        Ok(())
    }

    fn cell(&self, id: u32) -> Option<&OnceCell<Option<Box<DNode>>>> {
        let at = id as usize;
        let block = self.cells.get(at / BLOCK)?;
        block.get_or_init(|| (0..BLOCK).map(|_| OnceCell::new()).collect()).get(at % BLOCK)
    }

    // ---- pages and screens ---------------------------------------------------------------------------------------

    /// Makes the pages (canvases) of the file as page nodes. A pasted file without a document gets the canvases it
    /// has, or one page of its top-level nodes.
    pub(crate) fn pages(&self, name: &str, cancel: &CancelToken) -> Result<Vec<f64>, EngineError> {
        // 1. The canvases under the document node, else any canvas
        let is_canvas = |k: &Key| self.node_of(k).is_some_and(|n| kind_of(n) == "CANVAS");
        let document = self.live().find(|(_, n)| kind_of(n) == "DOCUMENT").map(|(k, _)| k.clone());
        let under = document.map_or(&[][..], |d| self.kids_of(&d));
        let mut canvases: Vec<Key> = under.iter().filter(|k| is_canvas(k)).cloned().collect();
        if canvases.is_empty() {
            canvases = self.live().filter(|(k, _)| is_canvas(k)).map(|(k, _)| k.clone()).collect();
        }
        canvases.retain(|k| !flag(self.node_of(k).and_then(|n| n.get("internalOnly")), false));
        let mut out = Vec::new();
        for (at, canvas) in canvases.iter().enumerate() {
            if at.is_multiple_of(64) && cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            // One page node for each canvas
            out.extend(self.page(canvas, cancel)?);
        }
        // 2. A document with no canvas: its parentless nodes are the page
        if out.is_empty() {
            let orphan = |n: &Obj| parent_of(n).is_none_or(|p| !self.index.contains_key(&p));
            let roots: Vec<Key> =
                self.live().filter(|(_, n)| orphan(n) && kind_of(n) != "DOCUMENT").map(|(k, _)| k.clone()).collect();
            let name = if name.is_empty() { "Page" } else { name };
            out.extend(self.page_of(name, &roots, None, cancel)?);
        }
        Ok(out)
    }

    /// A page node for a canvas: its colour has its own opacity folded into the alpha.
    fn page(&self, canvas: &str, cancel: &CancelToken) -> Result<Option<f64>, EngineError> {
        let Some(n) = self.node_of(canvas) else { return Ok(None) };
        // Switched off or absent: no colour
        let alpha = num(n.get("backgroundOpacity"), 1.0);
        let color = n.get("backgroundColor");
        let shown = flag(n.get("backgroundEnabled"), true) && is_rec(color);
        let background = shown.then(|| {
            let c = color_of(color);
            DColor { a: c.a * alpha, ..c }
        });
        // The canvas name and its children
        self.page_of(str_of(n.get("name"), ""), self.kids_of(canvas), background, cancel)
    }

    /// The screen candidates among `keys`: sections are looked through, their transforms composed.
    fn flatten(
        &self,
        keys: &[Key],
        extra: Option<Matrix>,
        depth: u32,
        cancel: &CancelToken,
        out: &mut Vec<(Key, Option<Matrix>)>,
    ) -> Result<(), EngineError> {
        for k in keys {
            check(out.len(), cancel)?;
            // A node that is gone is passed over
            let Some(n) = self.node_of(k) else { continue };
            if kind_of(n) != "SECTION" || depth >= MAX_DEPTH {
                out.push((k.clone(), extra));
                continue;
            }
            // A member of a section is placed by both transforms
            let t = matrix_of(n.get("transform")).unwrap_or(IDENTITY);
            let under = extra.map_or(t, |e| multiply(&t, &e));
            self.flatten(self.kids_of(k), Some(under), depth.saturating_add(1), cancel, out)?;
        }
        Ok(())
    }

    /// A page node holding the screens among `tops`.
    fn page_of(
        &self,
        name: &str,
        tops: &[Key],
        background: Option<DColor>,
        cancel: &CancelToken,
    ) -> Result<Option<f64>, EngineError> {
        let mut flat = Vec::new();
        self.flatten(tops, None, 0, cancel, &mut flat)?;
        // 1. Screens are the containers; a page with none shows whatever it has
        let is_container =
            |k: &Key| self.node_of(k).is_some_and(|n| matches!(kind_of(n), "FRAME" | "SYMBOL" | "INSTANCE"));
        let is_drawn =
            |k: &Key| self.node_of(k).is_some_and(|n| design_type(kind_of(n)).is_some()) || self.has_geometry(k);
        // One container anywhere on the page makes the rest decoration
        let any = flat.iter().any(|f| is_container(&f.0));
        let screens = flat.into_iter().filter(|f| if any { is_container(&f.0) } else { is_drawn(&f.0) });
        // 2. The page node
        let mut state = self.state.borrow_mut();
        let mut children = Vec::new();
        for (key, extra) in screens {
            let Some(id) = state.issue(Recipe { key, inst: None, extra }) else { break };
            children.push(id);
        }
        let id = state.take_id();
        let page = page_node(f64::from(id), name, children, background);
        Ok(self.cell(id).map(|cell| {
            cell.get_or_init(|| Some(Box::new(page)));
            f64::from(id)
        }))
    }

    /// True when a node carries outlines (a connector, a brush stroke), so one of an unknown type draws as a vector.
    fn has_geometry(&self, key: &str) -> bool {
        self.node_of(key)
            .is_some_and(|n| !list(n.get("fillGeometry")).is_empty() || !list(n.get("strokeGeometry")).is_empty())
    }

    // ---- instances -----------------------------------------------------------------------------------------------

    /// The layers of main `sym`; an instance nested in the main is not entered.
    fn scope(&self, sym: &Key, state: &mut State) -> Arc<Scope> {
        if let Some(known) = state.scopes.get(sym) {
            return known.clone();
        }
        // Walked from the children of the main
        let mut scope = Scope::default();
        let mut stack: Vec<(&Key, u32)> = self.kids_of(sym).iter().map(|k| (k, 1)).collect();
        let mut complete = state.work(stack.len());
        while let Some((key, depth)) = stack.pop() {
            // Deeper or larger than any real component
            if depth > MAX_DEPTH || scope.current.len() >= MAX_MADE as usize {
                complete = false;
                break;
            }
            if scope.current.contains(key) {
                continue;
            }
            let Some(n) = self.node_of(key) else { continue };
            // Every layer once, whatever the file says about parents
            scope.current.insert(key.clone());
            // A key claimed by two layers names neither
            if let Some(alias) = guid_key(n.get("overrideKey")) {
                scope.aliases.entry(alias).and_modify(|a| *a = None).or_insert_with(|| Some(key.clone()));
            }
            if kind_of(n) != "INSTANCE" {
                let children = self.kids_of(key);
                complete &= state.work(children.len());
                if !complete {
                    break;
                }
                stack.extend(children.iter().map(|c| (c, depth.saturating_add(1))));
            }
        }
        // A scope cut short could name the wrong layer for a key: no keys then
        if !complete {
            scope.aliases.clear();
        }
        let scope = Arc::new(scope);
        state.scopes.insert(sym.clone(), scope.clone());
        scope
    }

    /// The definition a copy of a property definition was made from, followed to the original.
    fn prop_root<'a>(&'a self, mut def: &'a Key) -> &'a Key {
        // The walk ends on a cycle of copies too
        for _ in 0..=MAX_DEPTH {
            let Some(parent) = self.prop_parents.get(def) else { break };
            def = parent;
        }
        def
    }

    /// Rows from the property values of the instance a layer sits in; they sit above every other row.
    fn prop_rows(&self, base: &Obj, inst: &Inst) -> Vec<Arc<Obj>> {
        // One row for each property the layer refers to and the instance sets
        let mut out = Vec::new();
        for reference in list(base.get("componentPropRefs")).iter().take(MAX_REFS) {
            // A reference to a property nobody set changes nothing
            let def = guid_key(reference.get("defID"));
            let Some(value) = def.and_then(|d| inst.props.get(self.prop_root(&d))) else { continue };
            // The field the property drives: visibility, the text, or the main of an instance
            match str_of(reference.get("componentPropNodeField"), "") {
                // Shown or hidden
                "VISIBLE" => {
                    if let Some(Value::Bool(b)) = value.get("boolValue") {
                        out.push(single("visible", Value::Bool(*b)));
                    }
                }
                "TEXT_DATA" => {
                    let text = value.get("textValue").or_else(|| value.get("textDataValue"));
                    if let Some(t) = text.filter(|t| is_rec(Some(t))) {
                        out.push(single("textData", t.clone()));
                    }
                }
                "OVERRIDDEN_SYMBOL_ID" => {
                    let symbol = || value.get("symbolIdValue").and_then(|s| s.get("guid"));
                    let guid = value.get("guidValue").or_else(symbol);
                    if let Some(g) = guid.filter(|g| guid_key(Some(g)).is_some()) {
                        out.push(single("overriddenSymbolID", g.clone()));
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The property values of an instance, with the outer instances' on top.
    fn props(&self, view: &View, outer: Option<&Inst>, state: &mut State) -> Option<HashMap<Key, Value>> {
        let assignments = list(view.get("componentPropAssignments"));
        if !state.work(assignments.len().saturating_add(outer.map_or(0, |o| o.props.len()))) {
            return None;
        }
        // By the root definition, so a variant finds its set's value
        let mut props = HashMap::new();
        for a in assignments {
            let def = guid_key(a.get("defID"));
            // The value, or the variable form that holds it when `value` is empty
            let filled = a.get("value").filter(|v| match v {
                Value::Obj(o) => !o.is_empty(),
                Value::Bytes(b) => !b.is_empty(),
                _ => false,
            });
            let value = filled.or_else(|| a.get("varValue").and_then(|v| v.get("value")));
            if let Some((def, value)) = def.zip(value).filter(|_| props.len() < MAX_PROPS) {
                props.insert(self.prop_root(&def).clone(), value.clone());
            }
        }
        // Values set further out replace these
        for (k, v) in outer.iter().flat_map(|o| &o.props) {
            props.insert(k.clone(), v.clone());
        }
        Some(props)
    }

    /// The main and the context of an instance's expanded layers; `None` when it has no main in the file, is its own
    /// ancestor or the work budget is spent.
    fn enter(
        &self,
        key: &Key,
        base: &Obj,
        view: &View,
        outer: Option<&Inst>,
        state: &mut State,
    ) -> Option<(Inst, Key)> {
        // 1. The main: an overridden id wins over the stored one
        let data = view.rec("symbolData");
        let stored = || guid_key(data.and_then(|d| d.get("symbolID")));
        let Some(sym) = guid_key(view.get("overriddenSymbolID")).or_else(stored) else {
            state.note("instance-without-main");
            return None;
        };
        // The main must be in the file
        if !self.index.contains_key(&sym) {
            state.note("instance-main-missing");
            return None;
        }
        // A main inside itself is not expanded again
        if outer.is_some_and(|o| o.symbols.contains(&sym)) {
            return None;
        }
        // The path of this instance below the outermost one (the outermost is not addressed)
        let own: Vec<Key> =
            outer.map_or_else(Vec::new, |o| o.path.iter().cloned().chain(std::iter::once(key.clone())).collect());
        let scope = self.scope(&sym, state);
        // A row may name a layer by the key it had when the row was written
        let normalize = |path: &mut [Key], at: usize| {
            let Some(seg) = path.get_mut(at).filter(|s| !scope.current.contains(*s)) else { return };
            if let Some(Some(current)) = scope.aliases.get(seg) {
                *seg = current.clone();
            }
        };
        // 2. Rows the outer instances wrote for layers below this one
        let mut overrides: IndexMap<Vec<Key>, Vec<Row>> = IndexMap::new();
        let mut total = 0usize;
        // Only paths that go below this instance
        for (path, rows) in outer.iter().flat_map(|o| &o.overrides) {
            if !state.work(own.len().saturating_add(1)) {
                return None;
            }
            if path.len() <= own.len() || !path.starts_with(&own) {
                continue;
            }
            if !state.work(path.len().saturating_add(rows.len())) {
                return None;
            }
            let mut path = path.clone();
            normalize(&mut path, own.len());
            overrides.entry(path).or_default().extend(rows.iter().cloned());
            total = total.saturating_add(rows.len());
        }
        // 3. This instance's own rows: explicit overrides, then the derived layout (stale in a resized nested one)
        let differs = |a: f64, b: f64| (a - b).abs() > 1e-6 * a.abs().max(b.abs()).max(1.0);
        let resized = outer.is_some()
            && match (size_of(base.get("size")), size_of(view.get("size"))) {
                (Some(a), Some(b)) => differs(a.0, b.0) || differs(a.1, b.1),
                (a, b) => a.is_none() != b.is_none(),
            };
        let depth = outer.map_or(0, |o| o.symbols.len());
        let mut ordinal = 0usize;
        // Explicit overrides first
        let layers = [list(data.and_then(|d| d.get("symbolOverrides"))), list(view.get("derivedSymbolData"))];
        for (layer, rows) in layers.into_iter().enumerate() {
            for row in rows {
                if !state.work(1) {
                    return None;
                }
                let Some(row) = obj(Some(row)) else { continue };
                total = total.saturating_add(1);
                if total > MAX_ROWS {
                    continue;
                }
                // The layer, by the guids from the main down
                let guids = list(row.get("guidPath").and_then(|p| p.get("guids")));
                if !state.work(guids.len().saturating_add(own.len())) {
                    return None;
                }
                let mut rel: Vec<Key> = guids.iter().filter_map(|g| guid_key(Some(g))).collect();
                let order = ordinal;
                ordinal = ordinal.saturating_add(1);
                if rel.is_empty() || (rel.len() == 1 && rel.first() == Some(&sym)) {
                    continue;
                }
                normalize(&mut rel, 0);
                let kind = match () {
                    () if layer == 0 => Kind::Override,
                    () if resized => Kind::Stale,
                    () => Kind::Derived,
                };
                let path: Vec<Key> = own.iter().cloned().chain(rel).collect();
                let level = num(row.get("overrideLevel"), 0.0).floor().clamp(0.0, f64::from(MAX_DEPTH)) as usize;
                let row = Row { row: row.clone(), kind, depth, level, ordinal: order };
                overrides.entry(path).or_default().push(row);
            }
        }
        let props = self.props(view, outer, state)?;
        // 4. Deeper rows apply first and outer rows win (equal depths keep wire order)
        for rows in overrides.values_mut() {
            rows.sort_by(|a, b| {
                let sum = (b.depth.saturating_add(b.level)).cmp(&a.depth.saturating_add(a.level));
                sum.then(b.depth.cmp(&a.depth)).then(a.ordinal.cmp(&b.ordinal))
            });
        }
        let mut symbols = outer.map_or_else(Vec::new, |o| o.symbols.clone());
        symbols.push(sym.clone());
        // 5. What stays in memory until the layers are made
        let kept = overrides.values().map(Vec::len).fold(props.len(), usize::saturating_add);
        let live = state.live.clone();
        let inst = Inst { path: own, overrides, symbols, props, kept, live };
        if inst.live.fetch_add(kept, Ordering::Relaxed).saturating_add(kept) > MAX_LIVE_ROWS {
            state.note("nodes-capped");
            return None;
        }
        Some((inst, sym))
    }

    // ---- nodes ---------------------------------------------------------------------------------------------------

    /// The design node of a recipe.
    fn build(&self, id: f64, recipe: &Recipe, state: &mut State) -> Option<DNode> {
        // 1. The file node and the rows addressed to it inside the instance being expanded
        let base = self.node_of(&recipe.key)?;
        // Once a budget is spent nothing more is computed only to be thrown away
        if state.held > MAX_HELD || !state.work(0) {
            state.note("nodes-capped");
            return None;
        }
        let figma = kind_of(base);
        let inst = recipe.inst.as_deref();
        let rows: &[Row] = inst.map_or(&[], |i| {
            let path: Vec<Key> = i.path.iter().cloned().chain(std::iter::once(recipe.key.clone())).collect();
            i.overrides.get(&path).map_or(&[], Vec::as_slice)
        });
        let by_prop = inst.map_or_else(Vec::new, |i| self.prop_rows(base, i));
        // Every field of a view looks through all its rows
        if !state.work(rows.len().saturating_mul(8)) {
            return None;
        }
        let layered = |stale: bool| {
            let kept = rows.iter().filter(|r| stale || r.kind != Kind::Stale).map(|r| r.row.clone());
            View(std::iter::once(base.clone()).chain(kept).chain(by_prop.iter().cloned()).collect())
        };
        let view = layered(true);
        // Size and place come from the rows that hold for this size (a stale derived layout does not)
        let fixed = rows.iter().any(|r| r.kind == Kind::Stale).then(|| layered(false));
        // 2. The design type; a frame that resizes to fit is a group; unknown types draw as vectors when they carry
        //    outlines
        let mut kind = design_type(figma);
        if figma == "FRAME" && view.flag("resizeToFit", false) {
            kind = Some("group");
        }
        if kind.is_none() && self.has_geometry(&recipe.key) {
            kind = Some("vector");
        }
        let Some(kind) = kind else {
            if figma != "DOCUMENT" && figma != "CANVAS" {
                state.note(&format!("layer:{}", short_lower(figma)));
            }
            return None;
        };
        // 3. The children: an instance shows its main's layers; any other node its own
        let mut inner = recipe.inst.clone();
        let mut keys = self.kids_of(&recipe.key);
        if figma == "INSTANCE" {
            match self.enter(&recipe.key, base, &view, inst, state) {
                Some((next, sym)) => {
                    inner = Some(Arc::new(next));
                    keys = self.kids_of(&sym);
                }
                None => keys = &[],
            }
        }
        // Ids for the children are issued in order; their nodes are made later
        let mut children = Vec::new();
        if kind != "booleanOp" || list(view.get("fillGeometry")).is_empty() {
            for key in keys {
                let recipe = Recipe { key: key.clone(), inst: inner.clone(), extra: None };
                let Some(child) = state.issue(recipe) else { break };
                children.push(child);
            }
        }
        // 4. The node, within what all made nodes may hold
        let fixed = fixed.as_ref().unwrap_or(&view);
        let name = str_of(base.get("name"), "");
        let mut node = self.node((id, name, kind), children, (&view, fixed), recipe.extra, state);
        hold(&mut node, state).then_some(node)
    }

    /// The outline of a blob, decoded once.
    fn blob_path(&self, index: f64, glyphs: &mut HashMap<usize, Option<Arc<PdfPath>>>) -> Option<Arc<PdfPath>> {
        // Only a whole number of 0 or more names a blob
        if !(index >= 0.0 && index.fract() == 0.0) {
            return None;
        }
        let blob = self.blobs.get(index as usize)?;
        glyphs.entry(index as usize).or_insert_with(|| path_from_blob(blob).map(Arc::new)).clone()
    }

    /// A design node from a view of the file node.
    fn node(
        &self,
        (id, name, kind): (f64, &str, &str),
        children: Vec<f64>,
        (view, fixed): (&View, &View),
        extra: Option<Matrix>,
        state: &mut State,
    ) -> DNode {
        // 1. Box and place: the node's own transform, then the section it was flattened out of
        let t = matrix_of(fixed.get("transform")).unwrap_or(IDENTITY);
        let (width, height) = size_of(fixed.get("size")).unwrap_or((0.0, 0.0));
        // 2. Corner radii: one for all, or one per corner
        let solo = view.num("cornerRadius", 0.0).max(0.0);
        let radii = if view.flag("rectangleCornerRadiiIndependent", false) {
            let corners = [
                "rectangleTopLeftCornerRadius",
                "rectangleTopRightCornerRadius",
                "rectangleBottomRightCornerRadius",
                "rectangleBottomLeftCornerRadius",
            ];
            corners.map(|k| view.num(k, solo).max(0.0))
        } else {
            [solo; 4]
        };
        // 3. Shapes: ellipse arc and star points
        let arc = view.rec("arcData");
        let angle = |name, d| num(arc.and_then(|a| a.get(name)), d);
        let start = angle("startingAngle", 0.0);
        let sweep = angle("endingAngle", std::f64::consts::PI * 2.0) - start;
        let ratio = if kind == "star" { view.num("starInnerScale", 0.5).clamp(0.001, 1.0) } else { 1.0 };
        let is_text = kind == "text";
        // Containers clip their children unless switched off
        let container = matches!(kind, "frame" | "component" | "instance" | "section");
        // 4. Paints, effects and stored outlines; the notes keep the order the fields are read in
        let dashes = list(view.get("dashPattern")).len();
        let spent_text = state.verbs > MAX_HELD_VERBS;
        let mut cost = dashes / 8;
        let State { notes, glyphs, .. } = state;
        let env = &mut PaintEnv { notes, blobs: &self.blobs, embedded: &self.embedded };
        let blend = blend_of(view.get("blendMode"), env);
        let fills = paints_of(view.get("fillPaints"), env);
        let strokes = if is_text { Vec::new() } else { paints_of(view.get("strokePaints"), env) };
        let stroke = stroke_of(|k| view.get(k), view.flag("borderStrokeWeightsIndependent", false));
        let effects = effects_of(view.get("effects"), env);
        // Present even when empty: the file says there is nothing to fill or stroke
        // Text draws its glyphs, not its box outlines
        let mut outlines = |name| match view.get(name) {
            Some(Value::List(entries)) if !is_text => Some(outlines_of(entries, |i| self.blob_path(i, glyphs))),
            _ => None,
        };
        let (fill_paths, stroke_paths) = (outlines("fillGeometry"), outlines("strokeGeometry"));
        // Stored outlines of the glyphs, or none
        let text = is_text.then(|| {
            // Once the file's stored outlines are spent the engine lays the characters out itself
            let stored = if spent_text {
                env.note("text-capped".to_owned());
                None
            } else {
                stored_text_of(view, |i| self.blob_path(i, glyphs), env, &mut cost).map(Box::new)
            };
            Box::new(DText { stored, ..text_style_of(view) })
        });
        // Everything the lowering reads
        // What the lists of this node took to read
        state.work(cost);
        DNode {
            id,
            name: name.to_owned(),
            node_type: kind.to_owned(),
            children,
            visible: view.flag("visible", true),
            opacity: view.num("opacity", 1.0).clamp(0.0, 1.0),
            blend,
            is_mask: view.flag("mask", false),
            clip: container && !view.flag("frameMaskDisabled", false),
            transform: extra.map_or(t, |e| multiply(&t, &e)),
            width: width.clamp(0.0, 1e6),
            height: height.clamp(0.0, 1e6),
            fills,
            strokes,
            stroke,
            effects,
            radii,
            smoothing: view.num("cornerSmoothing", 0.0),
            arc: [start, sweep, angle("innerRadius", 0.0).clamp(0.0, 1.0)],
            points: (view.num("count", 5.0).floor().clamp(3.0, 120.0), ratio),
            network: None,
            fill_paths,
            stroke_paths,
            op: match view.str("booleanOperation", "UNION") {
                "SUBTRACT" => BooleanOp::Subtract,
                "INTERSECT" => BooleanOp::Intersect,
                "XOR" => BooleanOp::Exclude,
                _ => BooleanOp::Union,
            },
            text,
            background: None,
        }
    }
}

/// The entries a list of paints holds.
fn weight(paints: &[DPaint]) -> usize {
    // A gradient holds its stops
    let one = |p: &DPaint| match p {
        DPaint::Gradient { stops, .. } => stops.len().saturating_add(1),
        _ => 1,
    };
    paints.iter().map(one).fold(0, usize::saturating_add)
}

/// Counts what a made node keeps against the file's budgets; false (noted) when the node may not be kept. Stored text
/// past its own budget is dropped, so the engine lays the characters out itself.
fn hold(node: &mut DNode, state: &mut State) -> bool {
    // Paints, outlines, children and effects
    let mut held = weight(&node.fills).saturating_add(weight(&node.strokes));
    let outlines = |p: &Option<Vec<_>>| p.as_ref().map_or(0, Vec::len);
    held = held.saturating_add(outlines(&node.fill_paths)).saturating_add(outlines(&node.stroke_paths));
    held = held.saturating_add(node.children.len()).saturating_add(node.effects.len());
    // Strings are copied by every instance
    let mut letters = node.name.len();
    // Stored text has a budget of verbs of its own
    if let Some(text) = node.text.as_mut() {
        for s in [&text.characters, &text.family, &text.weight_name] {
            letters = letters.saturating_add(s.len());
        }
        if let Some(stored) = &text.stored {
            let verbs: usize = stored.parts.iter().map(|p| p.path.verbs().len()).sum();
            state.verbs = state.verbs.saturating_add(verbs as u64);
            // Once past, stored text is not read again: the sum only grows
            if state.verbs > MAX_HELD_VERBS {
                text.stored = None;
                state.note("text-capped");
            }
        }
    }
    if let Some(stored) = node.text.as_ref().and_then(|t| t.stored.as_ref()) {
        for part in &stored.parts {
            held = held.saturating_add(part.fills.as_deref().map_or(1, weight));
        }
        held = held.saturating_add(stored.lines.iter().map(|l| l.edges.len()).sum());
    }
    // One sum for the whole file
    state.held = state.held.saturating_add(held.saturating_add(letters / 8) as u64);
    let fits = state.held <= MAX_HELD;
    if !fits {
        state.note("nodes-capped");
    }
    fits
}

/// A page has no file node of its own to read.
fn page_node(id: f64, name: &str, children: Vec<f64>, background: Option<DColor>) -> DNode {
    // Only the name, the children and the canvas colour matter
    DNode {
        id,
        name: name.to_owned(),
        node_type: "page".to_owned(),
        children,
        visible: true,
        opacity: 1.0,
        blend: BlendMode::Normal,
        is_mask: false,
        clip: false,
        // A page has no place and no size
        transform: IDENTITY,
        width: 0.0,
        height: 0.0,
        fills: Vec::new(),
        strokes: Vec::new(),
        // The defaults of a stroke
        stroke: stroke_of(|_| None, false),
        effects: Vec::new(),
        radii: [0.0; 4],
        smoothing: 0.0,
        arc: [0.0, std::f64::consts::PI * 2.0, 0.0],
        points: (5.0, 0.5),
        network: None,
        fill_paths: None,
        stroke_paths: None,
        // Nothing is stored
        op: BooleanOp::Union,
        text: None,
        background,
    }
}

impl NodeSource for Scene {
    fn get(&self, id: f64) -> Option<&DNode> {
        // Ids are whole numbers from 1
        if !(id >= 1.0 && id.fract() == 0.0 && id <= f64::from(u32::MAX)) {
            return None;
        }
        let cell = self.cell(id as u32)?;
        if let Some(made) = cell.get() {
            return made.as_deref();
        }
        // Not made yet: an id that was never issued stays empty
        let mut state = self.state.borrow_mut();
        let recipe = state.recipes.remove(&(id as u32))?;
        let node = self.build(id, &recipe, &mut state).map(Box::new);
        drop(state);
        cell.get_or_init(|| node).as_deref()
    }

    fn late_notes(&self, into: &mut IndexSet<String>) {
        // In the order first met
        for note in &self.state.borrow().notes {
            if !into.contains(note) {
                into.insert(note.clone());
            }
        }
    }
}
