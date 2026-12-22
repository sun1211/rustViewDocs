//! Bounds-checked little-endian reads of untrusted bytes: every read past the end is `None`.

use super::shapes::Point;

#[derive(Clone, Copy)]
pub(super) struct Bytes<'a>(pub(super) &'a [u8]);

impl<'a> Bytes<'a> {
    pub(super) fn len(self) -> usize {
        self.0.len()
    }

    fn array<const N: usize>(self, at: usize) -> Option<[u8; N]> {
        // The whole value must be inside
        self.0.get(at..at.checked_add(N)?)?.try_into().ok()
    }

    pub(super) fn u8(self, at: usize) -> Option<u8> {
        self.0.get(at).copied()
    }

    pub(super) fn u16(self, at: usize) -> Option<u16> {
        self.array(at).map(u16::from_le_bytes)
    }

    pub(super) fn i16(self, at: usize) -> Option<i16> {
        self.array(at).map(i16::from_le_bytes)
    }

    pub(super) fn u32(self, at: usize) -> Option<u32> {
        self.array(at).map(u32::from_le_bytes)
    }

    pub(super) fn i32(self, at: usize) -> Option<i32> {
        self.array(at).map(i32::from_le_bytes)
    }

    pub(super) fn f32(self, at: usize) -> Option<f32> {
        self.array(at).map(f32::from_le_bytes)
    }

    pub(super) fn slice(self, at: usize, len: usize) -> Option<Bytes<'a>> {
        self.0.get(at..at.checked_add(len)?).map(Bytes)
    }

    pub(super) fn tail(self, at: usize) -> Option<Bytes<'a>> {
        // An empty tail at the very end is allowed
        self.0.get(at..).map(Bytes)
    }

    /// `n` consecutive (x, y) pairs of 16- or 32-bit signed integers; `None` unless all of them fit.
    pub(super) fn points(self, at: usize, n: usize, wide: bool) -> Option<Vec<Point>> {
        // 16-bit or 32-bit pairs
        let size = if wide { 8 } else { 4 };
        let all = self.slice(at, n.checked_mul(size)?)?;
        // The length was checked, so every read succeeds
        all.0
            .chunks_exact(size)
            .map(|pair| {
                let pair = Bytes(pair);
                if wide {
                    Some((f64::from(pair.i32(0)?), f64::from(pair.i32(4)?)))
                } else {
                    Some((f64::from(pair.i16(0)?), f64::from(pair.i16(2)?)))
                }
            })
            .collect()
    }
}
