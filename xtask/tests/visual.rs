//! `cargo xtask visual`: which pixels count as changed, and where.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use xtask::visual::{
    BASELINES, Options, Picture, STATES, State, check, compare, over, read_png, sheet, states, write_png,
};

/// A white picture with a block of another colour.
fn picture(block: [u32; 4], colour: [u8; 4]) -> Picture {
    // White, but for the block
    let [left, top, width, height] = block;
    let pixel = |index: u32| {
        let (x, y) = (index % 100, index / 100);
        let is_in = (left..left + width).contains(&x) && (top..top + height).contains(&y);
        if is_in { colour } else { [255; 4] }
    };
    // Row by row, 100 by 100
    Picture { width: 100, height: 100, rgba: (0..10_000).flat_map(pixel).collect() }
}

const NONE: [u32; 4] = [0; 4];
/// The left half.
const DOCUMENT: Option<[u32; 4]> = Some([0, 0, 50, 100]);

#[test]
fn visual_one_changed_block_over_the_limit_fails_the_document_mask() {
    let white = picture(NONE, [0; 4]);
    // 20 of 5,000 pixels are 0.4 %, 21 are more
    let at_limit = compare(&white, &picture([10, 10, 20, 1], [0, 0, 0, 255]), DOCUMENT).unwrap();
    assert_eq!((at_limit.document.changed, at_limit.document.all, over(&at_limit)), (20, 5_000, vec![]));
    let above = compare(&white, &picture([10, 10, 21, 1], [0, 0, 0, 255]), DOCUMENT).unwrap();
    assert_eq!((above.document.changed, over(&above)), (21, vec!["document"]));
    // The mark is where the change is
    let mark = above.diff.rgba.as_chunks::<4>().0[1010];
    assert_eq!(mark, [220, 0, 0, 255]);
}

#[test]
fn visual_the_chrome_has_a_limit_of_its_own() {
    let white = picture(NONE, [0; 4]);
    let right = |width, colour| compare(&white, &picture([50, 0, width, 50], colour), DOCUMENT).unwrap();
    // 150 of 5,000 pixels are 3 %
    assert_eq!(over(&right(3, [0, 0, 0, 255])), Vec::<&str>::new());
    assert_eq!(over(&right(4, [0, 0, 0, 255])), ["chrome"]);
    // 16 levels are font smoothing, 17 are not
    assert_eq!(right(4, [239, 255, 255, 255]).chrome.changed, 0);
    assert_eq!(right(4, [238, 255, 255, 255]).chrome.changed, 200);
}

#[test]
fn visual_a_colour_of_the_document_is_measured_as_v1_did() {
    // One pixel of each colour
    let changed = |a: [u8; 4], b: [u8; 4]| {
        let whole = Some([0, 0, 100, 100]);
        compare(&picture([0, 0, 1, 1], a), &picture([0, 0, 1, 1], b), whole).unwrap().document.changed == 1
    };
    // The answers of `pixelmatch` 8 with threshold 0.12 for these pairs
    let pairs = [
        ([0, 0, 0, 255], [32, 32, 32, 255], true),
        ([0, 0, 0, 255], [48, 48, 48, 255], true),
        ([255, 255, 255, 255], [225, 225, 225, 255], false),
        ([255, 255, 255, 255], [215, 215, 215, 255], true),
        ([200, 0, 0, 255], [160, 0, 0, 255], true),
        ([128, 128, 128, 255], [128, 160, 128, 255], true),
        ([128, 128, 128, 255], [128, 180, 128, 255], true),
        ([0, 0, 255, 255], [0, 60, 255, 255], false),
    ];
    // Greys, dark and light, and single channels
    for (a, b, expected) in pairs {
        assert_eq!(changed(a, b), expected, "{a:?} {b:?}");
    }
}

#[test]
fn visual_another_size_is_an_error_and_not_a_change() {
    let small = Picture { width: 50, height: 200, ..picture(NONE, [0; 4]) };
    assert_eq!(compare(&picture(NONE, [0; 4]), &small, None).err().unwrap(), "50 x 200, v1.0 100 x 100");
}

#[test]
fn visual_the_states_are_read_and_have_their_pictures() {
    let text = "# note\n[[state]]\nid = \"a\"\nsize = [1280, 800]\nsteps = [\"open report\", \"home\"]\ndocument = [1, 2, 3, 4]\nelement = \"b\"\nask_above = 5\n";
    let expected = State {
        id: "a".to_owned(),
        size: [1280, 800],
        steps: vec!["open report".to_owned(), "home".to_owned()],
        document: Some([1, 2, 3, 4]),
        element: Some("b".to_owned()),
        ask_above: Some(5),
    };
    assert_eq!(states(text).unwrap(), [expected]);
    // A slip is found, not left out
    for bad in ["id = \"a\"", "[[state]]\nsize = [1]", "[[state]]\nmask = 1", "[[state]]\nid"] {
        assert!(states(bad).is_err(), "{bad}");
    }
    // The real file: every state has a picture, in its size
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let real = states(&std::fs::read_to_string(root.join(STATES)).unwrap()).unwrap();
    assert!(real.iter().any(|state| state.id == "home-empty"));
    assert!(real.iter().all(|state| state.themes(root).next() == Some("light")));
    for (state, theme) in real.iter().flat_map(|state| state.themes(root).map(move |theme| (state, theme))) {
        let picture = read_png(&root.join(BASELINES).join(format!("{}.{theme}.png", state.id))).unwrap();
        // A dialog is smaller than its window
        let is_right = match state.element {
            Some(_) => picture.width < state.size[0] && picture.height < state.size[1],
            None => [picture.width, picture.height] == state.size,
        };
        assert!(is_right, "{}: {} x {}", state.id, picture.width, picture.height);
    }
    // Both themes, but for the paper colours
    let count = |id: &str| real.iter().find(|state| state.id == id).unwrap().themes(root).count();
    assert_eq!((count("word-continuous"), count("word-paper-dark")), (2, 1));
    // All of v1.0
    assert_eq!(std::fs::read_dir(root.join(BASELINES)).unwrap().count(), 85);
}

#[test]
fn visual_a_check_writes_what_the_sheet_shows_and_says_both_numbers() {
    // A root of its own, laid out like the workspace
    let root = std::env::temp_dir().join(format!("viewdocs-visual-{}", std::process::id()));
    let folder = root.join("out");
    std::fs::create_dir_all(root.join(BASELINES)).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    // One picture of v1.0 and one of the app
    write_png(&root.join(BASELINES).join("a.light.png"), &picture(NONE, [0; 4])).unwrap();
    write_png(&folder.join("a.light.png"), &picture([0, 0, 10, 10], [0, 0, 0, 255])).unwrap();
    let state = State { id: "a".to_owned(), document: DOCUMENT, ..State::default() };
    let (line, over) = check(&root, &folder, &state, "light").unwrap();
    let written = ["a.light.src.png", "a.light.diff.png"].map(|name| folder.join(name).exists());
    std::fs::remove_dir_all(&root).unwrap();
    // Two per cent of the document, nothing elsewhere
    assert_eq!(
        line,
        "a.light: document 2.000 % of 5000 pixels (limit 0.4 %), chrome 0.000 % of 5000 pixels (limit 3 %): OVER in document"
    );
    assert_eq!((over, written), (vec!["document"], [true, true]));
    let sheet = sheet(&[line]);
    assert!(sheet.contains("<img src=\"a.light.src.png\"><img src=\"a.light.png\"><img src=\"a.light.diff.png\">"));
}

#[test]
fn visual_takes_one_state_or_all() {
    let parse = |line: &str| Options::parse(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>());
    assert_eq!(parse("").unwrap(), Options::default());
    // One state, judged
    let one = Options { state: Some("a".to_owned()), strict: true };
    assert_eq!(parse("--state a --strict").unwrap(), one);
    assert!(parse("--state").is_err() && parse("home-empty").is_err());
}

#[test]
fn visual_a_part_of_a_picture_has_the_pixels_of_its_place() {
    // Each pixel names its column and row
    let pixels = (0..3u8).flat_map(|y| (0..4u8).flat_map(move |x| [x, y, 0, 255]));
    let whole = Picture { width: 4, height: 3, rgba: pixels.collect() };
    let part = whole.part([1, 1, 2, 1]);
    assert_eq!((part.width, part.height, part.rgba), (2, 1, vec![1, 1, 0, 255, 2, 1, 0, 255]));
    // Beyond the edge there is nothing
    let corner = whole.part([3, 2, 5, 5]);
    assert_eq!((corner.width, corner.height, corner.rgba), (1, 1, vec![3, 2, 0, 255]));
}
