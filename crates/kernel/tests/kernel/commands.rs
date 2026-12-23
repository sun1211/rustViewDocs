//! The registry, ownership of slices, parameters and error kinds.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;
use vd_contracts::{DocId, EngineError, ErrorParam, Origin};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, InstallError, Installer, MenuPlace, Message,
};
use vd_test_support::kernel::TestKernelBuilder;

use crate::common::{NoteFeature, Notes, Page, add, failures, kernel, off, script};

/// A feature made of one install function.
struct With(&'static str, fn(&mut Installer) -> Result<(), InstallError>);
impl Feature for With {
    fn id(&self) -> &'static str {
        self.0
    }
    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        (self.1)(installer)
    }
}

/// The message of the install error of these features.
fn refusal(features: [With; 2]) -> String {
    // The kernel has no Debug form, so the answer is reduced to its text
    let [first, second] = features;
    match TestKernelBuilder::default().feature(first).feature(second).build() {
        Ok(_) => "installed".into(),
        Err(error) => error.to_string(),
    }
}

/// Commands that differ only in their id.
macro_rules! empty_command {
    ($name:ident, $id:literal) => {
        struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            type Params = ();
            type Output = ();
            fn run(_ctx: &mut Ctx<'_>, _params: ()) -> Result<(), CommandError> {
                Ok(())
            }
        }
    };
}
empty_command!(Open, "documents.open");
empty_command!(OpenAgain, "documents.open");
empty_command!(NoDot, "open");
empty_command!(NoFeature, ".open");
empty_command!(NoVerb, "documents.");
empty_command!(ThreeParts, "a.b.c");

#[test]
fn a_duplicate_command_id_is_a_registry_error_that_names_both_features() {
    // Two features meet in one id
    let error = refusal([With("documents", |i| i.command::<Open>()), With("other", |i| i.command::<OpenAgain>())]);
    assert_eq!(error, "command documents.open of other already belongs to documents");
    // One feature that registers its command twice
    let twice = refusal([
        With("documents", |i| {
            i.command::<Open>()?;
            i.command::<Open>()
        }),
        With("other", |_| Ok(())),
    ]);
    assert_eq!(twice, "command documents.open of documents already belongs to documents");
}

#[test]
fn a_command_id_without_a_feature_and_a_verb_is_refused() {
    let none = || With("none", |_| Ok(()));
    let bad = |id: &str| format!("command id {id:?} is not `<feature>.<verb>`");
    // No dot, an empty half, and one part too many
    assert_eq!(refusal([With("a", |i| i.command::<NoDot>()), none()]), bad("open"));
    assert_eq!(refusal([With("a", |i| i.command::<NoFeature>()), none()]), bad(".open"));
    assert_eq!(refusal([With("a", |i| i.command::<NoVerb>()), none()]), bad("documents."));
    assert_eq!(refusal([With("a", |i| i.command::<ThreeParts>()), none()]), bad("a.b.c"));
}

#[test]
fn a_second_owner_of_a_slice_and_a_second_feature_with_one_id_are_refused() {
    let app = refusal([With("a", |i| i.slice(1u8)), With("b", |i| i.slice(2u8))]);
    assert_eq!(app, "slice u8 of b already belongs to a");
    let doc = refusal([With("a", |i| i.document_slice(1u8)), With("b", |i| i.document_slice(2u8))]);
    assert_eq!(doc, "slice u8 of b already belongs to a");
    assert_eq!(refusal([With("a", |_| Ok(())), With("a", |_| Ok(()))]), "feature a is installed twice");
    // One type may be an app slice and a document slice: they are different places
    assert_eq!(refusal([With("a", |i| i.slice(1u8)), With("b", |i| i.document_slice(2u8))]), "installed");
}

/// Tries to write what another feature owns.
struct Steal;
impl Command for Steal {
    const ID: &'static str = "thief.steal";
    type Params = Option<DocId>;
    type Output = usize;
    fn run(ctx: &mut Ctx<'_>, doc: Option<DocId>) -> Result<usize, CommandError> {
        match doc {
            // Each write names a type the thief can see but does not own
            Some(doc) => ctx.document_mut::<Page>(doc)?.0 = 0,
            None => ctx.slice_mut::<Notes>()?.0.clear(),
        }
        Ok(0)
    }
}

/// Reads what another feature shares.
struct Look;
impl Command for Look {
    const ID: &'static str = "thief.look";
    type Params = ();
    type Output = usize;
    fn run(ctx: &mut Ctx<'_>, _params: ()) -> Result<usize, CommandError> {
        Ok(ctx.slice::<Notes>()?.0.len())
    }
}

#[test]
fn only_the_owner_writes_a_slice_and_everyone_reads_it() {
    let thief = With("thief", |i| {
        i.command::<Steal>()?;
        i.command::<Look>()
    });
    let mut k = TestKernelBuilder::default().feature(NoteFeature).feature(thief).build().unwrap();
    // Something to steal: one note and one document
    k.run(add("mine")).unwrap();
    k.run(script(|ctx| {
        ctx.create_document();
        Ok(())
    }))
    .unwrap();
    let doc = k.kernel.read().documents().next();
    assert!(doc.is_some());
    // App and document slices are both guarded
    let refused = Err(CommandError::Internal { detail: "thief may not write a slice of note".into() });
    for target in [None, doc] {
        assert_eq!(k.kernel.dispatch(CommandRequest::of::<Steal>(target), Origin::Ui), refused);
    }
    // Reading the same slice is allowed
    assert_eq!(k.kernel.dispatch(CommandRequest::of::<Look>(()), Origin::Ui), Ok(json!(1)));
}

#[test]
fn a_closed_document_is_a_normal_failure_and_a_missing_slice_a_bug() {
    let mut k = kernel();
    // A late command about a document that is gone, reading and writing
    let read = k.kernel.dispatch(script(|ctx| ctx.document::<Page>(DocId(9)).map(drop)), Origin::Ui);
    let write = k.kernel.dispatch(script(|ctx| ctx.document_mut::<Page>(DocId(9)).map(drop)), Origin::Ui);
    let message = Message { key: "error.not-found".into(), params: Vec::new() };
    let expected = Err(CommandError::Failed { message, detail: "not-found".into() });
    assert_eq!((&read, &write), (&expected, &expected));
    // Nobody installed a slice of this type
    let missing = Err(CommandError::Internal { detail: "slice u64 is not installed".into() });
    assert_eq!(k.kernel.dispatch(script(|ctx| ctx.slice::<u64>().map(drop)), Origin::Ui), missing);
    assert_eq!(k.kernel.dispatch(script(|ctx| ctx.slice_mut::<u64>().map(drop)), Origin::Ui), missing);
    assert_eq!(k.kernel.read().slice::<u64>(), None);
}

/// A completion with a payload that no text format can carry.
struct Loaded;
#[derive(Serialize, Deserialize)]
struct LoadedParams {
    page: u32,
    #[serde(skip)]
    pixels: Option<Arc<[u8]>>,
}
impl Command for Loaded {
    const ID: &'static str = "render.loaded";
    type Params = LoadedParams;
    type Output = (u32, Option<usize>);
    fn metadata() -> CommandMeta {
        // Every field, so the list of commands is checked with it
        CommandMeta {
            // Label, icon and shortcut for menus and the palette
            label: "render.loaded",
            icon: Some("page"),
            shortcut: Some("CmdOrCtrl+L"),
            menu: Some(MenuPlace { menu: "menu.view", group: 1, order: 2 }),
            ..CommandMeta::default()
        }
    }
    fn run(_ctx: &mut Ctx<'_>, params: LoadedParams) -> Result<Self::Output, CommandError> {
        Ok((params.page, params.pixels.map(|pixels| pixels.len())))
    }
}

#[test]
fn parameters_are_moved_inside_the_app_and_parsed_from_outside() {
    let mut k = TestKernelBuilder::default().feature(With("render", |i| i.command::<Loaded>())).build().unwrap();
    let typed = CommandRequest::of::<Loaded>(LoadedParams { page: 3, pixels: Some(Arc::from([1, 2, 3, 4])) });
    assert_eq!(typed.id(), "render.loaded");
    assert_eq!(k.kernel.dispatch(typed, Origin::Job), Ok(json!([3, 4])));
    // By id only the text part exists
    let named = CommandRequest::named("render.loaded", json!({ "page": 3 }));
    assert_eq!(k.kernel.dispatch(named, Origin::Control), Ok(json!([3, null])));
    // Empty, a missing field and a wrong type; the answer never quotes the value
    for bad in [json!(null), json!({}), json!({ "page": "secret" })] {
        let result = k.kernel.dispatch(CommandRequest::named("render.loaded", bad), Origin::Control);
        assert_eq!(result, Err(CommandError::InvalidParams { id: "render.loaded".into() }));
    }
}

#[test]
fn commands_are_listed_with_their_metadata_in_install_order() {
    let render = With("render", |i| i.command::<Loaded>());
    let k = TestKernelBuilder::default().feature(NoteFeature).feature(render).build().unwrap();
    // What the menu bar and the palette read
    let ids: Vec<_> = k.kernel.commands().map(|info| (info.id, info.feature)).collect();
    let expected = [("note.script", "note"), ("note.add", "note"), ("note.done", "note"), ("render.loaded", "render")];
    assert_eq!(ids, expected);
    let meta = k.kernel.commands().last().unwrap().meta;
    assert_eq!((meta.label, meta.icon, meta.shortcut), ("render.loaded", Some("page"), Some("CmdOrCtrl+L")));
    assert_eq!(meta.menu, Some(MenuPlace { menu: "menu.view", group: 1, order: 2 }));
    // A command without metadata says so with an empty label
    assert_eq!(k.kernel.commands().next().unwrap().meta, CommandMeta::default());
}

#[test]
fn check_answers_like_a_run_and_changes_nothing() {
    let k = kernel();
    // Disabled, forbidden and unknown, as in a run
    assert_eq!(k.kernel.check(add("off"), Origin::Menu), Err(CommandError::Disabled(off())));
    let done = CommandRequest::named("note.done", json!("x"));
    let forbidden = CommandError::Forbidden { id: "note.done".into(), origin: Origin::Menu };
    assert_eq!(k.kernel.check(done, Origin::Menu), Err(forbidden));
    let unknown = k.kernel.check(CommandRequest::named("a.b", json!(null)), Origin::Menu);
    assert_eq!(unknown, Err(CommandError::Unknown { id: "a.b".into() }));
    // Accepted, and still nothing ran
    assert_eq!((k.kernel.check(add("ok"), Origin::Menu), k.kernel.read().version()), (Ok(()), 0));
}

#[test]
fn an_engine_error_becomes_a_message_for_the_user_and_a_safe_detail() {
    // A file one byte over its limit
    let mut k = kernel();
    let outcomes = k
        .run(script(
            |_| Err(EngineError::Limit { limit: "maxFileBytes".into(), value: Some(11), max: Some(10) }.into()),
        ))
        .unwrap();
    // The text of `describe()` (§11): which limit, and its maximum
    let params = vec![("limit", ErrorParam::Text("maxFileBytes".into())), ("max", ErrorParam::Number(10))];
    let message = Message { key: "error.limit".into(), params };
    let expected = CommandError::Failed { message, detail: "limit".into() };
    assert_eq!(failures(&outcomes), [("note.script".to_owned(), expected)]);
}

#[test]
fn every_error_kind_has_its_own_name() {
    // One value of each kind
    let id = String::new;
    let kinds = [
        CommandError::Unknown { id: id() },
        CommandError::InvalidParams { id: id() },
        CommandError::Forbidden { id: id(), origin: Origin::Ui },
        CommandError::NeedsConfirm(off()),
        CommandError::Disabled(off()),
        CommandError::Failed { message: off(), detail: id() },
        CommandError::Internal { detail: id() },
    ]
    .map(|error| error.kind());
    // The names of ARCHITECTURE §11
    let names = ["unknown", "invalid-params", "forbidden", "needs-confirm", "disabled", "failed", "internal"];
    assert_eq!(kinds, names);
}
