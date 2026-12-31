# Actiona 4 — Script UI roadmap

**Next milestone — 3. Rich Message Box content.** Add a heading, collapsible details, copy controls and more icon choices.

Asking one question should take one visual action or one TypeScript call. Start with ready-made dialogs for common tasks. Keep customization optional and put advanced settings in collapsed sections. Later, let users combine the same widgets in forms.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | Script UI and window lifecycle | Implemented |
| 2 | Show and basic Message Box | Implemented |
| 3 | Rich Message Box content | Next |
| 4 | Flexible buttons and decisions | Planned |
| 5 | Additional Message Box interactions | Planned |
| 6 | Shared dialog options | Planned |
| 7 | Text and number input dialogs | Planned |
| 8 | List and checkbox dialogs | Planned |
| 9 | Color, date and time pickers | Planned |
| 10 | File and folder dialogs | Planned |
| 11 | Progress dialogs | Planned |
| 12 | Dialog refinements | Planned |
| 13 | Forms with typed results | Planned |
| 14 | Layouts | Planned |
| 15 | Interactive windows | Planned |
| 16 | Visual UI designer | Planned |

### Dialogs and forms

Use `dialogs` for ready-made prompts and `ui` for viewers, forms and interactive windows. Pair each visual action with a typed API in core. Reuse existing calls and give each dialog sensible defaults, localized labels and full keyboard support.

These calls already work through native dialogs. Milestones 7–11 add visual actions and extend the TypeScript APIs. Use GPUI Kit for the new input, selection, color, date and progress interfaces, and keep native file pickers where desktop integration is useful.

```ts
const name = await dialogs.textInput("Your name?");
const language = await dialogs.selectOne("Language", ["English", "French"]);
const features = await dialogs.selectMany("Features", ["A", "B", "C"]);
const color = await dialogs.colorPicker();
const birthday = await dialogs.date("Birthday");
```

For input dialogs, keep cancellation distinct from a submitted value such as an empty string, zero or an empty list. Let visual actions store the typed result in a variable and handle cancellation and timeout through branches.

## 1. Script UI and window lifecycle

The runner starts `actiona-editor --script-ui <key>` on the first request. This process runs GPUI Kit on its own main thread and stays available until the runtime shuts down. Core sends window descriptions and receives dismissal events over IPC. JavaScript objects and callbacks stay in the script runtime.

Each request owns a window. Cancellation and timeouts close that window. If the process disconnects, pending tasks reject and the next request can start a fresh process.

The editor links the `script-ui` library so each package ships one copy of GPUI. In script UI mode, the editor skips settings, shortcuts and interactive worker startup.

## 2. Show action and `ui.show()`

**Show** under **UI** evaluates its **Value** parameter (`SourceCode`) once. **Title** is optional. The action waits for dismissal and supports the common Timeout branch. It works in **Wait for all** and **Wait for any**. Losing a race closes the viewer.

- An Actiona `Image` opens directly in memory. The viewer supports fit, zoom, panning and original size. **Save as…** (Ctrl+S) saves the full image at its original resolution. The filename extension selects the format, with PNG as the default.
- Other values appear as selectable, scrollable text with copy support. The formatter handles custom `toString()` methods, arrays, objects and circular references.

`ui.show(value, { title, timeout, signal })` returns a `Task<MessageBoxResult>`. The options are optional. OK, Enter, Escape and closing the window return `MessageBoxResult.Ok`. A timeout returns `MessageBoxResult.Timeout`. Cancelling the task or aborting its signal rejects it.

For example, after [Generate Image](actiona4-ai-plan.md#milestone-8--generate-image) writes its result to `vars.image`, a script could use the following call.

```ts
await ui.show(vars.image, { title: "Generated image" });
```

Show also works for screenshots and ordinary script values with AI disabled. Use **UI → Message Box** for button-based decisions.

### Message Box

**Advanced → Format** defaults to **Automatic**, which detects HTML tags and otherwise displays plain text. Choose **Plain text** to display tags literally, or select **HTML** or **Markdown** explicitly. **Text** accepts literal text or a script expression returning text or a single image. Use HTML or Markdown to mix text and images.

After generating an image in a variable named `image`, enter `<b>Preview</b><br><img src="vars.image">` in HTML mode or `**Preview** ![Photo](image)` in Markdown mode. Both `image` and `vars.image` refer to the same Actiona variable.

Standalone TypeScript can supply local images by name.

```ts
const photo = new Image(64, 64);
photo.fill(Color.Red);
const answer = await dialogs.messageBox('<b>Keep this image?</b><br><img src="photo">', {
    images: { photo },
    title: "Review",
    buttons: MessageBoxButtons.YesNo,
});
```

Images are snapshots held in memory. Names in `images` take precedence over Actiona variables. Image sources cannot be URLs, file paths or JavaScript expressions. The dialog displays the HTML and Markdown subset supported by GPUI Kit. Links are inert.

**Planned Value mode editing.** Let users insert variables and images as GPUI tokens among literal text in the input field. Store references alongside the text and resolve them at execution time. Pass the resulting strings and images to the same renderer as Script expression mode.

Set `ACTIONA4_E2E_UI=1` when running `cargo make e2e` to exercise real viewer windows on a graphical desktop. To test a packaged build, set `ACTIONA4_E2E_RUNNER` to the absolute path of the AppImage or bundled runner.

## 3. Rich Message Box content

Keep `await dialogs.messageBox("Operation complete")` sufficient for a simple message. Add optional content to the action and API.

- Show a prominent heading above the message. Keep the window title plain text.
- Show a **Details** button only when details are supplied. Let users expand and collapse logs, stack traces or longer explanations without dismissing the dialog. Start collapsed unless the script requests otherwise.
- Allow copying the message and details independently.
- Add **Question**, **Success** and **None** to the existing icon choices.

## 4. Flexible buttons and decisions

Keep standard button sets for common questions. Let authors also define buttons with stable identifiers, display labels and normal, primary or destructive styles. Choose the default button for Enter and the dismissal button for Escape and window close.

Give each custom button its own action branch. For example, a **Save**, **Discard**, **Cancel** prompt should show those same branch names in the editor. Design the TypeScript result to identify the selected button independently of its label and accommodate the optional checkbox in milestone 5.

## 5. Additional Message Box interactions

- Add an optional checkbox with a label and initial state, such as **Apply to all files**. Expose its final state through an action output and the TypeScript result.
- Allow a button to require a checked box or remain disabled for a short delay before confirmation.
- Offer a visible timeout countdown. Keep the existing timeout outcome by default and let the author explicitly choose a button to activate on expiry.

## 6. Shared dialog options

Share optional window settings across Message Box, Show and subsequent GPUI dialogs. Support always on top, screen selection, positioning, dimensions and resizability. Keep automatic sizing and placement as defaults.

Use consistent keyboard navigation, visible focus, accessible labels and localized controls. Define how Enter, Escape, window close, timeout and script cancellation work for each dialog. Reuse the window lifecycle from milestone 1.

## 7. Text and number input dialogs

Bring the single-line, multiline and password modes of `dialogs.textInput()` to a GPUI input action. Add a number input action for integers and decimals. Support initial values, placeholders and optional validation, including numeric bounds. Show validation errors next to the field so users can correct the value.

With the proposed `dialogs.numberInput()` API, a script can ask for a nonnegative number in one call.

```ts
const age = await dialogs.numberInput("Your age?", { min: 0 });
```

## 8. List and checkbox dialogs

Build on `dialogs.selectOne()` and `dialogs.selectMany()`. Let users pick one item from a list or radio buttons, or several items from a checklist. Offer initial selections, optional filtering for long lists and minimum and maximum selection counts. Preserve checked items while filtering.

## 9. Color, date and time pickers

Extend `dialogs.colorPicker()` with optional alpha support and `dialogs.date()` with date limits. Add time and combined date-and-time pickers. Support initial values and applicable bounds. Return typed values that scripts can use directly.

## 10. File and folder dialogs

Expose `dialogs.pickFile()`, `pickFiles()`, `pickFolder()`, `pickFolders()` and `saveFile()` as visual actions. Keep the native pickers for desktop integration. Support an initial directory, a suggested save filename and file type filters where applicable.

## 11. Progress dialogs

Use GPUI Kit to display progress while a script works. A single dialog can cover a download, a loop or several steps. Close it automatically when the work ends, even if execution leaves early.

### TypeScript API

Keep `dialogs.progress()` for scripts that manage the window explicitly. The handle exposes `text`, `value` (0–1 or `undefined` for a busy indicator), `cancelled`, `waitForCancel()` and `close()`. Add a read-only `progress.signal` so scripts can pass cancellation to ongoing operations.

Add `dialogs.withProgress<T>(text, callback, options?)` returning `Task<T>`. Pass the handle to the callback, return its result and close the dialog on success, error or cancellation. User cancellation aborts `progress.signal` and rejects the task. Closing the dialog after success leaves the result intact.

```ts
const data = await dialogs.withProgress(
    "Downloading…",
    progress => progress.track(web.download(url)),
    { cancellable: true },
);
```

`progress.track(task, map?)` consumes the single progress iterator of a `ProgressTask`, forwards cancellation to the task and returns its result. Allow several sequential tasks in one dialog. Map downloads to bytes transferred, image searches to overall progress and the current step, and macro playback to its completion ratio. Show a busy indicator for unknown totals, including AI generation, with optional elapsed time or token counts.

A custom mapping can update both the text and the bar.

```ts
await progress.track(web.download(url), p => ({
    text: `Downloaded ${formatBytes(p.current)}`,
    value: p.total > 0 ? p.current / p.total : undefined,
}));
```

### Visual actions

**UI → Progress Dialog** owns a **Body** branch and an optional **Cancel** branch. Open the dialog on entry to **Body** and close it on exit. Allow optional **Text** and **Title**. Keep **Cancellable** off by default. When enabled, Cancel, Escape and window close cancel the active work, skip the rest of **Body**, close the dialog and run **Cancel** once. Stopping the script closes the window without running **Cancel**.

| Mode | Behaviour |
| --- | --- |
| Indeterminate (default) | Show a busy indicator. |
| Manual | Set **Initial value** (default 0) and **Maximum** (default 100). Accept expressions such as `vars.files.length` for the maximum. |
| Follow loop | Advance after each completed iteration of a **For** or **For Each** loop. |
| Follow operation | Display updates from a compatible action using the same mappings as `progress.track()`. |

**UI → Update Progress** targets the nearest enclosing Progress Dialog. Allow a text change on its own or together with **Set value**, **Advance by** or **Indeterminate**. For example, in Manual mode, set the maximum to the number of files, update the text before each copy and advance by one after it succeeds. In Follow loop mode, the loop handles the increment.

### Runtime and window lifecycle

Keep the handle in the action's runtime frame. Give **Body** a child cancellation token so cancelling the dialog leaves the surrounding script and **Cancel** branch runnable. Release the window whenever execution leaves the scope, including jumps, errors and script shutdown. Test nested dialogs and cancellation during an operation.

Extend the UI protocol with updates keyed by window ID. Coalesce frequent updates before sending them over IPC. Consider an optional **Show delay** of 300–500 ms so brief operations can finish without flashing a window.

## 12. Dialog refinements

Add optional footer text, custom dialog and button icons, keyboard shortcuts and command links with short descriptions. Keep links inert by default and allow authors to opt into clickable links or a Help button. Offer notification sounds and dismissal restrictions while preserving a keyboard-accessible way to respond.

## 13. Forms with typed results

Reuse the GPUI widgets and validation from the simple dialogs when several related questions belong in one window.

Offer text fields, multiline inputs, numbers, checkboxes and selections with defaults and validation. In the proposed `ui.form()` API, let scripts declare fields by name and have TypeScript infer the submitted values from the widgets. Distinguish cancellation from a submitted form.

```ts
const result = await ui.form({
    title: "Generate an image",
    fields: {
        prompt: ui.textArea("Prompt"),
        count: ui.number("Count", { min: 1, max: 10 }),
        save: ui.checkbox("Save automatically", { value: true }),
    },
});
```

## 14. Layouts

Add rows, columns, groups, tabs and scrolling. Keep a default layout for simple forms so users only specify structure when they need it.

## 15. Interactive windows

Add non-modal windows, button callbacks and dynamic updates. Send events over IPC and invoke callbacks in the original runtime so they can access script variables and Actiona APIs. Define how windows and handlers are released when the script ends.

## 16. Visual UI designer

Let users assemble, configure and preview forms in the editor. Reuse the same serializable widget descriptions as the script API so both paths share rendering and validation.
