//! Changes one part of a package instead of its compressed bytes, which would only teach the fuzzer to break ZIP files.

use libfuzzer_sys::fuzzer_mutate;
use vd_contracts::OpenLimits;
use vd_engine_base::package::opc::OpcPackage;
use vd_formats::{LimitsProfile, limits_for};

/// One change in so many is made to the bytes of the file itself.
const RAW: u32 = 8;
/// Parts of a package that are changed and packed again; more would leave no time for the readers.
const MAX_PARTS: usize = 200;

/// The changed file in `data`; answers its size.
pub fn mutate(data: &mut [u8], size: usize, max: usize, seed: u32) -> usize {
    // Now and then the package itself, so its directory is tried too
    let changed = if seed.is_multiple_of(RAW) { None } else { change_part(&data[..size], max, seed / RAW) };
    let Some(file) = changed.filter(|file| file.len() <= max.min(data.len())) else {
        return fuzzer_mutate(data, size, max);
    };
    data[..file.len()].copy_from_slice(&file);
    file.len()
}

/// The package with one part changed, or `None` for a file that is no package.
fn change_part(file: &[u8], max: usize, seed: u32) -> Option<Vec<u8>> {
    if !file.starts_with(b"PK") {
        return None;
    }
    // Small totals: the change has to be quick
    let limits = OpenLimits { max_total_bytes: 8 * 1024 * 1024, ..limits_for(LimitsProfile::Mobile) };
    let mut package = OpcPackage::open(file.to_vec(), limits).ok()?;
    let names: Vec<String> = package.names().take(MAX_PARTS).map(str::to_owned).collect();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for name in names {
        // A part that cannot be read is left out
        if let Ok(Some(bytes)) = package.bytes(&name) {
            parts.push((name, bytes.to_vec()));
        }
    }
    let count = u32::try_from(parts.len()).ok()?;
    let (_, part) = parts.get_mut(seed.checked_rem(count)? as usize)?;
    // Room to grow, within what the whole file may be
    let (size, room) = (part.len(), (part.len() * 2 + 64).min(max));
    if size > room {
        return None;
    }
    part.resize(room, 0);
    let size = fuzzer_mutate(part, size, room);
    part.truncate(size);
    Some(pack(&parts))
}

/// A ZIP file with the parts stored as they are. The engine does not read checksums, so there are none.
fn pack(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, bytes) in parts {
        let offset = out.len() as u32;
        // Version, UTF-8 names, method 0, no time, no checksum, both sizes, the length of the name, no extra field
        let mut head = Vec::new();
        [20_u16, 0x800, 0, 0, 0].iter().for_each(|v| head.extend(v.to_le_bytes()));
        [0, bytes.len() as u32, bytes.len() as u32].iter().for_each(|v| head.extend(v.to_le_bytes()));
        [name.len() as u16, 0].iter().for_each(|v| head.extend(v.to_le_bytes()));
        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(name.as_bytes());
        out.extend(bytes);
        // The same again, with where the part is
        directory.extend(b"PK\x01\x02\x14\x00");
        directory.extend(&head);
        directory.extend([0; 10]);
        directory.extend(offset.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let (count, start, size) = (parts.len() as u16, out.len() as u32, directory.len() as u32);
    // The end record: how many, how long and where
    out.extend(directory);
    out.extend(b"PK\x05\x06\0\0\0\0");
    [count, count].iter().for_each(|v| out.extend(v.to_le_bytes()));
    [size, start].iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend([0, 0]);
    out
}
