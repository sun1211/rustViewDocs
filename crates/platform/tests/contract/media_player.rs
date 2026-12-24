//! `MediaPlayer`: the copy has the ending of its type, and none is left behind.

use std::fs;
use std::path::Path;
use std::sync::Mutex;

use vd_contracts::EngineError;
use vd_platform::MediaPlayer;
use vd_platform::fake::FakeMediaPlayer;
use vd_platform::native::TempMediaPlayer;

use crate::TempDir;

/// What the launcher was given: the ending, and the bytes at that moment.
static OPENED: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());

fn record(path: &Path) -> vd_platform::Result<()> {
    let ending = path.extension().unwrap().to_str().unwrap().to_owned();
    OPENED.lock().unwrap().push((ending, fs::read(path).unwrap()));
    Ok(())
}

fn no_program(_: &Path) -> vd_platform::Result<()> {
    Err(EngineError::Engine { message: "no program".into() })
}

fn count(folder: &Path) -> usize {
    fs::read_dir(folder).map_or(0, Iterator::count)
}

#[test]
fn a_copy_is_opened_by_its_type_and_is_gone_after_clear() {
    let temp = TempDir::new();
    let folder = temp.path().join("media");
    // Left behind by a run that crashed
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("slide-media-1-1.mp4"), b"old").unwrap();
    let player = TempMediaPlayer::new(folder.clone(), record);
    player.clear().unwrap();
    assert!(!folder.exists());
    player.play("video/mp4", b"film").unwrap();
    assert_eq!(count(&folder), 1);
    // A second one does not replace the first, which may still be playing
    player.play("Audio/MPEG; rate=8000", b"song").unwrap();
    assert_eq!(count(&folder), 2);
    assert_eq!(*OPENED.lock().unwrap(), [("mp4".into(), b"film".to_vec()), ("mp3".into(), b"song".to_vec())]);
    player.clear().unwrap();
    assert!(!folder.exists());
    // Nothing to delete is no error
    assert_eq!(player.clear(), Ok(()));
}

#[test]
fn a_type_that_is_no_media_is_never_written_or_opened() {
    let temp = TempDir::new();
    let folder = temp.path().join("media");
    let player = TempMediaPlayer::new(folder.clone(), |_| panic!("opened"));
    // A document chooses this text
    for mime in ["application/x-msdownload", "video/../../a.exe", "video/mp4.exe", "", "video/"] {
        assert_eq!(player.play(mime, b"MZ"), Err(EngineError::Validation { field: "mime".into() }), "{mime}");
    }
    // Not even the folder
    assert!(!folder.exists());
}

#[test]
fn without_a_program_the_error_is_told_and_the_copy_still_goes() {
    let temp = TempDir::new();
    let folder = temp.path().join("media");
    let player = TempMediaPlayer::new(folder.clone(), no_program);
    // As on a computer without a player
    assert!(player.play("video/webm", b"film").is_err());
    player.clear().unwrap();
    assert!(!folder.exists());
}

/// Windows does not delete a file that a program holds without sharing it for deletion.
#[cfg(windows)]
#[test]
fn a_copy_that_is_held_is_deleted_by_a_later_call_and_does_not_keep_the_others() {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = TempDir::new();
    let folder = temp.path().join("media");
    let player = TempMediaPlayer::new(folder.clone(), |_| Ok(()));
    player.play("video/mp4", b"film").unwrap();
    let path = fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
    // As a player that reads it
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
    player.play("audio/wav", b"song").unwrap();
    assert!(player.clear().is_err());
    // Only the held one is left
    assert_eq!(count(&folder), 1);
    drop(held);
    player.clear().unwrap();
    assert!(!folder.exists());
}

#[test]
fn the_fake_keeps_the_copies_until_they_are_cleared() {
    let player = FakeMediaPlayer::default();
    player.play("video/mp4", b"film").unwrap();
    assert_eq!((player.copies(), player.played()), (vec![("video/mp4".into(), 4)], 1));
    // The count stays
    player.clear().unwrap();
    assert_eq!((player.copies().len(), player.played()), (0, 1));
}
