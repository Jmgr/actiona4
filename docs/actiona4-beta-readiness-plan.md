# Actiona 4 — Beta readiness

**Next milestone — 1. Keyboard actions.** Let users fill in a form, send a shortcut and wait for a key without writing JavaScript.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | [Keyboard actions](#1-keyboard-actions) | Next |
| 2 | [Window actions](#2-window-actions) | Planned |
| 3 | [Image actions](#3-image-actions) | Planned |
| 4 | [Pixel actions](#4-pixel-actions) | Planned |
| 5 | [Data actions](#5-data-actions) | Planned |
| 6 | [System actions](#6-system-actions) | Planned |
| 7 | [Filesystem actions](#7-filesystem-actions) | Planned |
| 8 | [UI actions](#8-ui-actions) | Planned |
| 9 | [Macro actions](#9-macro-actions) | Planned |

### Shared conventions

Each milestone should let someone complete a desktop task in the visual editor without writing JavaScript. Keep the common inputs visible and put optional settings under Advanced. Let users select an earlier action’s result directly, including properties such as the centre of an image match.

- Give every action a TypeScript equivalent. Share the Rust implementation with core and keep native dependencies out of the editor. The tables describe the intended visual behaviour.
- Conditions check once. State-based waits check immediately, then monitor for the requested state. Use the existing timeout branch, **Wait for any** and **Wait for all**. Cancel pending work when another input wins or the script stops.
- For each milestone, test the actions and their TypeScript equivalents on Windows and Linux/X11. Check platform availability in the editor, save and reopen a sample script, document API changes and regenerate declarations with `cargo make doc`.

## 1. Keyboard actions

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Write text | Multiline text | Type the resolved text into the focused application. |
| Key combination | One key or a shortcut | Tap a key such as Tab or send a shortcut such as Ctrl+Shift+S. |
| Press key | One key | Hold the key across subsequent actions. |
| Release key | One key | Release a previously held key. |
| Key condition | One key | Take the **Pressed** or **Released** branch immediately. |
| Wait for keys | One key or a combination, optional **Exact match** | Wait for the user to press the requested keys together. |

### Key selection and editing

Start with a shared key picker. Use single-key mode for Press key, Release key and Key condition. Allow multiple keys for Key combination and Wait for keys. Support literal values and expressions in both modes.

- Let users record a shortcut in the focused field or select keys from a searchable list. Include modifiers, function keys, navigation keys and keys such as Tab and Escape that normally control the editor.
- While recording, suppress editor shortcuts such as Ctrl+S. Provide a visible cancel control, restore the previous value on cancellation and end capture on focus loss.
- Show a readable summary such as **Ctrl+Shift+S** in the action tree. Store stable key identities separately from localized display names. Validate empty combinations, duplicate keys and unsupported keys before sending input.
- Keep the editor independent of Enigo. Map the shared parameter values to the core keyboard types in the runner. Follow the platform restrictions of the corresponding API on Windows, Linux/X11 and Wayland.

### Write text and send shortcuts

Use `keyboard.writeText()` for text, including accented characters, line breaks and literal strings such as `Ctrl+S`. Leave the clipboard unchanged. Use Key combination for navigation and shortcuts. A user can fill two fields with **Write text → Key combination (Tab) → Write text**.

Use `keyboard.tap()` for a single key. For a shortcut, press modifiers first, tap the main key and release modifiers in reverse order. Share the implementation with a typed TypeScript helper for combinations. Keep a modifier held if an earlier Press key action already holds it.

### Hold and release keys

Use `keyboard.press()` and `keyboard.release()`. A user can hold Shift, click two items and release Shift. Track keys pressed by the run and release outstanding keys on normal completion, Stop, cancellation and errors. If a shortcut fails partway through, unwind only the keys it pressed. Avoid releasing keys the user was already holding.

### Check key state and wait for input

Model Key condition on **Button condition**. Read the current state once with `keyboard.isKeyPressed()`. To wait for new input, use **Wait for keys** with the same `Waitable` and `PreparedWait` mechanism as **Wait for button**. Support standalone waits, **Wait for any**, **Wait for all** and the standard timeout branch. Cancel pending listeners when the run stops or another input wins a race.

Use `keyboard.waitForKeys()` in core. Ignore injected events and auto-repeat. Match either physical Control key when the user selects Ctrl. Allow extra keys by default. With **Exact match** enabled, Ctrl+Shift+S must not satisfy a wait for Ctrl+S.

Two fixes belong with this action.

- In [the core keyboard wait](../crates/core/src/api/keyboard/mod.rs), account for extra held keys before testing for an exact match. Filtering out unrelated keys first makes the exclusive check ineffective.
- Expose the optional `KeysOptions` argument accepted by [the TypeScript binding](../crates/core/src/api/keyboard/js.rs) in the generated declarations. Verify that the following example type-checks after regeneration.

```ts
await keyboard.waitForKeys([Key.Control, "s"], { exclusive: true });
```

### Verification

- [ ] Build and run a visual script that waits for F8, types `André`, taps Tab, types `Köln` and sends Ctrl+S in a test form. Save, reopen and run it again without editing the keys.
- [ ] Verify on Windows and Linux/X11 that recording Ctrl+S leaves the editor document untouched. Test single modifiers, Tab, Escape and a non-US keyboard layout. Check that unavailable actions are clearly identified on Wayland.
- [ ] Test both Key condition branches and stop a script between Press key and Release key. Repeat with an execution error and a partially sent shortcut. Confirm that no simulated modifier remains held.
- [ ] Test Ctrl+Shift+S against a Ctrl+S wait with Exact match both off and on. Cover key release, repeated input, injected events, timeout, cancellation and both wait groups. Confirm that a cancelled wait cannot trigger later.
- [ ] Test the visual actions and their TypeScript equivalents, document the API and regenerate declarations with `cargo make doc`.

## 2. Window actions

Let a script wait for the intended application and confirm focus before typing.

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Find window | Window criteria, result variable | Store a matching window handle or clear the result if none matches. |
| Wait for window | Window criteria, desired state | Wait for appearance, disappearance or focus. Return the handle when present. |
| Activate window | Window handle or criteria | Restore a minimized window, request focus and verify the result. |
| Window condition | Window handle or criteria, state | Branch on whether the window exists, is visible or is active. |
| Close window | Window handle or criteria | Request a normal close so the application can prompt to save. |

Build a shared picker on `windows.findAt()` and `windows.find()`. Let users point at an open window, inspect its title, class and process ID, and choose which criteria to keep. Offer exact and wildcard title matching. Avoid persisting a transient window ID as the default selector.

Use `WindowHandle` for subsequent operations. If multiple windows match, require a narrower selection before activating or closing one. Report loss of the target or failure to acquire focus before continuing to a typing action.

### Verification

- [ ] Open two documents with similar titles. Select one, minimize it, activate it and type into it. Confirm the other document is unchanged.
- [ ] Test a stale handle, ambiguous criteria, denied focus and a close request that opens a save prompt.

## 3. Image actions

Let users capture a button, find it again after it moves and pass its centre directly to **Click**.

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Find image | Reference image, search area, threshold | Store the best qualifying match or clear the previous result. |
| Wait for image | Same search, present or absent | Wait for an image to appear or disappear. Return the match on appearance. |
| Image condition | Same search | Branch on whether a matching image is present. |
| Take screenshot | Desktop, display, rectangle or window | Store an image in a variable and optionally save it to a file. |

Allow a captured reference to travel with the script as an attachment. Also accept an image variable or file. Share the region picker and preview between search actions. Use `Image.findOnScreen()` with `SearchIn` and expose the score, rectangle and centre in desktop coordinates. Use `screen.captureDesktop()`, `screen.captureDisplay()`, `screen.captureRect()` or `screen.captureWindow()` for capture and `Image.save()` for file output.

A capture error must propagate, especially when waiting for disappearance. Never interpret a failed capture as a missing image.

### Verification

- [ ] Find a button in a cropped region on a secondary monitor and click its centre. Check negative desktop coordinates and display scaling.
- [ ] Wait for a loading indicator to disappear. Test a score below the threshold, a missing reference, a failed capture and cancellation during a search.

## 4. Pixel actions

Use a single pixel to detect a status light or a colour change.

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Get pixel color | Position, result variable | Store the sampled `Color`. |
| Pixel color condition | Position, target colour, tolerance | Branch on whether the sampled colour matches. |
| Wait for pixel color | Same comparison, matches or differs | Wait for the pixel to enter or leave the accepted range. |

Use `screen.capturePixel()` and a picker that previews the magnified position and sampled colour. Offer exact RGB matching by default. For tolerance, accept a difference up to the specified value in each RGB channel. Share this comparison between the condition and wait.

### Verification

- [ ] Sample a test swatch, then change one channel by exactly the tolerance and by one more. Verify both wait directions.
- [ ] Check that an invalid position raises an error and that a colour change can win a **Wait for any** race against a key press.

## 5. Data actions

Let users keep a counter and make decisions using action results without writing expressions.

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Set variable | Variable, literal or action result | Assign the value while preserving its type. |
| Compare values | Left value, operator, optional right value | Choose the True or False branch. |
| Increment variable | Numeric variable, amount | Add 1 by default. Accept negative amounts for subtraction. |

Provide a shared comparison editor for **Compare values**, **If**, **While**, **Wait until** and **Wait while**. Keep expression mode available. Offer equality, inequality, numeric ordering, contains, starts with, ends with, regular expression, is empty and is defined. Hide the second input for single-value tests.

Use the existing script variable scope. Make type mismatches explicit, particularly when incrementing a string such as `"10"`. Show invalid regular expressions in the editor.

### Verification

- [ ] Initialize a counter to zero, increment it inside a loop and stop at three. Reopen the script and repeat.
- [ ] Compare clipboard text with a prefix. Test empty text, an undefined variable, numeric zero and an invalid pattern.

## 6. System actions

Launch a program with arguments and track the correct process through exit.

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Start process | Executable, arguments, working directory | Return a process handle and expose its PID. Optionally wait for exit and expose the exit code. |
| Wait for process | Handle, PID or name, desired state | Wait for a process to start or exit. For a name, wait for any match to start or all matches to exit. |
| Process condition | Handle, PID or name | Branch on whether a matching process is running. |

Use `process.start()`, `process.startAndWait()`, `ProcessHandle.closed` and `system.processes.find()`. Pass arguments as separate values without shell interpretation. Prefer the returned handle when following a specific launch. Cancelling a wait should leave the target running.

### Verification

- [ ] Launch a helper with spaces in its path and arguments. Distinguish a missing executable from a successful launch with a nonzero exit code.
- [ ] Start two instances and wait for one by handle. Verify the name condition stays true until both have exited.

## 7. Filesystem actions

Cover the everyday operations from [filesystem milestones 1–4](actiona4-filesystem-plan.md). Follow that plan for path resolution, search aliases, destination conflicts and deletion safeguards.

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Read text file | Path, encoding | Store the decoded string. Default to UTF-8. |
| Write text file | Path, text, mode | Overwrite, append or create only if absent. |
| Create directory | Path, create parents | Create the directory and, by default, missing parents. |
| If path exists | Path, entry type, optional negation | Branch on existence and distinguish access failures from absence. |
| Copy | Source, destination, conflict policy | Copy a file or directory. Report conflicts by default. |
| Move or rename | Source, destination mode and value | Move to a directory, rename in place or use a full destination path. |
| Delete | Path, deletion method | Default to trash or Recycle Bin. Never silently fall back to permanent deletion. |

### Verification

- [ ] In a temporary directory, write and append Unicode text, read it back, copy the file and rename the copy. Verify that a destination conflict preserves both originals.
- [ ] Insert **Rename** and **Append to text file** through search. Check their presets after reopening. Verify that failed trash operations leave the target intact.

## 8. UI actions

Use [script UI milestones 7, 8 and 10](actiona4-ui-plan.md) to collect typed values and paths while a script runs.

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Text input | Prompt, initial text, input mode | Return text from a single-line, multiline or password field. |
| Number input | Prompt, initial number, bounds | Validate integer or decimal input and return a number. |
| Select item | Prompt, items, initial selection | Return one selected item. |
| File dialog | Open or save, initial path, filters | Return the selected path from a native file picker. |
| Folder dialog | Initial directory | Return the selected directory from a native folder picker. |

Use `dialogs.textInput()`, `dialogs.selectOne()`, `dialogs.pickFile()`, `dialogs.saveFile()` and `dialogs.pickFolder()`. Add `dialogs.numberInput()` alongside the visual action. Give cancellation a distinct branch so a cancelled prompt cannot accidentally reuse an earlier answer.

### Verification

- [ ] Ask for a name, select a destination and save the answer with **Write text file**. Cancel each prompt in turn and verify no file is written.
- [ ] Distinguish an accepted empty string and zero from cancellation. Test numeric bounds, invalid input and stopping a script with a dialog open.

## 9. Macro actions

Record a task once, then use the existing **For** action to replay it ten times.

| Action | Inputs | Behaviour |
| --- | --- | --- |
| Record macro | Stop shortcut, input sources, optional duration | Return a `Macro` and optionally save it as a file with the `.amac` extension. |
| Play macro | Macro variable or file, speed, position mode | Replay the selected events and continue when playback finishes. |

Build on `macros.record()`, `macros.play()`, `Macro.save()` and `Macro.load()`. Reuse the keyboard picker for the recording shortcut. Show how to finish recording before capture begins. Exclude the stop shortcut from playback and keep the emergency stop available throughout.

Offer keyboard, mouse button, movement and scroll filters under Advanced. Support absolute and relative pointer movement. On interruption, release keys and mouse buttons held by playback.

### Verification

- [ ] Record a short interaction in a test window. Replay from the result variable and from a saved file. Verify ten repetitions and confirm the stop shortcut is never replayed.
- [ ] Stop during recording and during playback with a modifier or mouse button down. Check cleanup, invalid files and a second run immediately after cancellation.

## Beta workflow checks

Run these scripts entirely from the visual editor. Save and reopen each one before the final test.

- [ ] Fill in a form in another application using text, Tab and a shortcut.
- [ ] Wait for a button to appear, click the match and wait for the loading indicator to disappear.
- [ ] Launch an application, wait for its window, activate it and confirm focus before typing.
- [ ] Ask for a value and save it to a text file chosen by the user.
- [ ] Record a task once and replay it ten times. Interrupt a second run with the emergency stop and check that all simulated keys and mouse buttons are released.
