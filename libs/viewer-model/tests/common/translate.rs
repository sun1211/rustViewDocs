//! The real catalogs behind the library's translate function.

use vd_kernel::i18n::{self, Param};
use vd_viewer_model::Arg;

/// `t()` of the app, for the library's `Translate`.
pub fn t(key: &str, params: &[(&str, Arg<'_>)]) -> String {
    // The two parameter types hold the same values
    // so each is mapped one to one
    let params: Vec<(&str, Param<'_>)> = params
        .iter()
        .map(|(n, v)| {
            (
                *n,
                match *v {
                    Arg::Int(i) => Param::Int(i),
                    Arg::Text(s) => Param::Text(s),
                },
            )
        })
        .collect();
    i18n::t(key, &params)
}
