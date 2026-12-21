//! Compares `std` and `libm` with the V8 results `v8/collect.mjs` recorded: `maths <dir>`.

use spike_c::math::{Source, hypot};

fn main() -> std::io::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "../../target/vd/P0-04/maths".into()));
    println!("{:<6} {:>8} {:>10} {:>10}  note", "fn", "args", "std≠V8", "libm≠V8");
    for name in ["sin", "cos", "tan", "atan2", "exp", "log", "pow", "hypot"] {
        let bytes = std::fs::read(dir.join(format!("{name}.f64")))?;
        let (mut n, mut std_bad, mut libm_bad, mut own_bad) = (0u32, 0u32, 0u32, 0u32);
        for t in bytes.as_chunks::<24>().0 {
            let v = |i: usize| f64::from_le_bytes(std::array::from_fn(|k| t[i * 8 + k]));
            let (x, y, js) = (v(0), v(1), v(2));
            let apply = |s: Source| match name {
                "sin" => s.sin(x),
                "cos" => s.cos(x),
                "tan" => s.tan(x),
                "atan2" => s.atan2(x, y),
                "exp" => s.exp(x),
                "log" => s.ln(x),
                "pow" => s.pow(x, y),
                _ => {
                    if s == Source::Std {
                        x.hypot(y)
                    } else {
                        libm::hypot(x, y)
                    }
                }
            };
            // Any NaN equals any NaN; everything else is compared bit for bit
            let same = |a: f64| a.to_bits() == js.to_bits() || (a.is_nan() && js.is_nan());
            n += 1;
            std_bad += u32::from(!same(apply(Source::Std)));
            libm_bad += u32::from(!same(apply(Source::Libm)));
            if name == "hypot" {
                own_bad += u32::from(!same(hypot(x, y)));
            }
        }
        let note =
            if name == "hypot" { format!("V8 algorithm (math::hypot): {own_bad} differ") } else { String::new() };
        println!("{name:<6} {n:>8} {std_bad:>10} {libm_bad:>10}  {note}");
    }
    Ok(())
}
