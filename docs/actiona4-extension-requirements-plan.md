# Actiona 4 — Extension requirements

**Status — proposed.** Start by declaring the dependencies of actions and script APIs. Use those declarations for documentation, editor hints and, later, standalone export.

A standalone script must work on a computer without Actiona installed. A single run only exercises some branches. The exporter needs to know which extensions the script **may need**, including code that did not run during testing.

## Current inventory

| Extension | Visual actions | TypeScript API | When needed |
| --- | --- | --- | --- |
| UI | Show, Message Box | `ui.show()`, `dialogs.messageBox()` | Always |
| OpenCV | None yet | `Image.find()`, `Image.findAll()`, `Image.findOnScreen()`, `Image.findAllOnScreen()` | Always for these instance methods |
| Selection | None yet | `screen.askRect()`, `screen.askPosition()` | Always |
| Selection | None yet | `screen.askScreenshot()` | Required for Overlay, a fallback for Auto (the default), unused for Native |

Only count work performed by the script. Picking a point in the editor uses Selection, but a Mouse Click action with the resulting coordinates runs without it. Native file dialogs, creating an Image and capturing a fixed rectangle also need no extension.

## 1. Declare requirements at the definition

- Introduce a shared `ExtensionId` with stable IDs `ui`, `opencv` and `selection`. Keep the identifiers in a lightweight module alongside the shared platform identifiers. The action catalogue should remain independent of the IPC runtime and GPUI. Reuse the IDs for discovery and map them to executable names when packaging for a target platform.
- Add `required_extensions: &'static [ExtensionId]` to `ActionDefinition`. Extend the action macro to accept `extensions = [Ui]`, including multiple IDs, with an empty default. Mark Show and Message Box explicitly. Avoid inferring requirements from categories, icons or parameter types.
- Annotate extension-backed methods in core alongside their existing platform annotations. Have the macro emit structured rustdoc instructions for the documentation generator. Bind requirements to the public owner, member, call kind and overload so `ui.show()` and `window.show()` stay distinct. Cover aliases and global functions when applicable.
- Keep conditional requirements separate from unconditional ones. For `askScreenshot`, record the method option, its default and the rule for each value. Represent unknown options conservatively. Add an instance-level rule if an action gains conditional requirements.
- Validate IDs and reject duplicate or conflicting declarations. Derive action requirements from definitions when reading a script so editing and upgrading Actiona cannot leave stale lists in script files.

**Verification** — Check the complete inventory above, ordinary actions with no requirements, multiple IDs and invalid annotations. Include an action with a scriptable parameter whose expression references another extension.

## 2. Generate documentation and editor hints

- Extend `doc-generator` to produce consistent requirement text in TypeScript declarations and the documentation site. Regenerate with `cargo make doc`.
- Emit a machine-readable API index from the same data, using the final TypeScript names after renaming and overload expansion. Keep it available to the exporter without parsing prose or bundling the documentation generator.
- Show localized requirements in action descriptions and tooltips, following the platform badge pattern. Distinguish a required extension from an optional fallback. A missing local binary should not prevent editing a portable script.
- Keep the current runtime errors, cancellation and lazy startup behavior. Reading metadata must never start an extension.

**Verification** — Compare the generated index and documentation with the inventory. Check the three screenshot modes, similarly named methods and an unrelated native dialog. Test the metadata with all extensions absent.

## 3. Collect requirements for a script

- Analyze an immutable script snapshot. Walk all enabled branches, loops, timeout handlers and nested wait inputs, including collapsed branches and paths that may lose a race. Follow the runner's disabled-subtree rules. Record the originating action or source location for every dependency.
- Include executable code wherever it occurs, including Code actions, SourceCode values, script-mode parameters and nested expressions. Ignore literal text, comments and inactive parameter modes. Analyze standalone JS and TS through the same API index.
- Resolve calls against the public API declarations with scope and receiver information. A syntax parser alone cannot identify the receiver of `value.find()`. Handle aliases and shadowing. Treat unresolved dynamic calls, generated code and unavailable imports as uncertainty. Never execute user code during analysis.
- Report required extensions, possible dependencies and any unresolved code separately. For an initial implementation, mark unanalyzed code as unresolved. Keep that conservative behavior until the analyzer can prove which extensions can be omitted.

**Verification** — Cover a script with no extensions, a disabled UI subtree, an enabled alternate branch, a nested wait, shared aliases, unrelated methods named `find`, dynamic access and each screenshot mode. A Show action displaying the result of `image.find(...)` needs both UI and OpenCV.

## 4. Use the report for standalone export

- Bundle the union of required and possible dependencies for the target, preserving fallbacks. If analysis cannot narrow the set, include every target-supported extension and explain why. Let the user include extra extensions.
- Resolve each ID to the target executable and its supporting files using the packaging inventory. Report missing required artifacts before export, with the originating actions or API calls. Keep normal installations unchanged.
- Verify exports in isolation without access to an installed Actiona or its extension directory. Exercise text-only scripts, each individual extension, combinations, unexecuted branches and the conservative fallback for dynamic scripts.
