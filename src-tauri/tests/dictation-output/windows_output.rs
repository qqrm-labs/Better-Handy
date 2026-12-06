//! Real Windows focus controls with the normal paste transport replaced by a
//! recording fake. Actual keyboard/clipboard delivery is covered by the native
//! smoke tests in the dictation-target harness.

use crate::dictation_output::{begin, deliver, prepare_stop, take, OutputMode};
use crate::native_fixture::{Action, Fixture};
use crate::settings::DictationTarget;
use crate::AppHandle;

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn unchanged_start_target_uses_normal_paste_path() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let app = AppHandle::default();
    app.configure(|settings| {
        settings.dictation_target = DictationTarget::RecordingStart;
        settings.notify_delivery_failure = true;
    });
    begin(&app);
    prepare_stop(&app, OutputMode::Insert);
    deliver(take(&app), &app, "dictation".into()).expect("normal paste delivery");
    assert_eq!(app.effects().paste_calls, ["dictation"]);
    assert!(app.effects().clipboard_writes.is_empty());
    assert!(app.effects().notices.is_empty());
    assert_eq!(fixture.call(Action::ReadA), "before after");
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
}

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn start_capture_never_follows_later_stop_focus() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let app = AppHandle::default();
    app.configure(|settings| settings.notify_delivery_failure = true);
    begin(&app);
    fixture.call(Action::FocusB);
    prepare_stop(&app, OutputMode::Insert);
    deliver(take(&app), &app, "start target".into()).expect("clipboard fallback");
    assert_eq!(fixture.call(Action::ReadA), "before after");
    assert_eq!(fixture.call(Action::ReadB), "untouched B");
    assert_eq!(app.effects().clipboard_writes, ["start target"]);
    assert!(app.effects().paste_calls.is_empty());
    assert_eq!(app.effects().notices, ["fallback:Changed"]);
}

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn end_destination_is_checked_again_after_recognition() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusB);
    let app = AppHandle::default();
    app.configure(|settings| {
        settings.dictation_target = DictationTarget::RecordingEnd;
        settings.notify_delivery_failure = true;
    });
    begin(&app);
    fixture.call(Action::FocusA(7, 7));
    prepare_stop(&app, OutputMode::Insert);
    let output = take(&app);
    fixture.call(Action::FocusOtherField);
    deliver(output, &app, "end target".into()).expect("clipboard fallback");
    assert_eq!(fixture.call(Action::ReadA), "before after");
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
    assert_eq!(app.effects().clipboard_writes, ["end target"]);
    assert!(app.effects().paste_calls.is_empty());
}

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn destroyed_target_keeps_the_complete_text_in_clipboard() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let app = AppHandle::default();
    app.configure(|settings| settings.notify_delivery_failure = true);
    begin(&app);
    prepare_stop(&app, OutputMode::Insert);
    let output = take(&app);
    fixture.call(Action::DestroyA);
    fixture.call(Action::FocusB);
    let text = "Complete dictated text\nincluding the final line 🦀";
    deliver(output, &app, text.into()).expect("clipboard fallback");
    assert_eq!(fixture.call(Action::ReadB), "untouched B");
    assert_eq!(app.effects().clipboard_writes, [text]);
    let notices = app.effects().notices;
    assert!(notices == ["fallback:Unavailable"] || notices == ["fallback:Changed"]);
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
    assert_eq!(fixture.call(Action::ReadB), "untouched B");
    assert_eq!(app.effects().clipboard_writes, ["clipboard only"]);
    assert!(app.effects().paste_calls.is_empty());
    assert!(app.effects().notices.is_empty());
}
