//! What Windows shows of the program file: its icon, its name ("Open with" lists it) and its version. Written as a
//! compiled resource file, which the linker takes as it is, so no resource compiler is needed.
// A build script talks to cargo and may stop the build
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::cast_possible_truncation)]

use std::env::var;
use std::path::Path;

const ICON_FILE: &str = "../../assets/icons/app.ico";
/// Numbers of the resource kinds in `winuser.h`.
const ICON: u16 = 3;
const ICON_GROUP: u16 = 14;
const VERSION: u16 = 16;
/// US English, and the same with "Unicode" behind it.
const LANGUAGE: u16 = 0x0409;
const LANGUAGE_KEY: &str = "040904B0";
/// Head and one entry of an icon file; an entry in the program is 2 bytes shorter.
const HEAD: usize = 6;
const ENTRY: usize = 16;
const ENTRY_KEPT: usize = 12;

fn main() {
    println!("cargo:rerun-if-changed={ICON_FILE}");
    println!("cargo:rerun-if-changed=build.rs");
    // Only the linker of Microsoft reads this format
    if var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    // The tests of this package are other programs and need no icon
    let file = Path::new(&var("OUT_DIR").unwrap()).join("viewdocs.res");
    std::fs::write(&file, resources(&std::fs::read(ICON_FILE).unwrap())).unwrap();
    println!("cargo:rustc-link-arg-bin=viewdocs={}", file.display());
}

fn resources(icon: &[u8]) -> Vec<u8> {
    // An empty entry says that the file has the 32-bit form
    let mut out = Vec::new();
    add(&mut out, 0, 0, &[]);
    let count = usize::from(u16::from_le_bytes([icon[4], icon[5]]));
    let mut group = icon[..HEAD].to_vec();
    for index in 0..count {
        let entry = &icon[HEAD + index * ENTRY..][..ENTRY];
        let number = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
        // Each picture is a resource of its own
        let id = index as u16 + 1;
        add(&mut out, ICON, id, &icon[number(12)..][..number(8)]);
        // The group names it by its number instead of its place in the file
        group.extend(&entry[..ENTRY_KEPT]);
        group.extend(id.to_le_bytes());
    }
    // The first group is the icon of the program
    add(&mut out, ICON_GROUP, 1, &group);
    add(&mut out, VERSION, 1, &version());
    out
}

/// One resource with a number as its kind and its name.
fn add(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    const HEADER: u32 = 32;
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(HEADER.to_le_bytes());
    // 0xFFFF: a number follows, not a text
    for part in [0xFFFF, kind, 0xFFFF, id] {
        out.extend(part.to_le_bytes());
    }
    // Version of the data, flags, language, two versions nobody reads
    out.extend([0; 6]);
    out.extend(if kind == 0 { 0 } else { LANGUAGE }.to_le_bytes());
    out.extend([0; 8]);
    out.extend(data);
    // Each starts at a multiple of 4
    out.resize(out.len().next_multiple_of(4), 0);
}

/// The block `VS_VERSIONINFO`.
fn version() -> Vec<u8> {
    let number = |part: &str| var(format!("CARGO_PKG_VERSION_{part}")).unwrap().parse::<u32>().unwrap();
    let (high, low) = (number("MAJOR") << 16 | number("MINOR"), number("PATCH") << 16);
    // Signature, layout, version of the file and of the product, mask, flags, "Windows", "program", no more
    let fixed = [0xFEEF_04BD, 0x1_0000, high, low, high, low, 0x3F, 0, 0x4_0004, 1, 0, 0, 0];
    let fixed: Vec<u8> = fixed.iter().flat_map(|value: &u32| value.to_le_bytes()).collect();
    let text = |key: &str, value: &str| {
        let value: Vec<u8> = format!("{value}\0").encode_utf16().flat_map(u16::to_le_bytes).collect();
        block(key, (value.len() / 2) as u16, true, &value)
    };
    let release = var("CARGO_PKG_VERSION").unwrap();
    // Names as v1.0 gave them
    let texts = [
        text("CompanyName", "ViewDocs"),
        text("FileDescription", "ViewDocs"),
        text("FileVersion", &release),
        text("OriginalFilename", "viewdocs.exe"),
        text("ProductName", "ViewDocs"),
        text("ProductVersion", &release),
    ];
    let table = block("StringFileInfo", 0, true, &block(LANGUAGE_KEY, 0, true, &texts.concat()));
    // Which language the texts are in: US English, Unicode
    let translation = block("Translation", 4, false, &[0x09, 0x04, 0xB0, 0x04]);
    let languages = block("VarFileInfo", 0, true, &translation);
    block("VS_VERSION_INFO", fixed.len() as u16, false, &[fixed, table, languages].concat())
}

/// Length, length of the value, kind, name, value; filled up to a multiple of 4.
fn block(key: &str, value_length: u16, is_text: bool, content: &[u8]) -> Vec<u8> {
    // Filled in at the end, when it is known
    let mut out = vec![0; 2];
    out.extend(value_length.to_le_bytes());
    out.extend(u16::from(is_text).to_le_bytes());
    out.extend(format!("{key}\0").encode_utf16().flat_map(u16::to_le_bytes));
    // The value starts at a multiple of 4 too
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend(content);
    let length = out.len() as u16;
    out[..2].copy_from_slice(&length.to_le_bytes());
    out.resize(out.len().next_multiple_of(4), 0);
    out
}
