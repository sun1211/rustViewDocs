//! P1-07: hostile input (`$SRC` `hostile.test.ts` cases 1, 5, 6) and, for every entry that reads document bytes,
//! 10,000 generated inputs: no panic, only typed errors, and no allocation over the entry's budget.
// Test code: a broken fixture should stop the test at once. The counting allocator needs `unsafe`
#![allow(clippy::unwrap_used, clippy::expect_used, unsafe_code)]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;

use proptest::prelude::*;
use proptest::test_runner::{RngSeed, TestRunner};
use vd_contracts::{EngineError, OpenLimits};
use vd_engine_base::fonts::truetype::Font;
use vd_engine_base::image::{JpegScale, decode_image, image_size, is_metafile, metafile_items, parse_metafile};
use vd_engine_base::package::cfb::CompoundFile;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{XmlLimits, parse_xml};
use vd_engine_base::scene::BoxPt;
use vd_formats::{LimitsProfile, limits_for};

thread_local! {
    /// Bytes this thread holds, and the most it has held since the last reset.
    static HELD: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

/// The system allocator with a tally per thread.
struct Counting;

fn count(change: isize) {
    // `try_with`: allocations happen while a thread is being torn down too
    let _ = HELD.try_with(|held| {
        held.set(held.get().wrapping_add(change));
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(held.get())));
    });
}

// SAFETY: every call is passed to the system allocator unchanged; only the sizes are tallied
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size().cast_signed());
        // SAFETY: the caller's layout, as given
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(-layout.size().cast_signed());
        // SAFETY: `ptr` came from `System` with this layout
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most `run` held at once beyond what was held before it.
fn peak_of(run: impl FnOnce()) -> usize {
    // The peak starts at what is already held
    let before = HELD.get();
    PEAK.set(before);
    run();
    usize::try_from(PEAK.get() - before).unwrap_or(0)
}

const MIB: usize = 1 << 20;

/// Runs `entry` on 10,000 inputs grown from `seeds`, under a fixed random seed so every run is the same. A panic
/// fails the run with the smallest input found; so does holding more than `budget` bytes.
fn no_panic_within(budget: usize, magic: &'static [u8], seeds: Vec<Vec<u8>>, entry: impl Fn(&[u8])) {
    assert!(!seeds.is_empty() && seeds.iter().all(|s| !s.is_empty()));
    let seeds = Arc::new(seeds);
    // Noise behind the right magic number gets past the first check
    let noise = proptest::collection::vec(any::<u8>(), 0..2048).prop_map(move |tail| [magic, &tail].concat());
    // Single bytes changed, anywhere
    let edits = proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..12);
    let spread = proptest::collection::vec((any::<prop::sample::Index>(), any::<u32>()), 0..3);
    let pick = any::<prop::sample::Index>();
    // A real file with bytes, whole numbers or its end changed
    let mutated = (pick, edits, spread, proptest::option::of(any::<prop::sample::Index>())).prop_map(
        move |(which, edits, words, cut)| {
            let mut bytes = seeds[which.index(seeds.len())].clone();
            for (at, value) in edits {
                let at = at.index(bytes.len());
                bytes[at] = value;
            }
            // Four bytes at once reaches sizes and offsets that single bytes rarely do
            for (at, value) in words {
                let at = at.index(bytes.len());
                let end = bytes.len().min(at + 4);
                bytes[at..end].copy_from_slice(&value.to_le_bytes()[..end - at]);
            }
            if let Some(cut) = cut {
                bytes.truncate(cut.index(bytes.len()));
            }
            bytes
        },
    );
    // No persistence file: the seed makes a failure repeat by itself
    let config = ProptestConfig {
        cases: 10_000,
        rng_seed: RngSeed::Fixed(0x7a57),
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    let strategy = prop_oneof![1 => noise, 4 => mutated];
    TestRunner::new(config)
        .run(&strategy, |bytes| {
            let peak = peak_of(|| entry(&bytes));
            prop_assert!(peak <= budget, "{peak} bytes held for an input of {}", bytes.len());
            Ok(())
        })
        .unwrap();
}

/// The corpus files of these extensions that are small enough to mutate many times.
fn corpus(extensions: &[&str], most: usize) -> Vec<Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus");
    let mut paths = Vec::new();
    for folder in std::fs::read_dir(root).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()) {
        paths.extend(std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()));
    }
    // Sorted, so the seeds are the same on every machine
    paths.sort();
    // By extension, and small enough to copy 10,000 times
    let wanted = |p: &Path| p.extension().is_some_and(|x| extensions.iter().any(|want| x == *want));
    let small = |bytes: &Vec<u8>| bytes.len() > 8 && bytes.len() <= 16 * 1024;
    paths.iter().filter(|p| wanted(p)).map(|p| std::fs::read(p).unwrap()).filter(small).take(most).collect()
}

/// A typed error is the only way an entry may refuse: these are the ones a damaged document can cause.
fn expected(error: &EngineError) {
    // Damage, a limit, an unknown format or encryption
    let typed = matches!(
        error,
        EngineError::CorruptDocument { .. }
            | EngineError::Limit { .. }
            | EngineError::UnsupportedFormat { .. }
            | EngineError::NeedsPassword
    );
    // Anything else would mean the reader misjudged the input
    assert!(typed, "{error:?}");
}

#[test]
fn hostile_deep_xml_and_entities() {
    // 100,000 nested elements hit the depth limit without using the stack
    let deep = parse_xml(&"<a>".repeat(100_000), XmlLimits::default());
    assert!(matches!(deep, Err(EngineError::Limit { .. })));
    // Entities of a DOCTYPE stay literal text
    let bomb = r#"<!DOCTYPE r [<!ENTITY a "AAAA"><!ENTITY b "&a;&a;">]><r>&b;&amp;</r>"#;
    let root = parse_xml(bomb, XmlLimits::default()).unwrap();
    assert!(format!("{root:?}").contains("&b;&"));
    for bad in ["<a><b></a>", "<a", ""] {
        let got = parse_xml(bad, XmlLimits::default());
        assert!(matches!(got, Err(EngineError::CorruptDocument { .. })), "{bad}");
    }
}

#[test]
fn hostile_compound_files() {
    // Zeros are not a compound file
    let zeros = CompoundFile::parse(vec![0; 600], 1_000_000);
    assert!(matches!(zeros, Err(EngineError::CorruptDocument { .. })));
    // A real one: a stream over the budget, then a sector chain that points at itself
    let file = corpus(&["doc"], 1).remove(0);
    let whole = CompoundFile::parse(file.clone(), 1_000_000).unwrap();
    let names: Vec<String> = whole.names().map(str::to_owned).collect();
    let refused = |bytes: Vec<u8>, max| match CompoundFile::parse(bytes, max) {
        Ok(file) => names.iter().find_map(|n| file.stream(n).err()),
        Err(error) => Some(error),
    };
    assert!(matches!(refused(file.clone(), 16), Some(EngineError::Limit { .. })));
    // Every entry of the first FAT sector now points at itself
    let shift = u32::from(u16::from_le_bytes([file[30], file[31]]));
    let size = 1usize << shift;
    let fat = (u32::from_le_bytes(file[76..80].try_into().unwrap()) as usize + 1) * size;
    let mut looped = file;
    for sector in 0..size / 4 {
        looped[fat + sector * 4..fat + sector * 4 + 4].copy_from_slice(&(sector as u32).to_le_bytes());
    }
    assert!(matches!(refused(looped, 1_000_000), Some(EngineError::CorruptDocument { .. })));
}

#[test]
fn hostile_images_and_fonts() {
    // A PNG header claiming 100,000 × 100,000 pixels, a JPEG cut after its marker, and zeros as a font
    let mut png = vec![0u8; 40];
    png[..26].copy_from_slice(&[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 73, 72, 68, 82, 0, 1, 0x86, 0xa0, 0, 1, 0x86,
        0xa0, 8, 6,
    ]);
    // Each is refused without reading what it claims
    let full = JpegScale::Full;
    assert!(decode_image(&png, 1 << 24, full).is_none());
    assert!(decode_image(&[0xff, 0xd8, 0xff, 0xc0, 0, 5], 1 << 24, full).is_none());
    assert!(Font::parse(Arc::from(vec![0u8; 64]), false).is_err());
}

#[test]
fn hostile_generated_xml() {
    let limits = XmlLimits { max_depth: 64, max_nodes: 2_000 };
    // Elements, attributes, CDATA, comments and a DOCTYPE
    let seeds = [
        r#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body><w:p a="1&#x41;"><w:t>x</w:t></w:p></w:body></w:document>"#,
        "<a><![CDATA[<b>]]><!-- c --><c d='e'/>&lt;&#65;</a>",
        "<!DOCTYPE r [<!ENTITY a \"A\">]><r>&a;</r>",
    ];
    // The entry takes text: invalid UTF-8 is replaced, as the package reader does
    no_panic_within(4 * MIB, b"<a ", seeds.map(|s| s.as_bytes().to_vec()).to_vec(), |bytes| {
        if let Err(error) = parse_xml(&String::from_utf8_lossy(bytes), limits) {
            expected(&error);
        }
    });
}

#[test]
fn hostile_generated_zip() {
    // Tight limits, so the memory budget is about the reader
    let limits = OpenLimits {
        max_part_bytes: 256 * 1024,
        max_total_bytes: MIB as u64,
        max_zip_entries: 200,
        max_xml_nodes: 20_000,
        ..limits_for(LimitsProfile::Desktop)
    };
    // Every part is read, and parsed when it says it is XML
    no_panic_within(32 * MIB, b"PK\x03\x04", corpus(&["docx", "xlsx", "pptx"], 12), |bytes| {
        let mut package = match OpcPackage::open(bytes.to_vec(), limits) {
            Ok(package) => package,
            Err(error) => return expected(&error),
        };
        // Names first: reading borrows the package
        let names: Vec<String> = package.names().map(str::to_owned).collect();
        for name in names {
            let read = if name.ends_with(".xml") || name.ends_with(".rels") {
                package.xml(&name).map(drop)
            } else {
                package.bytes(&name).map(drop)
            };
            read.err().iter().for_each(expected);
        }
    });
}

#[test]
fn hostile_generated_compound_file() {
    // The signature of a compound file
    let magic = &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    no_panic_within(16 * MIB, magic, corpus(&["doc", "xls", "ppt"], 12), |bytes| {
        let file = match CompoundFile::parse(bytes.to_vec(), 256 * 1024) {
            Ok(file) => file,
            Err(error) => return expected(&error),
        };
        // Every stream is read, small and large ones
        let names: Vec<String> = file.names().map(str::to_owned).collect();
        for name in names {
            file.stream(&name).err().iter().for_each(expected);
        }
    });
}

/// Inputs of the recorded decoder cases, per format.
fn pictures() -> Vec<Vec<u8>> {
    let text = std::fs::read_to_string(common::data("images.jsonl")).unwrap();
    // The inputs of the image oracle cover each format and its corner cases
    let inputs = text.lines().map(|line| {
        let case: serde_json::Value = serde_json::from_str(line).unwrap();
        common::field_bytes(&case, "bytes")
    });
    let mut kept: Vec<(u8, usize, Vec<u8>)> = Vec::new();
    // A few of each first byte: PNG, JPEG, GIF, BMP and the metafiles differ there
    for bytes in inputs.filter(|b| b.len() > 8 && b.len() <= 4096) {
        let first = bytes[0];
        let had = kept.iter().filter(|k| k.0 == first).count();
        if had < 8 {
            kept.push((first, had, bytes));
        }
    }
    kept.into_iter().map(|k| k.2).collect()
}

#[test]
fn hostile_generated_images() {
    let seeds = pictures();
    assert!(seeds.len() > 20);
    // Small pixel budget, so the bound on memory is about the decoder and not the picture
    no_panic_within(32 * MIB, b"\x89PNG\r\n\x1a\n", seeds, |bytes| {
        let _ = image_size(bytes);
        // At full size and reduced
        for scale in [JpegScale::Full, JpegScale::Eighth] {
            if let Some(picture) = decode_image(bytes, 1 << 18, scale) {
                assert_eq!(picture.rgba.len(), picture.width as usize * picture.height as usize * 4);
            }
        }
        if is_metafile(bytes)
            && let Some(metafile) = parse_metafile(bytes)
        {
            let _ = metafile_items(&metafile, BoxPt { x: 0.0, y: 0.0, w: 100.0, h: 100.0 });
        }
    });
}

#[test]
fn hostile_generated_fonts() {
    // The smallest bundled face
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/files");
    let mut files: Vec<_> =
        std::fs::read_dir(folder).unwrap().map(|e| std::fs::read(e.unwrap().path()).unwrap()).collect();
    files.sort_by_key(Vec::len);
    files.truncate(1);
    no_panic_within(32 * MIB, &[0, 1, 0, 0], files, |bytes| {
        for lenient in [false, true] {
            let Ok(font) = Font::parse(Arc::from(bytes), lenient) else { continue };
            // Every lookup the renderer makes, on a spread of characters
            for code in (0x20..0x7f).chain([0xe9, 0x5d0, 0x4e00, 0x2611, 0x10_ffff]) {
                let glyph = font.glyph_id(code);
                let _ = (font.advance(glyph), font.kerning(glyph, glyph), font.outline(glyph));
            }
        }
    });
}
