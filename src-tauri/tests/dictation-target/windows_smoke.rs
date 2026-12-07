use crate::dictation_target::TargetSnapshot;
use crate::native_fixture::{Action, Fixture};
use crate::settings::{AutoSubmitKey, ClipboardHandling, PasteMethod};
use crate::{clipboard, paste_tx, AppHandle};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationTextPattern, TreeScope_Descendants,
    UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, PostMessageW, SetForegroundWindow, WM_CLOSE,
};

fn wait_until(description: &str, mut check: impl FnMut() -> bool) {
    wait_until_with_diagnostics(description, &mut check, String::new);
}

fn native_diagnostics(fixture: &Fixture, target: &TargetSnapshot) -> String {
    format!(
        "target_current={}; clipboard={:?}; {}",
        target.is_current(),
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
    let target = TargetSnapshot::capture().expect("capture target before production chords");
    assert!(
        target.is_current(),
        "target changed before production chords"
    );
    clipboard::paste_with_target("dictation ".into(), app.clone(), Some(target.clone()), true)
        .unwrap();
    wait_until_with_diagnostics(
        "real Ctrl+V text",
        || fixture.call(Action::ReadA) == "before dictation after",
        || {
            let native = native_diagnostics(&fixture, &target);
            let direct = fixture.call(Action::PasteA);
            format!("{native}; direct_wm_paste_text={direct:?}")
        },
    );
    wait_until_with_diagnostics(
        "real Ctrl+Enter",
        || fixture.submit_count() == 1,
        || native_diagnostics(&fixture, &target),
    );
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
    assert_eq!(fixture.call(Action::ReadB), "untouched B");
    assert_eq!(crate::read_clipboard_text(), "dictation ");
}

#[test]
#[ignore = "requires a dedicated Windows desktop"]
fn reliable_paste_insert_and_submit_matches_current_settings() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let target = TargetSnapshot::capture().unwrap();
    let diagnostic_target = target.clone();
    let app = AppHandle::new();
    let mut enigo = enigo::Enigo::new(&enigo::Settings::default()).unwrap();
    paste_tx::try_reliable_paste(
        "dictation ",
        &app,
        &PasteMethod::CtrlV,
        &mut enigo,
        paste_tx::ReliablePasteOptions {
            auto_submit: true,
            auto_submit_key: AutoSubmitKey::CtrlEnter,
            clipboard_handling: ClipboardHandling::CopyToClipboard,
            target: Some(target),
            notify_delivery_failure: true,
        },
    )
    .unwrap();
    wait_until_with_diagnostics(
        "reliable paste text",
        || fixture.call(Action::ReadA) == "before dictation after",
        || native_diagnostics(&fixture, &diagnostic_target),
    );
    wait_until_with_diagnostics(
        "reliable Ctrl+Enter",
        || fixture.submit_count() == 1,
        || native_diagnostics(&fixture, &diagnostic_target),
    );
    assert_eq!(crate::read_clipboard_text(), "dictation ");
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
}

#[test]
#[ignore = "requires a dedicated Windows desktop"]
fn reliable_paste_focus_change_cancels_insert_and_submit() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let target = TargetSnapshot::capture().unwrap();
    fixture.call(Action::FocusOtherField);
    let app = AppHandle::new();
    let mut enigo = enigo::Enigo::new(&enigo::Settings::default()).unwrap();
    paste_tx::try_reliable_paste(
        "must not be inserted",
        &app,
        &PasteMethod::CtrlV,
        &mut enigo,
        paste_tx::ReliablePasteOptions {
            auto_submit: true,
            auto_submit_key: AutoSubmitKey::CtrlEnter,
            clipboard_handling: ClipboardHandling::DontModify,
            target: Some(target),
            notify_delivery_failure: true,
        },
    )
    .unwrap();
    thread::sleep(Duration::from_millis(400));
    assert_eq!(fixture.call(Action::ReadA), "before after");
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
    assert_eq!(fixture.submit_count(), 0);
    assert_eq!(crate::read_clipboard_text(), "must not be inserted");
    assert_eq!(app.notices(), ["fallback:Changed"]);
}

#[test]
#[ignore = "requires a dedicated Windows desktop"]
fn reliable_error_with_focus_change_retains_complete_text() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let target = TargetSnapshot::capture().unwrap();
    let app = AppHandle::new();
    app.configure(|settings| {
        settings.reliable_paste = true;
        settings.auto_submit = true;
        settings.auto_submit_key = AutoSubmitKey::CtrlEnter;
        settings.clipboard_handling = ClipboardHandling::DontModify;
    });
    paste_tx::fail_next_publish_for_test(fixture.focus_other_callback());
    clipboard::paste_with_target(
        "complete text after reliable error".into(),
        app.clone(),
        Some(target),
        true,
    )
    .unwrap();
    thread::sleep(Duration::from_millis(400));
    assert_eq!(fixture.call(Action::ReadA), "before after");
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
    assert_eq!(fixture.submit_count(), 0);
    assert_eq!(
        crate::read_clipboard_text(),
        "complete text after reliable error"
    );
    assert_eq!(app.notices(), ["fallback:Changed"]);
}

struct ComApartment;
impl ComApartment {
    fn enter() -> Self {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
        Self
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Terminal {
    window: HWND,
}

impl Terminal {
    fn launch() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let title = format!("BetterHandySmoke-{}-{unique}", std::process::id());
        let shell_title = format!("title {title}");
        let mut launcher = std::process::Command::new("wt.exe")
            .args([
                "-w",
                "new",
                "new-tab",
                "--title",
                &title,
                "cmd.exe",
                "/k",
                &shell_title,
            ])
            .spawn()
            .expect("Windows Terminal is required for the terminal smoke test");
        let status = launcher.wait().expect("wait for Windows Terminal launcher");
        assert!(
            status.success(),
            "Windows Terminal launcher failed: {status}"
        );
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(window) = find_window(&title) {
                let foreground_deadline = Instant::now() + Duration::from_secs(3);
                while unsafe { GetForegroundWindow() } != window {
                    let _ = unsafe { SetForegroundWindow(window) };
                    assert!(Instant::now() < foreground_deadline);
                    thread::sleep(Duration::from_millis(25));
                }
                thread::sleep(Duration::from_millis(500));
                return Self { window };
            }
            assert!(Instant::now() < deadline, "Windows Terminal did not open");
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn text(&self, automation: &IUIAutomation) -> String {
        let root = unsafe { automation.ElementFromHandle(self.window) }.unwrap();
        let condition = unsafe { automation.CreateTrueCondition() }.unwrap();
        let elements = unsafe { root.FindAll(TreeScope_Descendants, &condition) }.unwrap();
        let mut result = String::new();
        for index in 0..unsafe { elements.Length() }.unwrap() {
            let element = unsafe { elements.GetElement(index) }.unwrap();
            if let Ok(pattern) = unsafe {
                element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            } {
                let document = unsafe { pattern.DocumentRange() }.unwrap();
                let text = unsafe { document.GetText(1_000_000) }.unwrap();
                result.push_str(&String::from_utf16(&text).unwrap());
            }
        }
        result
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = unsafe { PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

fn find_window(title: &str) -> Option<HWND> {
    struct Search<'a> {
        title: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        let search = unsafe { &mut *(data.0 as *mut Search<'_>) };
        let mut title = [0_u16; 1024];
        let length = unsafe { GetWindowTextW(window, &mut title) }.max(0) as usize;
        if String::from_utf16_lossy(&title[..length]).contains(search.title) {
            search.found = Some(window);
            return false.into();
        }
        true.into()
    }
    let mut search = Search { title, found: None };
    let _ = unsafe {
        EnumWindows(
            Some(visit),
            LPARAM((&mut search as *mut Search<'_>) as isize),
        )
    };
    search.found
}

#[test]
#[ignore = "requires Windows Terminal and a dedicated Windows desktop"]
fn windows_terminal_receives_reliable_paste_and_submit() {
    let _com = ComApartment::enter();
    let terminal = Terminal::launch();
    let target = TargetSnapshot::capture().unwrap();
    let diagnostic_target = target.clone();
    let app = AppHandle::new();
    let mut enigo = enigo::Enigo::new(&enigo::Settings::default()).unwrap();
    paste_tx::try_reliable_paste(
        "echo better-handy-smoke & echo BETTER_HANDY_SUBMITTED ",
        &app,
        &PasteMethod::CtrlV,
        &mut enigo,
        paste_tx::ReliablePasteOptions {
            auto_submit: true,
            auto_submit_key: AutoSubmitKey::Enter,
            clipboard_handling: ClipboardHandling::CopyToClipboard,
            target: Some(target),
            notify_delivery_failure: true,
        },
    )
    .unwrap();
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
    wait_until_with_diagnostics(
        "terminal paste",
        || terminal.text(&automation).contains("better-handy-smoke"),
        || {
            format!(
                "target_current={}; terminal_text={:?}",
                diagnostic_target.is_current(),
                terminal.text(&automation)
            )
        },
    );
    wait_until_with_diagnostics(
        "terminal Enter execution",
        || {
            terminal
                .text(&automation)
                .matches("BETTER_HANDY_SUBMITTED")
                .count()
                >= 2
        },
        || {
            format!(
                "target_current={}; terminal_text={:?}",
                diagnostic_target.is_current(),
                terminal.text(&automation)
            )
        },
    );
}
