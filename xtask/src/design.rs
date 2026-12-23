//! `cargo xtask design`: `target/design/sheet.html` shows every component of `ui-kit` next to the same component of the
//! design file, light and dark. It is for a person to look at; nothing is judged here.

use std::fmt::Write as _;
use std::path::Path;

/// The design file, from the root.
pub const SOURCE: &str = "docs/design/viewdocs-design-system.html";

/// The ending of a picture in the light theme; its name is the component before it.
const LIGHT: &str = "-light.png";

/// Runs last in the copy of the design: only the component named after `#` stays, in the theme named after `/`.
const ONLY_ONE: &str = r"<style>.stage{border:0!important;margin:0!important;padding:0!important}</style><script>
window.addEventListener('load', function () {
  setTimeout(function () {
    var parts = location.hash.slice(1).split('/');
    document.documentElement.setAttribute('data-theme', parts[1]);
    document.body.replaceChildren(document.getElementById('m-' + parts[0]));
  }, 200);
});
</script>";

/// The head of the sheet. The left column is a live part of the design, the right one a picture of the app.
const HEAD: &str = "<!doctype html><meta charset=\"utf-8\"><title>ViewDocs design sheet</title><style>
body{font:14px/20px sans-serif;margin:16px;background:#fff;color:#111}
table{border-collapse:collapse}td,th{border:1px solid #bbb;padding:8px;vertical-align:top;text-align:left}
iframe{border:0;width:900px}img{display:block}
</style><h1>Design file | Rust</h1><table><tr><th>Component</th><th>Design file</th><th>Rust</th></tr>
";

/// The components that have a picture, in the order of their names.
pub fn components(files: &[String]) -> Vec<&str> {
    let mut names: Vec<&str> = files.iter().filter_map(|file| file.strip_suffix(LIGHT)).collect();
    names.sort_unstable();
    names
}

/// A copy of the design file that can show one component alone.
pub fn single_view(design: &str) -> String {
    // After everything else, so the examples are there when it runs
    format!("{design}\n{ONLY_ONE}")
}

/// One row: name and theme, the design, the picture. The frame is as high as the picture.
fn row(out: &mut String, name: &str, theme: &str, height: u32, designed: bool) {
    // A live part of the design, or the words that it has none
    let left = if designed {
        format!("<iframe src=\"design.html#{name}/{theme}\" style=\"height:{height}px\"></iframe>")
    } else {
        "not in the design file".to_owned()
    };
    // Writing into a string cannot fail
    let _ =
        writeln!(out, "<tr><td>{name}<br>{theme}</td><td>{left}</td><td><img src=\"{name}-{theme}.png\"></td></tr>");
}

/// The sheet. `height` tells how high the picture of a component is.
pub fn sheet(design: &str, names: &[&str], height: impl Fn(&str) -> u32) -> String {
    let mut out = HEAD.to_owned();
    for name in names {
        // The parts that the app has and the design lacks get a row as well
        let designed = design.contains(&format!("id=\"m-{name}\""));
        for theme in ["light", "dark"] {
            row(&mut out, name, theme, height(name), designed);
        }
    }
    // The file ends with the table
    out.push_str("</table>\n");
    out
}

/// The height in the head of a PNG file.
pub fn png_height(bytes: &[u8]) -> Option<u32> {
    // Eight bytes of signature, length and type of the first part, then width and height
    let height = bytes.get(20..24)?.try_into().ok()?;
    Some(u32::from_be_bytes(height))
}

/// Writes the sheet for the pictures in `folder`. Answers how many components it has.
pub fn write(root: &Path, folder: &Path) -> std::io::Result<usize> {
    let design = std::fs::read_to_string(root.join(SOURCE))?;
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        files.push(entry?.file_name().to_string_lossy().into_owned());
    }
    // A picture that cannot be read shows as a broken image in its row
    let names = components(&files);
    let height =
        |name: &str| std::fs::read(folder.join(format!("{name}{LIGHT}"))).ok().and_then(|png| png_height(&png));
    // Both files refer to each other by name
    std::fs::write(folder.join("design.html"), single_view(&design))?;
    std::fs::write(folder.join("sheet.html"), sheet(&design, &names, |name| height(name).unwrap_or_default()))?;
    Ok(names.len())
}
