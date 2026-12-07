//! The output mode is frozen before recognition begins.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputMode {
    #[default]
    Insert,
    ClipboardOnly,
}
