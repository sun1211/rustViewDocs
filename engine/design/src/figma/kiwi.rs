//! A decoder for the kiwi binary schema format that a Figma `.fig` file uses for its document. Every read is
//! bounds-checked, nesting is capped, array counts cannot exceed the bytes left and the number of values is capped.
// Ported: $SRC packages/engine-ts/src/design/figma/kiwi.ts
// Engine: $FIGCRAFT format (fig/kiwi: Schema::decode, decode_message_within, value_budget)

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use vd_contracts::{CancelToken, EngineError};

/// Deepest struct and message nesting decoded.
const MAX_DEPTH: u32 = 64;
/// Most definitions in a schema, fields in one definition, and fields in the whole schema.
const MAX_DEFS: u32 = 10_000;
const MAX_FIELDS: u32 = 10_000;
const MAX_SCHEMA_FIELDS: u64 = 200_000;
/// Value budget bounds and its rate per compressed byte.
const MIN_VALUES: u64 = 20_000_000;
const MAX_VALUES: u64 = 128 << 20;
const VALUES_PER_PACKED_BYTE: u64 = 4;
/// Steps between two looks at the cancel token.
const CANCEL_EVERY: u32 = 65_536;

/// Most values decoded from a file whose compressed canvas is `packed` bytes.
#[must_use]
pub fn value_budget(packed: u64) -> u64 {
    // Four values per packed byte, between the floor and the ceiling
    packed.saturating_mul(VALUES_PER_PACKED_BYTE).clamp(MIN_VALUES, MAX_VALUES)
}

/// A decoded value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Num(f64),
    Str(Arc<str>),
    /// A `byte` array.
    Bytes(Arc<[u8]>),
    List(Arc<[Value]>),
    Obj(Arc<Obj>),
}

impl Value {
    /// The value of a field; `None` when this is not an object or has no such field.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        // A byte array is an object to JavaScript, but it has none of the names a reader asks for
        match self {
            Self::Obj(o) => o.get(name),
            _ => None,
        }
    }
}

/// A decoded struct or message: its fields, sorted by name.
#[derive(Debug, Default, PartialEq)]
pub struct Obj(Box<[(Arc<str>, Value)]>);

impl Obj {
    /// An object of the given fields; of two fields with one name the later counts.
    #[must_use]
    pub fn new(mut fields: Vec<(Arc<str>, Value)>) -> Self {
        // A stable sort keeps the order of equal names, so the last of a run is the one set last
        fields.sort_by(|a, b| a.0.cmp(&b.0));
        fields.dedup_by(|later, kept| {
            let same = later.0 == kept.0;
            // The later value moves into the field that stays
            if same {
                std::mem::swap(later, kept);
            }
            same
        });
        Self(fields.into_boxed_slice())
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        let at = self.0.binary_search_by(|f| (*f.0).cmp(name)).ok()?;
        self.0.get(at).map(|f| &f.1)
    }

    /// The field names, in sorted order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|f| &*f.0)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A field type: a built-in or the index of a definition.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ty {
    Bool,
    Byte,
    Int,
    Uint,
    Float,
    Str,
    Int64,
    Uint64,
    Def(usize),
}

/// Built-in types in schema order: a type number below zero is `!index`.
const BUILTINS: [Ty; 8] = [Ty::Bool, Ty::Byte, Ty::Int, Ty::Uint, Ty::Float, Ty::Str, Ty::Int64, Ty::Uint64];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Enum,
    Struct,
    Message,
}

/// One field of a definition, or one value of an enum (which has no type).
struct Field {
    name: Arc<str>,
    ty: Option<Ty>,
    array: bool,
    value: u32,
}

/// One definition of a schema.
struct Def {
    name: Arc<str>,
    kind: Kind,
    fields: Vec<Field>,
    /// Field positions by id (or enum value), made on first use.
    ids: OnceLock<HashMap<u32, usize>>,
}

impl Def {
    /// The first field with the id.
    fn field(&self, id: u32) -> Option<&Field> {
        // Indexed the first time a definition is used
        let ids = self.ids.get_or_init(|| {
            let mut map = HashMap::with_capacity(self.fields.len());
            for (at, f) in self.fields.iter().enumerate() {
                map.entry(f.value).or_insert(at);
            }
            map
        });
        // An id no field has is not found
        self.fields.get(*ids.get(&id)?)
    }
}

/// A decoded schema.
pub struct Schema {
    defs: Vec<Def>,
}

/// What to keep of a message, by definition and field name; the rest is read past without building anything.
pub type KeepField<'a> = &'a dyn Fn(&str, &str) -> bool;

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: format!("kiwi: {reason}") }
}

fn ended() -> EngineError {
    corrupt("unexpected end of data")
}

/// A bounds-checked reader over kiwi bytes.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn left(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn byte(&mut self) -> Result<u8, EngineError> {
        // One byte, or the end of the data
        let b = *self.data.get(self.pos).ok_or_else(ended)?;
        self.pos = self.pos.saturating_add(1);
        Ok(b)
    }

    /// A view of the next `n` bytes.
    fn take(&mut self, n: usize) -> Result<&'a [u8], EngineError> {
        // Never past the data
        let end = self.pos.checked_add(n).ok_or_else(ended)?;
        let s = self.data.get(self.pos..end).ok_or_else(ended)?;
        self.pos = end;
        Ok(s)
    }

    /// Seven bits per byte, low first; the fifth byte may carry four bits only.
    fn var_uint(&mut self) -> Result<u32, EngineError> {
        let (mut value, mut shift) = (0u32, 0u32);
        loop {
            let b = self.byte()?;
            // The low seven bits; the high bit says another byte follows
            let part = b & 127;
            if shift == 28 && (part > 0x0f || b & 128 != 0) {
                return Err(corrupt("u32 varint overflow"));
            }
            value |= u32::from(part) << shift;
            // At most five rounds: the check above ends the fifth
            shift = shift.saturating_add(7);
            if b & 128 == 0 {
                return Ok(value);
            }
        }
    }

    /// Zig-zag: the low bit is the sign.
    fn var_int(&mut self) -> Result<f64, EngineError> {
        Ok(zig_zag(f64::from(self.var_uint()?)))
    }

    /// Up to nine bytes (the ninth carries eight bits), as a double.
    fn var_uint64(&mut self) -> Result<f64, EngineError> {
        let (mut value, mut scale) = (0.0f64, 1.0f64);
        // Eight bytes of seven bits each
        for _ in 0..8 {
            let b = self.byte()?;
            value += f64::from(b & 127) * scale;
            scale *= 128.0;
            if b & 128 == 0 {
                return Ok(value);
            }
        }
        // The ninth byte: 2^56 and all its bits
        Ok(value + f64::from(self.byte()?) * scale)
    }

    /// A zero first byte is 0.0; otherwise four bytes with the exponent stored first.
    fn var_float(&mut self) -> Result<f64, EngineError> {
        if self.data.get(self.pos) == Some(&0) {
            self.pos = self.pos.saturating_add(1);
            return Ok(0.0);
        }
        let b = <[u8; 4]>::try_from(self.take(4)?).map_err(|_| ended())?;
        // Rotated back so that the sign and exponent are on top again
        Ok(f64::from(f32::from_bits(u32::from_le_bytes(b).rotate_left(23))))
    }

    /// NUL-terminated UTF-8; a leading byte-order mark is dropped, as `TextDecoder` does.
    fn string(&mut self) -> Result<&'a [u8], EngineError> {
        // The NUL must exist
        let rest = self.data.get(self.pos..).unwrap_or_default();
        let len = rest.iter().position(|&b| b == 0).ok_or_else(|| corrupt("unterminated string"))?;
        self.pos = self.pos.saturating_add(len).saturating_add(1);
        let s = rest.get(..len).unwrap_or_default();
        Ok(s.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(s))
    }

    fn text(&mut self) -> Result<Arc<str>, EngineError> {
        Ok(String::from_utf8_lossy(self.string()?).into())
    }
}

fn zig_zag(v: f64) -> f64 {
    let half = (v / 2.0).floor();
    if v % 2.0 == 1.0 { -half - 1.0 } else { half }
}

/// A definition as written, with its type numbers still signed.
struct RawDef {
    name: Arc<str>,
    kind: Kind,
    fields: Vec<(Arc<str>, f64, bool, u32)>,
}

/// One definition of the schema bytes.
fn read_def(r: &mut Reader<'_>, total: &mut u64, cancel: Option<&CancelToken>) -> Result<RawDef, EngineError> {
    // Name, kind, field count, fields
    let name = r.text()?;
    let kind = match r.byte()? {
        0 => Kind::Enum,
        1 => Kind::Struct,
        2 => Kind::Message,
        k => return Err(corrupt(&format!("unknown definition kind {k}"))),
    };
    // The field count is bounded by the bytes left and by the schema-wide total
    let n = r.var_uint()?;
    *total = total.saturating_add(u64::from(n));
    if n > MAX_FIELDS || u64::from(n) > r.left() as u64 || *total > MAX_SCHEMA_FIELDS {
        return Err(corrupt("too many fields"));
    }
    // Ids of a message are distinct
    let mut ids = HashSet::new();
    let mut fields = Vec::new();
    for _ in 0..n {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(EngineError::Cancelled);
        }
        // A field is a name, a type, an array flag and an id (or an enum value)
        let fname = r.text()?;
        let ty = r.var_int()?;
        let array = r.byte()? & 1 != 0;
        let value = r.var_uint()?;
        if kind == Kind::Message && !ids.insert(value) {
            return Err(corrupt(&format!("duplicate field id {value} in {name}")));
        }
        fields.push((fname, ty, array, value));
    }
    Ok(RawDef { name, kind, fields })
}

/// The type a signed type number names, in a schema of `count` definitions.
fn resolve(number: f64, count: usize, field: &str) -> Result<Ty, EngineError> {
    // Below zero is a built-in, otherwise a definition index
    if number < 0.0 {
        let found = BUILTINS.get((-number - 1.0) as usize).copied();
        return found.ok_or_else(|| corrupt(&format!("unknown type {number}")));
    }
    // A definition index must name a definition
    if number >= count as f64 {
        return Err(corrupt(&format!("field {field} names a missing definition")));
    }
    Ok(Ty::Def(number as usize))
}

fn schema_from(data: &[u8], cancel: Option<&CancelToken>) -> Result<Schema, EngineError> {
    // 1. The definitions with their raw (signed) type numbers
    let mut r = Reader { data, pos: 0 };
    let count = r.var_uint()?;
    if count > MAX_DEFS || u64::from(count) > r.left() as u64 {
        return Err(corrupt("too many definitions"));
    }
    // The fields of all definitions are counted together
    let mut total = 0;
    let mut raw = Vec::new();
    for _ in 0..count {
        raw.push(read_def(&mut r, &mut total, cancel)?);
    }
    // 2. Resolve the type numbers; enum values carry no type
    let n = raw.len();
    let def = |d: RawDef| {
        let fields = d.fields.into_iter().map(|(name, number, array, value)| {
            let ty = if d.kind == Kind::Enum { None } else { Some(resolve(number, n, &name)?) };
            Ok(Field { name, ty, array, value })
        });
        let fields = fields.collect::<Result<Vec<_>, EngineError>>()?;
        Ok(Def { name: d.name, kind: d.kind, fields, ids: OnceLock::new() })
    };
    let defs = raw.into_iter().map(def).collect::<Result<Vec<_>, EngineError>>()?;
    Ok(Schema { defs })
}

/// Decodes a binary schema.
///
/// # Errors
/// `CorruptDocument` for a schema that cannot be read or is over a count limit.
pub fn decode_schema(data: &[u8]) -> Result<Schema, EngineError> {
    schema_from(data, None)
}

/// [`decode_schema`] that a cancel can stop.
pub(crate) fn decode_schema_within(data: &[u8], cancel: &CancelToken) -> Result<Schema, EngineError> {
    schema_from(data, Some(cancel))
}

/// The recursive decoder.
struct Decoder<'a> {
    schema: &'a Schema,
    r: Reader<'a>,
    budget: u64,
    keep: Option<KeepField<'a>>,
    cancel: &'a CancelToken,
    ticks: u32,
}

/// Decodes a message of the definition named `root`, within `budget` values.
///
/// # Errors
/// `CorruptDocument` for damaged data, `Cancelled`.
pub fn decode_message(
    schema: &Schema,
    root: &str,
    data: &[u8],
    budget: u64,
    keep: Option<KeepField<'_>>,
    cancel: &CancelToken,
) -> Result<Value, EngineError> {
    // The first definition of the name must exist and be a message
    let found = schema.defs.iter().enumerate().find(|d| &*d.1.name == root);
    let Some((index, _)) = found.filter(|d| d.1.kind == Kind::Message) else {
        return Err(corrupt(&format!("the schema has no {root} message")));
    };
    // The message starts at the first byte; what follows its end is not read
    let r = Reader { data, pos: 0 };
    let mut decoder = Decoder { schema, r, budget, keep, cancel, ticks: 0 };
    decoder.message(index, 0)
}

impl<'a> Decoder<'a> {
    /// Every value, array element and field counts against the budget.
    fn spend(&mut self, n: u64) -> Result<(), EngineError> {
        self.budget = self.budget.checked_sub(n).ok_or_else(|| corrupt("too many values"))?;
        self.tick()
    }

    /// The cancel token is looked at now and then.
    fn tick(&mut self) -> Result<(), EngineError> {
        // Cheap: one look in many thousand steps
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(CANCEL_EVERY) && self.cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        Ok(())
    }

    fn def(&self, index: usize) -> Result<&'a Def, EngineError> {
        self.schema.defs.get(index).ok_or_else(|| corrupt("missing definition"))
    }

    fn open(&mut self, index: usize, depth: u32) -> Result<&'a Def, EngineError> {
        // Every struct and message costs a value and a level
        if depth > MAX_DEPTH {
            return Err(corrupt("nested too deeply"));
        }
        self.spend(1)?;
        self.def(index)
    }

    /// The field the next tag names; `None` at the zero tag.
    fn tagged(&mut self, def: &'a Def) -> Result<Option<&'a Field>, EngineError> {
        // A tag is a field id
        self.tick()?;
        let id = self.r.var_uint()?;
        if id == 0 {
            return Ok(None);
        }
        // The zero tag ends a message; an unknown one is damage
        let missing = || corrupt(&format!("{} has no field {id}", def.name));
        def.field(id).map(Some).ok_or_else(missing)
    }

    /// Tag, value, tag, value ... until a zero tag.
    fn message(&mut self, index: usize, depth: u32) -> Result<Value, EngineError> {
        // Fields arrive in any order
        let def = self.open(index, depth)?;
        let mut out = Vec::new();
        while let Some(f) = self.tagged(def)? {
            self.read_field(def, f, depth, &mut out)?;
        }
        Ok(Value::Obj(Arc::new(Obj::new(out))))
    }

    /// Every field in schema order.
    fn record(&mut self, index: usize, depth: u32) -> Result<Value, EngineError> {
        // A struct has all its fields, untagged
        let def = self.open(index, depth)?;
        let mut out = Vec::new();
        for f in &def.fields {
            self.read_field(def, f, depth, &mut out)?;
        }
        Ok(Value::Obj(Arc::new(Obj::new(out))))
    }

    fn read_field(
        &mut self,
        owner: &'a Def,
        f: &'a Field,
        depth: u32,
        out: &mut Vec<(Arc<str>, Value)>,
    ) -> Result<(), EngineError> {
        // A kept field is built into `out`; a dropped one is read past
        if self.keep.is_none_or(|keep| keep(&owner.name, &f.name)) {
            let value = self.field_value(f, depth)?;
            out.push((f.name.clone(), value));
            // A message may repeat a tag for ever: the list is folded before it grows far past its names
            if out.len() >= 1 << 16 && out.len().is_power_of_two() {
                let folded = Obj::new(std::mem::take(out));
                out.extend(folded.0.into_vec());
            }
            return Ok(());
        }
        self.skip_field(f, depth)
    }

    /// The count of an array: no larger than the bytes left.
    fn length(&mut self) -> Result<usize, EngineError> {
        // Each element takes at least a byte in any real file
        let n = self.r.var_uint()? as usize;
        if n > self.r.left() {
            return Err(corrupt("array longer than the data"));
        }
        Ok(n)
    }

    fn field_value(&mut self, f: &Field, depth: u32) -> Result<Value, EngineError> {
        let ty = f.ty.ok_or_else(|| corrupt("untyped field"))?;
        if !f.array {
            // A nested definition spends its own value
            if !matches!(ty, Ty::Def(_)) {
                self.spend(1)?;
            }
            return self.value(ty, depth);
        }
        // An array: one value for itself and one for each element
        let n = self.length()?;
        self.spend(1)?;
        if ty == Ty::Byte {
            return Ok(Value::Bytes(self.r.take(n)?.into()));
        }
        self.spend(n as u64)?;
        // Grown as the elements arrive: a count is not trusted with memory
        let mut list = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            list.push(self.value(ty, depth)?);
            self.tick()?;
        }
        Ok(Value::List(list.into()))
    }

    fn value(&mut self, ty: Ty, depth: u32) -> Result<Value, EngineError> {
        Ok(match ty {
            // Scalars read their own encoding
            Ty::Bool => Value::Bool(self.r.byte()? != 0),
            Ty::Byte => Value::Num(f64::from(self.r.byte()?)),
            Ty::Int => Value::Num(self.r.var_int()?),
            Ty::Uint => Value::Num(f64::from(self.r.var_uint()?)),
            Ty::Float => Value::Num(self.r.var_float()?),
            Ty::Str => Value::Str(self.r.text()?),
            Ty::Int64 => Value::Num(zig_zag(self.r.var_uint64()?)),
            Ty::Uint64 => Value::Num(self.r.var_uint64()?),
            // Anything else is a definition, one level deeper
            Ty::Def(index) => self.definition(index, depth.saturating_add(1))?,
        })
    }

    /// An enum is its name (or the number when the schema has no such value); the others are objects.
    fn definition(&mut self, index: usize, depth: u32) -> Result<Value, EngineError> {
        // The kind of the definition decides the encoding
        let def = self.def(index)?;
        match def.kind {
            Kind::Enum => {
                self.spend(1)?;
                let v = self.r.var_uint()?;
                Ok(def.field(v).map_or(Value::Num(f64::from(v)), |f| Value::Str(f.name.clone())))
            }
            // Structs read every field in order; messages read tagged fields
            Kind::Struct => self.record(index, depth),
            Kind::Message => self.message(index, depth),
        }
    }

    /// The same reads as `field_value` without building anything.
    fn skip_field(&mut self, f: &Field, depth: u32) -> Result<(), EngineError> {
        let ty = f.ty.ok_or_else(|| corrupt("untyped field"))?;
        // One value, or a counted run of them
        if !f.array {
            return self.skip_value(ty, depth);
        }
        let n = self.length()?;
        if ty == Ty::Byte {
            self.r.take(n)?;
            return Ok(());
        }
        // Element by element, spending only for definitions
        for _ in 0..n {
            self.skip_value(ty, depth)?;
            self.tick()?;
        }
        Ok(())
    }

    fn skip_value(&mut self, ty: Ty, depth: u32) -> Result<(), EngineError> {
        // Each type advances the reader by its own encoding
        match ty {
            Ty::Bool | Ty::Byte => drop(self.r.byte()?),
            Ty::Int | Ty::Uint => drop(self.r.var_uint()?),
            Ty::Float => drop(self.r.var_float()?),
            // A string runs to its NUL
            Ty::Str => drop(self.r.string()?),
            Ty::Int64 | Ty::Uint64 => drop(self.r.var_uint64()?),
            Ty::Def(index) => self.skip_definition(index, depth.saturating_add(1))?,
        }
        Ok(())
    }

    /// Enums are one number; structs read every field; messages read tagged fields to the zero tag.
    fn skip_definition(&mut self, index: usize, depth: u32) -> Result<(), EngineError> {
        // A skipped definition costs a value too, as a built one does
        let def = self.open(index, depth)?;
        // Walked by kind
        match def.kind {
            Kind::Enum => drop(self.r.var_uint()?),
            Kind::Struct => {
                for f in &def.fields {
                    self.skip_field(f, depth)?;
                }
            }
            Kind::Message => {
                while let Some(f) = self.tagged(def)? {
                    self.skip_field(f, depth)?;
                }
            }
        }
        Ok(())
    }
}
