# Pinned dictation target checks

This harness compiles the production focus tracking, keyboard input and reliable
clipboard transaction without building audio models or a WebView. Only Tauri
state and notification delivery are shimmed. Clipboard operations and keyboard
input use the real Windows desktop.

```sh
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/tests/dictation-target/Cargo.toml --all-targets -- -D warnings
```

The headed tests are ignored by default. Run each in its own process, serially,
on a dedicated Windows desktop as in `media-pause-windows.yml`:

```sh
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked native_fixture::unchanged_focus_ignores_text_capabilities_and_caret -- --exact --ignored --test-threads=1
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked native_fixture::sibling_field_and_other_window_invalidate_target -- --exact --ignored --test-threads=1
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked native_fixture::destroyed_or_cancelled_target_is_not_current -- --exact --ignored --test-threads=1
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked windows_smoke::production_ctrl_v_and_ctrl_enter_insert_and_submit -- --exact --ignored --test-threads=1
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked windows_smoke::reliable_paste_insert_and_submit_matches_current_settings -- --exact --ignored --test-threads=1
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked windows_smoke::reliable_paste_focus_change_cancels_insert_and_submit -- --exact --ignored --test-threads=1
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked windows_smoke::windows_terminal_receives_reliable_paste_and_submit -- --exact --ignored --test-threads=1
```

The fixtures use real Win32 edit controls, including two fields sharing one
window. They verify that text changes and caret movement do not invalidate the
captured target, while focus moving to a sibling field, another window, or a
closed field does. No test reads or writes field contents through UI Automation.

The keyboard tests issue the production `Ctrl+V` and `Ctrl+Enter` functions and
read back the resulting edit-control text. A small edit-control subclass counts
the actual submit chord. The reliable-paste cases also exercise clipboard read
receipts and verify that changed focus leaves the complete text in the clipboard
without inserting or submitting into the new field.

The terminal scenario opens a new Windows Terminal window with an isolated
`cmd.exe` session. It pastes and submits only `rem` plus a fixed echo marker, then
reads the terminal text through test-only UI Automation code to prove execution.
The fixture closes only the uniquely identified window it opened.

Do not run these tests in an active user session: they temporarily own foreground
focus and the desktop clipboard. Compilation alone is not evidence that the
headed scenarios passed.
