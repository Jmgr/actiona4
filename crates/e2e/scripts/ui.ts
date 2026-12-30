assertEq(typeof ui.show, "function", "ui.show should be registered");
const controller = new AbortController();
controller.abort();
const options: UiShowOptions = { title: "Cancelled", signal: controller.signal };
const cancelled: Task<MessageBoxResult> = ui.show(undefined, options);
await assertRejectsContains(() => cancelled, "Cancelled", "abort before opening");

// The desktop tests require a graphical session with a GPUI rendering backend.
if (app.env["ACTIONA4_E2E_UI"] === "1") {
    const title = "Actiona viewer test " + Date.now();
    const image = new Image(128, 64);
    image.fill(Color.Red);
    const text = ui.show({ items: [1, null] }, { title, timeout: "10s" });
    const photo = ui.show(image, { title: title + " image", timeout: "10s" });
    if (system.platform !== "wayland") {
        async function waitForViewer(name: string, visible: boolean): Promise<void> {
            const deadline = Date.now() + 5000;
            while ((windows.find({ title: new RegExp("^" + name + "$") }).length > 0) !== visible) {
                if (Date.now() > deadline) throw new Error("Viewer visibility did not change: " + name);
                await sleep(50);
            }
        }
        const messageTitle = title + " question";
        const question = dialogs.messageBox('<b>Keep</b> <img src="image"> or <img src="image">?', {
            images: { image },
            title: messageTitle,
            buttons: MessageBoxButtons.YesNo,
            timeout: "10s",
        });
        await waitForViewer(messageTitle, true);
        windows.find({ title: new RegExp("^" + messageTitle + "$") })[0]!.close();
        assertEq(await question, MessageBoxResult.No, "closing a Yes/No message returns No");
        await waitForViewer(title, true);
        await waitForViewer(title + " image", true);
        windows.find({ title: new RegExp("^" + title + "$") })[0]!.close();
        assertEq(await text, MessageBoxResult.Ok, "closing the text window dismisses it");
        await waitForViewer(title, false);
        photo.cancel();
        await assertRejectsContains(() => photo, "Cancelled", "cancel the remaining image task");
        await waitForViewer(title + " image", false);
    } else {
        await sleep("1s");
        text.cancel();
        photo.cancel();
        await assertRejectsContains(() => text, "Cancelled", "cancel the text task");
        await assertRejectsContains(() => photo, "Cancelled", "cancel the image task");
    }
    assertEq(
        await dialogs.messageBox("**Preview** ![Photo](image)", {
            format: MessageBoxFormat.Markdown, images: { image }, timeout: "300ms",
        }),
        MessageBoxResult.Timeout,
        "Markdown image message timeout",
    );
    assertEq(await dialogs.messageBox(image, { timeout: "300ms" }), MessageBoxResult.Timeout, "image message timeout");
    assertEq(
        await dialogs.messageBox("Times out", {
            buttons: MessageBoxButtons.YesNoCancel,
            labels: { yes: "Save", no: "Discard" },
            icon: MessageBoxIcon.Warning,
            timeout: "300ms",
        }),
        MessageBoxResult.Timeout,
        "dialogs.messageBox should return Timeout",
    );

    await assertRejectsContains(
        async () => {
            const task = dialogs.messageBox("Cancelled");
            await sleep("300ms");
            task.cancel();
            await task;
        },
        "Cancelled",
        "cancelling a dialog's task should reject it",
    );

    const stop = new AbortController();
    const task = ui.show("Abort", { signal: stop.signal });
    await sleep("250ms");
    stop.abort();
    await assertRejectsContains(() => task, "Cancelled", "abort an open window");
    assertEq(await ui.show(42, { timeout: "300ms" }), MessageBoxResult.Timeout, "reuse after cancellation");
}
