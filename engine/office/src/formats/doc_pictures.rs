//! Inline pictures of Word 97-2003 files (`$SRC` `formats/doc-pictures.ts`): a `PICF` in the Data stream holds either
//! the image bytes or an `OfficeArt` inline shape whose BLIP store entry has them ([MS-DOC] 2.9.190, [MS-ODRAW] 2.2.23).

use vd_engine_base::scene::Crop;
use vd_engine_base::unzlib;

/// A picture found for one inline anchor: size in points, type, bytes and crop fractions.
pub(super) struct DocPicture {
    pub w: f64,
    pub h: f64,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    pub crop: Option<Crop>,
}

/// Largest picture and largest inflated metafile kept, and the records looked at in one shape.
const MAX_PICTURE_BYTES: usize = 64 << 20;
const MAX_METAFILE: usize = 64 << 20;
const MAX_RECORDS: u32 = 10_000;
/// `OfficeArt` record types used here.
const SP_CONTAINER: u16 = 0xf004;
const FBSE: u16 = 0xf007;
const OPTIONS: [u16; 3] = [0xf00b, 0xf121, 0xf122];
const BLIP_EMF: u16 = 0xf01a;
const BLIP_WMF: u16 = 0xf01b;
const BLIP_JPEG: u16 = 0xf01d;
const BLIP_PNG: u16 = 0xf01e;
const BLIP_DIB: u16 = 0xf01f;
const BLIP_JPEG_CMYK: u16 = 0xf02a;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let field = data.get(at..)?.first_chunk().copied();
    field.map(u16::from_le_bytes)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let field = data.get(at..)?.first_chunk().copied();
    field.map(u32::from_le_bytes)
}

/// The tail of a buffer from `at`, empty when `at` is past the end.
fn from(data: &[u8], at: usize) -> &[u8] {
    data.get(at..).unwrap_or_default()
}

/// One `OfficeArt` record: instance, type and body, cut to what the buffer holds.
#[derive(Clone, Copy)]
struct Record<'a> {
    instance: u16,
    kind: u16,
    body: &'a [u8],
}

/// The record at the start of a buffer.
fn record(data: &[u8]) -> Option<Record<'_>> {
    // Header: version and instance, type, body length
    let (version, kind, length) = (u16_at(data, 0)?, u16_at(data, 2)?, u32_at(data, 4)? as usize);
    let end = length.saturating_add(8).min(data.len());
    Some(Record { instance: version >> 4, kind, body: data.get(8..end)? })
}

/// Sibling records of a container body, within a shared record budget.
fn children<'a>(body: &'a [u8], budget: &mut u32) -> Vec<Record<'a>> {
    // A truncated header stops the walk
    let mut out = Vec::new();
    let mut at = 0_usize;
    // Each record counts, so a deep or wide tree cannot multiply the work
    while *budget > 0 && at.saturating_add(8) <= body.len() {
        let Some(found) = record(from(body, at)) else { break };
        *budget = budget.saturating_sub(1);
        out.push(found);
        at = at.saturating_add(8).saturating_add(found.body.len());
    }
    out
}

/// The shape properties a picture needs: the BLIP number (`pib`) and the crop fractions.
fn shape_props(shape: Record<'_>, budget: &mut u32) -> (Option<u32>, Crop) {
    // Only the property tables matter here
    let mut crop = Crop { l: 0.0, t: 0.0, r: 0.0, b: 0.0 };
    let mut blip = None;
    for found in children(shape.body, budget) {
        if !OPTIONS.contains(&found.kind) {
            continue;
        }
        // A table of 6-byte entries; the instance is their count
        let count = usize::from(found.instance).min(found.body.len() / 6);
        // Complex data follows the table and is skipped
        for entry in found.body.chunks(6).take(count) {
            let (id, value) = (u16_at(entry, 0).unwrap_or(0), u32_at(entry, 2).unwrap_or(0));
            if id & 0x8000 != 0 {
                continue;
            }
            // Crops are 16.16 fixed point: from the top, bottom, left and right
            let fraction = (f64::from(value.cast_signed()) / 65_536.0).clamp(0.0, 0.99);
            match id & 0x3fff {
                0x100 => crop.t = fraction,
                0x101 => crop.b = fraction,
                0x102 => crop.l = fraction,
                0x103 => crop.r = fraction,
                0x104 => blip = Some(value),
                _ => {}
            }
        }
    }
    (blip, crop)
}

/// The BLIP record of a store entry: after the entry's header and name, else in the delay stream at its offset.
fn store_blip<'a>(entry: &'a [u8], delay: &'a [u8]) -> Option<Record<'a>> {
    let (offset, name) = (u32_at(entry, 28)? as usize, *entry.get(33)?);
    record(from(entry, usize::from(name).saturating_add(36))).or_else(|| record(from(delay, offset)))
}

/// A DIB gets the 14-byte BMP file header it lacks: the pixels start after its header and palette.
fn bitmap(data: &[u8]) -> Option<Vec<u8>> {
    // Only known header sizes are accepted
    let header = u32_at(data, 0).unwrap_or(0);
    if !(12..=124).contains(&header) {
        return None;
    }
    let bits = u16_at(data, 14).unwrap_or(24);
    let used = u32_at(data, 32).unwrap_or(0);
    // Signature, size, reserved and pixel offset
    let colours = if bits <= 8 && used == 0 { 1 << bits } else { used };
    let offset = colours.wrapping_mul(4).wrapping_add(header).wrapping_add(14);
    let length = u32::try_from(data.len().saturating_add(14)).unwrap_or(u32::MAX);
    let head = [b"BM".as_slice(), &length.to_le_bytes(), &[0; 4], &offset.to_le_bytes()].concat();
    Some([head.as_slice(), data].concat())
}

/// Decodes a BLIP: bitmaps follow their identifiers and a tag byte; metafiles a 34-byte header, often compressed.
fn blip(found: Record<'_>) -> Option<(&'static str, Vec<u8>)> {
    // The odd instance of each type carries a second 16-byte identifier
    let ids: usize = if found.instance & 1 == 1 { 32 } else { 16 };
    // Bitmaps are stored as they are, after one tag byte
    match found.kind {
        BLIP_PNG | BLIP_JPEG | BLIP_JPEG_CMYK | BLIP_DIB => {
            let data = from(found.body, ids.saturating_add(1));
            if data.is_empty() || data.len() > MAX_PICTURE_BYTES {
                return None;
            }
            match found.kind {
                BLIP_PNG => Some(("image/png", data.to_vec())),
                BLIP_DIB => Some(("image/bmp", bitmap(data)?)),
                _ => Some(("image/jpeg", data.to_vec())),
            }
        }
        BLIP_EMF | BLIP_WMF => {
            // Sizes: cbSize, then the bounds and size, cbSave, compression (0 is deflate) and filter
            let size = u32_at(found.body, ids).unwrap_or(0) as usize;
            // Metafiles may be compressed with zlib
            let saved = u32_at(found.body, ids.saturating_add(28)).unwrap_or(0) as usize;
            let compression = *found.body.get(ids.saturating_add(32))?;
            let tail = from(found.body, ids.saturating_add(34));
            let raw = tail.get(..saved.min(tail.len())).filter(|r| !r.is_empty())?;
            // The inflated size is capped: the declared one, bounded
            let cap = if size == 0 { MAX_METAFILE } else { size.min(MAX_METAFILE) };
            let bytes = if compression == 0 { unzlib(raw, cap)? } else { raw.to_vec() };
            let mime = if found.kind == BLIP_EMF { "image/x-emf" } else { "image/x-wmf" };
            (!bytes.is_empty()).then_some((mime, bytes))
        }
        _ => None,
    }
}

/// The offset and type of an image signature near the start of a `PICF` body.
fn sniff(body: &[u8]) -> Option<(usize, &'static str)> {
    // Images may follow a short header of a few known sizes
    [0, 8, 12, 16, 20, 22, 24, 32].into_iter().find_map(|at| {
        let data = from(body, at);
        let signatures: [(&[u8], &str); 4] =
            [(b"\x89PNG", "image/png"), (b"\xff\xd8\xff", "image/jpeg"), (b"GIF8", "image/gif"), (b"BM", "image/bmp")];
        signatures.iter().find(|(magic, _)| data.starts_with(magic)).map(|(_, mime)| (at, *mime))
    })
}

/// The picture whose `PICF` starts at `at` in the Data stream. Sizes are the goal in twips scaled in thousandths;
/// cropped pictures also lose the cropped share. `None` when nothing decodable is there.
pub(super) fn doc_picture(data: &[u8], at: usize) -> Option<DocPicture> {
    // The header gives the length, its own size and the mapping mode
    let picture = from(data, at);
    let (length, header, mapping) = (u32_at(picture, 0)? as usize, u16_at(picture, 4)?, u16_at(picture, 6)?);
    if picture.len() < 36 {
        return None;
    }
    let header = if (0x20..=0x100).contains(&header) { usize::from(header) } else { 0x44 };
    let end = length.min(picture.len());
    let goal = |at: usize| f64::from(u16_at(picture, at).unwrap_or(0).cast_signed());
    // Goal size in twips and scale in thousandths
    let factor = |at: usize| match u16_at(picture, at).unwrap_or(0) {
        0 => 1.0,
        m => (f64::from(m) / 1000.0).clamp(0.01, 100.0),
    };
    let size = |goal: f64, factor: f64, cut: f64| (goal / 20.0 * (1.0 - cut).max(0.01) * factor).clamp(1.0, 1584.0);
    let (dxa, dya, mx, my) = (goal(28), goal(30), factor(32), factor(34));
    // MM_SHAPE and MM_SHAPEFILE: an OfficeArt inline shape follows the header (after a name for the latter)
    if mapping == 0x64 || mapping == 0x66 {
        let name = if mapping == 0x66 { usize::from(*picture.get(header).unwrap_or(&0)).saturating_add(1) } else { 0 };
        let start = header.saturating_add(name);
        let mut budget = MAX_RECORDS;
        let records = children(picture.get(start..end.max(start).min(picture.len())).unwrap_or_default(), &mut budget);
        // The BLIP number is 1-based; the first store is the fallback
        let shape = records.iter().find(|r| r.kind == SP_CONTAINER);
        let none = (None, Crop { l: 0.0, t: 0.0, r: 0.0, b: 0.0 });
        let (number, crop) = shape.map_or(none, |&s| shape_props(s, &mut budget));
        let stores: Vec<_> = records.iter().filter(|r| r.kind == FBSE).collect();
        let named = number.and_then(|n| stores.get((n as usize).checked_sub(1)?));
        let store = named.or_else(|| stores.first())?;
        let (mime, bytes) = blip(store_blip(store.body, data)?)?;
        // A cropped picture is shown smaller by the cut share
        let cropped = [crop.l, crop.t, crop.r, crop.b].iter().any(|c| *c != 0.0);
        let (w, h) = (size(dxa, mx, crop.l + crop.r), size(dya, my, crop.t + crop.b));
        return Some(DocPicture { w, h, mime, bytes, crop: cropped.then_some(crop) });
    }
    // Otherwise the image bytes follow the header
    let body = picture.get(header..end.max(header).min(picture.len()))?;
    let (offset, mime) = sniff(body)?;
    if body.len().saturating_sub(offset) > MAX_PICTURE_BYTES {
        return None;
    }
    let bytes = from(body, offset).to_vec();
    Some(DocPicture { w: size(dxa, mx, 0.0), h: size(dya, my, 0.0), mime, bytes, crop: None })
}
