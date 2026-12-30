# Actiona 4 — Script execution roadmap

This document records the design discussion for Actiona 4 and proposes an incremental implementation plan. Work is expected to take place on `feature/editor2` (or its successor). Inspect the current checkout first, since the branch is evolving rapidly. Existing code and tests may already cover some of the tasks below.

## Goal

Complete the visual editor's edit-run-debug workflow, then progressively support multiple documents, concurrent executions, desktop automation coordination and management of standalone scripts.

Implement one milestone at a time. Each milestone should be independently useful and testable. Treat later milestones as design context, and avoid implementing them prematurely. The ordering is a recommendation that can be adjusted when justified by the current code.

## Architecture and design decisions

- Keep the separation between `action-definition`, `action-execution` and `core`. The editor must remain independent of native execution dependencies such as QuickJS, SWC and Enigo. The runner must not acquire a GPUI dependency.
- Use `actiona-run` as a separate worker process for editor executions. Retain the existing command-line and standalone execution modes.
- Use one worker implementation for editor tools and script execution. Keep one instance ready for interactive requests throughout the editor session. Give each script a separate, single-use instance so JavaScript state, triggers, callbacks, background work, extensions and input state cannot leak between runs.
- Distinguish document identity, execution identity and worker process identity. Maintain an independent execution manager inside the editor process initially. Keep its process/protocol logic independent of GPUI.
- Reuse the existing typed `ipc-rpc` infrastructure and the process lifecycle code in the extension system and `--watch`. Isolate library-specific details so the transport can be replaced if needed; `ipc-rpc` has limited adoption. `interprocess`, already used for watch control, is a potential fallback.
- Track [runtime extension requirements](actiona4-extension-requirements-plan.md) on action definitions and script APIs so standalone exports can bundle the extensions a script may need.
- Execute an immutable snapshot of the current script, including unsaved edits. Keep the script path and attachment storage separate from the working directory. Workers inherit the caller’s working directory.
- Never automatically rerun an execution that failed or crashed. Restarting an idle worker is acceptable.
- Use a consistent Run command that keeps the editor visible. Provide an explicit Run and hide editor command. No global setting or document-count-dependent behaviour.
- Preserve the existing global emergency stop hotkey. Per-execution stop and editor-owned Stop all should have clear, distinct scopes.
- Keep standalone runner tray icons enabled by default. Suppress tray icons for editor-managed workers, including idle workers. The editor can have one native tray icon with commands for its own executions.
- Use event-based execution feedback (current action, elapsed time, logs, status). The action tree is non-linear; meaningful percentage progress cannot generally be calculated.
- Enabled actions have no permanent checkbox. Explicitly disabled actions have a visible disabled indicator and can be enabled or disabled via the context menu, Edit menu and command palette. Disabling a parent skips the subtree without modifying children's individual enabled flags.

## Relevant code (verify against current checkout)

| Area | Starting point |
| --- | --- |
| Editor orchestration | `crates/editor/src/editor/mod.rs` |
| File opening and saving | `crates/editor/src/editor/open.rs`, `save.rs` |
| Action tree UI | `crates/editor/src/script_panel/mod.rs` and `table/` |
| Action definitions and node IDs | `crates/action-definition/src/tree/` |
| Tree execution | `crates/action-execution/src/run.rs`, `context.rs` |
| SQLite script and attachment format | `crates/file-format/src/script/mod.rs` |
| Runner CLI | `crates/run/src/lib.rs`, `args.rs` |
| Watch supervisor and cancellation | `crates/run/src/watch/` |
| Runtime lifecycle, task tracking and cancellation | `crates/core/src/runtime/mod.rs` |
| Extension IPC and supervision | `crates/extension/src/{protocol,host,extension}.rs`, `ipc/` |
| Stop hotkey broadcast | `crates/core/src/runtime/platform/{win,x11}/stop_hotkey.rs` |

## Milestone 0.5 — Run saved Actiona scripts from the CLI

**Outcome** — Run a saved Actiona script with `actiona-run script.actiona` or `actiona-run run script.actiona`.

- [x] Load the SQLite document through `file-format` and execute its action tree in the standalone runtime.
- [x] Resolve relative paths from the caller’s working directory, leave the document untouched and skip TypeScript declaration setup.
- [x] Honour disabled actions and subtrees and distinguish scripted Stop and Exit from user cancellation.
- [x] Report document errors and action failures on stderr, including the node ID when available.
- [x] Test direct and explicit invocation, Ctrl+C interruption and watch reloads alongside existing JavaScript and TypeScript coverage.

**Verification** — Run the CLI integration tests in `crates/run/tests/actiona_script.rs` with a desktop session or Xvfb on Linux. Expect exit code 0 on success, 1 on failure and 130 on user cancellation.

## Milestone 1 — Basic script execution

**Outcome:** Run the currently loaded Actiona script and reliably stop it.

### 1.1 — Worker and IPC

- [x] Run a saved Actiona script once in a private `actiona-run editor-worker` process using the standalone execution path, including disabled-subtree handling.
- [x] Reuse the extension IPC transport with a versioned readiness handshake. Disable worker tray icons and skip interactive setup and update checks.
- [x] Acknowledge Execute immediately, send Started after loading and report Finished after runtime cleanup. Return script failure and cancellation as outcomes and surface transport and process errors separately.
- [x] Support Stop during startup and execution, interrupt busy JavaScript and reap the worker. Allow three seconds for graceful shutdown before forced termination.
- [x] Verify the emergency hotkey and process-tree cleanup on Linux.
- [ ] Verify the emergency hotkey and process-tree cleanup on Windows.

The GPUI-independent `execution` crate provides `WorkerProcess::spawn`, a start notification, cancellation and `wait`. Protocol version 1 accepts a saved path or a snapshot of the current Actiona script. The supervisor never retries an execution. Await cleanup before releasing the execution slot.

### 1.2 — Execution manager and snapshots

- [x] Track the document ID, execution ID and starting revision. Allow one active execution through cleanup.
- [x] Capture unsaved action tree edits and attachment metadata. Avoid copying all attachment data on every run. Test with 100 MB of attachments and verify consistent reads across edits, saves and file replacement.
- [x] Keep resource access independent of the worker’s inherited working directory.

The editor captures the tree and attachment metadata and pins the SQLite file if the document references attachments. Ready attachments are append-only. The worker can request individual chunks by execution ID and attachment ID over IPC. No action currently consumes attachment data. The 100 MiB regression test checks the encoded snapshot size and reads back the original bytes after a save. It also replaces the open file on Unix. Windows may prevent replacement while the file is open.

### 1.3 — Editor integration

- [x] Wire Run and Stop to the manager and show starting, running, stopping and terminal states. Keep the editor visible.
- [x] Allow edits during execution. Apply them to subsequent runs while preserving the running snapshot.
- [x] Stop and await cleanup on editor shutdown. Verify unsaved and modified documents, cancellation during startup and execution, failed actions and crashed workers.

Run (F5) and Stop (Shift+F5) are available from the Script menu, toolbar and command palette. The editor launches the adjacent `actiona-run`. Editing and saving stay available during a run. New and Open are unavailable until cleanup finishes. Linux desktop checks covered a new document, deleting an action while running, rerunning with the unsaved edit, both stop shortcuts, quitting during execution and a worker crash.

## Milestone 1.5 — Interactive worker and position picking

**Outcome** — Pick a screen position in one gesture from a position field or code dialog without running the script.

### 1.5.1 — Shared worker lifecycle

Both roles use the same `actiona-run editor-worker` request loop. The editor's `ExecutionManager` decides when to start or replace each instance.

| Behaviour | Interactive worker | Script execution worker |
| --- | --- | --- |
| Startup | At editor launch | On demand until Milestone 6 adds prewarming |
| Lifetime | Editor session | One script execution |
| Requests | Cursor queries and position picks, one at a time | One Execute request |
| Restart after a crash | Automatically, with backoff | Never restart a failed execution |
| Retry interrupted request | Never | Never |
| Cancellation | Clean up the request and return to Ready | Clean up the execution and exit |
| Emergency shortcut | Registered only for the active request | Registered during script execution |
| Normal shutdown | When the editor closes | When execution finishes or the editor closes |
| Tray icon | Disabled | Disabled |

- [x] Start one interactive worker asynchronously at editor launch. Keep it across document changes and script runs.
- [x] Share process startup, role and version checks, IPC, disconnect handling, bounded shutdown and cleanup. Use a fresh process for each script.
- [x] Accept one tool request at a time, acknowledge it promptly and report completion by request ID. Test repeated read-only cursor queries and cancellation without restarting the runtime.
- [x] Keep script Stop independent. Register the interactive worker's emergency shortcut during each request and release it before returning to Ready.
- [x] Restore interactive availability after failure with cancellable exponential backoff. Never replay requests. Keep a localized status bar warning visible until recovery.
- [x] Verify concurrent script and tool use, crash recovery, emergency stop and shutdown on Linux.
- [ ] Verify shortcut registration and release, crash recovery and process-tree cleanup on Windows.

The private `editor-worker --interactive` mode starts only the selection extension when installed. The editor retries worker startup after 500 ms, doubling to a maximum of 30 seconds. After 30 seconds of stable operation the next retry starts at 500 ms again. The cursor query exercises the protocol without changing the desktop.

### 1.5.2 — Position picker

- [x] Enable the picker when the worker and selection extension are ready. Release overlays and input capture on every exit path.
- [x] Add a target button beside position parameters. On primary mouse **press**, hide the editor before screen capture and show a target cursor. Reuse the selection extension's crosshair and desktop coordinate conversion.
- [x] Reuse the picker in the code and expression dialog toolbar. Insert `new Point(x, y)` at the caret or replace the selection in one undoable edit. Keep the change in the draft until Apply and leave the clipboard untouched.
- [x] While the button is held, follow the pointer across displays. On **release of that same button**, capture the screen coordinates, restore the editor and update the originating field as one undoable edit. No second click or countdown.
- [x] Track release from the initial press, including during overlay startup and changes in pointer capture. Esc, lost capture or worker failure must restore the editor and leave the field unchanged. Discard stale results if the original field is gone.
- [x] Verify quick release, drag, single undo, Esc, request cancellation, worker and extension crashes, recovery and shutdown on Linux/X11.
- [ ] Verify on Windows and on physical multi-monitor desktops with different scale factors and negative origins.

Build `actiona-editor`, `actiona-run` and `extension-selection` together. The crosshair button is disabled until the worker reports a connected selection extension. If the button is already up when the request arrives, the picker uses the current desktop position.

On X11 the pointer grab supplies a native crosshair immediately. A small magnifier samples the desktop beneath the pointer throughout the drag, so a frame of the editor's hide animation cannot cover the desktop. The release event supplies the exact root coordinates. On Windows the picker tracks the physical cursor and button state while the full-screen selection overlay opens.

The Linux integration test uses a bare virtual desktop so the window manager cannot grab the synthetic press on the root window.

```sh
cargo build --bin actiona-editor --bin actiona-run --bin extension-selection
xvfb-run -a cargo test -p run --test actiona_script position_picker -- --ignored
xvfb-run -a cargo test -p extension-selection stationary_lens -- --ignored
```

**Verification** — On Linux and Windows, test a quick press and release, dragging to another display, Esc, a worker crash while hidden and repeated picks. Check that the editor never appears in the captured desktop. Verify that cancelling a pick leaves an independent script running and that quitting removes all overlays and child processes.

## Milestone 2 — Execution feedback

**Outcome:** Understand what a script is doing and why it failed.

- [ ] Report action start/completion/failure, structured logs and terminal outcomes using execution and node IDs.
- [ ] Highlight the current action in the action tree.
- [ ] Show state and elapsed time in the status bar.
- [ ] Implement a dockable console and link errors to their originating actions.
- [ ] Display JavaScript diagnostics and stack traces.
- [ ] Bound console history and coalesce high-frequency UI updates. Consider batching notifications because the current `notify()` implementation temporarily reserves reply slots.
- [ ] Distinguish main body completion from waiting for background work where relevant.

## Milestone 3 — Visibility and tray

**Outcome:** Run desktop automation without obstructing the target, and retain stop controls.

- [ ] Add Run and Run and hide editor commands with stable shortcuts and a toolbar split button.
- [ ] Hide before the first action starts when explicitly requested.
- [ ] Track automatic hiding and respect manual restoration. Avoid stealing focus or restoring the editor in the middle of other desktop automation.
- [ ] Add an editor tray icon with Show editor, Stop and later per-execution/Stop all commands.
- [ ] Disable per-worker tray icons in managed mode. Keep standalone behaviour.
- [ ] Use native tray menus initially. Consider a separate GPUI management window later rather than relying on cross-platform tray-anchored custom popup positioning.

## Milestone 4 — Multiple loaded scripts

**Outcome:** Load and edit several independent documents while executing at most one at a time.

- [ ] Extract the document-specific state from `Editor`: script, ScriptPanel entity, saved revision, pending save, file identity, execution association.
- [ ] Reuse the existing central dock tab mechanism if suitable.
- [ ] Keep per-document undo/redo, filters, selection, scroll and expansion state.
- [ ] Resolve active documents dynamically for toolbar/menu actions and shortcuts. Existing menu closures capture a specific panel.
- [ ] Route asynchronous saves and opens to their originating document identity, independent of the active tab.
- [ ] Handle duplicate file identity, multi-file opening, unsaved changes and closing documents.
- [ ] Consider session restoration later.

## Milestone 5 — Concurrent execution

**Outcome:** Run several different documents independently.

- [ ] Maintain multiple worker connections and execution records; initially allow one active run per document.
- [ ] Add per-document Start/Stop/Restart, running tab indicators and global running count.
- [ ] Implement an Executions panel, console filtering, individual stop and Stop all managed executions.
- [ ] Handle closing a running document and editor shutdown explicitly.
- [ ] List managed executions in the editor tray menu.
- [ ] Preserve the global emergency stop broadcast, including cancellation of queued execution starts.
- [ ] Until desktop input coordination is available, make the risk of competing input clear and consider limiting concurrent desktop automation. Background tasks can already benefit from concurrency.

## Milestone 6 — Prewarmed script execution workers

**Outcome:** Reduce time from Run to first action.

- [ ] Measure startup, platform setup, QuickJS, extension discovery and idle memory before optimising.
- [ ] Consider lazy extension initialisation where it improves startup and memory.
- [ ] Use the shared worker lifecycle from Milestone 1.5 to keep one fresh instance ready for script execution per editor, in addition to the interactive worker.
- [ ] When assigned to a run, start a replacement worker asynchronously; spawn on demand if none is ready.
- [ ] Use backoff for idle-worker failures. Do not retry active script execution.
- [ ] Ensure idle workers neither participate in execution-specific cancellation nor expose unnecessary tray icons; stop pending executions on emergency stop.
- [ ] Verify runtime state isolation and process cleanup on Linux and Windows.

## Milestone 7 — Exclusive actions and desktop coordination

**Outcome:** Prevent participating scripts from interfering with one another's desktop input.

- [ ] Design a cancellable, interprocess lock scoped to the current desktop session. Evaluate OS primitives or a broker; support standalone CLI runners as well as editor-managed runners.
- [ ] Start with a single desktop resource because mouse, keyboard and window focus interact.
- [ ] Protect compound input operations (move + click, drag, typing, shortcuts, macro playback). Account for held keys/buttons across operations.
- [ ] Add explicit Exclusive action with a child body for multi-action sequences. Allow unrelated background work to continue.
- [ ] Ensure nested scopes are reentrant where appropriate and lock waiting is cancellable.
- [ ] Reconcile active execution scopes when control flow changes. Goto, Break, Continue, Stop, exceptions and cancellation may bypass normal `on_body_completed()`.
- [ ] Ensure lock release on process failure and cancellation. Integrate with core JavaScript APIs and detached macro playback; avoid creating deadlocks with background tasks.
- [ ] Report resource waiting/acquisition to the editor. Emergency stop must bypass locking.
- [ ] Consider named user-defined resources only later.

## Milestone 8 — Advanced execution features

Implement independently in order of user value.

- [ ] Run selection and Run from selected action, including hide-editor variants.
- [ ] Define semantics for selected actions inside loops, branches and other containers.
- [ ] Pause/resume, then breakpoints, step execution and variable inspection.
- [ ] Handle stale node IDs and revisions in execution feedback when editing a running document.
- [ ] Execution history and statistics.

## Milestone 9 — External execution management (optional)

**Outcome:** Inspect and control independent runners without launching the editor.

- [ ] Design explicit registration/discovery with appropriately restricted local IPC access. Avoid PID/name scanning as the main discovery mechanism.
- [ ] Introduce shared management APIs and possibly `actiona-run list/status/stop/logs` subcommands.
- [ ] Distinguish external executions from editor-owned ones in UI and stop scopes. Standalone daemon lifetime must be independent of editor lifetime.
- [ ] Add external execution monitoring to the editor's Executions panel if useful.
- [ ] Consider a standalone manager/tray UI, scheduling, launch-on-login and explicitly configured service restart policies only when needed.

## Milestone 10 — Action previews

**Outcome** — Preview a supported action with its current parameters without running the script.

- [ ] Let supported actions declare preview behaviour in `action-definition`. Show Preview only for those actions. Capture the current unsaved parameters on click and dispatch the preview through the interactive worker from Milestone 1.5. Do not execute surrounding actions or depend on a running script's variables.
- [ ] Start with Move Cursor. Show a visible, cancellable countdown (for example 3, 2, 1) before moving the pointer so the user can choose a starting position. Reuse the action's movement settings. Cancelling during the countdown must leave the pointer alone.
- [ ] Make the countdown optional per action. Allow previews to show temporary on-screen markers without performing input. A future Find Image preview could mark every match. Find Image and template matching are outside this milestone.

**Verification** — On Linux and Windows, preview unsaved movement settings, cancel during the countdown, then preview again. Verify that cancelling a preview leaves an independent script running and that quitting removes all overlays and child processes.

## Implementation handoff

The next development milestone is Milestone 2 — Execution feedback. Inspect the current branch and applicable repository instructions. Identify which pieces already exist and reuse proven infrastructure. Keep future milestones in mind when choosing interfaces, without introducing unused abstractions.

Report the implementation, tests run, unresolved questions and proposed next milestone when finished. Update checklist items to reflect verified progress as the roadmap evolves.
