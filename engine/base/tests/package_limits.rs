//! P1-02: the limits and the behaviours of the containers, on files built here (`$SRC` `perf-equivalence.test.ts`
//! case 6 is `package_media_is_the_same_allocation_and_xml_is_not_kept_as_bytes`).
// Test code: builders may stop at once on a mistake
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use miniz_oxide::deflate::compress_to_vec;
use vd_contracts::{EngineError, OpenLimits};
use vd_engine_base::package::cfb::CompoundFile;
use vd_engine_base::package::opc::{OpcPackage, Relationship, resolve_part_name};
use vd_engine_base::package::xml::{XmlLimits, parse_xml, parse_xml_streamed};
use vd_formats::{LimitsProfile, limits_for};

/// One part of a test ZIP.
struct Part<'a> {
    name: &'a str,
    data: &'a [u8],
    deflate: bool,
    flags: u16,
}

fn part<'a>(name: &'a str, data: &'a [u8]) -> Part<'a> {
    // Stored and UTF-8 unless a test changes it
    Part { name, data, deflate: false, flags: 0x800 }
}

fn put(out: &mut Vec<u8>, values: &[(u64, usize)]) {
    // Little-endian fields of the given width
    for &(value, width) in values {
        out.extend_from_slice(&value.to_le_bytes()[..width]);
    }
}

/// A ZIP with a central directory; checksums are zero because nothing reads them.
fn zip(parts: &[Part]) -> Vec<u8> {
    // Local headers and data first, the directory and end record after
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for p in parts {
        let offset = out.len() as u64;
        let data = if p.deflate { compress_to_vec(p.data, 6) } else { p.data.to_vec() };
        let method = if p.deflate { 8 } else { 0 };
        let (csize, size, name) = (data.len() as u64, p.data.len() as u64, p.name.len() as u64);
        // Local header, name, data
        put(&mut out, &[(0x0403_4b50, 4), (20, 2), (u64::from(p.flags), 2), (method, 2), (0, 8), (csize, 4)]);
        put(&mut out, &[(size, 4), (name, 2), (0, 2)]);
        out.extend_from_slice(p.name.as_bytes());
        out.extend_from_slice(&data);
        // Its central directory entry
        put(&mut directory, &[(0x0201_4b50, 4), (20, 2), (20, 2), (u64::from(p.flags), 2), (method, 2), (0, 8)]);
        put(&mut directory, &[(csize, 4), (size, 4), (name, 2), (0, 8), (0, 4), (offset, 4)]);
        directory.extend_from_slice(p.name.as_bytes());
    }
    let (at, length, count) = (out.len() as u64, directory.len() as u64, parts.len() as u64);
    out.extend_from_slice(&directory);
    put(&mut out, &[(0x0605_4b50, 4), (0, 4), (count, 2), (count, 2), (length, 4), (at, 4), (0, 2)]);
    out
}

fn desktop() -> OpenLimits {
    limits_for(LimitsProfile::Desktop)
}

fn refused(result: Result<OpcPackage, EngineError>) -> EngineError {
    // The package must not open
    result.err().unwrap()
}

fn is_limit(error: &EngineError, name: &str) -> bool {
    matches!(error, EngineError::Limit { limit, .. } if limit == name)
}

#[test]
fn package_ratio_bomb_is_refused_before_inflating() {
    // 8 MiB of zeros deflates about 1000 to 1
    let zeros = vec![0; 8 * 1024 * 1024];
    let bomb = zip(&[Part { deflate: true, ..part("big.bin", &zeros) }]);
    let limits = OpenLimits { max_compression_ratio: 500.0, ..desktop() };
    assert!(is_limit(&refused(OpcPackage::open(bomb, limits)), "maxCompressionRatio"));
    // Below 1 MiB the ratio is not judged
    let small = zip(&[Part { deflate: true, ..part("small.xml", &zeros[..1024 * 1024]) }]);
    assert!(OpcPackage::open(small, limits).is_ok());
}

#[test]
fn package_part_and_total_limits() {
    // Each limit at its value and one past it
    let bytes = zip(&[part("a.bin", &[1; 100]), part("b.bin", &[2; 100])]);
    // Exactly at the limit is allowed, one over is not
    let at = OpenLimits { max_part_bytes: 100, max_total_bytes: 200, ..desktop() };
    assert!(OpcPackage::open(bytes.clone(), at).is_ok());
    let part_over = OpenLimits { max_part_bytes: 99, ..desktop() };
    assert_eq!(
        refused(OpcPackage::open(bytes.clone(), part_over)),
        EngineError::Limit { limit: "maxPartBytes".into(), value: Some(100), max: Some(99) }
    );
    let total_over = OpenLimits { max_total_bytes: 199, ..desktop() };
    assert!(is_limit(&refused(OpcPackage::open(bytes.clone(), total_over)), "maxTotalBytes"));
    let entries = OpenLimits { max_zip_entries: 1, ..desktop() };
    assert!(is_limit(&refused(OpcPackage::open(bytes, entries)), "maxZipEntries"));
}

#[test]
fn package_truncated_central_directory_is_corrupt() {
    let whole = zip(&[part("a.xml", b"<a/>")]);
    // The end record stays; so little of the 51-byte entry is left that its 46-byte header runs past the file
    let mut cut = whole[..whole.len() - 22 - 40].to_vec();
    cut.extend_from_slice(&whole[whole.len() - 22..]);
    assert!(matches!(refused(OpcPackage::open(cut, desktop())), EngineError::CorruptDocument { .. }));
    // No end record at all
    let none = whole[..whole.len() - 22].to_vec();
    assert!(matches!(refused(OpcPackage::open(none, desktop())), EngineError::CorruptDocument { .. }));
}

#[test]
fn package_refuses_encryption_and_duplicate_names() {
    let locked = zip(&[Part { flags: 0x801, ..part("a.xml", b"<a/>") }]);
    assert_eq!(refused(OpcPackage::open(locked, desktop())), EngineError::NeedsPassword);
    // Names that differ only by case are ambiguous
    let twice = zip(&[part("A.xml", b"<a/>"), part("a.xml", b"<a/>")]);
    assert!(matches!(refused(OpcPackage::open(twice, desktop())), EngineError::CorruptDocument { .. }));
}

#[test]
fn package_reads_parts_relationships_and_text() {
    let rels = br#"<Relationships><Relationship Id="r1" Type="http://x/image" Target="../media/a.png"/>
        <Relationship Id="r2" Type="hyperlink" Target="https://example.com" TargetMode="External"/></Relationships>"#;
    let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain("héllo".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let bytes = zip(&[
        Part { deflate: true, ..part("ppt/slides/_rels/s.xml.rels", rels) },
        part("ppt/media/a.png", b"png"),
        part("u.txt", &utf16),
    ]);
    let mut package = OpcPackage::open(bytes, desktop()).unwrap();
    let found = package.rels("ppt/slides/s.xml").unwrap();
    let image =
        Relationship { id: "r1".into(), kind: "image".into(), target: "ppt/media/a.png".into(), external: false };
    assert_eq!(found[0], image);
    // An external target is kept as written
    assert_eq!(found[1].target, "https://example.com");
    assert!(found[1].external);
    assert_eq!(package.rel_by_id("ppt/slides/s.xml", "r2").unwrap().unwrap().kind, "hyperlink");
    assert_eq!(package.rels_of_type("ppt/slides/s.xml", "image").unwrap().len(), 1);
    // Part names ignore case, and UTF-16 is read by its mark
    assert_eq!(&*package.bytes("PPT/Media/A.PNG").unwrap().unwrap(), b"png");
    assert_eq!(package.text("u.txt").unwrap().unwrap(), "héllo");
    assert_eq!(package.text_head("u.txt", 2).unwrap().unwrap(), "hé");
    assert_eq!(package.bytes("missing.bin").unwrap(), None);
    // `..` never leaves the package
    assert_eq!(resolve_part_name("a/b.xml", "../../../etc/x"), "etc/x");
}

#[test]
fn package_media_is_the_same_allocation_and_xml_is_not_kept_as_bytes() {
    let bytes = zip(&[part("ppt/media/p.jpg", &[7; 64]), part("ppt/slide.xml", b"<a/>")]);
    let mut package = OpcPackage::open(bytes, desktop()).unwrap();
    let first = package.bytes("ppt/media/p.jpg").unwrap().unwrap();
    assert!(Arc::ptr_eq(&first, &package.bytes("ppt/media/p.jpg").unwrap().unwrap()));
    assert_eq!(package.media().bytes(), 64);
    // An XML part is read again each time
    let xml = package.bytes("ppt/slide.xml").unwrap().unwrap();
    assert!(!Arc::ptr_eq(&xml, &package.bytes("ppt/slide.xml").unwrap().unwrap()));
    assert_eq!(package.media().bytes(), 64);
    // Releasing gives the bytes back; the next read is a new allocation with the same content
    package.media().release();
    assert_eq!(package.media().bytes(), 0);
    let again = package.bytes("ppt/media/p.jpg").unwrap().unwrap();
    assert!(!Arc::ptr_eq(&first, &again));
    assert_eq!(first, again);
}

#[test]
fn package_a_compressed_stream_must_end_even_when_the_declared_size_is_reached() {
    let text = b"<a>0123456789012345678901234567890123456789</a>";
    let mut bytes = zip(&[Part { deflate: true, ..part("a.xml", text) }]);
    let directory = bytes.windows(4).position(|w| w == [0x50, 0x4b, 1, 2]).unwrap();
    // Declared 10 bytes: the first 10 are handed out
    bytes[directory + 24] = 10;
    let mut package = OpcPackage::open(bytes.clone(), desktop()).unwrap();
    assert_eq!(&*package.bytes("a.xml").unwrap().unwrap(), &text[..10]);
    // The same with the stream cut short is damage
    bytes[directory + 20] -= 4;
    let mut package = OpcPackage::open(bytes, desktop()).unwrap();
    assert!(matches!(package.bytes("a.xml"), Err(EngineError::CorruptDocument { .. })));
}

#[test]
fn package_names_without_the_utf8_flag_are_listed_but_not_found() {
    // `$SRC` reads them two ways, so the part is never found
    let bytes = zip(&[Part { flags: 0, ..part("é.xml", b"<a/>") }]);
    let mut package = OpcPackage::open(bytes, desktop()).unwrap();
    assert!(package.has("é.xml"));
    assert_eq!(package.bytes("é.xml").unwrap(), None);
}

#[test]
fn package_reads_zip64_offsets() {
    // The same file `$SRC` reads as `<a>zip64</a>`
    let bytes = include_bytes!("data/zip64.zip").to_vec();
    let mut package = OpcPackage::open(bytes, desktop()).unwrap();
    assert_eq!(package.text("a.xml").unwrap().unwrap(), "<a>zip64</a>");
}

#[test]
fn package_xml_depth_and_node_limits() {
    let deep = |n: usize| "<a>".repeat(n) + &"</a>".repeat(n);
    let limits = XmlLimits { max_depth: 256, max_nodes: 1000 };
    // At the limit, then one past it
    assert!(parse_xml(&deep(256), limits).is_ok());
    assert!(is_limit(&parse_xml(&deep(257), limits).unwrap_err(), "maxXmlDepth"));
    let wide = |n: usize| format!("<r>{}</r>", "<c/>".repeat(n));
    assert!(parse_xml(&wide(999), limits).is_ok());
    assert!(is_limit(&parse_xml(&wide(1000), limits).unwrap_err(), "maxXmlNodes"));
    // Elements a hook takes still count, and the depth is still bounded
    let mut take_all = |_, _, _: &str| None;
    assert!(is_limit(&parse_xml_streamed(&wide(1000), limits, &mut take_all).unwrap_err(), "maxXmlNodes"));
    assert!(is_limit(&parse_xml_streamed(&deep(257), limits, &mut take_all).unwrap_err(), "maxXmlDepth"));
}

#[test]
fn package_xml_skips_attribute_names_every_javascript_object_has() {
    let node = parse_xml(r#"<a constructor="1" x:constructor="2" id="3"/>"#, XmlLimits::default()).unwrap();
    // Only the qualified name is stored, as in `$SRC`
    assert_eq!(node.attr("constructor"), None);
    assert_eq!(node.attr("x:constructor"), Some("2"));
    assert_eq!(node.attr("id"), Some("3"));
}

/// A version 3 compound file: FAT in sector 0, directory in sector 1, one stream of `size` bytes from sector 2.
fn compound(size: u32, links: &[u32]) -> Vec<u8> {
    // Four sectors of zeros, filled field by field
    let mut out = vec![0u8; 512 * 4];
    let mut at = |offset: usize, value: u32, width: usize| {
        out[offset..offset + width].copy_from_slice(&value.to_le_bytes()[..width]);
    };
    for (i, byte) in [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1].into_iter().enumerate() {
        at(i, byte, 1);
    }
    // Sector shifts, one FAT sector, directory at 1, cutoff 0 so every stream is a regular one, no mini FAT
    at(30, 9, 2);
    at(32, 6, 2);
    at(44, 1, 4);
    at(48, 1, 4);
    at(56, 0, 4);
    at(60, 0xffff_fffe, 4);
    at(68, 0xffff_fffe, 4);
    at(76, 0, 4);
    // The FAT: itself, the directory, then the stream's links
    for (i, value) in [0xffff_fffd, 0xffff_fffe].iter().chain(links).enumerate() {
        at(512 + i * 4, *value, 4);
    }
    // Root entry and one stream entry named "S"
    for (entry, name, kind, start, length) in [(0, 'R', 5, 0xffff_fffe_u32, 0), (1, 'S', 2, 2, size)] {
        let base = 1024 + entry * 128;
        at(base, u32::from(name), 2);
        at(base + 64, 4, 2);
        at(base + 66, kind, 1);
        at(base + 116, start, 4);
        at(base + 120, length, 4);
    }
    out
}

#[test]
fn package_compound_file_chain_cycle_and_stream_limit() {
    // One sector, chain ends: it reads
    let good = CompoundFile::parse(compound(512, &[0xffff_fffe]), 4096).unwrap();
    assert_eq!(good.names().collect::<Vec<_>>(), ["S"]);
    assert_eq!(good.stream("s").unwrap().unwrap().len(), 512);
    // Sector 2 points back to itself
    let cycle = CompoundFile::parse(compound(512, &[2]), 4096).unwrap();
    assert!(matches!(cycle.stream("S"), Err(EngineError::CorruptDocument { .. })));
    // A stream above the cap is refused before anything is allocated
    let big = CompoundFile::parse(compound(u32::MAX, &[0xffff_fffe]), 4096).unwrap();
    assert!(is_limit(&big.stream("S").unwrap_err(), "maxPartBytes"));
    assert!(matches!(CompoundFile::parse(vec![0; 512], 4096), Err(EngineError::CorruptDocument { .. })));
}
