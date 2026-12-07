//! Per-recording output ownership. A stop command fixes the output mode before
//! recognition; only that recording may deliver the resulting text.

pub use policy::OutputMode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};

mod policy;

#[derive(Default)]
pub struct DictationOutputState(Mutex<OutputState>);

#[derive(Default)]
struct OutputState {
    active: Option<Arc<AtomicBool>>,
    recording: Option<Arc<AtomicBool>>,
    prepared: Option<PreparedOutput>,
}

/// Owned by the asynchronous transcription task, never by the next recording.
pub struct PreparedOutput {
    active: Arc<AtomicBool>,
    mode: OutputMode,
}

pub fn begin(app: &AppHandle) {
    cancel(app);
    let Some(state) = app.try_state::<DictationOutputState>() else {
        return;
    };
    let active = Arc::new(AtomicBool::new(true));
    match state.0.lock() {
        Ok(mut state) => {
            state.active = Some(Arc::clone(&active));
            state.recording = Some(active);
        }
        Err(_) => {
            log::error!("Dictation output state is unavailable; output will stay in clipboard")
        }
    };
}

/// Runs at the accepted stop edge, before microphone tail capture or ASR.
pub fn prepare_stop(app: &AppHandle, mode: OutputMode) {
    let Some(state) = app.try_state::<DictationOutputState>() else {
        return;
    };
    let active = state
        .0
        .lock()
        .ok()
        .and_then(|mut state| state.recording.take());
    let Some(active) = active else { return };
    let prepared = PreparedOutput { active, mode };
    if let Ok(mut state) = state.0.lock() {
        if prepared.active.load(Ordering::Acquire)
            && state
                .active
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(active, &prepared.active))
        {
            state.prepared = Some(prepared);
        }
    };
}

pub fn take(app: &AppHandle) -> Option<PreparedOutput> {
    let state = app.try_state::<DictationOutputState>()?;
    let prepared = state.0.lock().ok()?.prepared.take();
    prepared
}

/// Invalidate also the output already owned by an ASR/delivery task.
pub fn cancel(app: &AppHandle) {
    let Some(state) = app.try_state::<DictationOutputState>() else {
        return;
    };
    if let Ok(mut state) = state.0.lock() {
        if let Some(active) = state.active.take() {
            active.store(false, Ordering::Release);
        }
        state.recording = None;
        state.prepared = None;
    };
}

fn copy_to_clipboard(app: &AppHandle, text: &str) -> Result<(), String> {
    crate::clipboard::write_text_to_clipboard(app, text).inspect_err(|_| {
        crate::notifications::show_clipboard_error(app);
    })
}

/// Clipboard writes use the normal clipboard, including Win+V history. Normal
/// insertion goes to whichever field is focused when delivery occurs.
pub fn deliver(
    output: Option<PreparedOutput>,
    app: &AppHandle,
    text: String,
) -> Result<(), String> {
    let Some(output) = output else {
        return copy_to_clipboard(app, &text);
    };
    if !output.active.load(Ordering::Acquire) {
        return Ok(());
    }
    if output.mode == OutputMode::ClipboardOnly {
        copy_to_clipboard(app, &text)
    } else {
        crate::utils::paste(text, app.clone())
    }
}
