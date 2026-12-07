#![cfg_attr(windows, allow(dead_code))]

// Exercise production focus tracking and keyboard/clipboard code without audio
// models or a WebView. Only Tauri state and notification delivery are shimmed.
#[path = "../../src/dictation_target/mod.rs"]
pub mod dictation_target;

#[cfg(windows)]
extern crate self as tauri;

#[cfg(windows)]
use std::any::Any;
#[cfg(windows)]
use std::ops::Deref;
#[cfg(windows)]
use std::sync::{Arc, Mutex};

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
}

#[cfg(windows)]
impl AppHandle {
    pub fn new() -> Self {
        Self(Arc::new(AppState {
            enigo: input::EnigoState::new().expect("real Windows input state"),
            notices: Mutex::new(Vec::new()),
        }))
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
}

#[cfg(windows)]
pub mod clipboard {
    use std::thread;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    use super::AppHandle;

    fn open_clipboard() {
        let deadline = Instant::now() + Duration::from_secs(2);
        while unsafe { OpenClipboard(Some(HWND::default())) }.is_err() {
            assert!(Instant::now() < deadline, "clipboard stayed busy");
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn write_text_to_clipboard(_app: &AppHandle, text: &str) -> Result<(), String> {
        let value: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        open_clipboard();
        unsafe { EmptyClipboard() }.map_err(|error| error.to_string())?;
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(value.as_slice())) }
            .map_err(|error| error.to_string())?;
        let data = unsafe { GlobalLock(memory) };
        assert!(!data.is_null());
        unsafe { std::ptr::copy_nonoverlapping(value.as_ptr(), data.cast::<u16>(), value.len()) };
        let _ = unsafe { GlobalUnlock(memory) };
        if let Err(error) =
            unsafe { SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))) }
        {
            let _ = unsafe { GlobalFree(Some(memory)) };
            return Err(error.to_string());
        }
        unsafe { CloseClipboard() }.map_err(|error| error.to_string())
    }

    pub fn read_text() -> String {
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
                    std::slice::from_raw_parts(
                        data.cast::<u16>(),
                        size / std::mem::size_of::<u16>(),
                    )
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
}

#[cfg(all(windows, test))]
mod native_fixture;
#[cfg(all(windows, test))]
mod windows_smoke;
