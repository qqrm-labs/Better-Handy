//! A one-shot address for dictation output, captured before transcription.
//!
//! The module records only window, focus and process identity. It never reads
//! field contents, judges editor capabilities, injects input or touches the
//! clipboard. The normal clipboard paste path performs the actual delivery.

use std::fmt;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{TargetCapture, TargetSnapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetError {
    Unavailable,
    Changed,
}

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "The original window or input field is no longer available",
            Self::Changed => "The original window or input field changed",
        })
    }
}

impl std::error::Error for TargetError {}

#[cfg(not(windows))]
#[derive(Clone, Debug)]
pub struct TargetSnapshot;

#[cfg(not(windows))]
impl TargetSnapshot {
    pub fn is_current(&self) -> bool {
        true
    }
}
