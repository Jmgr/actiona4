## Call / Return (subroutine)

Purpose: invoke a `Marker` like `Goto` does, but come back to the calling
point afterward instead of jumping away permanently. This is exactly the
`// TODO: call function` comment in `post_run.rs`.

Suggested parameters:

- `Target`: `Scriptable<Label>`, same shape as `Goto::target`.

Execution behavior:

- Needs a call stack, most likely in `ExecutionState` (`context.rs`) rather
  than per-node `runtime_state`, since the return address belongs to the
  call site, not the callee.
- `Call` pushes the current position and returns a new `PostRun` variant
  (e.g. `PostRun::CallLabel(String)`) that the executor resolves like
  `GotoLabel` but records where to return.
- A implicit or explicit `Return` (either a dedicated action or "falling off
  the end" of the called branch) pops the call stack and resumes after the
  `Call` node.

Open questions:

- Whether `Return` needs to be its own action (explicit, can return early) or
  purely implicit (reaching the end of the subroutine's action list).
- Recursion / re-entrancy limits to avoid runaway call stacks.

## Try / Catch

Purpose: catch a `RunError` from actions inside a branch and run an error
handler branch instead of aborting the whole run. Currently any `RunError`
presumably terminates execution outright — worth confirming in the executor
loop before committing to this design.

Suggested shape:

- Two branches: `Body` and `Catch` (or `Error`).
- On success, `NextSibling` after the body.
- On failure inside the body, jump to `Catch`, likely with the error message
  exposed as a script variable via `set_variable` (e.g. `"error"`).

Open questions:

- How deep the "catch" needs to reach — only direct children, or errors from
  arbitrarily nested branches/loops/calls underneath `Body`.

## Repeat Until

Purpose: condition-based loop that always runs `Body` at least once, then
evaluates a `Scriptable<bool>` condition after each pass. Complements `While`,
where the condition is checked before the first pass.

Suggested parameters:

- `Condition`: `Scriptable<bool>`.
- Optional `Max iterations` safety cap, same reason as `While`.

Execution behavior:

- On first entry, run `Body`.
- On `RunReason::BranchCompleted(BranchKind::Body)`, evaluate `Condition`.
- If false, run `Body` again; if true, `PostRun::NextSibling`.
- If the safety cap is set and reached, exit via `NextSibling` or surface a
  warning/error, TBD.

## Retry

Purpose: run a `Body` branch and retry it when an action inside fails. This is
smaller than full `Try / Catch` but likely useful for flaky UI, clipboard, and
window automation.

Suggested parameters:

- `Max attempts`: `Scriptable<u32>`.
- `Delay`: optional `Scriptable<DurationValue>`.
- Optional backoff mode: fixed, linear, exponential.

Execution behavior:

- Run `Body`.
- If it completes successfully, continue with `NextSibling`.
- If it errors and attempts remain, wait for the configured delay, then rerun
  `Body`.
- If attempts are exhausted, either rethrow the last `RunError` or branch to a
  failure branch.

Open questions:

- Needs executor support to route errors from inside `Body` back to the owning
  `Retry` action instead of aborting the whole run immediately.

## Guard / Assert

Purpose: evaluate a precondition and either continue, stop, error, or branch
when it is false. Useful for making flows self-checking before performing a
destructive or stateful action.

Suggested parameters:

- `Condition`: `Scriptable<bool>`.
- `On failure`: stop, error, next sibling, or branch.
- Optional `Message`: scriptable string for the error/log message.

Execution behavior:

- Evaluate `Condition`.
- If true, `PostRun::NextSibling`.
- If false, perform the configured failure behavior.

## Scope / Block

Purpose: a plain `Body` branch container for visual grouping and future scoped
behavior. The initial version can be semantically simple while still making
large flows easier to organize.

Execution behavior:

- Enter `Body`.
- When `Body` completes, continue with `NextSibling`.

Possible future extensions:

- Local variable bindings scoped to the block.
- Defer/finally hooks that always run when leaving the block.
- Collapsible groups in the editor without adding new control semantics.

## Finally / Ensure

Purpose: always run cleanup after a `Body` branch, even if the body errors or
exits early. Useful for restoring mouse state, closing windows, releasing held
buttons, or clearing temporary variables.

Suggested shape:

- Two branches: `Body` and `Finally`.
- On successful body completion, run `Finally`, then `NextSibling`.
- On error inside `Body`, run `Finally`, then rethrow the original error unless
  a policy says otherwise.

Open questions:

- Needs the same kind of error/control propagation machinery as `Try / Catch`.
- Needs clear rules for what happens if `Finally` itself errors.

## Parallel / Race

Purpose: run multiple branches concurrently. `Parallel` waits for all branches;
`Race` continues when the first branch completes and cancels the rest.

Suggested shape:

- Named branches, probably data-driven via `BranchKind::Named`.
- Mode: wait for all, first success, first completion, or first error.

Open questions:

- Requires executor support for multiple active run paths, branch-local
  cancellation, and deterministic error aggregation.
- Shared script globals could make concurrent branches surprising unless
  variable mutation rules are explicit.

## Suspend / Resume

Purpose: pause execution at a point and resume later, either manually from the
UI or from an external trigger. This is probably a larger application-level
feature rather than just a normal action.

Possible behavior:

- `Suspend` records enough execution state to restart after the action.
- Resume continues with `NextSibling`.

Open questions:

- Requires serializable execution state and careful handling of runtime state,
  labels, cancellation tokens, and script context.

## Return Value From Branch

Purpose: let a subroutine or branch produce a value for the caller, instead of
only controlling where execution goes next. Pairs naturally with `Call / Return`.

Suggested parameters:

- `Value`: scriptable expression to evaluate.
- `Result variable`: variable name in the caller's context.

Execution behavior:

- Evaluate `Value` before returning.
- Store it somewhere the call-stack frame can apply to the caller when control
  resumes.

Open questions:

- Depends on the `Call / Return` design and whether variables are global,
  scoped, or eventually stack-framed.
