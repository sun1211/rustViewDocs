//! One byte budget for every picture kept while drawing: decoded pictures, their reduced copies and the pictures of
//! PDF pages (`$SRC` `image/picture-cache.ts`). Anything evicted is made again when needed, with the same pixels.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use vd_contracts::Bitmap;
use vd_doc_rules::lru::LruCache;

/// The bytes a picture was made from. The cache holds them while it holds anything made from them, so their address
/// cannot come to mean another picture.
pub type Owner = Arc<[u8]>;

/// The keys one document stored.
pub type Scope = HashSet<String>;

fn size_of(entry: &(Owner, Bitmap)) -> u64 {
    // Pixels are where the memory is
    u64::try_from(entry.1.rgba.len()).unwrap_or(u64::MAX)
}

/// A byte-budgeted least-recently-used cache of pictures, keyed by the bytes a picture was made from and a tag.
pub struct PictureCache {
    lru: LruCache<(Owner, Bitmap)>,
    /// Makes that gave nothing, so an undecodable picture is not tried on every draw.
    failed: HashMap<String, Owner>,
}

fn key(owner: &Owner, tag: &str) -> String {
    format!("{:p}+{}:{tag}", Arc::as_ptr(owner).cast::<u8>(), owner.len())
}

impl PictureCache {
    #[must_use]
    pub fn new(max_bytes: u64) -> Self {
        Self { lru: LruCache::new(max_bytes, size_of), failed: HashMap::new() }
    }

    /// The picture kept from `owner` under `tag`; a hit counts as a use.
    pub fn peek(&mut self, owner: &Owner, tag: &str) -> Option<Bitmap> {
        self.lru.get(&key(owner, tag)).map(|(_, picture)| picture.clone())
    }

    /// The kept picture, or the one `make` gives now. A picture above the whole budget is returned and not kept.
    pub fn keep(
        &mut self,
        owner: &Owner,
        tag: &str,
        scope: Option<&mut Scope>,
        make: impl FnOnce() -> Option<Bitmap>,
    ) -> Option<Bitmap> {
        let key = key(owner, tag);
        // A failure stays a failure
        if self.failed.contains_key(&key) {
            return None;
        }
        if let Some((_, hit)) = self.lru.get(&key) {
            return Some(hit.clone());
        }
        let Some(made) = make() else {
            // Noted in the scope too, so closing the document lets go of the bytes
            if let Some(scope) = scope {
                scope.insert(key.clone());
            }
            self.failed.insert(key, owner.clone());
            return None;
        };
        // The LRU drops what no longer fits
        self.lru.set(&key, (owner.clone(), made.clone()));
        if let Some(scope) = scope {
            scope.insert(key);
        }
        Some(made)
    }

    /// Drops the pictures and failures of a closed document and empties its scope.
    pub fn forget(&mut self, scope: &mut Scope) {
        // Keys already evicted are simply absent
        for key in scope.drain() {
            self.lru.delete(&key);
            self.failed.remove(&key);
        }
    }

    /// Drops every kept picture (the host asks when the app is hidden or idle). Failures stay.
    pub fn clear(&mut self) {
        self.lru.trim_to(0.0);
    }

    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.lru.bytes()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.lru.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lru.is_empty()
    }
}
