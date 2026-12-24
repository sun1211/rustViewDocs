//! The dialogs over the document: which one is drawn, and what closing it does.
#![allow(clippy::unwrap_used)]

use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use serde_json::{Value, json};
use vd_feature_interaction::ui::render_dialogs;
use vd_feature_interaction::{Dialogs, InteractionFeature, Panel, ShowPanel};
use vd_kernel::CommandRequest;
use vd_test_support::kernel::{TestKernel, TestKernelBuilder};
use vd_ui_kit::theme::AppTheme;
use vd_ui_kit::widgets::Look;

const LOOK: Look = Look { theme: AppTheme::Light, reduced_motion: false };

fn window() -> Harness<'static, TestKernel> {
    let k = TestKernelBuilder::default().feature(InteractionFeature).build().unwrap();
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

#[test]
fn properties_without_a_document_close_at_once() {
    let mut h = window();
    h.state_mut().run(CommandRequest::of::<ShowPanel>(Some(Panel::Properties))).unwrap();
    h.run_steps(3);
    // Else the panel would keep the keys of the viewer asleep
    assert_eq!(h.state().kernel.read().slice::<Dialogs>().unwrap().panel, None);
    assert!(!has(&h, "info-modal"));
}
