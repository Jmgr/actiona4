# Actiona 4 — Share GPUI in the Editor package

**Status — proposed.** Ship one copy of GPUI in each distribution. Keep script windows in a separate process with their own event loop. Scripts must work when launched from the editor or directly through the bundled runner.

| Distribution | Command launched by the runner on the first UI request |
| --- | --- |
| Actiona Run | `extension-ui <key>` |
| Actiona Editor | `actiona-editor --ui-extension <key>` |

Both commands serve the same `UiProtocol`. The editor can be closed when the runner starts. Scripts that never request a UI window start neither helper.

## 1. Measure the baseline

- Run `cargo make release-size` on Linux. Record the stripped sizes of the editor and UI extension together, plus the size of the standalone UI extension for the Run package.
- Record the compressed sizes of both distributions separately. Use the same toolchain, target and release settings for the final comparison.

The initial Linux x86-64 build measured 52.14 MiB for `actiona-editor` and 37.88 MiB for `extension-ui`, or 90.02 MiB combined. The combined executable still needs the script window code, so measure the savings after linking.

## 2. Share the UI extension implementation

- Expose a library entry point in the `extension-ui` crate that accepts the IPC key and runs the GPUI event loop on the process main thread. Keep the standalone binary as a thin caller.
- Share the existing bridge, translations, viewers, message boxes and shutdown handling. Keep GPUI dependencies out of the runner.
- Run `ACTIONA4_E2E_UI=1 cargo make e2e` on a graphical desktop to check the standalone helper against the [script window lifecycle](actiona4-ui-plan.md#1-ui-extension-and-window-lifecycle).

## 3. Add the editor's UI extension mode

- Dispatch `--ui-extension <key>` before loading editor state or starting an interactive worker. Run the shared entry point and exit when the runner disconnects.
- Keep normal editor startup independent. A missing or invalid key must fail without opening the editor or writing editor settings.
- Verify that starting the helper alongside an open editor leaves the editor's windows, shortcuts and saved state untouched.

## 4. Launch the packaged helper

- Let the extension host pass fixed arguments before the IPC key. Keep the existing key-only invocation for standalone extensions.
- Resolve the UI command in the runner's installation directory. Prefer `extension-ui` when both binaries exist in a development build. Exercise the editor mode in a directory containing only the Editor package files.
- Preserve lazy startup, session reuse, cancellation and process supervision. Check that concurrent windows close independently, a disconnect rejects pending requests and the next request can start a fresh helper.

## 5. Package and verify both distributions

- Include `extension-ui` only in Run and `actiona-editor` only in Editor. Apply this to Linux AppImages, Windows installers and Windows archives. Keep signing and symbol generation for both executables.
- Test isolated packages on both platforms. Run Show and Message Box from the command line in each package and from the editor. Verify that stopping a script closes its windows and leaves no helper running.
- Compare the combined editor executable with the milestone 1 pair. Check the standalone Run size separately. Report stripped executable savings and compressed download savings for each distribution. The workspace total from `cargo make release-size` includes both executables because both are still built.
