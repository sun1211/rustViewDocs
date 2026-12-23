//! The dialog queue: first in, first out, one answer each, and the answer in the type the asking feature expects.
// Test code: a broken fixture should stop the test at once
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vd_contracts::{Origin, Warning, WarningCode};
use vd_feature_interaction::{CancelAll, Dialog, Dialogs, InteractionFeature, Panel, ShowPanel};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer};
use vd_test_support::kernel::{TestKernel, TestKernelBuilder};

/// A feature that asks and keeps the answers it gets.
struct Asker;

#[derive(Clone, Default)]
struct Answers(Vec<Value>);

struct Answered;

impl Command for Answered {
    const ID: &'static str = "asker.answered";
    type Params = Value;
    type Output = ();

    fn run(ctx: &mut Ctx<'_>, params: Value) -> Result<(), CommandError> {
        ctx.slice_mut::<Answers>()?.0.push(params);
        Ok(())
    }
}

impl Feature for Asker {
    fn id(&self) -> &'static str {
        "asker"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        installer.slice(Answers::default())?;
        installer.command::<Answered>()
    }
}

fn kernel() -> TestKernel {
    TestKernelBuilder::default().feature(InteractionFeature).feature(Asker).build().unwrap()
}

/// Asks as another feature does: by id and JSON.
fn ask(k: &mut TestKernel, dialog: Value, tag: u32) -> String {
    let reply = json!({ "command": "asker.answered", "params": { "tag": tag } });
    let request = CommandRequest::named("interaction.ask", json!({ "dialog": dialog, "reply": reply }));
    k.run(request).unwrap()[0].result.clone().unwrap().as_str().unwrap().to_owned()
}

fn answer(k: &mut TestKernel, id: &str, value: Value) {
    let request = CommandRequest::named("interaction.answer", json!({ "id": id, "answer": value }));
    assert!(k.run(request).unwrap().iter().all(|o| o.result.is_ok()));
}

fn answers(k: &TestKernel) -> Vec<Value> {
    k.kernel.read().slice::<Answers>().unwrap().0.clone()
}

/// Id and dialog on screen.
fn current(k: &TestKernel) -> Option<(String, Dialog)> {
    let view = k.kernel.read();
    view.slice::<Dialogs>().unwrap().current().map(|(id, dialog)| (id.to_owned(), dialog.clone()))
}

fn password() -> Value {
    json!({ "kind": "password", "fileName": "a.docx", "retry": true, "attempt": 2 })
}

fn link() -> Value {
    json!({ "kind": "external-link", "url": "https://example.com/" })
}

fn large() -> Value {
    json!({ "kind": "large-file", "fileName": "b.pdf", "bytes": 300, "softLimit": 200 })
}

#[test]
fn dialogs_show_one_at_a_time_in_the_order_they_were_asked() {
    let mut k = kernel();
    // Two questions at once
    let first = ask(&mut k, password(), 1);
    let second = ask(&mut k, link(), 2);
    let shown = Dialog::Password { file_name: "a.docx".into(), retry: true, attempt: 2 };
    assert_eq!(current(&k), Some((first.clone(), shown)));
    // The second can be answered before the first; the first stays on screen
    answer(&mut k, &second, json!(true));
    assert_eq!(current(&k).unwrap().0, first);
    let third = ask(&mut k, large(), 3);
    answer(&mut k, &first, json!("pw"));
    let shown = Dialog::LargeFile { file_name: "b.pdf".into(), bytes: 300, soft_limit: 200 };
    assert_eq!(current(&k), Some((third.clone(), shown)));
    answer(&mut k, &third, json!(false));
    assert_eq!(current(&k), None);
    // Each asker got its own answer with the parameters it gave
    let expected = [
        json!({ "tag": 2, "answer": true }),
        json!({ "tag": 1, "answer": "pw" }),
        json!({ "tag": 3, "answer": false }),
    ];
    assert_eq!(answers(&k), expected);
}

#[test]
fn an_answer_of_the_wrong_type_is_a_no() {
    let mut k = kernel();
    // Only a text is a password, only `true` is a yes
    for (dialog, given, expected) in [
        (password(), json!(true), json!(null)),
        (password(), json!(null), json!(null)),
        (password(), json!(""), json!("")),
        (link(), json!("yes"), json!(false)),
        (link(), json!(null), json!(false)),
        (large(), json!(true), json!(true)),
    ] {
        // Asked again for each pair
        let id = ask(&mut k, dialog.clone(), 0);
        answer(&mut k, &id, given.clone());
        assert_eq!(answers(&k).last().unwrap()["answer"], expected, "{dialog} {given}");
    }
}

#[test]
fn a_dialog_is_answered_once() {
    let mut k = kernel();
    let id = ask(&mut k, link(), 1);
    answer(&mut k, &id, json!(true));
    // Another question takes its place
    let next = ask(&mut k, link(), 2);
    // A repeated and an unknown answer find nothing, and do not hit the next dialog
    answer(&mut k, &id, json!(true));
    answer(&mut k, "dialog-99", json!(true));
    assert_eq!(answers(&k).len(), 1);
    assert_eq!(current(&k).unwrap().0, next);
}

#[test]
fn closing_the_window_answers_everyone_with_no() {
    let mut k = kernel();
    ask(&mut k, password(), 1);
    ask(&mut k, link(), 2);
    // Both wait when the window closes
    k.run(CommandRequest::of::<CancelAll>(())).unwrap();
    assert_eq!(answers(&k), [json!({ "tag": 1, "answer": null }), json!({ "tag": 2, "answer": false })]);
    assert_eq!(current(&k), None);
}

#[test]
fn warnings_ask_nothing_and_name_replaced_fonts_once() {
    let mut k = kernel();
    // Two fonts were replaced and the reader gave no warning
    let dialog =
        json!({ "kind": "warnings", "fileName": "a.docx", "warnings": [], "missingFonts": ["Calibri", "Cambria"] });
    // No reply: whoever shows it does not wait
    k.run(CommandRequest::named("interaction.ask", json!({ "dialog": dialog }))).unwrap();
    let (id, shown) = current(&k).unwrap();
    assert_eq!(shown.font_notice(), Some(2));
    answer(&mut k, &id, json!(true));
    assert_eq!((current(&k), answers(&k).len()), (None, 0));
    // The reader's own warning says it already; without missing fonts there is nothing to say
    let notice = |code: WarningCode, fonts: &[&str]| {
        let missing_fonts = fonts.iter().map(|f| (*f).to_owned()).collect();
        Dialog::Warnings { file_name: String::new(), warnings: vec![Warning { code, count: 2 }], missing_fonts }
            .font_notice()
    };
    assert_eq!(notice(WarningCode::FontsSubstituted, &["Calibri"]), None);
    assert_eq!(notice(WarningCode::FeatureNotSupported, &["Calibri"]), Some(1));
    assert_eq!(notice(WarningCode::FeatureNotSupported, &[]), None);
}

#[test]
fn one_panel_is_open_at_a_time_beside_the_dialogs() {
    let mut k = kernel();
    let panel = |k: &TestKernel| k.kernel.read().slice::<Dialogs>().unwrap().panel;
    k.run(CommandRequest::named("interaction.showPanel", json!("properties"))).unwrap();
    assert_eq!(panel(&k), Some(Panel::Properties));
    // A question does not close the panel
    ask(&mut k, link(), 1);
    // The other panel takes its place
    k.run(CommandRequest::of::<ShowPanel>(Some(Panel::Shortcuts))).unwrap();
    assert_eq!((panel(&k), current(&k).is_some()), (Some(Panel::Shortcuts), true));
    k.run(CommandRequest::of::<ShowPanel>(None)).unwrap();
    assert_eq!((panel(&k), current(&k).is_some()), (None, true));
}

#[test]
fn passwords_and_urls_stay_out_of_the_log() {
    let mut k = kernel();
    let id = ask(&mut k, password(), 1);
    // The asker is gone, so the reply fails: the error must not quote the password
    let request = json!({ "dialog": password(), "reply": { "command": "nobody.there" } });
    k.run(CommandRequest::named("interaction.ask", request)).unwrap();
    answer(&mut k, &id, json!("hunter2"));
    // The one whose asker is gone
    let lost = current(&k).unwrap().0;
    let params = json!({ "id": lost, "answer": "hunter2" });
    let outcomes = k.run(CommandRequest::named("interaction.answer", params)).unwrap();
    let failed = outcomes.iter().find(|o| o.result.is_err()).unwrap();
    assert_eq!(failed.origin, Origin::Command);
    assert!(!format!("{outcomes:?} {:?}", k.platform.log.lines()).contains("hunter2"));
}
