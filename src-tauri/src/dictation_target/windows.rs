use super::TargetError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_TIMEOUT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayDestroy, SafeArrayGetDim, SafeArrayGetElement, SafeArrayGetElemsize,
    SafeArrayGetLBound, SafeArrayGetUBound,
};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Accessibility::{CUIAutomation8, IUIAutomation, IUIAutomationElement};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsWindow, GUITHREADINFO,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct FocusAnchor {
    foreground: usize,
    focused: usize,
    process_id: u32,
    thread_id: u32,
}

impl FocusAnchor {
    fn capture() -> Result<Self, TargetError> {
        let foreground = unsafe { GetForegroundWindow() };
        if foreground.0.is_null() {
            return Err(TargetError::Unavailable);
        }
        let foreground_thread = unsafe { GetWindowThreadProcessId(foreground, None) };
        let mut gui = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetGUIThreadInfo(foreground_thread, &mut gui) }
            .map_err(|_| TargetError::Unavailable)?;
        let focused = if gui.hwndFocus.0.is_null() {
            foreground
        } else {
            gui.hwndFocus
        };
        let mut process_id = 0;
        let thread_id = unsafe { GetWindowThreadProcessId(focused, Some(&mut process_id)) };
        if process_id == 0 || thread_id == 0 {
            return Err(TargetError::Unavailable);
        }
        Ok(Self {
            foreground: foreground.0 as usize,
            focused: focused.0 as usize,
            process_id,
            thread_id,
        })
    }

    fn validate(&self) -> Result<(), TargetError> {
        if Self::capture()? == *self {
            Ok(())
        } else {
            Err(TargetError::Changed)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CaretAnchor {
    window: usize,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl CaretAnchor {
    fn capture(thread_id: u32) -> Option<Self> {
        let mut gui = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetGUIThreadInfo(thread_id, &mut gui) }.ok()?;
        if gui.hwndCaret.0.is_null() {
            return None;
        }
        Some(Self {
            window: gui.hwndCaret.0 as usize,
            left: gui.rcCaret.left,
            top: gui.rcCaret.top,
            right: gui.rcCaret.right,
            bottom: gui.rcCaret.bottom,
        })
    }
}

/// The captured destination contains no text and imposes no editor capabilities.
/// UIA is used only to distinguish fields sharing one native window handle.
#[derive(Clone)]
pub struct TargetSnapshot {
    anchor: FocusAnchor,
    element_id: Option<Vec<i32>>,
    caret: Option<CaretAnchor>,
    active: Arc<AtomicBool>,
}

impl TargetSnapshot {
    #[cfg(test)]
    #[allow(dead_code)]
    pub fn capture() -> Result<Self, TargetError> {
        TargetCapture::begin().resolve(Arc::new(AtomicBool::new(true)))
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub fn capture_caret_only() -> Result<Self, TargetError> {
        TargetCapture::begin_caret_only().resolve(Arc::new(AtomicBool::new(true)))
    }

    pub fn validate(&self) -> Result<(), TargetError> {
        self.anchor.validate()?;
        let foreground = HWND(self.anchor.foreground as *mut std::ffi::c_void);
        let focused = HWND(self.anchor.focused as *mut std::ffi::c_void);
        if !unsafe { IsWindow(Some(foreground)) }.as_bool()
            || !unsafe { IsWindow(Some(focused)) }.as_bool()
        {
            return Err(TargetError::Unavailable);
        }
        struct OwnedHandle(HANDLE);
        impl Drop for OwnedHandle {
            fn drop(&mut self) {
                let _ = unsafe { CloseHandle(self.0) };
            }
        }
        let process = OwnedHandle(
            unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, self.anchor.process_id) }
                .map_err(|_| TargetError::Unavailable)?,
        );
        if unsafe { WaitForSingleObject(process.0, 0) } != WAIT_TIMEOUT {
            return Err(TargetError::Unavailable);
        }
        if let Some(expected) = &self.element_id {
            let current = focused_runtime_id(self.anchor.process_id).ok_or(TargetError::Changed)?;
            if &current != expected {
                return Err(TargetError::Changed);
            }
            self.anchor.validate()?;
        } else if let Some(expected) = self.caret {
            let current =
                CaretAnchor::capture(self.anchor.thread_id).ok_or(TargetError::Changed)?;
            if current != expected {
                return Err(TargetError::Changed);
            }
            self.anchor.validate()?;
        }
        Ok(())
    }

    pub fn is_current(&self) -> bool {
        self.active.load(Ordering::Acquire) && self.validate().is_ok()
    }
}

pub struct TargetCapture {
    anchor: Result<FocusAnchor, TargetError>,
    element_id: Option<Vec<i32>>,
    caret: Option<CaretAnchor>,
}

impl TargetCapture {
    pub fn begin() -> Self {
        Self::begin_internal(true)
    }

    #[cfg(test)]
    fn begin_caret_only() -> Self {
        Self::begin_internal(false)
    }

    fn begin_internal(capture_uia: bool) -> Self {
        let anchor = FocusAnchor::capture();
        let element_id = if capture_uia {
            anchor
                .as_ref()
                .ok()
                .and_then(|anchor| focused_runtime_id(anchor.process_id))
        } else {
            None
        };
        let caret = if element_id.is_none() {
            anchor
                .as_ref()
                .ok()
                .and_then(|anchor| CaretAnchor::capture(anchor.thread_id))
        } else {
            None
        };
        Self {
            anchor,
            element_id,
            caret,
        }
    }

    pub fn resolve(self, active: Arc<AtomicBool>) -> Result<TargetSnapshot, TargetError> {
        Ok(TargetSnapshot {
            anchor: self.anchor?,
            element_id: self.element_id,
            caret: self.caret,
            active,
        })
    }
}

struct ComApartment;
impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn focused_runtime_id(process_id: u32) -> Option<Vec<i32>> {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if com.is_err() {
        return None;
    }
    let _com = ComApartment;
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let element = unsafe { automation.GetFocusedElement() }.ok()?;
    if unsafe { element.CurrentProcessId() }.ok()? as u32 != process_id {
        return None;
    }
    runtime_id(&element).ok()
}

fn runtime_id(element: &IUIAutomationElement) -> Result<Vec<i32>, TargetError> {
    struct Array(*mut SAFEARRAY);
    impl Drop for Array {
        fn drop(&mut self) {
            let _ = unsafe { SafeArrayDestroy(self.0) };
        }
    }
    let array = Array(unsafe { element.GetRuntimeId() }.map_err(|_| TargetError::Unavailable)?);
    if array.0.is_null()
        || unsafe { SafeArrayGetDim(array.0) } != 1
        || unsafe { SafeArrayGetElemsize(array.0) } != 4
    {
        return Err(TargetError::Unavailable);
    }
    let lower = unsafe { SafeArrayGetLBound(array.0, 1) }.map_err(|_| TargetError::Unavailable)?;
    let upper = unsafe { SafeArrayGetUBound(array.0, 1) }.map_err(|_| TargetError::Unavailable)?;
    if upper < lower || i64::from(upper) - i64::from(lower) > 64 {
        return Err(TargetError::Unavailable);
    }
    let mut result = Vec::new();
    for index in lower..=upper {
        let mut value = 0_i32;
        unsafe { SafeArrayGetElement(array.0, &index, (&mut value as *mut i32).cast()) }
            .map_err(|_| TargetError::Unavailable)?;
        result.push(value);
    }
    Ok(result)
}
