# Actiona 4 — AI actions and editor roadmap

**Next milestone — 9. AI script assistant.** Help users create and edit scripts in the editor.

See the [AI guide](../crates/ai/README.md) for current editor, CLI and TypeScript usage. Update the milestone status here as work is completed.

## Milestones

| # | Milestone | Status |
| --- | --- | --- |
| 1 | Store secrets in Linux Secret Service and configure provider connections from the CLI | Done |
| 2 | Discover models and test saved connections without running inference | Done |
| 3 | Add waitable Generate Text and Generate Number actions | Done |
| 4 | Manage connections, defaults, model selection and the Disable AI setting in the editor | Done |
| 5 | Expose `ai.text()` and `ai.number()` in TypeScript, stream text progress and report usage and estimated costs | Done |
| 6 | Expand cloud provider support and add local model discovery for Ollama, LM Studio and llama.cpp | Done |
| 7 | Generate JSON | Done |
| 8 | Generate Image | Done |
| 8.1 | Generate images with OpenAI-compatible servers | Planned |
| 8.2 | Generate images with local ComfyUI workflows | Planned |
| 9 | AI script assistant in the editor | Next |
| 10 | Visual grounding | Planned |

## Milestone 7 — Generate JSON

The waitable **Generate JSON** action and `ai.json()` accept any JSON value, including arrays, scalars and `null`. Scripts can read a product’s price directly from `vars.json[0].price` or `result.value[0].price` after checking the result shape.

Both use the same connection and model defaults, timeouts, cancellation and metadata as Generate Number. A self-contained Draft 2020-12 JSON Schema is optional. Actiona includes it in the instructions by default. Users can opt into native structured output for supported models. Both modes validate the complete response locally before publishing the result.

See the [AI guide](../crates/ai/README.md#typescript-generation) for examples.

## Milestone 8 — Generate Image

The waitable **Generate Image** action and `ai.image()` return one editable Actiona `Image` from OpenAI, Gemini or xAI. Choose an aspect ratio and optional provider-specific size and quality. The editor and CLI manage separate image models and automatic connection defaults.

See [Generate an image](../crates/ai/README.md#generate-an-image) for setup and usage. The [script UI roadmap](actiona4-ui-plan.md#2-show-action-and-uishow) covers previewing the result with **Show**.

### Image provider follow-ups

**8.1. OpenAI-compatible servers** — Support servers that return inline image data from the image generation endpoint. Verify image generation independently of text support. Allow a saved image model and local-only automatic selection where supported.

**8.2. ComfyUI** — Let users configure a local workflow and map the prompt, checkpoint and image options to its inputs. Submit the workflow, track the queued job, handle cancellation and retrieve one output image. Checkpoint discovery alone does not establish that a workflow can run.

Both follow-ups extend **Generate Image** and `ai.image()` with the same result, timeout and metadata behavior.

## Later milestones

**9. AI script assistant** — Help users create and edit scripts in the editor. Define what script context the assistant may receive and how users can review proposed changes before applying them.

**10. Visual grounding** — Locate a target described in plain language, such as “the Save button”, in a screenshot or image. Expose the result through a visual action and a matching TypeScript API so scripts can use the location with existing mouse actions. Decide whether to return a point, a bounding rectangle or both, how to map image coordinates to the desktop, and how to report missing or ambiguous matches.

## Shared requirements

Keep credentials out of scripts and action parameters. Respect the shared Disable AI setting and preserve portable account and scope selections. Follow the [project conventions](../AGENTS.md) for action files, TypeScript parity and generated declarations.
