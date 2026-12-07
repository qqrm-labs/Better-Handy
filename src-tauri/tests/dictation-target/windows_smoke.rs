use crate::native_fixture::{Action, Fixture};
use crate::settings::{AutoSubmitKey, ClipboardHandling};
use crate::{clipboard, AppHandle};
use std::thread;
use std::time::{Duration, Instant};

fn native_diagnostics(fixture: &Fixture) -> String {
    format!(
        "clipboard={:?}; {}",
        crate::read_clipboard_text(),
        fixture.call(Action::Diagnostics)
    )
}

fn wait_until_with_diagnostics(
    description: &str,
    mut check: impl FnMut() -> bool,
    diagnostics: impl FnOnce() -> String,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !check() {
        if Instant::now() >= deadline {
            panic!("timed out waiting for {description}; {}", diagnostics());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "requires a dedicated Windows desktop"]
fn production_ctrl_v_and_ctrl_enter_insert_and_submit() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let app = AppHandle::new();
    app.configure(|settings| {
        settings.auto_submit = true;
        settings.auto_submit_key = AutoSubmitKey::CtrlEnter;
        settings.clipboard_handling = ClipboardHandling::CopyToClipboard;
    });
    fixture.call(Action::FocusB);
    clipboard::paste("dictation ".into(), app.clone()).unwrap();
    wait_until_with_diagnostics(
        "real Ctrl+V text in the field focused at delivery",
        || fixture.call(Action::ReadB) == "dictation untouched B",
        || {
            let native = native_diagnostics(&fixture);
            let direct = fixture.call(Action::PasteA);
            format!("{native}; direct_wm_paste_text={direct:?}")
        },
    );
    wait_until_with_diagnostics(
        "real Ctrl+Enter",
        || fixture.submit_count() == 1,
        || native_diagnostics(&fixture),
    );
    assert_eq!(fixture.call(Action::ReadA), "before after");
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
    assert_eq!(crate::read_clipboard_text(), "dictation ");
}
