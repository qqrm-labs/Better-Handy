#![cfg_attr(windows, allow(dead_code))]

// Exercise production focus tracking and keyboard/clipboard code without audio
// models or a WebView. Only Tauri state and notification delivery are shimmed.
#[path = "../../src/dictation_target/mod.rs"]
pub mod dictation_target;

#[cfg(windows)]
extern crate self as tauri;
#[cfg(windows)]
extern crate self as tauri_plugin_clipboard_manager;

#[cfg(windows)]
use std::any::Any;
#[cfg(windows)]
use std::ops::Deref;
#[cfg(windows)]
use std::sync::{Arc, Mutex};

#[cfg(windows)]
#[path = "../../src/clipboard.rs"]
pub mod clipboard;
#[cfg(windows)]
#[path = "../../src/input.rs"]
pub mod input;
#[cfg(windows)]
#[path = "../../src/paste_tx/mod.rs"]
pub mod paste_tx;

#[cfg(windows)]
pub struct State<'a, T: Send + Sync + 'static> {
    value: &'a T,
}

#[cfg(windows)]
impl<T: Send + Sync + 'static> Deref for State<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        self.value
    }
}

#[cfg(windows)]
pub trait Manager {
    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<'_, T>>;
}

#[cfg(windows)]
#[derive(Clone)]
pub struct AppHandle(Arc<AppState>);

#[cfg(windows)]
struct AppState {
    enigo: input::EnigoState,
    notices: Mutex<Vec<String>>,
    settings: Mutex<settings::AppSettings>,
}

#[cfg(windows)]
impl AppHandle {
    pub fn new() -> Self {
        Self(Arc::new(AppState {
            enigo: input::EnigoState::new().expect("real Windows input state"),
            notices: Mutex::new(Vec::new()),
            settings: Mutex::new(settings::AppSettings::default()),
        }))
    }

    pub fn configure(&self, update: impl FnOnce(&mut settings::AppSettings)) {
        update(&mut self.0.settings.lock().unwrap());
    }

    pub fn notices(&self) -> Vec<String> {
        self.0.notices.lock().unwrap().clone()
    }
}

#[cfg(windows)]
impl Default for AppHandle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl Manager for AppHandle {
    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<'_, T>> {
        (&self.0.enigo as &dyn Any)
            .downcast_ref()
            .map(|value| State { value })
    }
}

#[cfg(windows)]
pub mod settings {
    use super::AppHandle;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum AutoSubmitKey {
        #[default]
        Enter,
        CtrlEnter,
        CmdEnter,
    }
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum ClipboardHandling {
        #[default]
        DontModify,
        CopyToClipboard,
    }
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum PasteMethod {
        #[default]
        CtrlV,
        Direct,
        None,
        ShiftInsert,
        CtrlShiftV,
        ExternalScript,
    }

    #[derive(Clone, Debug, Default)]
    pub struct AppSettings {
        pub append_trailing_space: bool,
        pub paste_method: PasteMethod,
        pub reliable_paste: bool,
        pub auto_submit: bool,
        pub auto_submit_key: AutoSubmitKey,
        pub clipboard_handling: ClipboardHandling,
        pub paste_delay_ms: u64,
        pub paste_delay_after_ms: u64,
        pub external_script_path: Option<String>,
    }

    pub fn get_settings(app: &AppHandle) -> AppSettings {
        app.0.settings.lock().unwrap().clone()
    }
}

#[cfg(windows)]
pub mod notifications {
    use super::AppHandle;

    #[derive(Debug)]
    pub enum DeliveryFailureReason {
        Unavailable,
        Changed,
    }

    pub fn show_delivery_fallback(app: &AppHandle, reason: DeliveryFailureReason) {
        app.0
            .notices
            .lock()
            .unwrap()
            .push(format!("fallback:{reason:?}"));
    }

    pub fn show_clipboard_error(app: &AppHandle) {
        app.0.notices.lock().unwrap().push("clipboard_error".into());
    }

    pub fn show_auto_submit_skipped(app: &AppHandle) {
        app.0
            .notices
            .lock()
            .unwrap()
            .push("auto_submit_skipped".into());
    }
}

#[cfg(windows)]
#[derive(Clone)]
pub struct ClipboardImage;

#[cfg(windows)]
pub struct Clipboard;

#[cfg(windows)]
pub trait ClipboardExt {
    fn clipboard(&self) -> Clipboard;
}

#[cfg(windows)]
impl ClipboardExt for AppHandle {
    fn clipboard(&self) -> Clipboard {
        Clipboard
    }
}

#[cfg(windows)]
impl Clipboard {
    pub fn read_text(&self) -> Result<String, String> {
        Ok(read_clipboard_text())
    }

    pub fn write_text(&self, text: &str) -> Result<(), String> {
        write_clipboard_text(text)
    }

    pub fn read_image(&self) -> Result<ClipboardImage, String> {
        Err("clipboard image fixtures are not supported".into())
    }

    pub fn write_image(&self, _image: &ClipboardImage) -> Result<(), String> {
        Err("clipboard image fixtures are not supported".into())
    }

    pub fn clear(&self) -> Result<(), String> {
        write_clipboard_text("")
    }
}

#[cfg(windows)]
fn open_clipboard() {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while unsafe {
        windows::Win32::System::DataExchange::OpenClipboard(Some(
            windows::Win32::Foundation::HWND::default(),
        ))
    }
    .is_err()
    {
        assert!(
            std::time::Instant::now() < deadline,
            "clipboard stayed busy"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(windows)]
fn write_clipboard_text(text: &str) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    let value: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    open_clipboard();
    unsafe { EmptyClipboard() }.map_err(|error| error.to_string())?;
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(value.as_slice())) }
        .map_err(|error| error.to_string())?;
    let data = unsafe { GlobalLock(memory) };
    assert!(!data.is_null());
    unsafe { std::ptr::copy_nonoverlapping(value.as_ptr(), data.cast::<u16>(), value.len()) };
    let _ = unsafe { GlobalUnlock(memory) };
    if let Err(error) = unsafe { SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))) }
    {
        let _ = unsafe { GlobalFree(Some(memory)) };
        let _ = unsafe { CloseClipboard() };
        return Err(error.to_string());
    }
    unsafe { CloseClipboard() }.map_err(|error| error.to_string())
}

#[cfg(windows)]
pub fn read_clipboard_text() -> String {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    open_clipboard();
    let result = unsafe { GetClipboardData(CF_UNICODETEXT.0 as u32) }
        .ok()
        .and_then(|handle| {
            let global = HGLOBAL(handle.0);
            let size = unsafe { GlobalSize(global) };
            let data = unsafe { GlobalLock(global) };
            if data.is_null() {
                return None;
            }
            let units = unsafe {
                std::slice::from_raw_parts(data.cast::<u16>(), size / std::mem::size_of::<u16>())
            };
            let end = units
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(units.len());
            let text = String::from_utf16(&units[..end]).ok();
            let _ = unsafe { GlobalUnlock(global) };
            text
        })
        .unwrap_or_default();
    let _ = unsafe { CloseClipboard() };
    result
}

#[cfg(all(windows, test))]
mod native_fixture;
#[cfg(all(windows, test))]
mod windows_smoke;
