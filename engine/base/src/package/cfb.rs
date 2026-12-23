//! Compound File Binary (OLE2) reader: the container of `.doc`, `.xls` and of encrypted OOXML (`$SRC`
//! `package/cfb.ts`). Read-only and bounds-checked; sector chains are followed with loop detection.

use std::collections::HashSet;

use vd_contracts::EngineError;

use super::{corrupt, limit, u16_at, u32_at};

const SIGNATURE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const FREE: u32 = 0xffff_ffff;
const END: u32 = 0xffff_fffe;
/// Longest directory or mini-FAT chain.
const MAX_TABLE_SECTORS: f64 = 100_000.0;

struct DirEntry {
    name: String,
    kind: u8,
    start: u32,
    size: u32,
}

/// A parsed compound file with its streams by name.
pub struct CompoundFile {
    bytes: Vec<u8>,
    sector_size: usize,
    /// Negative or odd values come from hostile headers and simply read nothing.
    mini_size: i64,
    mini_cutoff: u32,
    max_bytes: u64,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    mini_stream: Vec<u8>,
    entries: Vec<DirEntry>,
}

/// Follows a chain. A loop or a sector outside the table is damage; more than `max` sectors is a limit.
fn chain(start: u32, table: &[u32], max: f64) -> Result<Vec<u32>, EngineError> {
    // END and FREE close a chain; every sector may appear once
    // The length is checked as it grows, so a long chain stops early
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut sector = start;
    while sector != END && sector != FREE {
        let next = table.get(sector as usize).filter(|_| seen.insert(sector));
        let next = *next.ok_or_else(|| corrupt("sector chain"))?;
        out.push(sector);
        if out.len() as f64 > max {
            return Err(limit("maxPartBytes", None, None));
        }
        sector = next;
    }
    Ok(out)
}

impl CompoundFile {
    /// Parses a compound file; `max_bytes` caps any single stream.
    ///
    /// # Errors
    /// `CorruptDocument` for a bad header or chain, `Limit` for a chain or stream that is too long.
    pub fn parse(bytes: Vec<u8>, max_bytes: u64) -> Result<Self, EngineError> {
        if bytes.len() < 512 || !bytes.starts_with(&SIGNATURE) {
            return Err(corrupt("not a compound file"));
        }
        // Header: sector sizes and where the FAT, directory, mini FAT and DIFAT start
        let shift = u16_at(&bytes, 30);
        if shift != 9 && shift != 12 {
            return Err(corrupt("sector size"));
        }
        // Read in order: the FAT first, everything else is found through it
        let mut file = Self {
            sector_size: if shift == 9 { 512 } else { 4096 },
            // `1 << n` of JavaScript takes the shift modulo 32 and may give a negative number
            mini_size: i64::from(1i32.wrapping_shl(u16_at(&bytes, 32))),
            mini_cutoff: u32_at(&bytes, 56),
            max_bytes,
            fat: Vec::new(),
            mini_fat: Vec::new(),
            mini_stream: Vec::new(),
            entries: Vec::new(),
            bytes,
        };
        file.read_fat()?;
        file.read_directory()?;
        file.read_mini()?;
        Ok(file)
    }

    fn sector_offset(&self, sector: u32) -> usize {
        // Sector 0 follows the header, which takes one sector
        (sector as usize).saturating_add(1).saturating_mul(self.sector_size)
    }

    /// The FAT sector list (109 in the header, the rest in the DIFAT chain), then the FAT.
    fn read_fat(&mut self) -> Result<(), EngineError> {
        let per_sector = self.sector_size.checked_div(4).unwrap_or(0);
        // Whole sectors after the header
        let after_header = self.bytes.len().checked_sub(self.sector_size);
        let sectors = after_header.map_or(0, |n| n.checked_div(self.sector_size).unwrap_or(0).saturating_add(1));
        let count = u32_at(&self.bytes, 44) as usize;
        if count > sectors {
            return Err(corrupt("FAT size"));
        }
        let mut list: Vec<u32> =
            (0..109usize.min(count)).map(|i| u32_at(&self.bytes, i.saturating_mul(4).saturating_add(76))).collect();
        let mut difat = u32_at(&self.bytes, 68);
        // Each round adds entries, so the count bounds the walk
        for _ in 0..u32_at(&self.bytes, 72) {
            if difat == END || difat == FREE || difat as usize >= sectors || list.len() >= count {
                break;
            }
            let at = self.sector_offset(difat);
            let take = per_sector.saturating_sub(1).min(count.saturating_sub(list.len()));
            list.extend((0..take).map(|i| u32_at(&self.bytes, at.saturating_add(i.saturating_mul(4)))));
            // The last word of a DIFAT sector names the next one
            difat = u32_at(&self.bytes, at.saturating_add(self.sector_size).saturating_sub(4));
        }
        let mut fat = Vec::with_capacity(list.len().saturating_mul(per_sector));
        for sector in list {
            let at = self.sector_offset(sector);
            // Entries past the end of the file are free
            fat.extend((0..per_sector).map(|i| {
                let word = at.saturating_add(i.saturating_mul(4));
                if word.saturating_add(4) <= self.bytes.len() { u32_at(&self.bytes, word) } else { FREE }
            }));
        }
        self.fat = fat;
        Ok(())
    }

    /// Directory entries of 128 bytes: name, type, start sector, size.
    fn read_directory(&mut self) -> Result<(), EngineError> {
        // The directory is itself a FAT chain
        // Entries follow each other in every sector of it
        let mut entries = Vec::new();
        for sector in chain(u32_at(&self.bytes, 48), &self.fat, MAX_TABLE_SECTORS)? {
            let base = self.sector_offset(sector);
            for k in 0..self.sector_size.checked_div(128).unwrap_or(0) {
                let at = base.saturating_add(k.saturating_mul(128));
                // The name length counts its terminating zero
                let len = (u16_at(&self.bytes, at.saturating_add(64)) as usize).min(64);
                let units =
                    (0..len.saturating_sub(2)).step_by(2).map(|i| u16_at(&self.bytes, at.saturating_add(i)) as u16);
                entries.push(DirEntry {
                    name: char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect(),
                    kind: self.bytes.get(at.saturating_add(66)).copied().unwrap_or(0),
                    start: u32_at(&self.bytes, at.saturating_add(116)),
                    size: u32_at(&self.bytes, at.saturating_add(120)),
                });
            }
        }
        self.entries = entries;
        Ok(())
    }

    /// The mini stream (small streams, in the root entry's stream) and its FAT.
    fn read_mini(&mut self) -> Result<(), EngineError> {
        // The first entry must be the root storage
        let root = self.entries.first().filter(|root| root.kind == 5).ok_or_else(|| corrupt("root entry"))?;
        let (start, size) = (root.start, root.size);
        if size > 0 {
            self.mini_stream = self.read_regular(start, size)?;
        }
        let first = u32_at(&self.bytes, 60);
        let per_sector = self.sector_size.checked_div(4).unwrap_or(0);
        let mut mini_fat = Vec::new();
        // END and FREE give an empty chain
        for sector in chain(first, &self.fat, MAX_TABLE_SECTORS)? {
            let at = self.sector_offset(sector);
            mini_fat.extend((0..per_sector).map(|i| u32_at(&self.bytes, at.saturating_add(i.saturating_mul(4)))));
        }
        self.mini_fat = mini_fat;
        Ok(())
    }

    /// A stream of `size` bytes, allocated only after the size passed the cap.
    fn sized(&self, size: u32) -> Result<Vec<u8>, EngineError> {
        // The check comes before the allocation
        let wide = u64::from(size);
        if wide > self.max_bytes {
            return Err(limit("maxPartBytes", Some(wide), Some(self.max_bytes)));
        }
        Ok(vec![0; size as usize])
    }

    fn read_regular(&self, start: u32, size: u32) -> Result<Vec<u8>, EngineError> {
        // Sector by sector; the last one partly
        let mut out = self.sized(size)?;
        // The chain may not be longer than the declared size needs
        let max = (f64::from(size) / self.sector_size as f64).ceil() + 1.0;
        let sectors = chain(start, &self.fat, max)?;
        for (piece, sector) in out.chunks_mut(self.sector_size).zip(sectors) {
            copy_from(piece, &self.bytes, self.sector_offset(sector));
        }
        Ok(out)
    }

    fn read_small(&self, start: u32, size: u32) -> Result<Vec<u8>, EngineError> {
        // `$SRC` has no cap here; a hostile cutoff would make any size "small"
        let mut out = self.sized(size)?;
        let max = (f64::from(size) / self.mini_size as f64).ceil() + 1.0;
        let sectors = chain(start, &self.mini_fat, max)?;
        let Ok(step @ 1..) = usize::try_from(self.mini_size) else { return Ok(out) };
        // Addressed by mini-sector index inside the mini stream
        for (piece, sector) in out.chunks_mut(step).zip(sectors) {
            copy_from(piece, &self.mini_stream, (sector as usize).saturating_mul(step));
        }
        Ok(out)
    }

    /// Bytes of the whole file. A stream may claim more: what is missing reads as zero.
    #[must_use]
    pub fn file_size(&self) -> usize {
        self.bytes.len()
    }

    /// Stream names (entries that are streams), in directory order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        // Storages and the root are not listed
        self.entries.iter().filter(|e| e.kind == 2).map(|e| e.name.as_str())
    }

    /// The stream of this name, whatever its case and storage depth.
    ///
    /// # Errors
    /// As [`Self::parse`].
    pub fn stream(&self, name: &str) -> Result<Option<Vec<u8>>, EngineError> {
        let wanted = name.to_lowercase();
        let Some(entry) = self.entries.iter().find(|e| e.kind == 2 && e.name.to_lowercase() == wanted) else {
            return Ok(None);
        };
        // Streams below the cutoff live in the mini stream
        let read = if entry.size < self.mini_cutoff { Self::read_small } else { Self::read_regular };
        read(self, entry.start, entry.size).map(Some)
    }
}

/// Copies what `source` holds from `at` on into `piece`; what is missing stays zero.
fn copy_from(piece: &mut [u8], source: &[u8], at: usize) {
    // Both ends are clamped, so a sector past the end copies nothing
    let available = source.get(at.min(source.len())..).unwrap_or_default();
    for (to, from) in piece.iter_mut().zip(available) {
        *to = *from;
    }
}
