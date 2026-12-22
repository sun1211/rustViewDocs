//! Windows Metafile (WMF) and Enhanced Metafile (EMF) pictures as filled and stroked paths, bitmaps and text runs
//! in a frame with y down (`$SRC` `image/metafile.ts`). Records outside the supported set are skipped. Every read is
//! bounds-checked and every count capped: hostile input gives a shorter picture or `None`.

mod bytes;
mod canvas;
mod dib;
mod emf;
mod picture;
mod shapes;
mod wmf;

pub use picture::{
    MetaItem, MetaPicture, TextAlign, TextRun, VerticalAlign, is_metafile, metafile_items, parse_metafile,
};
