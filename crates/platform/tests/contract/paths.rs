//! `Paths`: the data folder rule of §13 and the fake's fixed folders.

use std::path::{Path, PathBuf};

use vd_platform::Paths;
use vd_platform::fake::FakePaths;
use vd_platform::native::{Build, NativePaths, resolve_data_dir};

fn resolve(build: Build, data_override: Option<&str>) -> PathBuf {
    resolve_data_dir(build, Path::new("/cfg"), data_override.map(Path::new))
}

#[test]
fn only_a_release_build_resolves_view_docs() {
    // Release ignores the override
    assert_eq!(resolve(Build::Release, None), Path::new("/cfg/ViewDocs"));
    assert_eq!(resolve(Build::Release, Some("/tmp/x")), Path::new("/cfg/ViewDocs"));
    assert_eq!(resolve(Build::Development, None), Path::new("/cfg/ViewDocs-dev"));
    assert_eq!(resolve(Build::Development, Some("/tmp/x")), Path::new("/tmp/x"));
    // Empty, or the real folder, is no override
    for refused in ["", "/cfg/ViewDocs", "/cfg/ViewDocs/"] {
        assert_eq!(resolve(Build::Development, Some(refused)), Path::new("/cfg/ViewDocs-dev"), "{refused:?}");
    }
}

// The tests are a debug build, so this is what a debug build really resolves
#[test]
fn a_debug_build_never_resolves_the_real_view_docs_folder() {
    // The OS folder the real app uses
    let config = dirs::config_dir().unwrap();
    // Also when told to use the real one
    for is_e2e in [false, true] {
        let plain = NativePaths::new(is_e2e, None).data_dir().unwrap();
        assert_eq!(plain, config.join("ViewDocs-dev"));
        let forced = NativePaths::new(is_e2e, Some(config.join("ViewDocs"))).data_dir().unwrap();
        assert_eq!(forced, config.join("ViewDocs-dev"));
    }
}

#[test]
fn native_paths_name_the_temp_folder_and_this_executable() {
    let paths = NativePaths::new(false, None);
    assert_eq!(paths.temp_dir(), std::env::temp_dir());
    assert_eq!(paths.executable().unwrap(), std::env::current_exe().unwrap());
}

#[test]
fn the_fake_gives_the_folders_it_was_given() {
    // Nothing is read from the machine
    let paths = FakePaths { data_dir: "/d".into(), temp_dir: "/t".into(), executable: "/e".into() };
    assert_eq!(paths.data_dir(), Ok("/d".into()));
    assert_eq!(paths.temp_dir(), Path::new("/t"));
    assert_eq!(paths.executable(), Ok("/e".into()));
}
