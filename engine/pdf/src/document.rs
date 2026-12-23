//! The PDF file reader (ISO 32000-2 §7.5): header, cross-reference tables and streams, hybrid files, object streams,
//! incremental updates, decryption, and repair by scanning when the cross-reference data is wrong or missing.
//! Objects are parsed lazily and cached. Every count and length from the file is bounded.
// Ported: $SRC packages/engine-ts/src/pdf/document.ts
// Engine: $PDFCRAFT cos::Document::open_with_password (document/{open,reader,xref,objects}.rs, security.rs),
// hayro-syntax xref.rs (root_xref, fallback; MAX_XREF_CHAIN_DEPTH 256, MAX_REFERENCE_HOPS 32)

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use vd_contracts::{EngineError, OpenLimits, Warning, WarningCode};

use crate::crypt::SecurityHandler;
use crate::filters::{DecodedStream, decode_stream, filter_chain};
use crate::objects::{PdfDict, PdfObj, PdfRef, PdfStream, entry};
use crate::parser::{Lexer, index_of_bytes, is_ws, last_index_of_bytes, read_indirect_object};

/// Hostile-input limits of the PDF reader, derived from the open limits.
#[derive(Clone, Copy, Debug)]
pub struct PdfLimits {
    /// Decoded bytes of one stream.
    pub max_stream_bytes: usize,
    /// Entries in the cross-reference data.
    pub max_objects: usize,
    /// Pages walked in the page tree.
    pub max_pages: u32,
    /// Pixels of one decoded image.
    pub max_image_pixels: u64,
    /// Content-stream operators run for one page.
    pub max_operators: u64,
    /// Decoded content bytes of one page (all its streams and forms).
    pub max_page_bytes: usize,
}

/// 256 MiB: the most one stream, or one page, ever decodes to.
const MAX_DECODED: usize = 256 * 1024 * 1024;

/// Maps the shared open limits to the PDF reader's limits.
#[must_use]
pub fn pdf_limits(l: &OpenLimits) -> PdfLimits {
    PdfLimits {
        // One stream never decodes past the part limit or 256 MiB, whichever is smaller
        max_stream_bytes: usize::try_from(l.max_part_bytes).unwrap_or(usize::MAX).min(MAX_DECODED),
        // Entries, operators and bytes have fixed upper bounds; the page cap follows the open limits
        max_objects: 8_000_000,
        max_pages: l.max_pages,
        max_image_pixels: 40_000_000,
        max_operators: 4_000_000,
        max_page_bytes: MAX_DECODED,
    }
}

/// Follow at most this many references in a row (a reference cycle ends in null).
const MAX_REF_HOPS: u32 = 32;
/// Longest `/Prev` chain followed.
const MAX_XREF_CHAIN: u32 = 256;
/// How far into the file a header may sit, and how far from the end `startxref` is searched.
const HEADER_WINDOW: usize = 1024;
const STARTXREF_WINDOW: usize = 2048;
/// Most objects loading inside one another (a `/Length` that is itself in a stream whose length is indirect, …).
/// $SRC is stopped by the JavaScript call stack here; Rust must count.
const MAX_LOAD_DEPTH: usize = 64;
/// Most values resolved inside `/Encrypt`: references repeated at every level would otherwise multiply.
const MAX_ENCRYPT_VALUES: usize = 10_000;

/// One cross-reference entry. Offsets and indexes stay the file's numbers until they are used.
#[derive(Clone, Copy)]
enum XrefEntry {
    Free,
    At(f64),
    Within { stream: f64, index: f64 },
}

/// The table, iterated in the order numbers were first listed (as a JavaScript `Map`).
#[derive(Default)]
struct Xref {
    order: Vec<i64>,
    map: HashMap<i64, XrefEntry>,
}

impl Xref {
    /// Sets or replaces an entry; a replaced number keeps its place.
    fn set(&mut self, num: i64, e: XrefEntry) {
        if self.map.insert(num, e).is_none() {
            self.order.push(num);
        }
    }

    fn entries(&self) -> Vec<(i64, XrefEntry)> {
        self.order.iter().filter_map(|n| self.map.get(n).map(|e| (*n, *e))).collect()
    }
}

/// An object stream's index: object numbers and their offsets after `/First`.
struct ObjStm {
    data: Vec<u8>,
    first: f64,
    nums: Vec<f64>,
    offs: Vec<f64>,
}

/// One cross-reference section: its trailer and, for a classic table, the free numbers.
struct Section {
    trailer: PdfDict,
    frees: Vec<i64>,
}

/// An open PDF: object access, stream decoding, warnings.
pub struct PdfDocument {
    data: Arc<[u8]>,
    limits: PdfLimits,
    warnings: RefCell<Vec<Warning>>,
    /// The merged trailer (newest `/Root`, `/Encrypt`, `/ID`, `/Info`).
    trailer: RefCell<Arc<PdfDict>>,
    /// True when the file is encrypted, even if the empty password opened it.
    encrypted: Cell<bool>,
    xref: RefCell<Xref>,
    cache: RefCell<HashMap<i64, PdfObj>>,
    loading: RefCell<HashSet<i64>>,
    obj_stms: RefCell<HashMap<i64, Option<Arc<ObjStm>>>>,
    header_offset: Cell<usize>,
    security: RefCell<Option<Arc<SecurityHandler>>>,
    encrypt_num: Cell<i64>,
    rebuilt: Cell<bool>,
}

/// An error about the file's structure.
fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.into() }
}

/// A file offset as a position, clamped to the file; a fraction points at nothing.
fn position(offset: f64, len: usize) -> Option<usize> {
    (offset.fract() == 0.0).then(|| offset.clamp(0.0, len as f64) as usize)
}

impl PdfDocument {
    /// Opens a file. Typed errors only: corrupt, needs a password, wrong password, limit, unsupported.
    pub fn open(data: Arc<[u8]>, password: Option<&str>, limits: PdfLimits) -> Result<Self, EngineError> {
        // Empty caches and no security handler until the file is read
        let doc = Self {
            data,
            limits,
            warnings: RefCell::default(),
            trailer: RefCell::default(),
            encrypted: Cell::new(false),
            xref: RefCell::default(),
            cache: RefCell::default(),
            loading: RefCell::default(),
            obj_stms: RefCell::default(),
            header_offset: Cell::new(0),
            security: RefCell::default(),
            encrypt_num: Cell::new(-1),
            rebuilt: Cell::new(false),
        };
        // Reading, authenticating and repairing happen in one pass
        doc.init(password)?;
        // Only a fully opened document is handed out
        Ok(doc)
    }

    #[must_use]
    pub fn limits(&self) -> PdfLimits {
        self.limits
    }

    /// The merged trailer.
    #[must_use]
    pub fn trailer(&self) -> Arc<PdfDict> {
        self.trailer.borrow().clone()
    }

    #[must_use]
    pub fn encrypted(&self) -> bool {
        self.encrypted.get()
    }

    /// What was repaired or skipped, in the order first met.
    #[must_use]
    pub fn warnings(&self) -> Vec<Warning> {
        self.warnings.borrow().clone()
    }

    /// Records a warning (repeats are counted).
    pub fn warn(&self, code: WarningCode) {
        let mut warnings = self.warnings.borrow_mut();
        // One entry per code, counting repeats
        match warnings.iter_mut().find(|w| w.code == code) {
            Some(w) => w.count = w.count.saturating_add(1),
            None => warnings.push(Warning { code, count: 1 }),
        }
    }

    /// The open sequence: header → cross-reference chain → security → catalog check → repair when needed.
    fn init(&self, password: Option<&str>) -> Result<(), EngineError> {
        // 1. The header may sit after leading junk (up to a KiB); offsets in the file are relative to it
        let header = index_of_bytes(&self.data, b"%PDF-", 0, HEADER_WINDOW).ok_or_else(|| corrupt("no PDF header"))?;
        self.header_offset.set(header);
        // 2. Read the cross-reference chain; any failure here means "repair", not "give up"
        let ok = match self.read_xref_chain() {
            Ok(()) => true,
            Err(e @ EngineError::Limit { .. }) => return Err(e),
            Err(_) => false,
        };
        // 3. Security first: the catalog may sit in an encrypted object stream, unreadable before the key is known
        if ok {
            self.setup_security(password)?;
        }
        // 4. A missing catalog (or one without /Pages) means the cross-reference data is wrong: rebuild it by scanning.
        // After the rebuild any catalog is accepted: a damaged page tree is recovered later from the page objects.
        if !ok || !self.has_root(true)? {
            self.rebuild()?;
            self.setup_security(password)?;
            self.register_object_streams()?;
            if !self.has_root(false)? {
                return Err(corrupt("no document catalog"));
            }
        }
        Ok(())
    }

    // ---- objects -------------------------------------------------------------------------------------------

    /// Loads object `num` (cached); null for free, missing or unreadable objects.
    pub fn get(&self, num: i64) -> Result<PdfObj, EngineError> {
        if let Some(o) = self.cache.borrow().get(&num) {
            return Ok(o.clone());
        }
        let found = self.xref.borrow().map.get(&num).copied();
        // Free and unknown numbers are null
        let Some(e) = found.filter(|e| !matches!(e, XrefEntry::Free)) else { return Ok(PdfObj::Null) };
        {
            // An object that is mid-load answers null to its own recursive request, and nesting is bounded
            let mut loading = self.loading.borrow_mut();
            if loading.len() >= MAX_LOAD_DEPTH || !loading.insert(num) {
                return Ok(PdfObj::Null);
            }
        }
        let loaded = match e {
            XrefEntry::At(offset) => self.load_at(num, offset),
            XrefEntry::Within { stream, index } => self.load_from_stream(num, stream, index),
            XrefEntry::Free => Ok(PdfObj::Null),
        };
        self.loading.borrow_mut().remove(&num);
        let obj = loaded?;
        // Both hits and misses are cached so a missing object is looked up once
        self.cache.borrow_mut().insert(num, obj.clone());
        Ok(obj)
    }

    /// Follows references until a direct object (at most `MAX_REF_HOPS`).
    pub fn resolve(&self, o: &PdfObj) -> Result<PdfObj, EngineError> {
        let mut current = o.clone();
        // Each hop loads one object; a cycle or a long chain ends in null
        for _ in 0..MAX_REF_HOPS {
            let PdfObj::Ref(r) = current else { return Ok(current) };
            current = self.get(r.num)?;
        }
        Ok(PdfObj::Null)
    }

    /// The dictionary behind an object (a dictionary or a stream's).
    pub fn dict(&self, o: &PdfObj) -> Result<Option<Arc<PdfDict>>, EngineError> {
        Ok(self.resolve(o)?.as_dict().cloned())
    }

    /// A resolved number entry of a dictionary.
    pub fn num(&self, d: &PdfDict, key: &str) -> Result<Option<f64>, EngineError> {
        Ok(self.resolve(entry(d, key))?.number())
    }

    /// A resolved array entry of a dictionary, with its elements resolved one level.
    pub fn array(&self, d: &PdfDict, key: &str) -> Result<Option<Vec<PdfObj>>, EngineError> {
        let a = self.resolve(entry(d, key))?;
        let Some(items) = a.as_array() else { return Ok(None) };
        items.iter().map(|x| self.resolve(x)).collect::<Result<_, _>>().map(Some)
    }

    /// A resolved name entry of a dictionary.
    pub fn name(&self, d: &PdfDict, key: &str) -> Result<Option<String>, EngineError> {
        Ok(self.resolve(entry(d, key))?.as_name().map(str::to_owned))
    }

    /// Runs a stream's filter chain, bounded by `limits.max_stream_bytes`.
    pub fn decode(&self, stream: &PdfStream) -> Result<DecodedStream, EngineError> {
        decode_stream(stream, &|o| self.resolve(o), self.limits.max_stream_bytes)
    }

    /// Decoded bytes of a stream with no image codec in its chain (empty when the chain ends in one).
    pub fn bytes(&self, stream: &PdfStream) -> Result<Vec<u8>, EngineError> {
        let d = self.decode(stream)?;
        Ok(if d.image.is_some() { Vec::new() } else { d.data })
    }

    /// [`Self::bytes`] with a smaller cap: a caller may ask for less than the stream limit, never for more.
    ///
    /// # Errors
    /// A typed error from the filter chain; a limit error past the cap.
    pub fn bytes_up_to(&self, stream: &PdfStream, max: usize) -> Result<Vec<u8>, EngineError> {
        let d = decode_stream(stream, &|o| self.resolve(o), max.min(self.limits.max_stream_bytes))?;
        Ok(if d.image.is_some() { Vec::new() } else { d.data })
    }

    /// Number of objects the cross-reference data lists.
    #[must_use]
    pub fn object_count(&self) -> usize {
        self.xref.borrow().order.len()
    }

    /// The numbers of all listed objects, ascending (used only to repair a broken page tree).
    #[must_use]
    pub fn object_numbers(&self) -> Vec<i64> {
        let mut numbers = self.xref.borrow().order.clone();
        numbers.sort_unstable();
        numbers
    }

    // ---- loading -------------------------------------------------------------------------------------------

    /// The object at a position, when the header there names `num`.
    fn object_at(&self, num: i64, at: usize) -> Result<Option<PdfObj>, EngineError> {
        let length = |o: &PdfObj| Ok(self.resolve(o)?.int());
        let found = read_indirect_object(&self.data, at, &length)?;
        // A header naming another number means the offset is wrong
        match found.filter(|r| r.num == num) {
            Some(r) => self.decrypt_object(&r.obj, num, r.gen_num).map(Some),
            None => Ok(None),
        }
    }

    /// Reads the object at a file offset; a header that names another object triggers one repair.
    fn load_at(&self, num: i64, offset: f64) -> Result<PdfObj, EngineError> {
        let header = self.header_offset.get();
        // Try the offset relative to the header first (junk before `%PDF-` shifts every offset), then as written
        let bases: &[usize] = if header > 0 { &[header, 0] } else { &[0] };
        for &base in bases {
            if let Some(at) = position(offset + base as f64, self.data.len())
                && let Some(obj) = self.object_at(num, at)?
            {
                return Ok(obj);
            }
        }
        // The offset is wrong: rebuild the table once and try again. The security handler survives the rebuild (same
        // /Encrypt dictionary, same key), so the password is not needed again.
        if !self.rebuilt.get() {
            self.rebuild()?;
            self.register_object_streams()?;
            return self.reload(num);
        }
        Ok(PdfObj::Null)
    }

    /// Loads an object after a rebuild: the offsets come from the scan, so they are exact and need no second try.
    fn reload(&self, num: i64) -> Result<PdfObj, EngineError> {
        // The borrow ends before loading, which may look up other objects
        let found = self.xref.borrow().map.get(&num).copied();
        // Only listed, used entries have anything to load
        match found {
            Some(XrefEntry::At(offset)) => match position(offset, self.data.len()) {
                Some(at) => Ok(self.object_at(num, at)?.unwrap_or_default()),
                None => Ok(PdfObj::Null),
            },
            Some(XrefEntry::Within { stream, index }) => self.load_from_stream(num, stream, index),
            _ => Ok(PdfObj::Null),
        }
    }

    /// Reads object `num` out of an object stream (those objects are not encrypted individually).
    fn load_from_stream(&self, num: i64, stream: f64, index: f64) -> Result<PdfObj, EngineError> {
        // A fractional stream number names no object
        if stream.fract() != 0.0 {
            return Ok(PdfObj::Null);
        }
        let Some(os) = self.object_stream(stream as i64)? else { return Ok(PdfObj::Null) };
        // The index in the entry may be stale in damaged files; fall back to a search by object number
        let wanted = num as f64;
        let at_index = position(index, os.nums.len()).filter(|&i| index >= 0.0 && os.nums.get(i) == Some(&wanted));
        let Some(i) = at_index.or_else(|| os.nums.iter().position(|&n| n == wanted)) else { return Ok(PdfObj::Null) };
        let offset = os.first + os.offs.get(i).copied().unwrap_or(0.0);
        if offset >= os.data.len() as f64 {
            return Ok(PdfObj::Null);
        }
        let Some(at) = position(offset, os.data.len()) else { return Ok(PdfObj::Null) };
        Lexer::new(&os.data, at).read_object(true)
    }

    /// Decodes and indexes an object stream (cached).
    fn object_stream(&self, stream: i64) -> Result<Option<Arc<ObjStm>>, EngineError> {
        if let Some(known) = self.obj_stms.borrow().get(&stream) {
            return Ok(known.clone());
        }
        // Guard against a cycle (an object stream listed inside itself) while loading it
        self.obj_stms.borrow_mut().insert(stream, None);
        let mut result = None;
        // Anything but a stream stays cached as unusable
        if let PdfObj::Stream(s) = self.get(stream)? {
            let data = self.bytes(&s)?;
            let n = self.num(&s.dict, "N")?.unwrap_or(0.0);
            let first = self.num(&s.dict, "First")?.unwrap_or(0.0);
            // N object pairs must fit in the data before First; a larger claim is damaged or hostile
            let len = data.len() as f64;
            if n.fract() == 0.0 && n >= 0.0 && n <= len / 2.0 && first >= 0.0 && first <= len {
                let mut lex = Lexer::with_end(&data, 0, first.ceil() as usize);
                let (mut nums, mut offs) = (Vec::new(), Vec::new());
                // The header is N pairs "objnum offset"
                for _ in 0..n as usize {
                    let (PdfObj::Num(a), PdfObj::Num(b)) = (lex.read_object(false)?, lex.read_object(false)?) else {
                        break;
                    };
                    nums.push(a);
                    offs.push(b);
                }
                result = Some(Arc::new(ObjStm { data, first, nums, offs }));
            }
        }
        self.obj_stms.borrow_mut().insert(stream, result.clone());
        Ok(result)
    }

    // ---- decryption ----------------------------------------------------------------------------------------

    /// Decrypts the strings and stream data of a freshly loaded object (a no-op for unencrypted files).
    fn decrypt_object(&self, o: &PdfObj, num: i64, gen_num: i64) -> Result<PdfObj, EngineError> {
        let security = self.security.borrow().clone();
        match security {
            // The /Encrypt dictionary itself is never encrypted
            Some(sec) if num != self.encrypt_num.get() => self.decrypt_value(&sec, o, num, gen_num),
            _ => Ok(o.clone()),
        }
    }

    /// Recursive worker (the parser bounds the nesting): rebuilds containers around decrypted strings.
    fn decrypt_value(&self, sec: &SecurityHandler, o: &PdfObj, num: i64, gen_num: i64) -> Result<PdfObj, EngineError> {
        // Only strings and stream data are ever encrypted
        Ok(match o {
            PdfObj::String(s) => PdfObj::String(sec.decrypt_string(num, gen_num, s).into()),
            PdfObj::Array(a) => {
                let items: Result<Vec<_>, _> = a.iter().map(|x| self.decrypt_value(sec, x, num, gen_num)).collect();
                PdfObj::Array(items?.into())
            }
            // Dictionary values may hold strings; keys never need decrypting
            PdfObj::Dict(d) => PdfObj::Dict(Arc::new(self.decrypt_dict(sec, d, num, gen_num)?)),
            PdfObj::Stream(s) => {
                let dict = Arc::new(self.decrypt_dict(sec, &s.dict, num, gen_num)?);
                // Exempt: cross-reference streams, identity crypt filters, and clear metadata
                let kind = entry(&dict, "Type").as_name();
                let exempt = kind == Some("XRef")
                    || (kind == Some("Metadata") && !sec.encrypt_metadata())
                    || self.has_identity_crypt(&dict)?;
                let raw = if exempt { s.raw.clone() } else { sec.decrypt_stream(num, gen_num, &s.raw).into() };
                PdfObj::Stream(Arc::new(PdfStream { dict, raw, num, gen_num }))
            }
            other => other.clone(),
        })
    }

    fn decrypt_dict(&self, sec: &SecurityHandler, d: &PdfDict, num: i64, gen_num: i64) -> Result<PdfDict, EngineError> {
        d.iter().map(|(k, v)| Ok((k.clone(), self.decrypt_value(sec, v, num, gen_num)?))).collect()
    }

    /// True when the stream's filters include `/Crypt` with the identity filter (not encrypted).
    fn has_identity_crypt(&self, dict: &PdfDict) -> Result<bool, EngineError> {
        let chain = filter_chain(dict, &|o| self.resolve(o))?;
        // The first crypt filter decides; one without a name means Identity
        let crypt = chain.iter().find(|f| f.name == "Crypt");
        Ok(crypt.is_some_and(|f| {
            f.parms.as_ref().and_then(|p| entry(p, "Name").as_name()).unwrap_or("Identity") == "Identity"
        }))
    }

    /// Creates the security handler from the trailer (authenticating the password), dropping anything cached before.
    fn setup_security(&self, password: Option<&str>) -> Result<(), EngineError> {
        let trailer = self.trailer();
        let encrypt = entry(&trailer, "Encrypt").clone();
        if encrypt.is_null() {
            self.encrypted.set(false);
            return Ok(());
        }
        self.encrypted.set(true);
        // The /Encrypt dictionary is read plain: security is not set up yet, and it is exempt afterwards
        self.security.replace(None);
        self.forget_loaded();
        self.encrypt_num.set(match encrypt {
            PdfObj::Ref(r) => r.num,
            _ => -1,
        });
        let dict = self.dict(&encrypt)?.ok_or_else(|| corrupt("unreadable /Encrypt dictionary"))?;
        // The first file identifier is part of the key in revisions 2 to 4
        let ids = self.resolve(entry(&trailer, "ID"))?;
        let first_id = match ids.as_array().and_then(<[PdfObj]>::first) {
            Some(id) => self.resolve(id)?.as_string().map(<[u8]>::to_vec).unwrap_or_default(),
            None => Vec::new(),
        };
        // Resolve indirect entries of the dictionary once (/CF and its entries are often references)
        let mut budget = MAX_ENCRYPT_VALUES;
        let mut flat = PdfDict::new();
        for (k, v) in dict.iter() {
            flat.insert(k.clone(), self.resolve_deep(v, 0, &mut budget)?);
        }
        let handler = SecurityHandler::open(&flat, &first_id, password)?;
        self.security.replace(Some(Arc::new(handler)));
        // Anything loaded while the handler was missing was not decrypted
        self.forget_loaded();
        Ok(())
    }

    /// Drops the object and object-stream caches.
    fn forget_loaded(&self) {
        self.cache.borrow_mut().clear();
        self.obj_stms.borrow_mut().clear();
    }

    /// Resolves references inside the small /Encrypt structure, limited in depth and in total.
    fn resolve_deep(&self, o: &PdfObj, depth: u32, budget: &mut usize) -> Result<PdfObj, EngineError> {
        *budget = budget.checked_sub(1).ok_or_else(|| corrupt("/Encrypt dictionary too large"))?;
        let r = self.resolve(o)?;
        // Only a few levels are resolved: a hostile dictionary could nest forever
        if depth > 4 {
            return Ok(r);
        }
        let deeper = depth.saturating_add(1);
        // Containers are rebuilt with their entries resolved one level deeper
        Ok(match &r {
            PdfObj::Array(a) => {
                let items: Result<Vec<_>, _> = a.iter().map(|x| self.resolve_deep(x, deeper, budget)).collect();
                PdfObj::Array(items?.into())
            }
            // Keys are names and stay as they are
            PdfObj::Dict(d) => {
                let mut map = PdfDict::new();
                for (k, v) in d.iter() {
                    map.insert(k.clone(), self.resolve_deep(v, deeper, budget)?);
                }
                PdfObj::Dict(Arc::new(map))
            }
            _ => r,
        })
    }

    // ---- cross-reference data ------------------------------------------------------------------------------

    /// True when the trailer names a catalog dictionary (strict: one that also has a /Pages entry).
    fn has_root(&self, strict: bool) -> Result<bool, EngineError> {
        let root = self.dict(entry(&self.trailer(), "Root"))?;
        Ok(root.is_some_and(|r| !strict || r.contains_key("Pages")))
    }

    /// Reads every cross-reference section from the last `startxref`, newest first, following /Prev and /XRefStm.
    fn read_xref_chain(&self) -> Result<(), EngineError> {
        let tail = self.data.len().saturating_sub(STARTXREF_WINDOW);
        let at = last_index_of_bytes(&self.data, b"startxref", tail).ok_or_else(|| corrupt("no startxref"))?;
        let PdfObj::Num(start) = Lexer::new(&self.data, at.saturating_add(9)).read_object(false)? else {
            return Err(corrupt("bad startxref"));
        };
        let mut seen: HashSet<u64> = HashSet::new();
        let mut offset = Some(start);
        let mut first = true;
        // Newest section first; a seen-set cuts /Prev cycles and the depth cap bounds long chains
        for _ in 0..MAX_XREF_CHAIN {
            let Some(at) = offset.filter(|at| seen.insert(at.to_bits())) else { break };
            let Some(section) = self.read_xref_section(at)? else {
                if first {
                    return Err(corrupt("unreadable xref"));
                }
                break;
            };
            // The newest trailer wins; older ones only fill keys that are still missing
            let mut merged = if first { PdfDict::new() } else { (*self.trailer()).clone() };
            for (k, v) in &section.trailer {
                merged.entry(k.clone()).or_insert_with(|| v.clone());
            }
            self.trailer.replace(Arc::new(merged));
            first = false;
            // Hybrid files: the /XRefStm stream holds the entries for compressed objects, read right after the table
            let stream = entry(&section.trailer, "XRefStm").int();
            if let Some(stream) = stream.filter(|s| seen.insert(s.to_bits())) {
                self.read_xref_section(stream)?;
            }
            // Now the table's free entries apply (to objects the hybrid stream did not list)
            for n in section.frees {
                self.add_entry(n, XrefEntry::Free)?;
            }
            offset = entry(&section.trailer, "Prev").int();
        }
        Ok(())
    }

    /// Reads one cross-reference table or stream at `offset` (shifted by the header offset, then as written).
    fn read_xref_section(&self, offset: f64) -> Result<Option<Section>, EngineError> {
        let header = self.header_offset.get();
        let shifted = [offset + header as f64, offset];
        // Without leading junk the two are the same place
        let offsets = if header > 0 { &shifted[..] } else { &shifted[1..] };
        for &o in offsets {
            if o < 0.0 || o >= self.data.len() as f64 {
                continue;
            }
            let Some(at) = position(o, self.data.len()) else { continue };
            let mut lex = Lexer::new(&self.data, at);
            lex.skip_ws();
            // A classic table starts with the keyword xref, otherwise it must be a cross-reference stream object
            let is_table = self.data.get(lex.pos..).is_some_and(|rest| rest.starts_with(b"xref"));
            let section = if is_table {
                lex.pos = lex.pos.saturating_add(4);
                self.read_xref_table(&mut lex)?
            } else {
                self.read_xref_stream(lex.pos)?
            };
            // An unreadable reading of the offset lets the other one be tried
            if section.is_some() {
                return Ok(section);
            }
        }
        Ok(None)
    }

    /// Refuses one entry more than the cap.
    fn check_room(&self, size: usize) -> Result<(), EngineError> {
        // The table may reach the cap but not pass it
        if size < self.limits.max_objects {
            return Ok(());
        }
        let max = self.limits.max_objects as u64;
        Err(EngineError::Limit { limit: "maxObjects".into(), value: Some(size as u64), max: Some(max) })
    }

    /// Adds an entry only when the number has none yet (sections are read newest first, so the first one wins).
    fn add_entry(&self, num: i64, e: XrefEntry) -> Result<(), EngineError> {
        let mut xref = self.xref.borrow_mut();
        // A newer section already listed this number
        if xref.map.contains_key(&num) {
            return Ok(());
        }
        self.check_room(xref.order.len())?;
        // The cap holds for every listing path
        xref.set(num, e);
        Ok(())
    }

    /// Parses a classic table: subsections of "offset gen n|f" lines, then the trailer dictionary. Free entries are
    /// returned, not added.
    fn read_xref_table(&self, lex: &mut Lexer) -> Result<Option<Section>, EngineError> {
        let mut frees = Vec::new();
        // Subsections until the "trailer" keyword
        for _ in 0..100_000 {
            if lex.peek_byte() == Some(b't') {
                break;
            }
            let (PdfObj::Num(mut start), PdfObj::Num(count)) = (lex.read_object(false)?, lex.read_object(false)?)
            else {
                return Ok(None);
            };
            if start.fract() != 0.0 || count.fract() != 0.0 || count < 0.0 {
                return Ok(None);
            }
            // Each entry needs at least ~18 bytes: a larger count than the file can hold is hostile or damaged
            if count > self.data.len().saturating_sub(lex.pos) as f64 / 10.0 + 1.0 {
                return Ok(None);
            }
            for i in 0..count as usize {
                let (off, gen_num, kind) = (lex.read_object(false)?, lex.read_object(false)?, lex.read_object(false)?);
                let (PdfObj::Num(off), PdfObj::Num(gen_num), PdfObj::Keyword(kind)) = (off, gen_num, kind) else {
                    return Ok(None);
                };
                // Quirk: "1 N" subsections whose first entry is the free head (0 65535 f) are really numbered from 0
                if i == 0 && start == 1.0 && &*kind == "f" && gen_num == 65535.0 {
                    start = 0.0;
                }
                let num = (start as i64).saturating_add(i as i64);
                // A free entry must not hide what a hybrid /XRefStm says about the object: the caller adds frees later
                if &*kind == "n" {
                    self.add_entry(num, XrefEntry::At(off))?;
                } else {
                    frees.push(num);
                }
            }
        }
        // The trailer dictionary ends the table
        let keyword = lex.read_object(false)?;
        if !matches!(&keyword, PdfObj::Keyword(w) if &**w == "trailer") {
            return Ok(None);
        }
        Ok(match lex.read_object(true)? {
            PdfObj::Dict(trailer) => Some(Section { trailer: (*trailer).clone(), frees }),
            _ => None,
        })
    }

    /// Parses a cross-reference stream object: `/W` field widths, `/Index` ranges, binary entries.
    fn read_xref_stream(&self, offset: usize) -> Result<Option<Section>, EngineError> {
        let found = read_indirect_object(&self.data, offset, &|_| Ok(None))?;
        let Some(PdfObj::Stream(s)) = found.map(|r| r.obj) else { return Ok(None) };
        let Some([a, b, c, ..]) = entry(&s.dict, "W").as_array() else { return Ok(None) };
        // Field widths are small (the spec allows up to 8 bytes; 4 covers every real file)
        let widths = [a, b, c].map(|x| x.number().unwrap_or(0.0));
        if widths.iter().any(|&x| x.fract() != 0.0 || !(0.0..=8.0).contains(&x)) {
            return Ok(None);
        }
        let widths = widths.map(|x| x as usize);
        let row = widths.iter().sum::<usize>();
        // Rows must have a positive width or the stream holds no entries
        if row == 0 {
            return Ok(None);
        }
        let data = decode_stream(&s, &|o| Ok(o.clone()), self.limits.max_stream_bytes)?.data;
        let size = entry(&s.dict, "Size").int().unwrap_or(0.0);
        let ranges: Vec<f64> = match entry(&s.dict, "Index").as_array() {
            Some(index) => index.iter().map(|x| x.number().unwrap_or(0.0)).collect(),
            None => vec![0.0, size],
        };
        let mut rows = data.chunks_exact(row);
        // Each range "first count" consumes `count` rows
        for &[first, count] in ranges.as_chunks::<2>().0 {
            if first.fract() != 0.0 || count.fract() != 0.0 || first < 0.0 || count < 0.0 {
                return Ok(None);
            }
            // `count` is the file's claim; the rows actually present bound the loop
            for i in 0..count as u64 {
                let Some(bytes) = rows.next() else { break };
                let mut at = 0_usize;
                // Big-endian field of width n; a zero width means the default value
                let [kind, second, third] =
                    [(widths[0], 1.0), (widths[1], 0.0), (widths[2], 0.0)].map(|(n, default)| {
                        if n == 0 {
                            return default;
                        }
                        let field = bytes.get(at..at.saturating_add(n)).unwrap_or_default();
                        at = at.saturating_add(n);
                        field.iter().fold(0.0_f64, |v, &b| v * 256.0 + f64::from(b))
                    });
                let num = (first as i64).saturating_add(i64::try_from(i).unwrap_or(i64::MAX));
                // Types 0, 1 and 2: free, at an offset, inside an object stream (others are ignored)
                if kind == 0.0 {
                    self.add_entry(num, XrefEntry::Free)?;
                } else if kind == 1.0 {
                    self.add_entry(num, XrefEntry::At(second))?;
                } else if kind == 2.0 {
                    self.add_entry(num, XrefEntry::Within { stream: second, index: third })?;
                }
            }
        }
        Ok(Some(Section { trailer: (*s.dict).clone(), frees: Vec::new() }))
    }

    // ---- repair --------------------------------------------------------------------------------------------

    /// Rebuilds the cross-reference table by scanning for `N G obj` headers (the last definition of a number wins, as
    /// for incremental updates) and finds the trailer from `trailer` dictionaries, a cross-reference stream or the
    /// catalog.
    fn rebuild(&self) -> Result<(), EngineError> {
        self.warn(WarningCode::Repaired);
        self.rebuilt.set(true);
        self.xref.replace(Xref::default());
        self.forget_loaded();
        // 1. Every "obj" keyword preceded by "<digits> <digits>" starts an object
        let data = &self.data;
        for (i, _) in data.windows(3).enumerate().filter(|(_, w)| *w == b"obj".as_slice()) {
            let Some((num, start)) = object_header(data.get(..i).unwrap_or_default()) else { continue };
            let mut xref = self.xref.borrow_mut();
            if !xref.map.contains_key(&num) {
                self.check_room(xref.order.len())?;
            }
            xref.set(num, XrefEntry::At(start as f64));
        }
        // 2. The trailer: the newest `trailer` dictionary's keys, completed from older ones
        let mut found = Vec::new();
        let mut at = 0;
        for _ in 0..100_000 {
            let Some(hit) = index_of_bytes(data, b"trailer", at, data.len()) else { break };
            at = hit.saturating_add(7);
            if let PdfObj::Dict(dict) = Lexer::new(data, at).read_object(true)? {
                found.push(dict);
            }
        }
        // Walked newest first, so a key keeps the value of the latest trailer
        let mut trailer = PdfDict::new();
        for dict in found.iter().rev() {
            for (k, v) in dict.iter() {
                trailer.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        // Cross-reference-stream files have no trailer keyword at all
        let has_root = trailer.contains_key("Root");
        self.trailer.replace(Arc::new(trailer));
        // 3. No usable trailer (cross-reference-stream files): take it from an /XRef stream, else find the catalog
        if !has_root {
            self.trailer_from_objects()?;
        }
        Ok(())
    }

    /// Last-resort trailer: a cross-reference stream dictionary, or an object whose /Type is /Catalog.
    fn trailer_from_objects(&self) -> Result<(), EngineError> {
        // Start from what the trailer scan found, then fill the gaps from the objects themselves
        let mut trailer = (*self.trailer()).clone();
        let mut catalog = None;
        let entries = self.xref.borrow().entries();
        // Parse objects in file order (bounded); remember /XRef stream keys and the last catalog
        for (num, e) in entries.into_iter().filter(|(_, e)| matches!(e, XrefEntry::At(_))).take(500_000) {
            let XrefEntry::At(offset) = e else { continue };
            let Some(at) = position(offset, self.data.len()) else { continue };
            // No length lookups here: there is no trusted table yet
            let found = read_indirect_object(&self.data, at, &|_| Ok(None))?;
            let Some(dict) = found.and_then(|r| r.obj.as_dict().cloned()) else { continue };
            let kind = entry(&dict, "Type").as_name();
            if kind == Some("XRef") {
                for key in ["Root", "Encrypt", "ID", "Info"] {
                    if let Some(v) = dict.get(key) {
                        trailer.entry(key.to_owned()).or_insert_with(|| v.clone());
                    }
                }
            }
            if kind == Some("Catalog") {
                catalog = Some(num);
            }
        }
        // A /Root already named wins over the scanned catalog
        if let Some(num) = catalog {
            trailer.entry("Root".to_owned()).or_insert(PdfObj::Ref(PdfRef { num, gen_num: 0 }));
        }
        self.trailer.replace(Arc::new(trailer));
        Ok(())
    }

    /// After a rebuild: lists the objects held in object streams (their entries were not in the scanned table).
    fn register_object_streams(&self) -> Result<(), EngineError> {
        if !self.rebuilt.get() {
            return Ok(());
        }
        // Only streams whose dictionary says /Type /ObjStm matter
        let entries = self.xref.borrow().entries();
        let mut streams = Vec::new();
        for (num, _) in entries.into_iter().filter(|(_, e)| matches!(e, XrefEntry::At(_))).take(500_000) {
            if let PdfObj::Stream(s) = self.get(num)?
                && entry(&s.dict, "Type").as_name() == Some("ObjStm")
            {
                streams.push(num);
            }
        }
        for stream in streams {
            // A stream that cannot be decoded lists nothing
            let Some(os) = self.object_stream(stream)? else { continue };
            let mut xref = self.xref.borrow_mut();
            // Each listed number maps to (stream, index) unless the scan found a top-level object of that number
            for (i, &n) in os.nums.iter().enumerate() {
                let num = n as i64;
                if n.fract() == 0.0 && !xref.map.contains_key(&num) && xref.order.len() < self.limits.max_objects {
                    xref.set(num, XrefEntry::Within { stream: stream as f64, index: i as f64 });
                }
            }
        }
        self.find_compressed_catalog()
    }

    /// The tail of the file (and with it the trailer) may be gone: look for the catalog among compressed objects.
    fn find_compressed_catalog(&self) -> Result<(), EngineError> {
        if self.trailer().contains_key("Root") {
            return Ok(());
        }
        // Only compressed entries: top-level objects were already searched
        let entries = self.xref.borrow().entries();
        let compressed = entries.into_iter().filter(|(_, e)| matches!(e, XrefEntry::Within { .. }));
        for (num, _) in compressed.take(200_000) {
            let dict = self.dict(&PdfObj::Ref(PdfRef { num, gen_num: 0 }))?;
            // The first catalog found is taken
            if dict.is_some_and(|d| entry(&d, "Type").as_name() == Some("Catalog")) {
                let mut trailer = (*self.trailer()).clone();
                trailer.insert("Root".to_owned(), PdfObj::Ref(PdfRef { num, gen_num: 0 }));
                self.trailer.replace(Arc::new(trailer));
                break;
            }
        }
        Ok(())
    }
}

/// Reads "<num> <gen> " backwards from the end of `before` (the bytes preceding `obj`): the number and where it starts.
fn object_header(before: &[u8]) -> Option<(i64, usize)> {
    // The length of `bytes` without its trailing run of the given class
    fn strip(bytes: &[u8], class: fn(u8) -> bool) -> &[u8] {
        let kept = bytes.iter().rposition(|&c| !class(c)).map_or(0, |i| i.saturating_add(1));
        bytes.get(..kept).unwrap_or_default()
    }
    // White space must separate the keyword from the generation ("endobj" has a letter there)
    before.last().filter(|&&c| is_ws(c))?;
    let before_gen_space = strip(before, is_ws);
    let before_gen = strip(before_gen_space, |c| c.is_ascii_digit());
    // A header needs generation digits, white space, then another run of digits for the number
    if before_gen.len() == before_gen_space.len() || !before_gen.last().is_some_and(|&c| is_ws(c)) {
        return None;
    }
    let number_end = strip(before_gen, is_ws);
    let start = strip(number_end, |c| c.is_ascii_digit()).len();
    let digits = number_end.get(start..)?;
    // The object number is at most ten digits (a longer run is not a header)
    if digits.is_empty() || digits.len() > 10 {
        return None;
    }
    let num = digits.iter().fold(0_i64, |n, &c| n.saturating_mul(10).saturating_add(i64::from(c.wrapping_sub(b'0'))));
    Some((num, start))
}
