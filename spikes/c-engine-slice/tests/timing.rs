//! Card P0-04: the Rust time per scene is at most `$SRC`'s in Node on the same machine (median of 10). Run with
//! `--release`. `VIEWDOCS_SRC` names the v1.0 worktree (default: `../viewDocs-src` beside the repository).

use spike_c::{font::FontDb, math::Source, render};
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

#[test]
fn rust_draws_each_scene_at_least_as_fast_as_src() {
    if cfg!(debug_assertions) {
        panic!("timing needs --release");
    }
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo");
    let src = std::env::var_os("VIEWDOCS_SRC").map_or_else(|| repo.join("../viewDocs-src"), PathBuf::from);
    let out = Command::new("npx")
        .args(["vite-node", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/time.mjs"), "--", "/x"])
        .current_dir(&src)
        .env("VIEWDOCS_SRC", &src)
        .output()
        .expect("npx");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout
        .lines()
        .find(|l| l.starts_with('{'))
        .unwrap_or_else(|| panic!("no timing: {}", String::from_utf8_lossy(&out.stderr)));
    let node: serde_json::Value = serde_json::from_str(line).expect("json");

    let fonts = FontDb::from_pack(&repo.join("packages/fonts")).expect("font pack");
    let mut slower = Vec::new();
    println!("{:<10} {:>9} {:>13} {:>13}", "scene", "rust ms", "node cold ms", "node warm ms");
    for name in ["text", "path", "shadow"] {
        let bytes = std::fs::read(repo.join(format!("fixtures/oracle/scenes/{name}.json"))).expect("scene");
        let scene: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        for scale in [1u32, 2] {
            let mut times: Vec<f64> = (0..10)
                .map(|_| {
                    let start = Instant::now();
                    let bitmap = render(&scene, f64::from(scale), &fonts, Source::Libm).expect("drawn");
                    let ms = start.elapsed().as_secs_f64() * 1000.0;
                    std::hint::black_box(bitmap.rgba);
                    ms
                })
                .collect();
            times.sort_by(f64::total_cmp);
            let rust = (times[4] + times[5]) / 2.0;
            let key = format!("{name}@{scale}");
            let (cold, warm) = (node[&key]["cold"].as_f64().expect("cold"), node[&key]["warm"].as_f64().expect("warm"));
            println!("{key:<10} {rust:>9.3} {cold:>13.3} {warm:>13.3}");
            // The warmed-up figure is the stricter bound
            if rust > warm {
                slower.push(format!("{key}: {rust:.3} > {warm:.3} ms"));
            }
        }
    }
    assert!(slower.is_empty(), "slower than $SRC: {slower:?}");
}
