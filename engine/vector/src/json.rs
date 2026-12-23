//! JSON as `JSON.parse` reads it, with bounded memory: no recursion, a cap on the number of values, and containers
//! below the deepest level the model can reach are checked for syntax and dropped.
// Why: engine crates may not use serde_json (§5.4), and it also differs from JSON.parse (big numbers, lone surrogates)
// Ported: $SRC packages/engine-ts/src/vector/read.ts (the JSON.parse call)

/// Most values one file may hold (two million anchors with both handles need about twenty million).
pub const MAX_VALUES: usize = 24_000_000;
/// Deepest container kept. The model stops at 64 nodes, which is under 200 levels of JSON.
pub const MAX_KEPT_DEPTH: usize = 400;

/// A parsed value.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(Box<str>),
    Arr(Box<[Json]>),
    /// Members in the order first written; a repeated name keeps its place and takes the last value.
    Obj(Box<[(Box<str>, Json)]>),
}

/// Why bytes are not a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonError {
    Syntax,
    TooManyValues,
}

impl Json {
    /// The value of a member; `None` when this is not an object or has no such member.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Json> {
        // Names are unique after parsing, so the first is the only one
        match self {
            Self::Obj(members) => members.iter().find(|m| &*m.0 == name).map(|m| &m.1),
            _ => None,
        }
    }

    /// What reading this value may cost: its members or items, and the length of the strings in it (one level of
    /// objects down, as a colour is).
    #[must_use]
    pub fn cost(&self) -> u64 {
        self.cost_within(1)
    }

    fn cost_within(&self, down: u32) -> u64 {
        // Strings are lowercased and copied by their readers
        let inner = |v: &Self| match v {
            Self::Str(s) => s.len() as u64 / 64,
            _ if down > 0 => v.cost_within(down.saturating_sub(1)),
            _ => 0,
        };
        // An array is charged by its length only
        let (len, strings) = match self {
            Self::Obj(members) => (members.len(), members.iter().map(|m| inner(&m.1)).fold(0, u64::saturating_add)),
            Self::Arr(items) => (items.len(), 0),
            _ => (0, 0),
        };
        strings.saturating_add(len as u64)
    }

    #[must_use]
    pub fn is_object(&self) -> bool {
        matches!(self, Self::Obj(_))
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        // Only a string
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The items of an array, else none.
    #[must_use]
    pub fn items(&self) -> &[Json] {
        // Anything else has no items
        match self {
            Self::Arr(items) => items,
            _ => &[],
        }
    }
}

/// One open container.
struct Frame {
    object: bool,
    items: Vec<Json>,
    members: Vec<(Box<str>, Json)>,
    name: Box<str>,
}

impl Frame {
    fn new(object: bool) -> Self {
        Self { object, items: Vec::new(), members: Vec::new(), name: Box::default() }
    }

    fn close(self) -> Json {
        if self.object { Json::Obj(unique(self.members)) } else { Json::Arr(self.items.into_boxed_slice()) }
    }
}

/// Members with each name once: the first place, the last value.
fn unique(members: Vec<(Box<str>, Json)>) -> Box<[(Box<str>, Json)]> {
    // The index maps a name to its place in the output
    let mut at: std::collections::HashMap<Box<str>, usize> = std::collections::HashMap::new();
    let mut out: Vec<(Box<str>, Json)> = Vec::with_capacity(members.len());
    for (name, value) in members {
        // A repeated name overwrites in place
        match at.get(&name).and_then(|&i| out.get_mut(i)) {
            Some(held) => held.1 = value,
            None => {
                at.insert(name.clone(), out.len());
                out.push((name, value));
            }
        }
    }
    out.into_boxed_slice()
}

/// The reader's place in the text.
struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn step(&mut self, n: usize) {
        self.at = self.at.saturating_add(n);
    }

    fn space(&mut self) {
        // JSON allows these four only
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.step(1);
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), JsonError> {
        // Space may come before the punctuation
        self.space();
        if self.peek() != Some(byte) {
            return Err(JsonError::Syntax);
        }
        self.step(1);
        Ok(())
    }

    /// Four hex digits of a `\u` escape.
    fn hex(&mut self) -> Result<u32, JsonError> {
        let digits = self.text.get(self.at..self.at.saturating_add(4)).ok_or(JsonError::Syntax)?;
        // `from_str_radix` would take a sign
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(JsonError::Syntax);
        }
        self.step(4);
        u32::from_str_radix(digits, 16).map_err(|_| JsonError::Syntax)
    }

    /// The character of an escape, after its backslash.
    fn escape(&mut self) -> Result<char, JsonError> {
        // The escapes JSON knows; any other is an error
        let kind = self.peek().ok_or(JsonError::Syntax)?;
        // Past the letter
        self.step(1);
        Ok(match kind {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            // Four hex digits, maybe the first half of a pair
            b'u' => {
                let first = self.hex()?;
                self.code_point(first)?
            }
            _ => return Err(JsonError::Syntax),
        })
    }

    /// Joins a surrogate pair; half a pair alone becomes U+FFFD (a Rust string cannot hold it).
    fn code_point(&mut self, first: u32) -> Result<char, JsonError> {
        let high = (0xd800..0xdc00).contains(&first);
        let next = self.text.get(self.at..).is_some_and(|rest| rest.starts_with("\\u"));
        // Only a high half looks for its partner
        if high && next {
            let back = self.at;
            self.step(2);
            let second = self.hex()?;
            if (0xdc00..0xe000).contains(&second) {
                let code = 0x10000_u32
                    .saturating_add(first.saturating_sub(0xd800) << 10)
                    .saturating_add(second.saturating_sub(0xdc00));
                return Ok(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            // Not the second half: it is read again on its own
            self.at = back;
        }
        Ok(char::from_u32(first).unwrap_or('\u{fffd}'))
    }

    /// A string, after its opening quote.
    fn string(&mut self) -> Result<Box<str>, JsonError> {
        let mut out = String::new();
        loop {
            // A missing closing quote is an error
            let rest = self.text.get(self.at..).ok_or(JsonError::Syntax)?;
            // The stretch up to the next quote, backslash or control character is copied as it is
            let end = rest.bytes().position(|b| b == b'"' || b == b'\\' || b < 0x20).ok_or(JsonError::Syntax)?;
            out.push_str(rest.get(..end).ok_or(JsonError::Syntax)?);
            self.step(end);
            // Quote ends, backslash escapes, a raw control character is refused
            match self.peek() {
                Some(b'"') => {
                    self.step(1);
                    return Ok(out.into_boxed_str());
                }
                Some(b'\\') => {
                    self.step(1);
                    out.push(self.escape()?);
                }
                _ => return Err(JsonError::Syntax),
            }
        }
    }

    fn digits(&mut self) -> usize {
        // Counts the digits consumed
        let start = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.step(1);
        }
        self.at.saturating_sub(start)
    }

    /// A number in JSON's form: no leading zeros, no bare point.
    fn number(&mut self) -> Result<f64, JsonError> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.step(1);
        }
        // The whole part is required
        let zero = self.peek() == Some(b'0');
        let whole = self.digits();
        if whole == 0 || (zero && whole > 1) {
            return Err(JsonError::Syntax);
        }
        // A point needs digits after it
        if self.peek() == Some(b'.') {
            self.step(1);
            if self.digits() == 0 {
                return Err(JsonError::Syntax);
            }
        }
        // The exponent is optional and may be signed
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.step(1);
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.step(1);
            }
            if self.digits() == 0 {
                return Err(JsonError::Syntax);
            }
        }
        // Rust rounds as JavaScript does; a huge number is infinite in both
        let text = self.text.get(start..self.at).ok_or(JsonError::Syntax)?;
        text.parse().map_err(|_| JsonError::Syntax)
    }

    /// A string, number or literal.
    fn scalar(&mut self) -> Result<Json, JsonError> {
        // The three literals
        for (word, value) in [("null", Json::Null), ("true", Json::Bool(true)), ("false", Json::Bool(false))] {
            if self.text.get(self.at..).is_some_and(|r| r.starts_with(word)) {
                self.step(word.len());
                return Ok(value);
            }
        }
        // A string, else it must be a number
        match self.peek() {
            Some(b'"') => {
                self.step(1);
                Ok(Json::Str(self.string()?))
            }
            _ => Ok(Json::Num(self.number()?)),
        }
    }

    /// The name of the next member, with its colon.
    fn name(&mut self) -> Result<Box<str>, JsonError> {
        // Quoted, then a colon
        self.expect(b'"')?;
        let name = self.string()?;
        self.expect(b':')?;
        Ok(name)
    }
}

/// Parses one value that fills the whole text.
///
/// # Errors
/// [`JsonError`] when the text is not JSON or holds more than [`MAX_VALUES`] values.
pub fn parse(text: &str) -> Result<Json, JsonError> {
    parse_capped(text, MAX_VALUES)
}

/// [`parse`] with a cap of its own.
///
/// # Errors
/// As [`parse`].
pub fn parse_capped(text: &str, max_values: usize) -> Result<Json, JsonError> {
    // An explicit stack, so depth cannot overflow the thread's
    let mut reader = Reader { text, at: 0 };
    let mut kept: Vec<Frame> = Vec::new();
    // Containers below the kept depth: only whether each is an object
    let mut dropped: Vec<bool> = Vec::new();
    let mut values = 0usize;
    loop {
        reader.space();
        values = values.saturating_add(1);
        // Refused before the value is built
        if values > max_values {
            return Err(JsonError::TooManyValues);
        }
        // Either a container opens, or a whole value is read
        // A comma goes on, the right bracket closes
        let mut value = match reader.peek() {
            Some(open @ (b'{' | b'[')) => {
                reader.step(1);
                reader.space();
                let object = open == b'{';
                let close = if object { b'}' } else { b']' };
                if reader.peek() == Some(close) {
                    reader.step(1);
                    Frame::new(object).close()
                } else {
                    let name = if object { reader.name()? } else { Box::default() };
                    if dropped.is_empty() && kept.len() < MAX_KEPT_DEPTH {
                        kept.push(Frame { name, ..Frame::new(object) });
                    } else {
                        dropped.push(object);
                    }
                    continue;
                }
            }
            _ => reader.scalar()?,
        };
        // Put the value where it belongs, closing every container that ends here
        loop {
            reader.space();
            let inside_dropped = dropped.last().copied();
            // Nothing open: only space may follow
            let Some(object) = inside_dropped.or_else(|| kept.last().map(|f| f.object)) else {
                return if reader.peek().is_none() { Ok(value) } else { Err(JsonError::Syntax) };
            };
            if inside_dropped.is_none()
                && let Some(frame) = kept.last_mut()
            {
                let held = std::mem::replace(&mut value, Json::Null);
                if object {
                    frame.members.push((std::mem::take(&mut frame.name), held));
                } else {
                    frame.items.push(held);
                }
            }
            match reader.peek() {
                Some(b',') => {
                    reader.step(1);
                    if object {
                        let name = reader.name()?;
                        // A dropped container keeps no names
                        if let Some(frame) = kept.last_mut().filter(|_| inside_dropped.is_none()) {
                            frame.name = name;
                        }
                    }
                    break;
                }
                Some(b'}') if object => reader.step(1),
                Some(b']') if !object => reader.step(1),
                _ => return Err(JsonError::Syntax),
            }
            // The container is complete and is itself a value
            value = if dropped.pop().is_some() { Json::Null } else { kept.pop().map_or(Json::Null, Frame::close) };
        }
    }
}
