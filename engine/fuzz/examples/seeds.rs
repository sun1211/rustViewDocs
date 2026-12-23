//! `seeds <corpus> <out>`: the first files of each fuzz target, in `<out>/<target>/seeds`. Whole files go to the
//! target of their format; the targets of a part of a format get that part, taken out of the files.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use vd_contracts::OpenLimits;
use vd_engine_base::image::image_size;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_pdf::document::{PdfDocument, pdf_limits};
use vd_engine_pdf::objects::{PdfObj, entry};
use vd_formats::{LimitsProfile, limits_for};

/// Larger files are left out: each input costs time, and the parts that make a file large repeat.
const MAX_SEED: usize = 128 * 1024;
/// Parts kept for one target; the smallest say as much.
const MAX_SEEDS: usize = 400;

/// The first files, target by target. Equal ones are kept once.
#[derive(Default)]
struct Seeds(BTreeMap<&'static str, Vec<Vec<u8>>>);

impl Seeds {
    fn add(&mut self, target: &'static str, bytes: &[u8]) {
        let list = self.0.entry(target).or_default();
        // An empty input is what the fuzzer starts with anyway
        if !bytes.is_empty() && bytes.len() <= MAX_SEED && !list.iter().any(|seed| seed == bytes) {
            list.push(bytes.to_vec());
        }
    }

    /// Replaces the seeds of an earlier run.
    fn write(mut self, out: &Path) -> std::io::Result<()> {
        for (target, list) in &mut self.0 {
            let folder = out.join(target).join("seeds");
            if folder.exists() {
                fs::remove_dir_all(&folder)?;
            }
            fs::create_dir_all(&folder)?;
            // The smallest first, so the cap leaves out the large ones
            list.sort_by_key(Vec::len);
            list.truncate(MAX_SEEDS);
            for (number, seed) in list.iter().enumerate() {
                fs::write(folder.join(format!("{number:04}")), seed)?;
            }
            // Said, so a target that starts with nothing is seen
            println!("seeds: {target}: {}", list.len());
        }
        Ok(())
    }
}

/// The target of a whole file, by its ending.
fn target_of(ending: &str) -> Option<&'static str> {
    Some(match ending {
        // Text documents
        "docx" => "docx",
        "doc" => "doc",
        "rtf" => "rtf",
        "odt" => "odt",
        "html" => "html",
        "md" => "md",
        "txt" => "txt",
        // Slides and sheets
        "pptx" => "pptx",
        "xlsx" => "xlsx",
        "xlsb" => "xlsb",
        "xls" => "xls",
        "ods" => "ods",
        "csv" => "csv",
        // Fixed layout, drawings, pictures and fonts
        "pdf" => "pdf_syntax",
        "vectorcraft" => "vector",
        "figcraft" | "fig" => "design",
        "jpg" | "png" => "images",
        "ttf" => "fonts",
        _ => return None,
    })
}

/// The parts of a package: XML, pictures, and the canvas of a design file.
fn package(bytes: &[u8], limits: OpenLimits, seeds: &mut Seeds) {
    let Ok(mut package) = OpcPackage::open(bytes.to_vec(), limits) else { return };
    // Names first: reading a part changes the package
    let names: Vec<String> = package.names().map(str::to_owned).collect();
    for name in names {
        // A damaged part of a crafted file is no seed
        let Ok(Some(part)) = package.bytes(&name) else { continue };
        if part.starts_with(b"<") {
            seeds.add("xml", &part);
        } else if image_size(&part).is_some() || name.ends_with(".emf") || name.ends_with(".wmf") {
            seeds.add("images", &part);
        } else if name == "canvas.fig" {
            canvas(&part, seeds);
        }
    }
}

/// The schema and the message of a design file, unpacked, with where the message starts in front.
fn canvas(bytes: &[u8], seeds: &mut Seeds) {
    let mut rest = bytes.get(12..).unwrap_or_default();
    let mut chunks = Vec::new();
    // A length and as many bytes, twice
    while let (Some((length, after)), true) = (rest.split_first_chunk::<4>(), chunks.len() < 2) {
        let Some((chunk, after)) = after.split_at_checked(u32::from_le_bytes(*length) as usize) else { return };
        chunks.push(unpack(chunk));
        rest = after;
    }
    // A file with one chunk only has no message
    let [Some(schema), Some(message)] = chunks.as_slice() else { return };
    let Ok(at) = u16::try_from(schema.len()) else { return };
    seeds.add("kiwi", &[&at.to_le_bytes(), schema.as_slice(), message].concat());
}

/// A chunk is zstd when it says so, raw deflate otherwise.
fn unpack(chunk: &[u8]) -> Option<Vec<u8>> {
    if chunk.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        // A frame that is damaged gives nothing
        let mut out = Vec::new();
        let mut decoder = ruzstd::decoding::StreamingDecoder::new(chunk).ok()?;
        std::io::Read::read_to_end(&mut decoder, &mut out).ok()?;
        return Some(out);
    }
    // Within the size of a seed, so a chunk cannot fill the memory
    miniz_oxide::inflate::decompress_to_vec_with_limit(chunk, MAX_SEED).ok()
}

/// What pages draw, the font programs and the character maps of a PDF.
fn pdf(bytes: &[u8], limits: &OpenLimits, seeds: &mut Seeds) {
    let Ok(file) = PdfDocument::open(bytes.into(), None, pdf_limits(limits)) else { return };
    let mut add = |target, object: &PdfObj| {
        if let Ok(PdfObj::Stream(stream)) = file.resolve(object) {
            // A stream with a damaged filter is no seed
            let _ = file.bytes(&stream).map(|bytes| seeds.add(target, &bytes));
        }
    };
    for number in file.object_numbers() {
        let Ok(object) = file.get(number) else { continue };
        // A form draws like a page does
        if let PdfObj::Stream(stream) = &object {
            if entry(&stream.dict, "Subtype").as_name() == Some("Form") {
                add("pdf_content", &object);
            }
            continue;
        }
        // A page names its contents, a font its program and its map
        let Some(dict) = object.as_dict() else { continue };
        add("pdf_content", entry(dict, "Contents"));
        ["FontFile", "FontFile2", "FontFile3", "ToUnicode"].iter().for_each(|key| add("pdf_fonts", entry(dict, key)));
        add("fonts", entry(dict, "FontFile2"));
    }
}

/// Every file below `folder`.
fn files(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    // Folders are followed
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() { found.extend(files(&path)?) } else { found.push(path) }
    }
    // The same order on every machine
    found.sort();
    Ok(found)
}

fn main() -> std::io::Result<()> {
    let [corpus, out] = [1, 2].map(|n| PathBuf::from(std::env::args_os().nth(n).unwrap_or_default()));
    // As the app reads them, so that the parts are the ones it sees
    let limits = limits_for(LimitsProfile::Desktop);
    let mut seeds = Seeds::default();
    // The fonts of the app are the corpus of the font reader
    for path in files(&corpus)?.into_iter().chain(files(Path::new("assets/fonts/files"))?) {
        let ending = path.extension().unwrap_or_default().to_string_lossy().into_owned();
        let Some(target) = target_of(&ending) else { continue };
        let bytes = fs::read(&path)?;
        seeds.add(target, &bytes);
        // The file again for the readers below its format
        if bytes.starts_with(b"PK") {
            seeds.add("zip", &bytes);
            package(&bytes, limits, &mut seeds);
        } else if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
            seeds.add("cfb", &bytes);
        } else if target == "pdf_syntax" {
            pdf(&bytes, &limits, &mut seeds);
        }
    }
    seeds.write(&out)
}
