use crate::dictation_target::{TargetCapture, TargetError, TargetSnapshot};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_RETURN, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, PeekMessageW, PostThreadMessageW,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    TranslateMessage, UnregisterClassW, ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC, MSG,
    PM_REMOVE, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_GETTEXT, WM_GETTEXTLENGTH,
    WM_KEYDOWN, WM_PASTE, WM_SETTEXT, WNDCLASSW, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_TABSTOP,
    WS_VISIBLE,
};

const WAKE: u32 = WM_APP + 0x71;
const WAIT: Duration = Duration::from_secs(10);
static FIXTURE_LOCK: Mutex<()> = Mutex::new(());
static SUBMIT_COUNT: AtomicUsize = AtomicUsize::new(0);
static V_KEY_COUNT: AtomicUsize = AtomicUsize::new(0);
static V_WITHOUT_CTRL_COUNT: AtomicUsize = AtomicUsize::new(0);
static PASTE_COUNT: AtomicUsize = AtomicUsize::new(0);

pub(crate) enum Action {
    FocusA(usize, usize),
    FocusOtherField,
    FocusB,
    SetA(String),
    ReadA,
    ReadOther,
    ReadB,
    #[allow(dead_code)]
    Diagnostics,
    #[allow(dead_code)]
    PasteA,
    DestroyA,
    Stop,
}

struct Request {
    action: Action,
    reply: mpsc::Sender<String>,
}

pub(crate) struct Fixture {
    sender: mpsc::Sender<Request>,
    thread_id: u32,
    worker: Option<thread::JoinHandle<()>>,
    _serial: MutexGuard<'static, ()>,
}

impl Fixture {
    pub(crate) fn start() -> Self {
        let serial = FIXTURE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        SUBMIT_COUNT.store(0, Ordering::Release);
        V_KEY_COUNT.store(0, Ordering::Release);
        V_WITHOUT_CTRL_COUNT.store(0, Ordering::Release);
        PASTE_COUNT.store(0, Ordering::Release);
        let (sender, receiver) = mpsc::channel();
        let (ready, result) = mpsc::channel();
        let worker = thread::spawn(move || fixture_thread(receiver, ready));
        Self {
            sender,
            thread_id: result.recv_timeout(WAIT).expect("fixture ready"),
            worker: Some(worker),
            _serial: serial,
        }
    }

    pub(crate) fn call(&self, action: Action) -> String {
        let (reply, result) = mpsc::channel();
        self.sender.send(Request { action, reply }).unwrap();
        unsafe { PostThreadMessageW(self.thread_id, WAKE, WPARAM(0), LPARAM(0)) }.unwrap();
        result.recv_timeout(WAIT).expect("fixture operation")
    }

    #[allow(dead_code)]
    pub(crate) fn submit_count(&self) -> usize {
        SUBMIT_COUNT.load(Ordering::Acquire)
    }

    #[allow(dead_code)]
    pub(crate) fn focus_other_callback(&self) -> impl Fn() + Send + 'static {
        let sender = self.sender.clone();
        let thread_id = self.thread_id;
        move || {
            let (reply, result) = mpsc::channel();
            sender
                .send(Request {
                    action: Action::FocusOtherField,
                    reply,
                })
                .unwrap();
            unsafe { PostThreadMessageW(thread_id, WAKE, WPARAM(0), LPARAM(0)) }.unwrap();
            result.recv_timeout(WAIT).expect("fixture focus change");
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let (reply, result) = mpsc::channel();
        if self
            .sender
            .send(Request {
                action: Action::Stop,
                reply,
            })
            .is_ok()
            && unsafe { PostThreadMessageW(self.thread_id, WAKE, WPARAM(0), LPARAM(0)) }.is_ok()
        {
            let _ = result.recv_timeout(WAIT);
        }
        if let Some(worker) = self.worker.take() {
            if let Err(error) = worker.join() {
                if !thread::panicking() {
                    std::panic::resume_unwind(error);
                }
            }
        }
    }
}

struct FixtureWindows {
    top_a: HWND,
    top_b: HWND,
    instance: HINSTANCE,
}

impl Drop for FixtureWindows {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.top_a) };
        let _ = unsafe { DestroyWindow(self.top_b) };
        let _ = unsafe { UnregisterClassW(w!("HandyPinnedTargetFixture"), Some(self.instance)) };
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

fn set_value(hwnd: HWND, value: &str) {
    let text = wide(value);
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETTEXT,
            Some(WPARAM(0)),
            Some(LPARAM(text.as_ptr() as isize)),
        )
    };
}

fn read_value(hwnd: HWND) -> String {
    let length = unsafe { SendMessageW(hwnd, WM_GETTEXTLENGTH, None, None) }.0 as usize;
    let mut value = vec![0_u16; length + 1];
    let copied = unsafe {
        SendMessageW(
            hwnd,
            WM_GETTEXT,
            Some(WPARAM(value.len())),
            Some(LPARAM(value.as_mut_ptr() as isize)),
        )
    }
    .0 as usize;
    String::from_utf16(&value[..copied]).unwrap()
}

fn focus(top: HWND, edit: HWND) {
    let _ = unsafe { ShowWindow(top, SW_SHOW) };
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let _ = unsafe { SetForegroundWindow(top) };
        let _ = unsafe { SetFocus(Some(edit)) };
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if unsafe { GetForegroundWindow() } == top && unsafe { GetFocus() } == edit {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "fixture could not acquire real foreground/focus"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let control_down = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
    if message == WM_KEYDOWN && wparam.0 == VK_V.0 as usize {
        V_KEY_COUNT.fetch_add(1, Ordering::AcqRel);
        if !control_down {
            V_WITHOUT_CTRL_COUNT.fetch_add(1, Ordering::AcqRel);
        }
    }
    if message == WM_PASTE {
        PASTE_COUNT.fetch_add(1, Ordering::AcqRel);
    }
    if message == WM_KEYDOWN && wparam.0 == VK_RETURN.0 as usize && control_down {
        SUBMIT_COUNT.fetch_add(1, Ordering::AcqRel);
        return LRESULT(0);
    }
    let previous = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    let previous: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
        unsafe { std::mem::transmute(previous) };
    unsafe { CallWindowProcW(Some(previous), hwnd, message, wparam, lparam) }
}

fn subclass_edit(hwnd: HWND) {
    unsafe {
        let previous =
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, edit_proc as *const () as usize as isize);
        assert_ne!(previous, 0, "failed to subclass fixture edit");
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, previous);
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn fixture_thread(receiver: mpsc::Receiver<Request>, ready: mpsc::Sender<u32>) {
    let instance = HINSTANCE(unsafe { GetModuleHandleW(None) }.unwrap().0);
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: w!("HandyPinnedTargetFixture"),
        ..Default::default()
    };
    assert_ne!(unsafe { RegisterClassW(&class) }, 0);
    let make_window = |title: PCWSTR, visible: bool| {
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("HandyPinnedTargetFixture"),
                title,
                WS_OVERLAPPEDWINDOW | if visible { WS_VISIBLE } else { WINDOW_STYLE(0) },
                100,
                100,
                500,
                240,
                None,
                None,
                Some(instance),
                None,
            )
        }
        .unwrap()
    };
    let top_a = make_window(w!("Handy fixture document A"), true);
    let top_b = make_window(w!("Handy fixture document B"), false);
    let _windows = FixtureWindows {
        top_a,
        top_b,
        instance,
    };
    let make_edit = |parent: HWND, y: i32| {
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Edit"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                10,
                y,
                450,
                50,
                Some(parent),
                None,
                Some(instance),
                None,
            )
        }
        .unwrap()
    };
    let edit_a = make_edit(top_a, 10);
    let other_field = make_edit(top_a, 80);
    let edit_b = make_edit(top_b, 10);
    for edit in [edit_a, other_field, edit_b] {
        subclass_edit(edit);
    }
    set_value(edit_a, "before after");
    set_value(other_field, "untouched sibling");
    set_value(edit_b, "untouched B");
    ready.send(unsafe { GetCurrentThreadId() }).unwrap();
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        while let Ok(request) = receiver.try_recv() {
            let response = match request.action {
                Action::FocusA(start, end) => {
                    focus(top_a, edit_a);
                    unsafe {
                        SendMessageW(
                            edit_a,
                            EM_SETSEL,
                            Some(WPARAM(start)),
                            Some(LPARAM(end as isize)),
                        )
                    };
                    String::new()
                }
                Action::FocusOtherField => {
                    focus(top_a, other_field);
                    String::new()
                }
                Action::FocusB => {
                    focus(top_b, edit_b);
                    String::new()
                }
                Action::SetA(value) => {
                    set_value(edit_a, &value);
                    String::new()
                }
                Action::ReadA => read_value(edit_a),
                Action::ReadOther => read_value(other_field),
                Action::ReadB => read_value(edit_b),
                Action::Diagnostics => format!(
                    "text={:?}; other={:?}; v_keydown={}; v_without_ctrl={}; wm_paste={}; ctrl_enter={}",
                    read_value(edit_a),
                    read_value(other_field),
                    V_KEY_COUNT.load(Ordering::Acquire),
                    V_WITHOUT_CTRL_COUNT.load(Ordering::Acquire),
                    PASTE_COUNT.load(Ordering::Acquire),
                    SUBMIT_COUNT.load(Ordering::Acquire),
                ),
                Action::PasteA => {
                    unsafe {
                        SendMessageW(edit_a, WM_PASTE, Some(WPARAM(0)), Some(LPARAM(0)));
                    }
                    read_value(edit_a)
                }
                Action::DestroyA => {
                    unsafe { DestroyWindow(edit_a) }.unwrap();
                    String::new()
                }
                Action::Stop => {
                    let _ = request.reply.send(String::new());
                    return;
                }
            };
            let _ = request.reply.send(response);
        }
    }
}

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn unchanged_focus_ignores_text_capabilities_and_caret() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let target = TargetSnapshot::capture().expect("capture real edit A");
    fixture.call(Action::SetA("application changed this".into()));
    fixture.call(Action::FocusA(2, 2));
    assert!(target.is_current());
}

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn same_hwnd_caret_fallback_detects_logical_field_change() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let target = TargetSnapshot::capture_caret_only().unwrap();
    fixture.call(Action::FocusA(7, 7));
    assert!(target.is_current());
    fixture.call(Action::FocusA(2, 2));
    assert!(!target.is_current());
}

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn sibling_field_and_other_window_invalidate_target() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(7, 7));
    let target = TargetSnapshot::capture().expect("capture real edit A");
    fixture.call(Action::FocusOtherField);
    assert!(!target.is_current());

    fixture.call(Action::FocusA(7, 7));
    let target = TargetSnapshot::capture().expect("capture edit A again");
    fixture.call(Action::FocusB);
    assert!(!target.is_current());
    assert_eq!(fixture.call(Action::ReadOther), "untouched sibling");
    assert_eq!(fixture.call(Action::ReadB), "untouched B");
}

#[test]
#[ignore = "requires a Windows desktop; run explicitly in the Windows safety job"]
fn destroyed_or_cancelled_target_is_not_current() {
    let fixture = Fixture::start();
    fixture.call(Action::FocusA(0, 0));
    let active = Arc::new(AtomicBool::new(true));
    let target = TargetCapture::begin().resolve(active.clone()).unwrap();
    active.store(false, Ordering::Release);
    assert!(!target.is_current());

    fixture.call(Action::FocusA(0, 0));
    let target = TargetSnapshot::capture().unwrap();
    fixture.call(Action::DestroyA);
    fixture.call(Action::FocusB);
    assert_eq!(target.validate(), Err(TargetError::Changed));
}
