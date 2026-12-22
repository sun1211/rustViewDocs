//! CCITT fax decoding (ITU-T T.4 Group 3 one- and two-dimensional, T.6 Group 4) for /CCITTFaxDecode images. Output is
//! packed 1-bit rows as the PDF filter gives them: 0 = black unless /BlackIs1. Damaged data keeps the rows decoded so far
//! (the rest is white). Columns and rows are bounded before anything is allocated.
// Ported: $SRC packages/engine-ts/src/pdf/ccitt.ts
// Engine: $PDFCRAFT filters ccitt.rs (CcittParams, decode_ccitt_within), hayro-syntax filter/ccitt.rs. The code tables
// are the public T.4 tables.

use std::collections::HashMap;

/// Parameters of the filter (ISO 32000-2 Table 11), as the dictionary's numbers.
#[derive(Clone, Copy, Debug)]
pub struct CcittParams {
    /// K < 0: Group 4; K = 0: Group 3 1-D; K > 0: Group 3 mixed 1-D/2-D.
    pub k: f64,
    pub columns: f64,
    pub rows: f64,
    pub black_is_1: bool,
    /// Every row starts on a byte boundary.
    pub byte_align: bool,
}

/// Widest row accepted.
const MAX_COLUMNS: f64 = 65_536.0;
/// Most rows, and most pixels, of one picture.
const MAX_ROWS: f64 = 1_048_576.0;
const MAX_PIXELS: f64 = 268_435_456.0;

/// Terminating codes for runs 0..63.
const WHITE_TERM: &str = "00110101 000111 0111 1000 1011 1100 1110 1111 10011 10100 00111 01000 001000 000011 110100 110101 \
    101010 101011 0100111 0001100 0001000 0010111 0000011 0000100 0101000 0101011 0010011 0100100 0011000 00000010 \
    00000011 00011010 00011011 00010010 00010011 00010100 00010101 00010110 00010111 00101000 00101001 00101010 \
    00101011 00101100 00101101 00000100 00000101 00001010 00001011 01010010 01010011 01010100 01010101 00100100 \
    00100101 01011000 01011001 01011010 01011011 01001010 01001011 00110010 00110011 00110100";
const BLACK_TERM: &str = "0000110111 010 11 10 011 0011 0010 00011 000101 000100 0000100 0000101 0000111 00000100 00000111 \
    000011000 0000010111 0000011000 0000001000 00001100111 00001101000 00001101100 00000110111 00000101000 00000010111 \
    00000011000 000011001010 000011001011 000011001100 000011001101 000001101000 000001101001 000001101010 \
    000001101011 000011010010 000011010011 000011010100 000011010101 000011010110 000011010111 000001101100 \
    000001101101 000011011010 000011011011 000001010100 000001010101 000001010110 000001010111 000001100100 \
    000001100101 000001010010 000001010011 000000100100 000000110111 000000111000 000000100111 000000101000 \
    000001011000 000001011001 000000101011 000000101100 000001011010 000001100110 000001100111";
/// Make-up codes for runs 64, 128, … 1728.
const WHITE_MAKEUP: &str = "11011 10010 010111 0110111 00110110 00110111 01100100 01100101 01101000 01100111 011001100 \
    011001101 011010010 011010011 011010100 011010101 011010110 011010111 011011000 011011001 011011010 011011011 \
    010011000 010011001 010011010 011000 010011011";
const BLACK_MAKEUP: &str = "0000001111 000011001000 000011001001 000001011011 000000110011 000000110100 000000110101 \
    0000001101100 0000001101101 0000001001010 0000001001011 0000001001100 0000001001101 0000001110010 0000001110011 \
    0000001110100 0000001110101 0000001110110 0000001110111 0000001010010 0000001010011 0000001010100 0000001010101 \
    0000001011010 0000001011011 0000001100100 0000001100101";
/// Extended make-up codes (both colours) for runs 1792, 1856, … 2560.
const EXT_MAKEUP: &str = "00000001000 00000001100 00000001101 000000010010 000000010011 000000010100 000000010101 \
    000000010110 000000010111 000000011100 000000011101 000000011110 000000011111";

/// All run-length code words of one colour (so tests can check the table is prefix-free).
pub fn run_codes(black: bool) -> impl Iterator<Item = &'static str> {
    let (term, makeup) = if black { (BLACK_TERM, BLACK_MAKEUP) } else { (WHITE_TERM, WHITE_MAKEUP) };
    [term, makeup, EXT_MAKEUP].into_iter().flat_map(str::split_ascii_whitespace)
}

/// (bit length, value) → run length, so a bit-by-bit reader can look each prefix up.
type Table = HashMap<(u32, u32), usize>;

fn table(term: &'static str, makeup: &'static str) -> Table {
    // A code's run is its place in its list: terminating runs count by 1, make-up runs by 64 from 64 or from 1792
    let list = |codes: &'static str, first: usize, step: usize| {
        codes.split_ascii_whitespace().enumerate().map(move |(i, bits)| {
            let value = bits.bytes().fold(0_u32, |v, b| (v << 1) | u32::from(b == b'1'));
            let key = (u32::try_from(bits.len()).unwrap_or(0), value);
            (key, first.saturating_add(step.saturating_mul(i)))
        })
    };
    // Terminating, colour make-up and shared extended codes make one table
    list(term, 0, 1).chain(list(makeup, 64, 64)).chain(list(EXT_MAKEUP, 1792, 64)).collect()
}

/// Bit reader, most significant bit first.
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn end(&self) -> bool {
        self.pos >= self.data.len().saturating_mul(8)
    }

    /// The bit at `p`, if the data reaches it.
    fn at(&self, p: usize) -> Option<u32> {
        let byte = self.data.get(p >> 3)?;
        Some(u32::from(byte >> (!p & 7)) & 1)
    }

    /// Next bit, `None` past the end.
    fn bit(&mut self) -> Option<u32> {
        let b = self.at(self.pos)?;
        self.pos = self.pos.saturating_add(1);
        Some(b)
    }

    /// The next `n` bits without consuming them; missing bits read as 0.
    fn peek(&self, n: usize) -> u32 {
        (0..n).fold(0, |v, i| (v << 1) | self.at(self.pos.saturating_add(i)).unwrap_or(0))
    }

    fn skip(&mut self, n: usize) {
        self.pos = self.pos.saturating_add(n);
    }

    fn align(&mut self) {
        self.pos = self.pos.div_ceil(8).saturating_mul(8);
    }
}

/// Reads a full run (make-up codes then a terminating code) of one colour; `None` on an invalid code.
fn read_run(b: &mut Bits, table: &Table) -> Option<usize> {
    let mut total = 0_usize;
    // Make-up codes may repeat before the terminating code (< 64) ends the run
    for _ in 0..64 {
        let mut code = 0;
        let mut found = None;
        // Try code lengths 1..13 bit by bit
        for len in 1..=13 {
            code = (code << 1) | b.bit()?;
            found = table.get(&(len, code)).copied();
            if found.is_some() {
                break;
            }
        }
        // No code of any length matched: the data is damaged
        let run = found?;
        total = total.saturating_add(run);
        if run < 64 {
            return Some(total);
        }
    }
    None
}

/// The two run tables, built for one decode.
struct Tables {
    white: Table,
    black: Table,
}

impl Tables {
    fn of(&self, black: bool) -> &Table {
        if black { &self.black } else { &self.white }
    }
}

/// Decodes into packed 1-bit rows (1 = white unless `black_is_1`), or `None` when nothing could be decoded.
#[must_use]
pub fn decode_ccitt(data: &[u8], p: &CcittParams, expected_rows: f64) -> Option<Vec<u8>> {
    let columns = p.columns;
    // Both numbers come from the file: refused before anything is allocated
    if columns.fract() != 0.0 || !(1.0..=MAX_COLUMNS).contains(&columns) {
        return None;
    }
    let rows_wanted = if p.rows > 0.0 { p.rows } else { expected_rows };
    if !(rows_wanted > 0.0 && rows_wanted <= MAX_ROWS && rows_wanted * columns <= MAX_PIXELS) {
        return None;
    }
    // Both are bounded above, so the buffer size is too
    let columns = columns as usize;
    let row_bytes = columns.div_ceil(8);
    let wanted = rows_wanted.ceil() as usize;
    let size = (row_bytes as f64 * rows_wanted) as usize;
    // Background: white (bit 1 unless BlackIs1)
    let mut out = vec![if p.black_is_1 { 0 } else { 0xff }; size];
    let tables = Tables { white: table(WHITE_TERM, WHITE_MAKEUP), black: table(BLACK_TERM, BLACK_MAKEUP) };
    let mut b = Bits { data, pos: 0 };
    let mut reference = vec![columns, columns];
    let mut rows = 0_usize;
    // One iteration per row; a bad code ends the picture (remaining rows stay white)
    for row in out.chunks_mut(row_bytes).take(wanted) {
        let Some(one_d) = row_header(&mut b, p) else { break };
        let mut changes = Vec::new();
        let ok = if one_d {
            decode_1d(&mut b, &tables, columns, &mut changes)
        } else {
            decode_2d(&mut b, &tables, columns, &reference, &mut changes)
        };
        if !ok && changes.is_empty() {
            break;
        }
        // Paint the row: runs alternate white and black, starting with white
        paint_row(row, columns, &changes, p.black_is_1);
        let closed = changes.last().is_some_and(|&last| last >= columns);
        reference = changes;
        reference.push(columns);
        if !closed {
            reference.push(columns);
        }
        rows = rows.saturating_add(1);
        if !ok {
            break;
        }
    }
    (rows > 0).then_some(out)
}

/// What precedes a row: alignment, fill bits, EOL codes and the 1-D/2-D tag. `None` at the end of the data, else
/// whether the row is coded one-dimensionally.
fn row_header(b: &mut Bits, p: &CcittParams) -> Option<bool> {
    if p.byte_align {
        b.align();
    }
    // K = 0 is always one-dimensional, K < 0 never
    let mut one_d = p.k == 0.0;
    if p.k >= 0.0 {
        // Skip fill zeros then an EOL (000000000001); with K > 0 a tag bit then says 1-D (1) or 2-D (0)
        for _ in 0..4096 {
            if b.peek(12) != 0 || b.end() {
                break;
            }
            b.skip(1);
        }
        let saw_eol = b.peek(12) == 1;
        if saw_eol {
            b.skip(12);
        }
        if p.k > 0.0 {
            one_d = b.bit() == Some(1);
        }
        // A run of EOLs (RTC) ends the data
        if saw_eol && b.peek(12) == 1 {
            return None;
        }
    } else if b.peek(12) == 1 && b.peek(24) == 0x0000_1001 {
        // Group 4 ends with two EOL codes
        return None;
    }
    (!b.end()).then_some(one_d)
}

/// Sets the black runs of a row given its changing elements (white→black at even indexes).
fn paint_row(row: &mut [u8], columns: usize, changes: &[usize], black_is_1: bool) {
    // Changing elements come in pairs: where black starts and where it ends
    for pair in changes.chunks(2) {
        let from = pair.first().map_or(columns, |&x| x.min(columns));
        let to = pair.get(1).map_or(columns, |&x| x.min(columns));
        // Black pixels are 0 bits normally, 1 bits with BlackIs1
        for x in from..to {
            let Some(byte) = row.get_mut(x >> 3) else { break };
            let bit = 0x80 >> (x & 7);
            if black_is_1 {
                *byte |= bit;
            } else {
                *byte &= !bit;
            }
        }
    }
}

/// Drops trailing changes at the picture edge so painting sees closed pairs.
fn drop_edge(changes: &mut Vec<usize>, columns: usize) {
    while changes.last().is_some_and(|&x| x >= columns) {
        changes.pop();
    }
}

/// One-dimensional row: alternating white and black runs until the row is full.
fn decode_1d(b: &mut Bits, tables: &Tables, columns: usize, changes: &mut Vec<usize>) -> bool {
    let (mut x, mut black) = (0, false);
    // Runs add up to the row width; a run past it is clipped
    while x < columns {
        let Some(run) = read_run(b, tables.of(black)) else { return false };
        x = columns.min(x.saturating_add(run));
        // A colour change ends each run; the last black run stops at the picture edge
        if x < columns || !black {
            changes.push(x);
        }
        black = !black;
        // A stream of empty runs must not grow the list without end
        if changes.len() > columns.saturating_add(2) {
            return false;
        }
    }
    drop_edge(changes, columns);
    true
}

/// The 2-D mode codes (T.4 Table 4).
enum Mode {
    Pass,
    Horizontal,
    /// b1 shifted by -3..=3.
    Vertical(i64),
}

/// Reads one mode code.
fn read_mode(b: &mut Bits) -> Option<Mode> {
    // V0
    if b.bit() == Some(1) {
        return Some(Mode::Vertical(0));
    }
    let c2 = b.bit()?;
    let c3 = b.bit();
    // 01x: VR1 (011) / VL1 (010)
    if c2 == 1 {
        return Some(Mode::Vertical(if c3 == Some(1) { 1 } else { -1 }));
    }
    if c3 == Some(1) {
        return Some(Mode::Horizontal);
    }
    // 000…: pass (0001), VR2/VL2 (000011/000010), VR3/VL3 (0000011/0000010)
    if b.bit() == Some(1) {
        return Some(Mode::Pass);
    }
    let (c5, c6) = (b.bit(), b.bit());
    if c5 == Some(1) {
        return Some(Mode::Vertical(if c6 == Some(1) { 2 } else { -2 }));
    }
    let c7 = b.bit();
    match (c6, c7) {
        (Some(1), Some(c7)) => Some(Mode::Vertical(if c7 == 1 { 3 } else { -3 })),
        _ => None,
    }
}

/// Two-dimensional row coded against the reference row's changing elements.
fn decode_2d(b: &mut Bits, tables: &Tables, columns: usize, reference: &[usize], changes: &mut Vec<usize>) -> bool {
    // `a0` starts left of the row
    let mut a0 = -1_i64;
    let width = columns as i64;
    let mut black = false;
    let mut bi = 0_usize;
    // A reference position past the list is the right edge
    let at = |i: usize| reference.get(i).map_or(width, |&x| x as i64);
    // Reads mode codes until the row is complete; the count bounds codes that do not move forward
    for _ in 0..columns.saturating_mul(4).saturating_add(16) {
        if a0 >= width {
            break;
        }
        // b1: first reference change right of a0 whose colour is opposite to the current one (even = white→black)
        while bi > 0 && at(bi.wrapping_sub(1)) > a0 {
            bi = bi.saturating_sub(1);
        }
        while bi < reference.len() && (at(bi) <= a0 || (bi & 1) != usize::from(black)) {
            bi = bi.saturating_add(1);
        }
        let (b1, b2) = (at(bi), at(bi.saturating_add(1)));
        let mut push = |x: i64| changes.push(x.clamp(0, width) as usize);
        match read_mode(b) {
            None => return false,
            Some(Mode::Vertical(shift)) => {
                push(b1.saturating_add(shift));
                a0 = b1.saturating_add(shift);
                black = !black;
            }
            Some(Mode::Pass) => a0 = b2,
            Some(Mode::Horizontal) => {
                // Two runs, the current colour then the opposite
                let (Some(r1), Some(r2)) = (read_run(b, tables.of(black)), read_run(b, tables.of(!black))) else {
                    return false;
                };
                let first = a0.max(0).saturating_add(r1 as i64);
                a0 = first.saturating_add(r2 as i64);
                push(first);
                push(a0);
            }
        }
    }
    drop_edge(changes, columns);
    true
}
