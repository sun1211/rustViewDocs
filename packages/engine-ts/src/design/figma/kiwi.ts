// A decoder for the kiwi binary schema format (an open message format) that a Figma `.fig` file uses for its document. A binary schema lists definitions
// (enums, structs and messages with typed fields); a message is decoded with it into plain values keyed by field name. Everything here reads untrusted
// bytes: reads are bounds-checked, nesting is capped, array counts cannot exceed the bytes left, and the number of decoded values is capped.
// Engine: $FIGCRAFT format (fig/kiwi: Schema::decode, decode_message_within, value_budget).

import { CorruptDocumentError } from "@viewdocs/core";

/** Deepest struct and message nesting decoded. */
const MAX_DEPTH = 64;
/** Most definitions in a schema, fields in one definition, and fields in the whole schema (Figma's own has a few thousand). */
const MAX_DEFS = 10_000;
const MAX_FIELDS = 10_000;
const MAX_SCHEMA_FIELDS = 200_000;
/** Value budget bounds and its rate per compressed byte: a small file cannot expand into a huge tree, a large real one decodes. */
const MIN_VALUES = 20_000_000;
const MAX_VALUES = 128 << 20;
const VALUES_PER_PACKED_BYTE = 4;

/** Built-in field types, in schema order (a type index below zero is `!index`). */
const BUILTINS = ["bool", "byte", "int", "uint", "float", "string", "int64", "uint64"] as const;

/** A field type: a built-in name or the index of a definition. */
type FieldType = (typeof BUILTINS)[number] | number;

/** One field of a definition (or one value of an enum). */
interface Field { readonly name: string; readonly type: FieldType | undefined; readonly array: boolean; readonly value: number }

/** One definition of a schema. */
interface Def { readonly name: string; readonly kind: "enum" | "struct" | "message"; readonly fields: readonly Field[] }

/** A decoded schema. */
export interface Schema { readonly defs: readonly Def[] }

/** A decoded message object: field values by name (a field called `__proto__` is an own property, never the prototype). */
export type KObject = { [name: string]: unknown };

/** Most values decoded from a file whose compressed canvas is `packed` bytes. */
export function valueBudget(packed: number): number {
  // Four values per packed byte, between the floor and the ceiling
  return Math.min(MAX_VALUES, Math.max(MIN_VALUES, packed * VALUES_PER_PACKED_BYTE));
}

/** A bounds-checked reader over kiwi bytes. */
class Reader {
  pos = 0;
  constructor(readonly data: Uint8Array) {}

  left(): number { return this.data.length - this.pos; }

  byte(): number {
    // One byte, or the end of the data
    const b = this.data[this.pos];
    if (b === undefined) throw new CorruptDocumentError("kiwi: unexpected end of data");
    this.pos++;
    return b;
  }

  take(n: number): Uint8Array {
    // A view of the next `n` bytes (not a copy)
    if (!Number.isSafeInteger(n) || n < 0 || n > this.left()) throw new CorruptDocumentError("kiwi: unexpected end of data");
    const s = this.data.subarray(this.pos, this.pos + n);
    this.pos += n;
    return s;
  }

  varUint(): number {
    // Seven bits per byte, low first; the fifth byte may carry four bits only
    // Seven bits per byte, low first; a double holds all 32 bits without sign trouble
    let value = 0;
    let shift = 0;
    for (;;) {
      const b = this.byte();
      const part = b & 127;
      if (shift === 28 && (part > 0x0f || (b & 128) !== 0)) throw new CorruptDocumentError("kiwi: u32 varint overflow");
      value += part * 2 ** shift;
      shift += 7;
      if ((b & 128) === 0) return value;
    }
  }

  varInt(): number {
    // Zig-zag: the low bit is the sign
    const v = this.varUint();
    return v % 2 === 1 ? -Math.floor(v / 2) - 1 : Math.floor(v / 2);
  }

  varUint64(): number {
    // Up to nine bytes (the ninth carries eight bits); the value is a double, exact up to 2^53
    // A double is exact up to 2^53, which covers every id a file uses
    let value = 0;
    let shift = 0;
    for (;;) {
      const b = this.byte();
      if (shift === 56) return value + b * 2 ** 56;
      value += (b & 127) * 2 ** shift;
      shift += 7;
      if ((b & 128) === 0) return value;
    }
  }

  varInt64(): number {
    // Zig-zag over the 64-bit value
    const v = this.varUint64();
    return v % 2 === 1 ? -Math.floor(v / 2) - 1 : Math.floor(v / 2);
  }

  varFloat(): number {
    // A zero first byte is 0.0; otherwise four bytes with the exponent stored first
    if (this.data[this.pos] === 0) { this.pos++; return 0; }
    const b = this.take(4);
    const bits = ((b[0] ?? 0) | ((b[1] ?? 0) << 8) | ((b[2] ?? 0) << 16) | ((b[3] ?? 0) << 24)) >>> 0;
    const rotated = ((bits << 23) | (bits >>> 9)) >>> 0;
    FLOAT_VIEW.setUint32(0, rotated, true);
    return FLOAT_VIEW.getFloat32(0, true);
  }

  string(): string {
    // NUL-terminated UTF-8
    let end = this.pos;
    while (end < this.data.length && this.data[end] !== 0) end++;
    if (end >= this.data.length) throw new CorruptDocumentError("kiwi: unterminated string");
    const s = UTF8.decode(this.data.subarray(this.pos, end));
    this.pos = end + 1;
    return s;
  }
}

const UTF8 = new TextDecoder("utf-8");
const FLOAT_VIEW = new DataView(new ArrayBuffer(4));

/** Decodes a binary schema. */
export function decodeSchema(data: Uint8Array): Schema {
  // 1. The definitions with their raw (signed) type numbers
  const r = new Reader(data);
  const count = r.varUint();
  if (count > MAX_DEFS || count > r.left()) throw new CorruptDocumentError("kiwi: too many definitions");
  // The definitions as written, with their type numbers still signed
  const raw: { name: string; kind: Def["kind"]; fields: { name: string; type: number; array: boolean; value: number }[] }[] = [];
  let total = 0;
  for (let i = 0; i < count; i++) {
    const name = r.string();
    const k = r.byte();
    if (k > 2) throw new CorruptDocumentError(`kiwi: unknown definition kind ${k}`);
    const kind = k === 0 ? "enum" : k === 1 ? "struct" : "message";
    // The field count is bounded by the bytes left and by the schema-wide total
    const n = r.varUint();
    total += n;
    if (n > MAX_FIELDS || n > r.left() || total > MAX_SCHEMA_FIELDS) throw new CorruptDocumentError("kiwi: too many fields");
    // A field is a name, a type, an array flag and an id (or an enum value)
    const fields: { name: string; type: number; array: boolean; value: number }[] = [];
    for (let j = 0; j < n; j++) {
      const fname = r.string();
      const type = r.varInt();
      const array = (r.byte() & 1) !== 0;
      const value = r.varUint();
      if (kind === "message" && fields.some((f) => f.value === value)) throw new CorruptDocumentError(`kiwi: duplicate field id ${value} in ${name}`);
      fields.push({ name: fname, type, array, value });
    }
    raw.push({ name, kind, fields });
  }
  // 2. Resolve the type numbers: below zero is a built-in, otherwise a definition index
  const defs: Def[] = raw.map((d) => ({
    name: d.name,
    kind: d.kind,
    fields: d.fields.map((f): Field => {
      // Enum values carry no type
      if (d.kind === "enum") return { name: f.name, type: undefined, array: f.array, value: f.value };
      if (f.type < 0) {
        const b = BUILTINS[-f.type - 1];
        if (!b) throw new CorruptDocumentError(`kiwi: unknown type ${f.type}`);
        return { name: f.name, type: b, array: f.array, value: f.value };
      }
      // A definition index must name a definition of the schema
      if (f.type >= raw.length) throw new CorruptDocumentError(`kiwi: field ${f.name} names a missing definition`);
      return { name: f.name, type: f.type, array: f.array, value: f.value };
    }),
  }));
  return { defs };
}

/** Sets a field. A name that would reach the prototype is defined as an own data property instead, so a hostile schema cannot change what objects inherit. */
function setField(o: KObject, name: string, value: unknown): void {
  if (name === "__proto__") Object.defineProperty(o, name, { value, enumerable: true, writable: true, configurable: true });
  else o[name] = value;
}

/** What to keep of a message: a field of a definition may be skipped (read past without building anything). */
export type KeepField = (definition: string, field: string) => boolean;

/** Decodes a message of the definition named `root`, within `budget` values; `keep` (default: everything) drops fields without building them. */
export function decodeMessage(schema: Schema, root: string, data: Uint8Array, budget: number, keep?: KeepField): KObject {
  // The root definition must exist and be a message
  const index = schema.defs.findIndex((d) => d.name === root);
  const def = schema.defs[index];
  if (!def || def.kind !== "message") throw new CorruptDocumentError(`kiwi: the schema has no ${root} message`);
  return new Decoder(schema, new Reader(data), budget, keep).message(index, 0);
}

/** The recursive decoder; `ids[i]` indexes definition i's fields by id (message ids, enum values), built on first use. */
class Decoder {
  private readonly ids: (Map<number, Field> | undefined)[];

  constructor(private readonly schema: Schema, private readonly r: Reader, private budget: number, private readonly keep: KeepField | undefined) {
    this.ids = new Array<Map<number, Field> | undefined>(schema.defs.length).fill(undefined);
  }

  private spend(n: number): void {
    // Every value, array element and field counts against the budget
    this.budget -= n;
    if (this.budget < 0) throw new CorruptDocumentError("kiwi: too many values");
  }

  private field(defIndex: number, id: number): Field | undefined {
    // The first field with the id (or the enum value)
    // Index the definition's fields by id the first time it is used
    let m = this.ids[defIndex];
    if (!m) {
      m = new Map();
      for (const f of this.schema.defs[defIndex]?.fields ?? []) if (!m.has(f.value)) m.set(f.value, f);
      this.ids[defIndex] = m;
    }
    return m.get(id);
  }

  message(defIndex: number, depth: number): KObject {
    // Tag, value, tag, value ... until a zero tag
    if (depth > MAX_DEPTH) throw new CorruptDocumentError("kiwi: nested too deeply");
    this.spend(1);
    // The definition must exist
    const def = this.schema.defs[defIndex];
    if (!def) throw new CorruptDocumentError("kiwi: missing definition");
    const out: KObject = {};
    for (;;) {
      const id = this.r.varUint();
      if (id === 0) return out;
      const f = this.field(defIndex, id);
      if (!f) throw new CorruptDocumentError(`kiwi: ${def.name} has no field ${id}`);
      this.readField(def.name, f, depth, out);
    }
  }

  private struct(defIndex: number, depth: number): KObject {
    // Every field in schema order
    if (depth > MAX_DEPTH) throw new CorruptDocumentError("kiwi: nested too deeply");
    this.spend(1);
    // The definition must exist
    const def = this.schema.defs[defIndex];
    if (!def) throw new CorruptDocumentError("kiwi: missing definition");
    const out: KObject = {};
    for (const f of def.fields) this.readField(def.name, f, depth, out);
    return out;
  }

  private readField(owner: string, f: Field, depth: number, out: KObject): void {
    // A kept field is built into `out`; a dropped one is read past
    if (!this.keep || this.keep(owner, f.name)) setField(out, f.name, this.fieldValue(f, depth));
    else this.skipField(f, depth);
  }

  private fieldValue(f: Field, depth: number): unknown {
    const ty = f.type;
    if (ty === undefined) throw new CorruptDocumentError("kiwi: untyped field");
    if (!f.array) {
      // A nested definition spends its own value
      if (typeof ty !== "number") this.spend(1);
      return this.value(ty, depth);
    }
    // An array: a count no larger than the bytes left, one value each
    const n = this.r.varUint();
    if (n > this.r.left()) throw new CorruptDocumentError("kiwi: array longer than the data");
    this.spend(1);
    if (ty === "byte") return this.r.take(n);
    this.spend(n);
    const list: unknown[] = new Array<unknown>(n);
    for (let i = 0; i < n; i++) list[i] = this.value(ty, depth);
    return list;
  }

  private value(ty: FieldType, depth: number): unknown {
    switch (ty) {
      // Scalars read their own encoding
      case "bool": return this.r.byte() !== 0;
      case "byte": return this.r.byte();
      case "int": return this.r.varInt();
      case "uint": return this.r.varUint();
      case "float": return this.r.varFloat();
      case "string": return this.r.string();
      case "int64": return this.r.varInt64();
      case "uint64": return this.r.varUint64();
      // Anything else is a definition, one level deeper
      default: return this.definition(ty, depth + 1);
    }
  }

  private definition(defIndex: number, depth: number): unknown {
    // An enum is its name (or the number when the schema has no such value); a struct and a message are objects
    const def = this.schema.defs[defIndex];
    if (!def) throw new CorruptDocumentError("kiwi: missing definition");
    if (def.kind === "enum") {
      this.spend(1);
      const v = this.r.varUint();
      return this.field(defIndex, v)?.name ?? v;
    }
    // Structs read every field in order; messages read tagged fields
    return def.kind === "struct" ? this.struct(defIndex, depth) : this.message(defIndex, depth);
  }

  private skipField(f: Field, depth: number): void {
    // The same reads as `fieldValue` without building anything
    const ty = f.type;
    if (ty === undefined) throw new CorruptDocumentError("kiwi: untyped field");
    if (!f.array) { this.skipValue(ty, depth); return; }
    // An array: its count must fit in the bytes left
    const n = this.r.varUint();
    if (n > this.r.left()) throw new CorruptDocumentError("kiwi: array longer than the data");
    if (ty === "byte") { this.r.take(n); return; }
    for (let i = 0; i < n; i++) this.skipValue(ty, depth);
  }

  private skipValue(ty: FieldType, depth: number): void {
    // Scalars advance the reader; a definition is walked field by field
    switch (ty) {
      case "bool": case "byte": this.r.byte(); return;
      case "int": case "uint": this.r.varUint(); return;
      case "float": this.r.varFloat(); return;
      // A string runs to its NUL
      case "string": this.r.string(); return;
      case "int64": case "uint64": this.r.varUint64(); return;
      default: this.skipDefinition(ty, depth + 1);
    }
  }

  private skipDefinition(defIndex: number, depth: number): void {
    // Enums are one varint; structs read every field; messages read tagged fields to the zero tag
    if (depth > MAX_DEPTH) throw new CorruptDocumentError("kiwi: nested too deeply");
    this.spend(1);
    const def = this.schema.defs[defIndex];
    if (!def) throw new CorruptDocumentError("kiwi: missing definition");
    if (def.kind === "enum") { this.r.varUint(); return; }
    // A struct has every field, in order
    if (def.kind === "struct") { for (const f of def.fields) this.skipField(f, depth); return; }
    for (;;) {
      const id = this.r.varUint();
      if (id === 0) return;
      const f = this.field(defIndex, id);
      if (!f) throw new CorruptDocumentError(`kiwi: ${def.name} has no field ${id}`);
      this.skipField(f, depth);
    }
  }
}
