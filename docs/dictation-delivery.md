# Deferred: reliable delivery to arbitrary Windows input fields

This is the repository record for deferred dictation-target work. GitHub Issues
and Discussions are disabled for this repository, so the task is recorded here
rather than in an external tracker.

Dictation currently delivers through the normal paste path to whatever field is
active when recognition completes. Clipboard-only completion remains available
through **Cancel transcribes to clipboard**. Handy does not pin or track a target
field across recording and recognition.

Reliable tracking of arbitrary Windows input fields is not presently
implementable. HWND focus and UI Automation coverage do not consistently identify
logical editors, and caret or selection information is limited or absent in many
native, browser, custom-drawn, and terminal controls. In addition, validating a
field and injecting paste or auto-submit is non-atomic: focus or the logical
target can change after the final check but before `SendInput`, and an uncertain
write cannot be undone safely.

Future work must define a supportable scope rather than claim arbitrary-field
reliability. It needs evidence for target identity and lifetime, caret/selection
semantics, focus changes, and the validation-to-injection race on a dedicated
Windows desktop. Until then, delivery must retain normal active-field behavior
and must not reintroduce target pinning or target/focus-change notifications.
