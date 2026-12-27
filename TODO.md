* order actions and categories alphabetically
* add skip_serializing_if everywhere?

# Task and thread ownership

Use the owning component's `TaskTracker` for background work. Avoid direct
`tokio::spawn`, runtime handle spawns and manually started threads. Prefer
awaiting futures together when they share a lifetime. On shutdown, cancel
the work, close the tracker and wait for cleanup.

## Existing tasks and threads

- [ ] **Watch mode** — Track the shutdown signal listener in
  `crates/run/src/watch/mod.rs` and terminal forwarding in
  `crates/run/src/watch/platform/unix.rs`. Check repeated reloads and Ctrl+C.
- [ ] **Linux dialogs** — Manage the progress drivers in
  `crates/dialogs/src/linux/{kdialog,zenity}.rs` and the portal close request
  in `crates/dialogs/src/linux/portal.rs`. Dropping a dialog must still close it.
- [ ] **Windows dialogs** — Replace manual modal and progress threads and the
  progress completion task in `crates/dialogs/src/windows/{thread,task_dialog}.rs`.
  Preserve thread affinity and prevent queued window messages from reaching a
  later dialog.
- [ ] **Windows runtime** — Manage the tray shutdown and runtime tasks in
  `crates/core/src/runtime/mod.rs`. Keep the task waiting for a tracker
  outside that same tracker to avoid a shutdown deadlock.
- [ ] **Platform event loops** — Review the X11 local runtime and Windows
  message pump in `crates/core/src/runtime/platform/{x11,win}/mod.rs`.
  Preserve thread affinity, cancellation and orderly teardown.
- [x] **Selection extension** — Manage the extension and shutdown tasks in
  `crates/extensions/selection/src/main.rs` and the X11 pointer tracking
  thread in `crates/extensions/selection/src/cursor_tracker.rs`. Verify
  that cancelling selection releases the pointer before the next pick.
- [ ] **Tests** — Replace direct spawns in the pause cancellation test in
  `crates/action-execution/src/run.rs`, the busy loop test in
  `crates/core/src/runtime/mod.rs`, and the watch output readers in
  `crates/run/src/watch/platform/unix.rs` and `crates/run/tests/watch.rs`.

## Blocking work

- [ ] Review direct `spawn_blocking` calls in `crates/editor/src/editor/save.rs`,
  `crates/file-format/src/script/mod.rs` and
  `crates/core/src/api/notification/platform/x11.rs`. Check what happens if
  the caller drops the future while the operation is still running.

# Selection extension

- [ ] **X11** — Share the live magnifier and pointer tracking in
  `crates/extensions/selection/src/picker/x11/` between scripts and the editor.
  Scripts should wait for a new click. The editor should track the button
  already held and select on release. This changes script position selection
  from a frozen screenshot to a live desktop. Remove `cursor_tracker.rs` and
  its setup and cleanup in `app.rs` once both interactions work.
- [ ] **Windows** — Investigate a small live magnifier for both interactions.
  Verify physical coordinates across monitors with different DPI settings
  and negative origins. If viable, share magnifier rendering with X11 and
  remove position selection from the full-screen overlay in `app.rs` and
  `events.rs`. Keep the frozen full-screen overlay for rectangle selection.
- [ ] **Regression tests** — Cover quick release, repeated picks, Escape,
  cancellation and loss of pointer capture. Check that each pick releases
  input capture before the next one starts.
