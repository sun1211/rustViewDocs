//! `cargo xtask visual`: the app next to the pictures of v1.0 (README D8). The document must be the same, the chrome close.
// Ported: $SRC apps/desktop/e2e/lib/visual.mjs

use std::fmt::Write as _;
use std::path::Path;

/// The states, and the pictures of v1.0 below `src/<os>/`: each system has its own letters, so its own pictures.
pub const STATES: &str = "fixtures/visual/states.toml";
pub const BASELINES: &str = if cfg!(windows) {
    "fixtures/visual/src/windows"
} else if cfg!(target_os = "linux") {
    "fixtures/visual/src/linux"
} else {
    "fixtures/visual/src/darwin"
};
pub const THEMES: [&str; 2] = ["light", "dark"];

/// Colour distance from which a pixel of the document counts as changed (v1.0 `PIXEL_THRESHOLD`).
const DOCUMENT_DISTANCE: f64 = 0.12;
/// Share of the document that may change (v1.0 `MAX_DIFF_RATIO`), in percent.
pub const DOCUMENT_LIMIT: f64 = 0.4;
/// Difference of a colour channel from which a pixel of the chrome counts as changed: fonts are drawn by another program.
const CHROME_LEVELS: u8 = 16;
pub const CHROME_LIMIT: f64 = 3.0;

/// `[--state id] [--strict]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    /// Only this one.
    pub state: Option<String>,
    /// Over a limit is a failure.
    pub strict: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        // All states, and only recorded
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            // A misspelt flag must not run something else
            match arg.as_str() {
                "--state" => options.state = Some(args.next().ok_or("--state needs a name")?.clone()),
                "--strict" => options.strict = true,
                _ => return Err(format!("visual: unknown {arg}")),
            }
        }
        Ok(options)
    }
}

/// A state of the app that v1.0 has a picture of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub id: String,
    /// Of the content, in points.
    pub size: [u32; 2],
    /// `open <fixture>`, `notice <fixture>`, `home`, `click <test id>`, `press <key>` or `type <text>`, in this order after the start.
    pub steps: Vec<String>,
    /// Left, top, width and height of the document, in pixels; without it everything is chrome.
    pub document: Option<[u32; 4]>,
    /// The test id of a dialog, when the picture shows only that.
    pub element: Option<String>,
    /// A file with more bytes than this is asked about before it opens; without it the limits of the app hold.
    pub ask_above: Option<u64>,
}

impl State {
    /// The themes that v1.0 has a picture of: the paper colours were only taken in the light one.
    pub fn themes(&self, root: &Path) -> impl Iterator<Item = &'static str> {
        let folder = root.join(BASELINES);
        THEMES.into_iter().filter(move |theme| folder.join(format!("{}.{theme}.png", self.id)).is_file())
    }
}

/// Reads the states. Only what the file uses of TOML: tables `[[state]]` and values that are written as in JSON.
pub fn states(text: &str) -> Result<Vec<State>, String> {
    // Table by table
    let mut states: Vec<State> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if line == "[[state]]" {
            states.push(State::default());
            continue;
        }
        // Every other line belongs to the table above it
        let bad = || format!("{STATES}: {line}");
        let (key, value) = line.split_once('=').ok_or_else(bad)?;
        let state = states.last_mut().ok_or_else(bad)?;
        let value = serde_json::from_str::<serde_json::Value>(value.trim()).map_err(|_| bad())?;
        // An unknown key would be a rule that nobody follows
        let is_read = match key.trim() {
            "id" => value.as_str().map(|id| state.id = id.to_owned()),
            "size" => numbers(&value).map(|size| state.size = size),
            "document" => numbers(&value).map(|document| state.document = Some(document)),
            "ask_above" => value.as_u64().map(|bytes| state.ask_above = Some(bytes)),
            "element" => value.as_str().map(|id| state.element = Some(id.to_owned())),
            "steps" => words(&value).map(|steps| state.steps = steps),
            _ => None,
        };
        is_read.ok_or_else(bad)?;
    }
    Ok(states)
}

fn numbers<const N: usize>(value: &serde_json::Value) -> Option<[u32; N]> {
    let numbers = value.as_array()?.iter().map(|number| u32::try_from(number.as_u64()?).ok());
    // All of them, and as many as it needs
    numbers.collect::<Option<Vec<_>>>()?.try_into().ok()
}

fn words(value: &serde_json::Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(|word| word.as_str().map(str::to_owned)).collect()
}

/// Pixels as red, green, blue and alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// The part inside a rectangle of left, top, width and height, as far as the picture goes.
    #[must_use]
    pub fn part(&self, [left, top, width, height]: [u32; 4]) -> Self {
        let (right, bottom) = ((left + width).min(self.width), (top + height).min(self.height));
        let rows = (top..bottom).map(|y| y as usize * self.width as usize);
        // Four bytes for each pixel
        let row = |start: usize| (start + left as usize) * 4..(start + right as usize) * 4;
        let rgba = rows.filter_map(|start| self.rgba.get(row(start))).flatten().copied().collect();
        Self { width: right.saturating_sub(left), height: bottom.saturating_sub(top), rgba }
    }
}

pub fn read_png(path: &Path) -> Result<Picture, String> {
    let fail = |error: String| format!("{}: {error}", path.display());
    let file = std::fs::File::open(path).map_err(|error| fail(error.to_string()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    // Without alpha, with a palette or with 16 bits: always read as eight bits and expanded
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|error| fail(error.to_string()))?;
    let mut rgba = vec![0; reader.output_buffer_size().ok_or_else(|| fail("too large".to_owned()))?];
    let info = reader.next_frame(&mut rgba).map_err(|error| fail(error.to_string()))?;
    // Grey pictures are not made by a window
    if info.color_type != png::ColorType::Rgba {
        return Err(fail("no colours".to_owned()));
    }
    rgba.truncate(info.buffer_size());
    Ok(Picture { width: info.width, height: info.height, rgba })
}

pub fn write_png(path: &Path, picture: &Picture) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|error| error.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    // The bytes go through in one piece
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer.write_image_data(&picture.rgba).map_err(|error| error.to_string())
}

/// Changed pixels of one mask.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mask {
    pub changed: u64,
    pub all: u64,
}

impl Mask {
    #[must_use]
    pub fn percent(&self) -> f64 {
        // A mask without pixels has no changed ones
        self.changed as f64 * 100.0 / self.all.max(1) as f64
    }
}

/// Lightness and two colour axes of OKLab, the lightness with a toe, so that 1 is black against white.
fn oklab(colour: [u8; 4]) -> [f64; 3] {
    let [r, g, b] = [0, 1, 2].map(|channel| {
        // sRGB to linear light
        let value = f64::from(colour[channel]) / 255.0;
        if value <= 0.040_45 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    });
    // Cone responses, as the eye scales them
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    // The toe makes dark colours as far apart as they look
    let light = 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s;
    let (k1, k2) = (0.206, 0.03);
    let k3 = (1.0 + k1) / (1.0 + k2);
    let toe = k3 * light - k1;
    [
        0.5 * (toe + (toe * toe + 4.0 * k2 * k3 * light).sqrt()),
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

/// How far two colours are apart for the eye, from 0 to about 1: as `pixelmatch` 8 measures it, which v1.0 used. Unlike
/// there, a pixel that differs only by smoothing counts too, so this is never kinder.
fn distance(a: [u8; 4], b: [u8; 4]) -> f64 {
    let ([light, green, blue], [other_light, other_green, other_blue]) = (oklab(a), oklab(b));
    (light - other_light).abs() + (green - other_green).hypot(blue - other_blue)
}

/// The two masks and a picture of what changed: red in the document, orange in the chrome, on a pale copy of the app.
pub struct Compared {
    pub document: Mask,
    pub chrome: Mask,
    pub diff: Picture,
}

pub fn compare(before: &Picture, now: &Picture, document: Option<[u32; 4]>) -> Result<Compared, String> {
    if (before.width, before.height) != (now.width, now.height) {
        return Err(format!("{} x {}, v1.0 {} x {}", now.width, now.height, before.width, before.height));
    }
    let [left, top, width, height] = document.unwrap_or_default();
    let mut compared = Compared { document: Mask::default(), chrome: Mask::default(), diff: now.clone() };
    let pixels = before.rgba.as_chunks::<4>().0.iter().zip(now.rgba.as_chunks::<4>().0);
    for ((index, (a, b)), out) in pixels.enumerate().zip(compared.diff.rgba.as_chunks_mut::<4>().0) {
        let (x, y) = (index as u32 % now.width, index as u32 / now.width);
        // Each mask has a rule of its own
        let is_document = (left..left + width).contains(&x) && (top..top + height).contains(&y);
        let (mask, is_changed, colour) = if is_document {
            (&mut compared.document, a != b && distance(*a, *b) > DOCUMENT_DISTANCE, [220, 0, 0, 255])
        } else {
            let levels = (0..3).map(|channel| a[channel].abs_diff(b[channel])).max().unwrap_or(0);
            (&mut compared.chrome, levels > CHROME_LEVELS, [255, 140, 0, 255])
        };
        // Counted, and marked in the copy
        mask.all += 1;
        mask.changed += u64::from(is_changed);
        // Halfway to white, so that the marks stand out
        *out = if is_changed { colour } else { b.map(|channel| channel / 2 + 127) };
    }
    Ok(compared)
}

/// What is over its limit.
#[must_use]
pub fn over(compared: &Compared) -> Vec<&'static str> {
    let document = (compared.document.percent() > DOCUMENT_LIMIT).then_some("document");
    let chrome = (compared.chrome.percent() > CHROME_LIMIT).then_some("chrome");
    document.into_iter().chain(chrome).collect()
}

/// Compares one picture, writes the difference beside it, and answers with its line and what is over.
pub fn check(root: &Path, folder: &Path, state: &State, theme: &str) -> Result<(String, Vec<&'static str>), String> {
    let name = format!("{}.{theme}", state.id);
    let before = read_png(&root.join(BASELINES).join(format!("{name}.png")))?;
    let now = read_png(&folder.join(format!("{name}.png")))?;
    // The sheet shows all three
    let compared = compare(&before, &now, state.document).map_err(|error| format!("{name}: {error}"))?;
    write_png(&folder.join(format!("{name}.src.png")), &before)?;
    write_png(&folder.join(format!("{name}.diff.png")), &compared.diff)?;
    let part = |mask: &Mask, limit: f64| format!("{:.3} % of {} pixels (limit {limit} %)", mask.percent(), mask.all);
    let (document, chrome) = (part(&compared.document, DOCUMENT_LIMIT), part(&compared.chrome, CHROME_LIMIT));
    let over = over(&compared);
    // Both numbers always, also when a state has no document
    let state = if over.is_empty() { "ok".to_owned() } else { format!("OVER in {}", over.join(" and ")) };
    Ok((format!("{name}: document {document}, chrome {chrome}: {state}"), over))
}

/// The sheet for a person: v1.0, the app and the difference, side by side.
#[must_use]
pub fn sheet(lines: &[String]) -> String {
    // Three pictures in a row
    let mut out = "<!doctype html><meta charset=\"utf-8\"><title>ViewDocs visual check</title>\
        <style>body{font:14px/20px sans-serif}img{width:33%}</style><h1>v1.0 | Rust | difference</h1>\n"
        .to_owned();
    for line in lines {
        // The name of the pictures is what is before the colon
        let name = line.split(':').next().unwrap_or_default();
        let _ = writeln!(
            out,
            "<h2>{line}</h2><img src=\"{name}.src.png\"><img src=\"{name}.png\"><img src=\"{name}.diff.png\">"
        );
    }
    out
}
