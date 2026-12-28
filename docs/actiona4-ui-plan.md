# Actiona 4 — Script UI roadmap

**Next milestone — 1. UI extension.** Start with the infrastructure needed to show one value in a window. The first user-facing feature is **Show**.

The goal is to let people build small interfaces using familiar widgets from JavaScript and TypeScript. The proposed renderer is GPUI Kit. Scripts use Actiona's `ui` API, so they need no knowledge of GPUI, HTML or CSS. The API names and examples below are proposals.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | UI extension and window lifecycle | Next |
| 2 | Show action and `ui.show()` | Planned |
| 3 | Forms with typed results | Planned |
| 4 | Layouts | Planned |
| 5 | Interactive windows | Planned |
| 6 | Visual UI designer in the editor | Planned |

## 1. UI extension and window lifecycle

Use the existing extension infrastructure to launch `extension-ui` from the runner. Core sends serializable window descriptions over IPC. The extension renders them and reports events and results. Keep JavaScript objects and callbacks in the script runtime.

Start with opening and dismissing a window. Handle cancellation, timeouts, script termination and unexpected disconnection so no window or pending script task is left behind.

## 2. Show action and `ui.show()`

Add **Show** under **Miscellaneous**. Evaluate its **Value** parameter (`SourceCode`) once and accept an optional **Title**. The action and TypeScript call both wait for dismissal, whether the value is text or an image. Support OK, Escape and closing the window.

- Display an Actiona `Image` directly, with fit-to-window, zoom and original-size viewing. Avoid temporary files and external viewers.
- Show other values as selectable, scrollable text with copy support. Reuse core's value formatting, including custom `toString()` methods and readable formatting for arrays and objects.

For example, after [Generate Image](actiona4-ai-plan.md#milestone-8--generate-image) writes its result to `vars.image`, a script could use the following call.

```ts
await ui.show(vars.image, { title: "Generated image" });
```

Show should also work for screenshots and ordinary script values with AI disabled. Keep the existing Message Box action for button-based decisions.

## 3. Forms with typed results

Offer text fields, multiline inputs, numbers, checkboxes and selections with defaults and validation. Let scripts declare fields by name and have TypeScript infer the submitted values from the widgets. Distinguish cancellation from a submitted form.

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

## 4. Layouts

Add rows, columns, groups, tabs and scrolling. Keep a default layout for simple forms so users only specify structure when they need it.

## 5. Interactive windows

Add non-modal windows, button callbacks and dynamic updates. Send events over IPC and invoke callbacks in the original runtime so they can access script variables and Actiona APIs. Define how windows and handlers are released when the script ends.

## 6. Visual UI designer

Let users assemble, configure and preview forms in the editor. Reuse the same serializable widget descriptions as the script API so both paths share rendering and validation.
