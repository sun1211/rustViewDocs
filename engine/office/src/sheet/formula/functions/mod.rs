//! The worksheet functions (`$SRC` `sheet/formula/functions.ts`): the common ones, in the order of `$SRC`'s table.
//! Each takes its arguments unevaluated, so that `IF` and `IFERROR` evaluate only what they need.

mod args;
mod dates;
mod logic;
mod lookup;
mod math;
mod stats;
mod text;

use args::{Args, Res};

use super::eval::Ctx;

/// A worksheet function.
pub type Fun = fn(Args<'_>, &Ctx<'_>) -> Res;

/// The function of that name, in capitals.
#[must_use]
pub fn find(name: &str) -> Option<Fun> {
    // One table per group
    math::find(name)
        .or_else(|| stats::find(name))
        .or_else(|| logic::find(name))
        .or_else(|| text::find(name))
        .or_else(|| lookup::find(name))
        .or_else(|| dates::find(name))
}
