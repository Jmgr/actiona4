# Actiona 4 — TypeScript 7 LSP integration: design and findings

**Discussion summary — 22 November 2026**

## Goal

Replace Actiona 3's basic variable-name autocompletion with richer JavaScript completion in Actiona 4 using the TypeScript 7 language server (tested with **TypeScript 7.0.2**). Actiona 3 gathered script parameters, variable fields, `var` declarations and `$name` references (partly with regexes), as well as unsaved values in the currently edited field.

Actiona's actions do **not** necessarily execute in sequence: control flow includes jumps, loops and functions. Code in different actions shares the same JavaScript environment. Consequently, **all actions**, not just earlier actions, should contribute symbols to completion; source order cannot determine whether a binding has actually been initialized at runtime.

## Proposed virtual TypeScript project

Use one global-script JavaScript document per code action, all belonging to the same TypeScript project:

```text
actiona-script/
├── tsconfig.json
├── actiona-api.d.ts
├── actiona-context.d.ts       # generated only for non-code symbols
├── action-<stable-id>.js
├── action-<stable-id>.js
└── parameter-<ids>.js        # active, potentially unsaved editor fields
```

Suggested baseline compiler options include:

```json
{
  "compilerOptions": {
    "allowJs": true,
    "checkJs": true,
    "moduleDetection": "legacy",
    "noEmit": true
  }
}
```

- **Keep action files as global scripts**: adding `export {}` turns a file into a module, removing its top-level declarations from other actions' global completion scope.
- **Use original JavaScript files for user-defined symbols**: TypeScript can discover and infer `var` declarations, functions, classes and object properties without Actiona implementing a JS symbol extractor.
- **Use `.d.ts` declarations** for Actiona's built-in API and generated symbols not represented by JavaScript action source, such as script parameters, dedicated variable fields and (where appropriate) dedicated function-action signatures.
- **Use temporary LSP-managed documents** for unsaved parameter expressions, possibly wrapped as expressions when required. Give documents stable identities based on action/field IDs, rather than action positions.
- **Keep Actiona-specific `$name` substitution completion** separate when it is not ordinary JavaScript syntax.
- TypeScript LSP provides completion, type inference, signature help, hover and diagnostics; Actiona maps them back to the corresponding fields.

## Tests actually completed with TypeScript 7.0.2

The following were tested directly against the TypeScript language server via stdio, without GPUI integration:

| Test | Observed result |
| --- | --- |
| `person` declared in `action1.js`; type `person.` in `action2.js` | Completed inferred properties `age` and `name`. |
| Syntax error (`var unrelated = ;`) in a third action | Reported `Expression expected`; completion in the other action still worked. |
| Syntax error after a valid `person` declaration | Reported the error; completion still included both properties. |
| Variable, function and class declared in other actions | Completion suggested all three symbol names. |
| Add `export {}` to declaring action | That file became a module; its global symbol stopped being available in the other action. |
| Unfinished expression, function call, object literal or template interpolation in the active action | Completion still worked; a syntax error elsewhere did not prevent it. |
| Open unsaved `parameter.js` via LSP, without creating it on disk | Cross-action completion worked; unsaved edits were reflected. |
| Generated `.d.ts` for a script parameter or function signature | Parameter completion and callable signatures worked. |
| Same `var` declared in two actions with the same inferred type | No diagnostic. |
| Same `var` declared with incompatible types/object shapes, `checkJs: true` | TS2403; completion elsewhere used the first declaration's type in the tested project. |
| `var result = 42` in one action; assign a string in another | TS2322; completion retained number methods even after the assignment. |
| Explicit JSDoc `number \| string` union | Assignment accepted; completion after narrowing in the same action gave string members. |
| Disable `checkJs` | Hid these type diagnostics but kept the inferred number type and broadened some suggestions. |

**Conclusion from these tests:** one global-script file per action is viable for cross-action completion, even with ordinary syntax errors and live unsaved edits. `checkJs: true` provided useful inference, although type diagnostics do not always describe Actiona's dynamic semantics accurately.

### Additional tests against the Actiona 4 runtime

| Separate-action declarations | Actiona 4 runtime | TypeScript 7.0.2 (`checkJs: true`) |
| --- | --- | --- |
| `var value = 42` and `let value = "hello"` | The second executed action throws a redeclaration `SyntaxError`, regardless of execution order. | TS2451 at both declarations. |
| `function process() {}` and `var process = 42` | Collides with Actiona's already read-only `process` API global; execution fails. | TS2300 for the tested declarations. |
| `function testProcess() {}` and `var testProcess = 42` | Both can execute. `var` initializer can replace the function with `42`, causing a later call to fail; reverse order can leave it callable. | TS2300 in both orders, and the function-first declaration was treated as callable in a third file. |

The last case is a **real mismatch**: TypeScript's static model of duplicate global declarations cannot fully represent Actiona's dynamically changing bindings and arbitrary execution order. The runtime is authoritative for whether an action can execute and what a name refers to.

## Main risk: one action can degrade completion elsewhere

Separate files provide **parser isolation**, not full **semantic isolation**:

- An unfinished comment/string or malformed declaration may prevent some symbols *within that action* from being discovered; tested ordinary syntax errors did **not** break completion in other actions.
- Conflicting global declarations can alter which type TypeScript associates with a name across the whole project. Suppressing diagnostics does **not** repair that inference.
- Code that shadows globals such as `console`, `Array` or `Object` could affect completion of those names, though whether and how depends on the actual declarations and runtime behavior.
- Very large or complicated types, problematic JSDoc or a language-server bug could cause slow or failed completion. These are **risks**, not failures demonstrated by the tests above.

Thus, there is no guarantee that arbitrary code in one action cannot hurt completions in another; the observed error recovery is encouraging but narrower than such a guarantee.

## Recommended safeguards

1. **Retain the shared TypeScript project as the primary completion engine.** It has been validated for the main workflow.
2. **Keep `checkJs: true` internally for type-aware completion, but control diagnostic visibility in Actiona.** Show syntax errors; consider making TypeScript type errors advisory/optional. Be selective about TS2300/TS2403 warnings, especially when conflicts occur between different user actions. A conflict with a built-in API declaration might be more meaningful than one between user actions, but this must reflect actual runtime semantics.
3. **Do not interpret TypeScript diagnostics as proof of runtime failure**, nor clean diagnostics as proof that a binding exists at execution time. Gotos, loops and functions make flow-dependent existence undecidable in general.
4. **Have a degraded-mode fallback** for LSP failure, timeouts or crashes: a lightweight Actiona symbol index for plain name completion, potentially built from syntax trees. Actiona already has some name-discovery logic. Avoid assuming an empty completion list is necessarily an LSP failure.
5. **Keep completion responsive** with cancellation, timeouts and controlled restarts where needed. Avoid rebuilding the entire project on every keystroke; send document changes through LSP.
6. **Add regression tests** for conflicting globals, reserved Actiona API names, incomplete code, malformed JSDoc, expensive types and LSP recovery. Distinguish legitimate changes in a shared global binding from unexpected degradation of unrelated completion.
7. **Treat richer cross-action type inference as optional future work.** A variable may hold different shapes depending on which actions ran; TypeScript does not automatically combine them into useful cross-action completion. Explicit JSDoc is an available workaround. Generating unions or isolated declaration contexts would add significant complexity.

## Integration status and next steps

**Verified:** TypeScript 7.0.2 LSP over stdio; shared global-project discovery; syntax-error tolerance in tested cases; incomplete and unsaved expression completion; generated context declarations; selected mismatch cases checked against the Actiona 4 runner.

**Not yet verified:** GPUI/editor integration, end-to-end document lifecycle, performance on large real scripts, behavior under severe malformed input, and robust recovery from language-server failures. The language server also printed `Context canceled` and exited with status 1 after the shutdown exchange in both direct test runs; shutdown handling warrants checking during integration.

**Practical next milestone:** integrate a persistent LSP client into Actiona 4, synchronize stable per-action documents and the active unsaved field, merge TypeScript completion with Actiona-specific completion, filter/report diagnostics according to Actiona semantics, and test responsiveness and fallback behavior.

## Bottom line

**Use all action code, irrespective of position, as separate JavaScript global-script files in one TypeScript 7 project, plus Actiona API/generated declarations and temporary unsaved expression documents.** This was empirically successful for completion. Preserve the distinction between TypeScript's useful static approximation and Actiona's actual dynamic runtime, and provide a simple fallback so that a problematic action or LSP failure does not eliminate basic variable-name completion.
