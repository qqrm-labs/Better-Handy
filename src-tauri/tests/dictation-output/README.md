# Dictation output integration fixture

This crate imports the production `dictation_output/mod.rs` and `policy.rs`
directly. It does not copy or rewrite their implementation.

External fakes provide Tauri state borrowing, persisted settings, clipboard
writes, notification delivery, and the normal paste transport. Portable tests
cover normal delivery, clipboard-only completion, cancellation,
stale-session rejection, missing sessions, and clipboard errors.
`PreparedOutput: Send` is compile-checked for the blocking delivery worker.

```sh
cargo test --manifest-path src-tauri/tests/dictation-output/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/tests/dictation-output/Cargo.toml --all-targets -- -D warnings
```

The headed Windows tests use real Edit controls from the delivery fixture. Run
each in a separate process on an interactive Windows test desktop:

```sh
cargo test --manifest-path src-tauri/tests/dictation-output/Cargo.toml --locked windows_output::normal_stop_delivers_through_normal_paste_after_focus_changes -- --exact --ignored --test-threads=1
cargo test --manifest-path src-tauri/tests/dictation-output/Cargo.toml --locked windows_output::clipboard_stop_does_not_insert_or_submit_to_any_control -- --exact --ignored --test-threads=1
```

A fresh process per scenario preserves foreground activation eligibility after
the previous scenario destroys its last GUI thread. Each command must execute
one passing test. Compilation and portable tests are not Windows runtime
evidence, and the clipboard fake does not establish actual Windows clipboard
history behavior.
