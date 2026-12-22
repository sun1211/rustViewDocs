//! Coordinate spaces (`$SRC` `domain/units.ts`): page space in points, device pixels, and CSS pixels at 96 dpi for
//! sheet geometry. One type per space, so values of different spaces cannot be mixed.

use serde::{Deserialize, Serialize};

/// Points per inch.
pub const PT_PER_INCH: f64 = 72.0;
/// CSS pixels per inch.
pub const CSS_PER_INCH: f64 = 96.0;

macro_rules! unit {
    ($(#[$doc:meta])* $name:ident { $($field:ident),+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct $name { $(pub $field: f64),+ }
    };
}

unit!(
    /// A point in page or slide space, in points (1/72 inch).
    PointPt { x, y }
);
unit!(
    /// A size in points.
    SizePt { w, h }
);
unit!(
    /// A rectangle in points, origin top-left.
    RectPt { x, y, w, h }
);
unit!(
    /// A point in device pixels.
    PointPx { x, y }
);
unit!(
    /// A size in device pixels.
    SizePx { w, h }
);
unit!(
    /// A rectangle in device pixels.
    RectPx { x, y, w, h }
);
unit!(
    /// A point in CSS pixels (sheet space).
    PointCss { x, y }
);
unit!(
    /// A rectangle in CSS pixels (sheet space).
    RectCss { x, y, w, h }
);
