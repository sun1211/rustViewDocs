//! Documents that another program has open, that it saves by a rename, and paths that are long or not ASCII.

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use vd_contracts::CancelToken;
use vd_platform::native::{JsonKeyValueStore, StdFileSource};
use vd_platform::{FileSource, KeyValueStore, OpenedFile, WatchHandle};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::{DELETE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE};

use super::WAIT;
use crate::TempDir;

/// Longer than the 300 ms debounce by a wide margin.
const QUIET: Duration = Duration::from_millis(1200);

fn read(file: &OpenedFile) -> Vec<u8> {
    StdFileSource.read(file, 1024, &CancelToken::default()).unwrap()
}

fn watch(file: &OpenedFile) -> (WatchHandle, Receiver<()>) {
    let (send, changes) = channel();
    // A test that has ended listens no more
    let listener = Box::new(move || {
        send.send(()).ok();
    });
    (StdFileSource.watch(file, listener), changes)
}

#[test]
fn a_document_that_another_program_edits_still_opens() {
    let dir = TempDir::new();
    let path = dir.path().join("Budget.xlsx");
    std::fs::write(&path, "cells").unwrap();
    // As Excel holds it: open for writing, and others may only read
    let editing = GENERIC_READ.0 | GENERIC_WRITE.0;
    let excel = OpenOptions::new().access_mode(editing).share_mode(FILE_SHARE_READ.0).open(&path).unwrap();
    assert_eq!(read(&StdFileSource.describe(&path).unwrap()), b"cells");
    drop(excel);
    // About to be deleted or replaced by the one that holds it
    let all = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let _held = OpenOptions::new().access_mode(DELETE.0).share_mode(all.0).open(&path).unwrap();
    assert_eq!(read(&StdFileSource.describe(&path).unwrap()), b"cells");
}

#[test]
fn each_save_by_a_rename_is_seen() {
    let dir = TempDir::new();
    // No document by its name: other programs (a virus scanner, the search index) touch a new one a moment later, and the
    // watcher rightly tells that too
    let path = dir.path().join("report.saved");
    std::fs::write(&path, "one").unwrap();
    let file = StdFileSource.describe(&path).unwrap();
    let (_handle, changes) = watch(&file);
    // Twice: the file that was watched first is gone after the first one
    for text in ["two", "three"] {
        let new = dir.path().join("~report.tmp");
        std::fs::write(&new, text).unwrap();
        std::fs::rename(&new, &path).unwrap();
        // Told once, and the new bytes are there by then
        changes.recv_timeout(WAIT).unwrap();
        assert_eq!(read(&file), text.as_bytes());
    }
    assert!(changes.recv_timeout(QUIET).is_err(), "one save, one call");
}

/// A folder whose path is longer than the 260 characters of old programs, with letters of three scripts.
fn long_folder(dir: &TempDir) -> PathBuf {
    let mut folder = dir.path().to_path_buf();
    // No single name may be longer than 255
    for _ in 0..4 {
        folder.push(format!("Übersicht 文档 {}", "x".repeat(70)));
    }
    std::fs::create_dir_all(&folder).unwrap();
    // Else the test would prove nothing
    assert!(folder.as_os_str().len() > 300);
    folder
}

#[test]
fn a_long_path_that_is_not_ascii_is_read_watched_and_stored_to() {
    let dir = TempDir::new();
    let folder = long_folder(&dir);
    let path = folder.join("Отчёт 年度.docx");
    std::fs::write(&path, "one").unwrap();
    let file = StdFileSource.describe(&path).unwrap();
    assert_eq!((file.name.as_str(), read(&file)), ("Отчёт 年度.docx", b"one".to_vec()));
    // The watcher has its own way to the file
    let (_handle, changes) = watch(&file);
    std::fs::write(&path, "two").unwrap();
    changes.recv_timeout(WAIT).unwrap();
    // The data folder of a user can lie as deep
    let settings = folder.join("settings.json");
    JsonKeyValueStore::new(settings.clone()).set("k", "v").unwrap();
    assert_eq!(JsonKeyValueStore::new(settings).get("k").as_deref(), Some("v"));
}
