//! What lies over the document, from the top down (`$SRC` `viewer-app.tsx`): the oldest question, then the open panel.
//! While there is one, the keys of the viewer sleep, and Escape closes only the top one.

use vd_feature_interaction::{Answer, AnswerParams, Dialogs, ShowPanel};
use vd_kernel::{CommandRequest, ReadView};

/// Closes the top one: a question gets the answer "no". `None` when nothing lies over the document.
pub(crate) fn close_top(view: &ReadView) -> Option<CommandRequest> {
    let dialogs = view.slice::<Dialogs>()?;
    // A question is above the panel that was open when it came
    if let Some((id, _)) = dialogs.current() {
        return Some(CommandRequest::of::<Answer>(AnswerParams { id: id.to_owned(), answer: None }));
    }
    dialogs.panel.map(|_| CommandRequest::of::<ShowPanel>(None))
}

pub(crate) fn is_open(view: &ReadView) -> bool {
    close_top(view).is_some()
}
