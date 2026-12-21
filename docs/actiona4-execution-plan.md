# Actiona 4 — Script execution roadmap

This document records the design discussion for Actiona 4 and proposes an incremental implementation plan. Work is expected to take place on `feature/editor2` (or its successor). Inspect the current checkout first, since the branch is evolving rapidly. Existing code and tests may already cover some of the tasks below.

## Goal

Complete the visual editor's edit-run-debug workflow, then progressively support multiple documents, concurrent executions, desktop automation coordination and management of standalone scripts.

Implement one milestone at a time. Each milestone should be independently useful and testable. Treat later milestones as design context, and avoid implementing them prematurely. The ordering is a recommendation that can be adjusted when justified by the current code.

## Architecture and design decisions

- Keep the separation between `action-definition`, `action-execution` and `core`. The editor must remain independent of native execution dependencies such as QuickJS, SWC and Enigo. The runner must not acquire a GPUI dependency.
- Use `actiona-run` as a separate worker process for editor executions. Retain the existing command-line and standalone execution modes.
- Prefer single-use, optionally prewarmed workers. A fresh runtime per execution avoids having to reset JavaScript state, triggers, callbacks, background work, extension processes and input state between runs.
- Distinguish document identity, execution identity and worker process identity. Maintain an independent execution manager inside the editor process initially. Keep its process/protocol logic independent of GPUI.
- Reuse the existing typed `ipc-rpc` infrastructure and the process lifecycle code in the extension system and `--watch`. Isolate library-specific details so the transport can be replaced if needed; `ipc-rpc` has limited adoption. `interprocess`, already used for watch control, is a potential fallback.
- Execute an immutable snapshot of the current script, including unsaved edits. Preserve attachment access and the original script's logical directory for relative paths.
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

## Milestone 1 — Basic script execution

**Outcome:** Run the currently loaded visual script and reliably stop it.

- [ ] Connect the existing action tree execution engine to `actiona-run`. Consider supporting direct CLI invocation of saved `.actiona` scripts as part of this work.
- [ ] Reuse or extract the generic IPC and process-supervision infrastructure. Keep the abstraction proportionate to the current requirements.
- [ ] Introduce a private worker mode, spawned on demand, with an explicit readiness handshake.
- [ ] Define a typed, versioned protocol for execution requests, acknowledgements, stop requests and execution outcomes.
- [ ] Implement an editor execution manager and stable document/execution identities.
- [ ] Capture the current action tree and resources as an immutable execution snapshot. For the first version, consider a temporary self-contained SQLite copy using existing file-format APIs if attachment handling and cleanup are correct. Preserve the logical script directory, and measure large attachment copies before optimising.
- [ ] Wire the existing Run and Stop commands; maintain starting, running, stopping and terminal states. Disable editing/replacement of the running document for the first version if that simplifies implementation.
- [ ] Initialise the runtime, announce readiness, execute once, perform cleanup, then exit.
- [ ] Honour disabled actions and subtrees.
- [ ] Use the existing runtime cancellation token and JavaScript interruption mechanism. Reuse graceful stop with a bounded fallback to process termination.
- [ ] Handle cancellation before readiness, startup failure, disconnect, unexpected exit and editor shutdown. Ensure processes are reaped and managed children/extensions are cleaned up.
- [ ] Keep standalone CLI behaviour and the emergency stop hotkey working.
- [ ] Prevent further execution requests while the single active execution has not completed cleanup.

A small illustrative protocol, subject to the actual existing abstractions:

- Editor → worker: Execute(snapshot, execution ID), Stop, Shutdown.
- Worker → editor: Ready, Started, Finished(outcome).
- Execute is acknowledged quickly. Completion is delivered separately, so a long script does not outlive an RPC timeout.
- Distinguish successful completion, user cancellation, script failure and process failure. A connection alone is not proof of runtime readiness.

**Verification:** Run a new unsaved script, run a modified saved script, stop during execution, stop during startup, handle a failing action, handle a crashed runner, and close the editor during execution. Check that the existing standalone CLI, extensions and watch mode still work. Add tests for cancellation and process cleanup, using the existing test patterns.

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

## Milestone 6 — Prewarmed workers

**Outcome:** Reduce time from Run to first action.

- [ ] Measure startup, platform setup, QuickJS, extension discovery and idle memory before optimising.
- [ ] Consider lazy extension initialisation where it improves startup and memory.
- [ ] Keep one execution-ready worker per editor, regardless of open document count.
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
- [ ] Allow editing while an immutable snapshot is executing. Handle stale node IDs and revisions in execution feedback.
- [ ] Execution history and statistics.

## Milestone 9 — External execution management (optional)

**Outcome:** Inspect and control independent runners without launching the editor.

- [ ] Design explicit registration/discovery with appropriately restricted local IPC access. Avoid PID/name scanning as the main discovery mechanism.
- [ ] Introduce shared management APIs and possibly `actiona-run list/status/stop/logs` subcommands.
- [ ] Distinguish external executions from editor-owned ones in UI and stop scopes. Standalone daemon lifetime must be independent of editor lifetime.
- [ ] Add external execution monitoring to the editor's Executions panel if useful.
- [ ] Consider a standalone manager/tray UI, scheduling, launch-on-login and explicitly configured service restart policies only when needed.

## Implementation handoff

For the first development session, inspect the current branch and applicable repository instructions. Focus on milestone 1 exclusively. Identify which pieces already exist, reuse proven infrastructure, and implement the smallest complete execution workflow with tests. Keep future milestones in mind when choosing interfaces, without introducing unused abstractions.

Report the implementation, tests run, unresolved questions and proposed next milestone when finished. Update checklist items to reflect verified progress as the roadmap evolves.
