//! Bidirectional text (UAX #9) for right-to-left scripts, reduced to what documents need (`$SRC` `fonts/bidi.ts`):
//! no explicit embeddings or isolates (Word marks direction with properties), no bracket pairs, and a compact table
//! of the scripts and symbols documents use.

use super::tables::{LEFT_TO_RIGHT, NONSPACING_MARK, SPACING_MARK};

/// Bidi classes; boundary-neutral and the explicit classes fold into [`Class::On`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    L,
    R,
    Al,
    En,
    Es,
    Et,
    An,
    Cs,
    Nsm,
    B,
    S,
    Ws,
    On,
}

use Class::{Al, An, B, Cs, En, Es, Et, L, Nsm, On, R, S, Ws};

/// Code point ranges per class, checked in order: earlier ranges win.
#[rustfmt::skip]
const RANGES: &[(u32, u32, Class)] = &[
    (0x09, 0x09, S), (0x0a, 0x0a, B), (0x0b, 0x0b, S), (0x0c, 0x0c, Ws), (0x0d, 0x0d, B), (0x1c, 0x1e, B), (0x1f, 0x1f, S), (0x20, 0x20, Ws),
    (0x23, 0x25, Et), (0x2b, 0x2b, Es), (0x2c, 0x2c, Cs), (0x2d, 0x2d, Es), (0x2e, 0x2f, Cs), (0x30, 0x39, En), (0x3a, 0x3a, Cs),
    (0x85, 0x85, B), (0xa0, 0xa0, Cs), (0xa2, 0xa5, Et), (0xb0, 0xb1, Et), (0xb2, 0xb3, En), (0xb9, 0xb9, En),
    (0x0600, 0x0605, An), (0x0609, 0x060a, Et), (0x060c, 0x060c, Cs), (0x0660, 0x0669, An), (0x066a, 0x066a, Et), (0x066b, 0x066c, An),
    (0x06dd, 0x06dd, An), (0x06f0, 0x06f9, En), (0x08e2, 0x08e2, An),
    (0x0590, 0x05ff, R), (0x07c0, 0x085f, R), (0x0600, 0x07bf, Al), (0x0860, 0x08ff, Al),
    (0x0e3f, 0x0e3f, Et), (0x2000, 0x200a, Ws), (0x200e, 0x200e, L), (0x200f, 0x200f, R), (0x2028, 0x2028, Ws), (0x2029, 0x2029, B),
    (0x202f, 0x202f, Cs), (0x2030, 0x2034, Et), (0x2044, 0x2044, Cs), (0x205f, 0x205f, Ws), (0x2070, 0x2070, En), (0x2074, 0x2079, En),
    (0x207a, 0x207b, Es), (0x2080, 0x2089, En), (0x208a, 0x208b, Es), (0x20a0, 0x20cf, Et), (0x212e, 0x212e, Et), (0x2212, 0x2212, Es),
    (0x2213, 0x2213, Et), (0x3000, 0x3000, Ws), (0xfb1d, 0xfb4f, R), (0xfb50, 0xfdff, Al), (0xfe50, 0xfe50, Cs), (0xfe52, 0xfe52, Cs),
    (0xfe55, 0xfe55, Cs), (0xfe5f, 0xfe5f, Et), (0xfe62, 0xfe63, Es), (0xfe69, 0xfe6a, Et), (0xfe70, 0xfeff, Al), (0xff03, 0xff05, Et),
    (0xff0b, 0xff0b, Es), (0xff0c, 0xff0c, Cs), (0xff0d, 0xff0d, Es), (0xff0e, 0xff0f, Cs), (0xff10, 0xff19, En), (0xff1a, 0xff1a, Cs),
    (0xffe0, 0xffe1, Et), (0xffe5, 0xffe6, Et), (0x10800, 0x10fff, R), (0x1e800, 0x1edff, R), (0x1ee00, 0x1eeff, Al), (0x1ef00, 0x1efff, R),
];

/// Whether a sorted table of inclusive ranges holds the code point.
fn within(table: &[(u32, u32)], cp: u32) -> bool {
    // The first range that does not end before it
    table.get(table.partition_point(|&(_, end)| end < cp)).is_some_and(|&(start, _)| start <= cp)
}

/// The bidi class of one character.
#[must_use]
pub fn bidi_class(c: char) -> Class {
    let cp = u32::from(c);
    // Marks first: they occur inside the right-to-left blocks too
    if within(NONSPACING_MARK, cp) {
        return Nsm;
    }
    // Then the compact table, in its order
    if let Some(&(_, _, class)) = RANGES.iter().find(|&&(from, to, _)| (from..=to).contains(&cp)) {
        return class;
    }
    if within(LEFT_TO_RIGHT, cp) { L } else { On }
}

/// Whether the text holds a right-to-left character or an Arabic number: only then does a line need reordering.
#[must_use]
pub fn needs_bidi(text: &str) -> bool {
    // Nothing below the Hebrew block is ever right-to-left
    text.chars().any(|c| u32::from(c) >= 0x0590 && matches!(bidi_class(c), R | Al | An))
}

/// The strong direction a type counts as around neutrals: numbers count as right-to-left.
fn direction(class: Class) -> Option<Class> {
    // Everything else is neutral
    match class {
        L => Some(L),
        R | En | An => Some(R),
        _ => None,
    }
}

/// Weak types W1 to W7, in place; `e` is the type at the start of the sequence.
fn resolve_weak(t: &mut [Class], e: Class) {
    // W1: a mark takes the type of what it follows
    let mut previous = e;
    for c in t.iter_mut() {
        if *c == Nsm {
            *c = previous;
        }
        previous = *c;
    }
    // W2: European digits after Arabic letters are Arabic numbers; W3: Arabic letters are right-to-left
    let mut strong = e;
    for c in t.iter_mut() {
        if matches!(*c, L | R | Al) {
            strong = *c;
        } else if *c == En && strong == Al {
            *c = An;
        }
    }
    // W3 itself
    t.iter_mut().filter(|c| **c == Al).for_each(|c| *c = R);
    // W4: one separator between two numbers of the same kind joins them
    for i in 1..t.len().saturating_sub(1) {
        let (Some(&a), Some(&middle), Some(&b)) = (t.get(i.wrapping_sub(1)), t.get(i), t.get(i.saturating_add(1)))
        else {
            continue;
        };
        let joined = match middle {
            Es if a == En && b == En => Some(En),
            Cs if a == b && matches!(a, En | An) => Some(a),
            _ => None,
        };
        if let (Some(class), Some(to)) = (joined, t.get_mut(i)) {
            *to = class;
        }
    }
    resolve_terminators(t, e);
}

/// W5 to W7.
fn resolve_terminators(t: &mut [Class], e: Class) {
    // W5: a run of terminators next to a European number becomes part of it
    let mut i = 0;
    while i < t.len() {
        if t.get(i) != Some(&Et) {
            i = i.saturating_add(1);
            continue;
        }
        let end = i.saturating_add(t.iter().skip(i).take_while(|&&c| c == Et).count());
        let beside = (i > 0 && t.get(i.wrapping_sub(1)) == Some(&En)) || t.get(end) == Some(&En);
        if beside {
            t.iter_mut().take(end).skip(i).for_each(|c| *c = En);
        }
        i = end;
    }
    // W6: other separators and terminators are neutral
    t.iter_mut().filter(|c| matches!(**c, Es | Et | Cs)).for_each(|c| *c = On);
    // W7: European numbers after left-to-right text are left-to-right
    let mut strong = e;
    for c in t.iter_mut() {
        if matches!(*c, L | R) {
            strong = *c;
        } else if *c == En && strong == L {
            *c = L;
        }
    }
}

/// Resolved levels of one line at paragraph level `para` (0 or 1): weak types, neutrals (N1, N2), implicit levels
/// (I1, I2) and the reset of trailing whitespace (L1).
#[must_use]
pub fn bidi_levels(classes: &[Class], para: u8) -> Vec<u8> {
    let e = if para == 0 { L } else { R };
    let mut t = classes.to_vec();
    // Weak types first: the later rules read their results
    resolve_weak(&mut t, e);
    // N1, N2: neutrals between two strong types of one direction take it, else the paragraph direction
    let mut i = 0;
    while i < t.len() {
        if t.get(i).copied().and_then(direction).is_some() {
            i = i.saturating_add(1);
            continue;
        }
        let end = i.saturating_add(t.iter().skip(i).take_while(|&&c| direction(c).is_none()).count());
        // The ends of the line count as the paragraph direction
        let before = i.checked_sub(1).and_then(|at| t.get(at)).copied().and_then(direction).unwrap_or(e);
        let after = t.get(end).copied().and_then(direction).unwrap_or(e);
        let fill = if before == after { before } else { e };
        t.iter_mut().take(end).skip(i).for_each(|c| *c = fill);
        i = end;
    }
    // I1, I2: right-to-left text and numbers raise the level
    let mut levels: Vec<u8> = t
        .iter()
        .map(|&c| match (para == 0, c) {
            (true, R) => 1,
            (true, An | En) => 2,
            (true, _) => 0,
            (false, L | En | An) => 2,
            (false, _) => 1,
        })
        .collect();
    // L1: separators, and whitespace before them or at the end of the line, return to the paragraph level
    let mut trailing = true;
    for (level, &class) in levels.iter_mut().zip(classes).rev() {
        if matches!(class, S | B) {
            *level = para;
            trailing = true;
        } else if trailing && class == Ws {
            *level = para;
        } else {
            trailing = false;
        }
    }
    levels
}

/// L2: the logical indices in visual order, reversing every run from the highest level down to the lowest odd one.
#[must_use]
pub fn visual_order(levels: &[u8]) -> Vec<usize> {
    // Start from logical order
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let max = levels.iter().copied().max().unwrap_or(0);
    // Without an odd level nothing is reversed
    let Some(min_odd) = levels.iter().copied().filter(|l| l % 2 == 1).min() else { return order };
    for level in (min_odd.max(1)..=max).rev() {
        let at_or_above = |&i: &usize| levels.get(i).is_some_and(|&l| l >= level);
        for run in order.chunk_by_mut(|a, b| at_or_above(a) == at_or_above(b)) {
            if run.first().is_some_and(at_or_above) {
                run.reverse();
            }
        }
    }
    order
}

/// The mirrored form of a character drawn right-to-left (L4, the common pairs).
fn mirrored(c: char) -> char {
    // The common pairs of BidiMirroring.txt
    const PAIRS: [(char, char); 11] = [
        ('(', ')'),
        ('[', ']'),
        ('{', '}'),
        ('<', '>'),
        ('«', '»'),
        ('‹', '›'),
        ('⟨', '⟩'),
        ('≤', '≥'),
        ('⁅', '⁆'),
        ('⌈', '⌉'),
        ('⌊', '⌋'),
    ];
    // Either side of a pair gives the other
    let other = PAIRS.iter().find_map(|&(a, b)| match c {
        _ if c == a => Some(b),
        _ if c == b => Some(a),
        _ => None,
    });
    // Anything else is drawn as it is
    other.unwrap_or(c)
}

/// A right-to-left run in drawing order: clusters (a base and its marks) reversed, mirrored characters swapped. A
/// cluster is mirrored only when it is one character.
#[must_use]
pub fn reverse_run(text: &str) -> String {
    let is_mark = |c: char| within(NONSPACING_MARK, u32::from(c)) || within(SPACING_MARK, u32::from(c));
    let mut clusters: Vec<String> = Vec::new();
    // A mark joins the cluster before it, so the reversed string still draws it on the right letter
    for c in text.chars() {
        match clusters.last_mut() {
            Some(last) if is_mark(c) => last.push(c),
            _ => clusters.push(c.to_string()),
        }
    }
    // Clusters are drawn last first
    clusters
        .iter()
        .rev()
        .map(|cluster| {
            // A base with marks keeps its own form, as `$SRC` looks up the whole cluster
            let mut chars = cluster.chars();
            match (chars.next(), chars.next()) {
                (Some(only), None) => mirrored(only).to_string(),
                _ => cluster.clone(),
            }
        })
        .collect()
}
