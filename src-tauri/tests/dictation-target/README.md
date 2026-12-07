# Windows dictation delivery checks

This harness compiles the original production keyboard and clipboard code without
building audio models or a WebView. Only Tauri state and external application
services are shimmed. Clipboard operations and keyboard input use the real
Windows desktop. Reliable paste remains at its original default of disabled.

```sh
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/tests/dictation-target/Cargo.toml --all-targets -- -D warnings
```

The headed test is ignored by default. Run it in its own process on a dedicated
Windows desktop as in `media-pause-windows.yml`:

```sh
cargo test --manifest-path src-tauri/tests/dictation-target/Cargo.toml --locked windows_smoke::production_ctrl_v_and_ctrl_enter_insert_and_submit -- --exact --ignored --test-threads=1
```

The fixture uses real Win32 edit controls. It exercises the original `Ctrl+V` and
`Ctrl+Enter` path after focus moves between recording and delivery, reads back
edit-control text, and counts the actual submit chord through an edit-control
subclass. It also checks that the original field and sibling control remain
unchanged and that the configured clipboard handling is preserved.

Do not run this test in an active user session: it temporarily owns foreground
focus and the desktop clipboard. Compilation alone is not evidence that the
headed scenario passed.
