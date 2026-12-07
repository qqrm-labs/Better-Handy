//! Real Windows focus controls with the normal paste transport replaced by a
//! recording fake. Actual keyboard/clipboard delivery is covered by the native
//! smoke tests in the dictation-target harness.

use crate::dictation_output::{begin, deliver, prepare_stop, take, OutputMode};
use crate::native_fixture::{Action, Fixture};
use crate::AppHandle;

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn normal_stop_delivers_through_normal_paste_after_focus_changes() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let app = AppHandle::default();
    begin(&app);
    fixture.call(Action::FocusB);
    prepare_stop(&app, OutputMode::Insert);
    deliver(take(&app), &app, "current focus".into()).expect("normal paste delivery");
    assert_eq!(app.effects().paste_calls, ["current focus"]);
    assert!(app.effects().clipboard_writes.is_empty());
    assert!(app.effects().notices.is_empty());
    assert_eq!(fixture.call(Action::ReadA), "before after");
}

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn clipboard_stop_does_not_insert_or_submit_to_any_control() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let app = AppHandle::default();
    begin(&app);
    fixture.call(Action::FocusB);
    prepare_stop(&app, OutputMode::ClipboardOnly);
    deliver(take(&app), &app, "clipboard only".into()).expect("clipboard completion");
    assert_eq!(fixture.call(Action::ReadA), "before after");
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
    assert_eq!(fixture.call(Action::ReadB), "untouched B");
    assert_eq!(app.effects().clipboard_writes, ["clipboard only"]);
    assert!(app.effects().paste_calls.is_empty());
    assert!(app.effects().notices.is_empty());
}
