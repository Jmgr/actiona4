# Actiona 4 editor action notes

## Time-based flow actions

Actiona 3 had a single "Time condition" action that compared the current date/time
to one fixed date/time and let the user choose a behavior for past, now, and future.
For Actiona 4, split this into two actions with clearer responsibilities:

- `TimeCondition`: evaluates a time/date condition and selects a branch.
- `WaitUntilTime`: blocks until the next matching time, then continues.

### TimeCondition

Purpose: test the current local date/time and run either the `True` or `False`
branch. The action should not contain "continue", "skip", "goto", or "wait"
behavior parameters; those should be expressed by the actions placed in each
branch.

Suggested first-version parameters:

- `Mode`
  - `Time of day`
  - `Date and time`
- `Condition`
  - `Before`
  - `At or after`
  - `Between`
  - `Outside`
- `Time`
  - Used for `Time of day` with `Before` / `At or after`.
- `Start time`
  - Used for `Time of day` with `Between` / `Outside`.
- `End time`
  - Used for `Time of day` with `Between` / `Outside`.
- `Date/time`
  - Used for `Date and time`.
- `Timezone`
  - Start with local time only.

Possible later additions:

- `Date`
- `Day of week`
- `Day of month`
- `Within`
  - Explicit tolerance-based equality, for example "within 30s of 13:00".
  - Avoid plain exact equality because exact clock matches are usually missed.

Execution behavior:

- If the condition matches, return `PostRun::Branch(BranchKind::True)`.
- If it does not match, return `PostRun::Branch(BranchKind::False)`.
- Empty branches naturally mean "do nothing here and continue after the action".

Example:

```text
TimeCondition: current time is between 09:00 and 17:00
  True
    Run work-hours actions
  False
    Optional out-of-hours actions
Next action after condition
```

### WaitUntilTime

Purpose: wait until the next matching occurrence, then continue with the next
sibling action. This action should not have branches in the first version.

Suggested first-version parameters:

- `Kind`
  - `Daily time`
  - `Date and time`
- `Time`
  - Used for `Daily time`, for example `13:00:00`.
- `Date/time`
  - Used for `Date and time`, for example `2026-07-06 13:00:00`.
- `Missed occurrence`
  - `Wait for next occurrence`
  - `Continue immediately`
  - `Error`
- `Timeout`
  - Optional duration.
- `On timeout`
  - `Continue`
  - `Error`

Expected semantics:

- `Daily time` + `13:00:00`
  - If now is before 13:00, wait until today at 13:00.
  - If now is at or after 13:00, `Missed occurrence` decides what to do.
  - The normal default should be `Wait for next occurrence`, meaning tomorrow at
    13:00.
- `Date and time`
  - If the target is in the future, wait until that timestamp.
  - If the target is in the past, there is no natural next occurrence. The
    default should probably be `Continue immediately` or `Error`; avoid silently
    inventing a recurrence.
- `Timeout`
  - If omitted, wait indefinitely until the target time or cancellation.
  - If provided and reached before the target time, apply `On timeout`.
  - Do not add timeout branches initially; branching can be added later if a real
    workflow needs it.

Possible later additions:

- `Weekly`
  - `Day of week`
  - `Time`
- `Monthly`
  - `Day of month`
  - `Time`
- More explicit timezone selection.

Implementation notes:

- Reuse the existing schedule concept from `datetime.waitForSchedule`.
- Consider moving schedule calculation into shared core code instead of leaving
  it only in the JS API.
- Be deliberate around daylight-saving-time transitions. Avoid unchecked local
  time conversions that can panic or silently choose surprising times.
