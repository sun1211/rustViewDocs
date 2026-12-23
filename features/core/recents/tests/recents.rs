//! Recent files: order, limits, tokens in place of paths, and opening by token.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vd_contracts::{DocumentKind, Origin, RecentFile, RecentFiles};
use vd_feature_recents::{Add, Clear, FILTERED_RECENT_LIMIT, HOME_RECENT_LIMIT, Open, RecentsFeature, home_recents};
use vd_feature_settings::codec::{SETTINGS_KEY, decode_settings};
use vd_feature_settings::{Load, SettingsFeature};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer};
use vd_platform::KeyValueStore;
use vd_test_support::kernel::{TestKernel, TestKernelBuilder};

/// Stands for the `documents` feature: keeps what it is asked to open.
struct DocumentsStandIn;

#[derive(Clone, Default)]
struct Opened(Vec<Value>);

struct OpenDocument;

impl Command for OpenDocument {
    const ID: &'static str = "documents.open";
    type Params = Value;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, params: Value) -> Result<(), CommandError> {
        ctx.slice_mut::<Opened>()?.0.push(params);
        Ok(())
    }
}

impl Feature for DocumentsStandIn {
    fn id(&self) -> &'static str {
        "documents"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.slice(Opened::default())?;
        installer.command::<OpenDocument>()
    }
}

/// The app after start-up with nothing stored.
fn started() -> TestKernel {
    // Settings own the file, documents open
    let builder = TestKernelBuilder::default().feature(SettingsFeature).feature(RecentsFeature);
    let mut k = builder.feature(DocumentsStandIn).build().unwrap();
    run(&mut k, CommandRequest::of::<Load>(()));
    k
}

fn run(k: &mut TestKernel, request: CommandRequest) {
    for outcome in k.run(request).unwrap() {
        assert!(outcome.result.is_ok(), "{}: {:?}", outcome.id, outcome.result);
    }
}

/// Opens `/home/me/secret folder/<n>.pdf`.
fn add(k: &mut TestKernel, n: i64) {
    let source_id = format!("/home/me/secret folder/{n}.pdf");
    let file = RecentFile { name: format!("{n}.pdf"), source_id, kind: Some(DocumentKind::Pdf), opened_at: n };
    run(k, CommandRequest::of::<Add>(file));
}

fn shared(k: &TestKernel) -> RecentFiles {
    k.kernel.read().slice::<RecentFiles>().unwrap().clone()
}

fn times(files: &[RecentFile]) -> Vec<i64> {
    files.iter().map(|f| f.opened_at).collect()
}

fn token(k: &TestKernel, n: i64) -> String {
    shared(k).0.iter().find(|f| f.opened_at == n).unwrap().source_id.clone()
}

#[test]
fn twenty_are_kept_and_five_are_shown_newest_first() {
    let mut k = started();
    for n in 1..=21 {
        add(&mut k, n);
    }
    let list = shared(&k);
    assert_eq!(times(&list.0), (2..=21).rev().collect::<Vec<_>>());
    // The stored list is the same one
    let raw = k.platform.store.get(SETTINGS_KEY).unwrap();
    assert_eq!(times(&decode_settings(&raw).unwrap().recents), times(&list.0));
    assert_eq!((HOME_RECENT_LIMIT, FILTERED_RECENT_LIMIT), (5, 8));
    assert_eq!(times(&home_recents(&list, " \u{feff}")), [21, 20, 19, 18, 17]);
    // A filter reaches further down and lists a few more
    assert_eq!(home_recents(&list, "pdf").len(), 8);
    assert_eq!(times(&home_recents(&list, "2.pdf"))[0], 2);
}

#[test]
fn opening_a_file_again_moves_it_up_and_keeps_its_token() {
    let mut k = started();
    add(&mut k, 1);
    add(&mut k, 2);
    let before = token(&k, 1);
    // The same path at a later time
    let again = RecentFile {
        name: "1.pdf".into(),
        source_id: "/home/me/secret folder/1.pdf".into(),
        kind: Some(DocumentKind::Pdf),
        opened_at: 3,
    };
    run(&mut k, CommandRequest::of::<Add>(again));
    // One entry, on top
    assert_eq!(times(&shared(&k).0), [3, 2]);
    assert_eq!(token(&k, 3), before);
}

#[test]
fn nobody_else_sees_a_path_and_the_file_holds_four_fields() {
    let mut k = started();
    add(&mut k, 1);
    add(&mut k, 2);
    assert_eq!(shared(&k).0.len(), 2);
    for file in shared(&k).0 {
        // The token says nothing about the file
        assert!(!file.source_id.contains('/') && !file.source_id.contains(".pdf"), "{}", file.source_id);
        assert!(!file.name.contains('/'));
    }
    // The settings hold name, source id, kind and time, as v1.0 stores them, and nothing more
    let stored: Value = serde_json::from_str(&k.platform.store.get(SETTINGS_KEY).unwrap()).unwrap();
    let id = "/home/me/secret folder/2.pdf";
    assert_eq!(stored["recents"][0], json!({ "name": "2.pdf", "sourceId": id, "kind": "pdf", "openedAt": 2 }));
    // The log holds names of commands, never of files
    let log = format!("{:?}", k.platform.log.lines());
    assert!(!log.contains(".pdf") && !log.contains("secret"), "{log}");
}

#[test]
fn a_token_opens_its_file_and_nothing_else_does() {
    let mut k = started();
    add(&mut k, 1);
    add(&mut k, 2);
    let gone = token(&k, 1);
    run(&mut k, CommandRequest::of::<Open>(gone.clone()));
    let opened = k.kernel.read().slice::<Opened>().unwrap().0.clone();
    assert_eq!(opened, [json!({ "paths": ["/home/me/secret folder/1.pdf"] })]);
    // A path, an unknown token, and a token of a list that was cleared
    run(&mut k, CommandRequest::of::<Clear>(()));
    assert!(shared(&k).0.is_empty());
    for id in ["/home/me/secret folder/2.pdf", "recent-99", &gone] {
        let error = k.kernel.dispatch(CommandRequest::of::<Open>(id.to_owned()), Origin::Ui).unwrap_err();
        assert_eq!(error.kind(), "failed", "{id}");
    }
    // The same file gets a new token afterwards: an old one never opens anything
    add(&mut k, 3);
    assert_ne!(token(&k, 3), gone);
}
