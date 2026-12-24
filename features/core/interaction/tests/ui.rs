//! The dialogs over the document: which one is drawn, and what closing it does.
#![allow(clippy::unwrap_used)]

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use serde_json::{Value, json};
use vd_feature_interaction::ui::render_dialogs;
use vd_feature_interaction::{Dialogs, InteractionFeature, Panel, ShowPanel};
use vd_kernel::{Command, CommandError, CommandRequest, Ctx, Feature, InstallError, Installer};
use vd_test_support::kernel::{TestKernel, TestKernelBuilder};
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

/// Keeps the answers to the questions about links.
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

fn window() -> Harness<'static, TestKernel> {
    let k = TestKernelBuilder::default().feature(InteractionFeature).feature(Asker).build().unwrap();
    // The dialogs use the weights of the app
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    // The commands run after the frame, as in the shell
    Harness::builder().with_context_setup(move |ctx| ctx.set_fonts(fonts)).build_ui_state(
        |ui, k: &mut TestKernel| {
            let mut out = Vec::new();
            render_dialogs(ui.ctx(), LOOK, &k.kernel.read(), &mut out);
            for request in out {
                assert!(k.run(request).unwrap()[0].result.is_ok());
            }
        },
        k,
    )
}

fn has(h: &Harness<'_, TestKernel>, id: &str) -> bool {
    h.query_all(by().predicate(move |node| node.author_id() == Some(id))).count() > 0
}

fn ask(h: &mut Harness<'_, TestKernel>, dialog: Value) {
    // Nobody waits for the answer here
    let request = CommandRequest::named("interaction.ask", json!({ "dialog": dialog, "reply": null }));
    assert!(h.state_mut().run(request).unwrap()[0].result.is_ok());
    h.run_steps(3);
}

#[test]
fn a_question_comes_before_the_open_panel_and_its_button_answers_it() {
    let mut h = window();
    h.state_mut().run(CommandRequest::of::<ShowPanel>(Some(Panel::Shortcuts))).unwrap();
    h.run_steps(3);
    assert!(has(&h, "shortcuts-modal"));
    let warnings = json!([{ "code": "image-skipped", "count": 2 }]);
    ask(&mut h, json!({ "kind": "warnings", "fileName": "a.docx", "warnings": warnings, "missingFonts": ["Aptos"] }));
    // One at a time
    assert!(has(&h, "warnings-modal") && !has(&h, "shortcuts-modal"));
    h.get(by().predicate(|node| node.author_id() == Some("warnings-ok"))).click();
    h.run_steps(3);
    assert!(h.state().kernel.read().slice::<Dialogs>().unwrap().current().is_none());
    // The panel is still open
    assert!(has(&h, "shortcuts-modal"));
}

/// Asks about an address, clicks a button, and tells what the asker is told.
fn answers_about_a_link(button: &'static str) -> Vec<Value> {
    let mut h = window();
    // The answer goes to a command that a test can see
    let reply = json!({ "command": "asker.answered" });
    let dialog = json!({ "kind": "external-link", "url": "https://example.com/a?b=c" });
    let request = CommandRequest::named("interaction.ask", json!({ "dialog": dialog, "reply": reply }));
    h.state_mut().run(request).unwrap();
    h.run_steps(3);
    // The whole address, so the user can judge it
    let url = h.get(by().predicate(|node| node.author_id() == Some("link-url")));
    assert_eq!(url.accesskit_node().value().as_deref(), Some("https://example.com/a?b=c"));
    h.get(by().predicate(move |node| node.author_id() == Some(button))).click();
    h.run_steps(3);
    assert!(!has(&h, "link-modal"));
    h.state().kernel.read().slice::<Answers>().unwrap().0.clone()
}

#[test]
fn the_question_about_a_link_shows_its_address_and_tells_the_answer() {
    assert_eq!(answers_about_a_link("link-open"), [json!({ "answer": true })]);
    // Told as well, or whoever asked would wait
    assert_eq!(answers_about_a_link("link-cancel"), [json!({ "answer": false })]);
}

/// Asks for a password, types `text`, clicks a button, and tells what the asker is told.
fn answers_about_a_password(retry: bool, text: &str, button: &'static str) -> Vec<Value> {
    let mut h = window();
    // The answer goes to a command that a test can see
    let reply = json!({ "command": "asker.answered" });
    let dialog = json!({ "kind": "password", "fileName": "a.pdf", "retry": retry, "attempt": 1 });
    let request = CommandRequest::named("interaction.ask", json!({ "dialog": dialog, "reply": reply }));
    h.state_mut().run(request).unwrap();
    h.run_steps(3);
    // Words after a wrong one only
    assert_eq!(has(&h, "password-wrong"), retry);
    h.event(eframe::egui::Event::Text(text.to_owned()));
    h.run_steps(2);
    h.get(by().predicate(move |node| node.author_id() == Some(button))).click();
    h.run_steps(3);
    assert!(!has(&h, "password-modal"));
    h.state().kernel.read().slice::<Answers>().unwrap().0.clone()
}

#[test]
fn the_question_for_a_password_tells_what_was_typed_and_a_cancel_tells_nothing() {
    assert_eq!(answers_about_a_password(false, "pw", "password-open"), [json!({ "answer": "pw" })]);
    assert_eq!(answers_about_a_password(true, "pw", "password-open"), [json!({ "answer": "pw" })]);
    // Whoever asked is told, or the open would wait for ever
    assert_eq!(answers_about_a_password(false, "pw", "password-cancel"), [json!({ "answer": null })]);
}

#[test]
fn properties_without_a_document_close_at_once() {
    let mut h = window();
    h.state_mut().run(CommandRequest::of::<ShowPanel>(Some(Panel::Properties))).unwrap();
    h.run_steps(3);
    // Else the panel would keep the keys of the viewer asleep
    assert_eq!(h.state().kernel.read().slice::<Dialogs>().unwrap().panel, None);
    assert!(!has(&h, "info-modal"));
}
