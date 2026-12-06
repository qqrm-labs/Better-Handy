//! Per-recording output ownership. A stop command fixes the destination before
//! recognition; only that recording may deliver the resulting text.

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) mod policy;

pub use policy::OutputMode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};

#[cfg(windows)]
use crate::dictation_target::{TargetCapture, TargetError};
#[cfg(windows)]
use crate::settings::DictationTarget;

#[derive(Default)]
pub struct DictationOutputState(Mutex<OutputState>);

#[derive(Default)]
struct OutputState {
    active: Option<Arc<AtomicBool>>,
    recording: Option<RecordingOutput>,
    prepared: Option<PreparedOutput>,
}

struct RecordingOutput {
    active: Arc<AtomicBool>,
    #[cfg(windows)]
    notify_delivery_failure: bool,
    #[cfg(windows)]
    target: policy::RecordingTarget<TargetCapture>,
}

/// Owned by the asynchronous transcription task, never by the next recording.
pub struct PreparedOutput {
    active: Arc<AtomicBool>,
    mode: OutputMode,
    #[cfg(windows)]
    notify_delivery_failure: bool,
    #[cfg(windows)]
    target: Option<TargetCapture>,
}

/// Called before recording UI/model work can change the focused control.
pub fn begin(app: &AppHandle) {
    cancel(app);
    let Some(state) = app.try_state::<DictationOutputState>() else {
        return;
    };
    let active = Arc::new(AtomicBool::new(true));
    #[cfg(windows)]
    let settings = crate::settings::get_settings(app);
    let recording = RecordingOutput {
        active: Arc::clone(&active),
        #[cfg(windows)]
        notify_delivery_failure: settings.notify_delivery_failure,
        #[cfg(windows)]
        target: policy::RecordingTarget::begin(
            match settings.dictation_target {
                DictationTarget::RecordingStart => policy::CaptureMoment::Start,
                DictationTarget::RecordingEnd => policy::CaptureMoment::End,
            },
            TargetCapture::begin,
        ),
    };
    match state.0.lock() {
        Ok(mut state) => {
            state.active = Some(active);
            state.recording = Some(recording);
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
    let recording = state
        .0
        .lock()
        .ok()
        .and_then(|mut state| state.recording.take());
    let Some(recording) = recording else { return };
    let prepared = PreparedOutput {
        active: recording.active,
        mode,
        #[cfg(windows)]
        notify_delivery_failure: recording.notify_delivery_failure,
        #[cfg(windows)]
        target: recording.target.finish(mode, TargetCapture::begin),
    };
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
    let output = state.0.lock().ok()?.prepared.take();
    output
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

/// A missing session cannot authorize insertion into whatever happens to be
/// focused. Clipboard writes use the normal clipboard, including Win+V history.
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
        return copy_to_clipboard(app, &text);
    }
    #[cfg(windows)]
    {
        deliver_to_target(output, app, text)
    }
    #[cfg(not(windows))]
    {
        crate::utils::paste(text, app.clone())
    }
}

#[cfg(windows)]
fn deliver_to_target(output: PreparedOutput, app: &AppHandle, text: String) -> Result<(), String> {
    let target = output
        .target
        .map(|capture| capture.resolve(Arc::clone(&output.active)))
        .unwrap_or(Err(TargetError::Unavailable));
    if !output.active.load(Ordering::Acquire) {
        return Ok(());
    }
    match target {
        Ok(target) if target.is_current() => crate::clipboard::paste_with_target(
            text,
            app.clone(),
            Some(target),
            output.notify_delivery_failure,
        ),
        Ok(_) => retain_changed_target(
            app,
            &text,
            TargetError::Changed,
            output.notify_delivery_failure,
        ),
        Err(error) => retain_changed_target(app, &text, error, output.notify_delivery_failure),
    }
}

#[cfg(windows)]
fn retain_changed_target(
    app: &AppHandle,
    text: &str,
    error: TargetError,
    notify: bool,
) -> Result<(), String> {
    copy_to_clipboard(app, text)?;
    if notify {
        let reason = match error {
            TargetError::Changed => crate::notifications::DeliveryFailureReason::Changed,
            TargetError::Unavailable => crate::notifications::DeliveryFailureReason::Unavailable,
        };
        crate::notifications::show_delivery_fallback(app, reason);
    }
    log::warn!("Dictation retained in clipboard: {error}");
    Ok(())
}
