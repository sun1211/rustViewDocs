//! `FileSource`: the fake and `StdFileSource` behave alike; only the native one touches disk.

use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use vd_contracts::{CancelToken, EngineError};
use vd_platform::fake::{FakeFileSource, FileCall};
use vd_platform::native::StdFileSource;
use vd_platform::{FileSource, OpenedFile};

use crate::TempDir;

/// Longer than the 300 ms debounce by a wide margin.
const WAIT: Duration = Duration::from_secs(10);
/// Long enough for a wrong extra call to arrive after the 300 ms debounce.
const QUIET: Duration = Duration::from_millis(1200);

fn no_cancel() -> CancelToken {
    CancelToken::default()
}

fn not_found() -> EngineError {
    EngineError::NotFound { what: "file".into() }
}

fn reads_the_exact_bytes(source: &dyn FileSource, file: &OpenedFile, bytes: &[u8]) {
    let got = source.read(file, 1024, &no_cancel()).unwrap();
    assert_eq!(got, bytes);
    assert_eq!(file.size, bytes.len() as u64);
}

/// No write method on the trait, and none named like one in the implementation.
fn has_no_write_method(implementation: &str) {
    let trait_file = syn::parse_file(include_str!("../../src/file_source.rs")).unwrap();
    let methods: Vec<String> = trait_file
        .items
        .iter()
        .filter_map(|i| if let syn::Item::Trait(t) = i { Some(t) } else { None })
        .flat_map(|t| &t.items)
        .filter_map(|i| if let syn::TraitItem::Fn(f) = i { Some(f.sig.ident.to_string()) } else { None })
        .collect();
    assert_eq!(methods, ["describe", "read", "watch"]);
    // `$SRC`'s pattern over every function the implementation declares
    let file = syn::parse_file(implementation).unwrap();
    // Free functions and methods alike
    let mut names = Vec::new();
    for item in &file.items {
        match item {
            syn::Item::Fn(f) => names.push(f.sig.ident.to_string()),
            syn::Item::Impl(i) => {
                names.extend(
                    i.items.iter().filter_map(|i| {
                        if let syn::ImplItem::Fn(f) = i { Some(f.sig.ident.to_string()) } else { None }
                    }),
                );
            }
            _ => {}
        }
    }
    // Guard against looking at an empty list
    assert!(names.iter().any(|n| n == "read"), "nothing was looked at: {names:?}");
    // `$SRC`: /^(write|save|delete|remove|rename|lock)/
    let writes = ["write", "save", "delete", "remove", "rename", "lock"];
    let bad: Vec<_> = names.iter().filter(|n| writes.iter().any(|w| n.starts_with(w))).collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// Size limit at the boundary, empty file, cancel, and a file that is deleted after it was described.
fn keeps_limits_and_reports_errors(source: &dyn FileSource, file: &OpenedFile, empty: &OpenedFile) {
    assert_eq!(source.read(file, 4, &no_cancel()).unwrap(), [1, 2, 3, 4]);
    // Exactly the limit passes, one byte over does not
    let over = EngineError::Limit { limit: "maxFileBytes".into(), value: Some(4), max: Some(3) };
    assert_eq!(source.read(file, 3, &no_cancel()), Err(over));
    assert_eq!(source.read(empty, 0, &no_cancel()), Ok(Vec::new()));
    // A cancel already set stops the read
    let cancelled = no_cancel();
    cancelled.cancel();
    assert_eq!(source.read(file, 4, &cancelled), Err(EngineError::Cancelled));
}

mod fake_contract {
    use super::*;

    fn make() -> (FakeFileSource, OpenedFile) {
        let source = FakeFileSource::default();
        let file = source.add("a", "a.txt", &[1, 2, 3]);
        (source, file)
    }

    // Ported: packages/core/test/testing/contracts.test.ts "FileSource contract > [F-CORE-16] reads the exact bytes"
    #[test]
    fn f_core_16_reads_the_exact_bytes() {
        let (source, file) = make();
        reads_the_exact_bytes(&source, &file, &[1, 2, 3]);
    }

    // Ported: packages/core/test/testing/contracts.test.ts "FileSource contract > [F-CORE-16] has no write method"
    #[test]
    fn f_core_16_has_no_write_method() {
        has_no_write_method(include_str!("../../src/fake/file_source.rs"));
    }
}

mod native_contract {
    use super::*;

    // Ported: packages/node/test/adapters.test.ts "FileSource contract > [F-CORE-16] reads the exact bytes"
    #[test]
    fn f_core_16_reads_the_exact_bytes() {
        // A real file in a fresh folder
        let dir = TempDir::new();
        let path = dir.path().join("a.bin");
        std::fs::write(&path, [1, 2, 3, 4]).unwrap();
        let file = StdFileSource.describe(&path).unwrap();
        reads_the_exact_bytes(&StdFileSource, &file, &[1, 2, 3, 4]);
    }

    // Ported: packages/node/test/adapters.test.ts "FileSource contract > [F-CORE-16] has no write method"
    #[test]
    fn f_core_16_has_no_write_method() {
        let source = include_str!("../../src/native/std_file_source.rs");
        has_no_write_method(source);
        // Nor does it open anything for writing
        for forbidden in ["OpenOptions", "File::create", "fs::write", "remove_file", "fs::rename"] {
            assert!(!source.contains(forbidden), "{forbidden}");
        }
    }
}

// Ported: packages/node/test/adapters.test.ts "[F-CORE-11] node adapters > reports missing files with a typed error and no path"
#[test]
fn f_core_11_reports_missing_files_with_a_typed_error_and_no_path() {
    let dir = TempDir::new();
    let error = StdFileSource.describe(&dir.path().join("missing.docx")).unwrap_err();
    assert_eq!(error, not_found());
    // Neither form of the error may carry the path
    assert!(!format!("{error} {error:?}").contains("missing.docx"));
}

#[test]
fn a_deleted_file_is_not_found() {
    let dir = TempDir::new();
    let path = dir.path().join("gone.txt");
    std::fs::write(&path, "x").unwrap();
    let file = StdFileSource.describe(&path).unwrap();
    // Deleted between describe and read
    std::fs::remove_file(&path).unwrap();
    assert_eq!(StdFileSource.read(&file, 10, &no_cancel()), Err(not_found()));
    assert_eq!(StdFileSource.describe(&path), Err(not_found()));
    // The fake reports the same
    let fake = FakeFileSource::default();
    let file = fake.add("gone", "gone.txt", b"x");
    fake.vanish("gone");
    assert_eq!(fake.read(&file, 10, &no_cancel()), Err(not_found()));
    assert_eq!(fake.describe(Path::new("gone")), Err(not_found()));
}

#[test]
fn both_keep_the_size_limit_and_report_typed_errors() {
    let fake = FakeFileSource::default();
    let (file, empty) = (fake.add("a", "a", &[1, 2, 3, 4]), fake.add("e", "e", &[]));
    keeps_limits_and_reports_errors(&fake, &file, &empty);
    // Reads are recorded, refused ones too
    assert_eq!(fake.calls().first(), Some(&FileCall::Read("a".into())));
    assert_eq!(fake.calls().len(), 4);

    // The same on real files
    let dir = TempDir::new();
    let (a, e) = (dir.path().join("a"), dir.path().join("e"));
    std::fs::write(&a, [1, 2, 3, 4]).unwrap();
    std::fs::write(&e, []).unwrap();
    let (file, empty) = (StdFileSource.describe(&a).unwrap(), StdFileSource.describe(&e).unwrap());
    keeps_limits_and_reports_errors(&StdFileSource, &file, &empty);
}

#[test]
fn a_folder_is_not_a_document() {
    let dir = TempDir::new();
    assert_eq!(StdFileSource.describe(dir.path()), Err(not_found()));
}

#[test]
fn a_unicode_name_and_a_file_over_one_chunk_are_read_exactly() {
    let dir = TempDir::new();
    let path = dir.path().join("Ünï 文.txt");
    // 3 MiB and 1 byte, more than any single read
    let bytes: Vec<u8> = (0..3 * 1024 * 1024 + 1).map(|i| (i % 251) as u8).collect();
    std::fs::write(&path, &bytes).unwrap();
    let file = StdFileSource.describe(&path).unwrap();
    assert_eq!((file.name.as_str(), file.size), ("Ünï 文.txt", 3_145_729));
    // assert! rather than assert_eq!: a failure must not print 3 MiB
    assert!(StdFileSource.read(&file, 3_145_729, &no_cancel()).unwrap() == bytes);
}

/// A watched real file and the channel its listener reports on.
fn watched(dir: &TempDir) -> (OpenedFile, vd_platform::WatchHandle, Receiver<()>) {
    let path = dir.path().join("w.txt");
    std::fs::write(&path, "one").unwrap();
    let file = StdFileSource.describe(&path).unwrap();
    // Each call of the listener is one message
    let (send, receive) = channel();
    // The caller keeps the handle to keep watching
    let handle = StdFileSource.watch(
        &file,
        Box::new(move || {
            send.send(()).ok();
        }),
    );
    (file, handle, receive)
}

#[test]
fn a_burst_of_writes_is_told_once_and_reading_is_not_a_change() {
    let dir = TempDir::new();
    let (file, _handle, changes) = watched(&dir);
    // First a read, which must stay silent
    StdFileSource.read(&file, 10, &no_cancel()).unwrap();
    assert!(changes.recv_timeout(QUIET).is_err(), "a read was reported as a change");
    // Then three writes well inside one debounce
    for text in ["two", "three", "four"] {
        std::fs::write(&file.id, text).unwrap();
    }
    changes.recv_timeout(WAIT).unwrap();
    assert!(changes.recv_timeout(QUIET).is_err(), "one burst, one call");
}

#[test]
fn a_dropped_watch_says_nothing_even_about_a_change_still_waiting() {
    let dir = TempDir::new();
    let (file, handle, changes) = watched(&dir);
    std::fs::write(&file.id, "two").unwrap();
    // Inside the 300 ms debounce
    drop(handle);
    assert!(changes.recv_timeout(QUIET).is_err());
}

#[test]
fn the_fake_tells_watchers_of_that_file_until_dropped() {
    let source = FakeFileSource::default();
    let (a, b) = (source.add("a", "a", b"1"), source.add("b", "b", b"2"));
    // Two files with one watcher each
    let (send, changes) = channel();
    let other = send.clone();
    let handle = source.watch(
        &a,
        Box::new(move || {
            send.send("a").ok();
        }),
    );
    let _b = source.watch(
        &b,
        Box::new(move || {
            other.send("b").ok();
        }),
    );
    // Only the watcher of the touched file hears it
    source.touch("a");
    assert_eq!(changes.try_iter().collect::<Vec<_>>(), ["a"]);
    // After unsubscribing nothing arrives
    drop(handle);
    source.touch("a");
    assert_eq!(changes.try_iter().count(), 0);
}

#[test]
fn a_file_over_the_limit_is_refused_by_its_size_before_it_is_read() {
    let dir = TempDir::new();
    let path = dir.path().join("huge.bin");
    // A sparse 8 GiB file: the error carries its whole size, which only the check before the read knows
    std::fs::File::create(&path).unwrap().set_len(8 << 30).unwrap();
    let file = StdFileSource.describe(&path).unwrap();
    let over = EngineError::Limit { limit: "maxFileBytes".into(), value: Some(8_589_934_592), max: Some(10) };
    assert_eq!(StdFileSource.read(&file, 10, &no_cancel()), Err(over));
}

/// A file whose size is only known once it is read, as one that grows after the check.
#[cfg(target_os = "linux")]
#[test]
fn a_file_longer_than_its_stated_size_is_still_bounded() {
    let file = StdFileSource.describe(Path::new("/proc/self/maps")).unwrap();
    assert_eq!(file.size, 0);
    // The bytes that were read count, not the size that was stated
    let read = StdFileSource.read(&file, 10, &no_cancel()).unwrap_err();
    let EngineError::Limit { value: Some(value), max, .. } = read else { panic!("{read}") };
    assert!(value > 10 && max == Some(10));
}
