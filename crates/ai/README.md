# AI connections

This crate manages local connections, discovers models and generates text, numbers, JSON and images.
Automatic connection selection works offline. The editor can query a local
server while you set up a connection.

## Editor setup

Open **Settings → AI → Manage connections…** or choose **Manage connections…**
in the connection picker for any AI generation action. Saving
a connection refreshes the picker and keeps the script’s existing selection.

1. Choose **Add connection…**, select a provider and give the account a name.
   Text, number and JSON generation support OpenAI, Anthropic Claude, Google Gemini,
   Groq, DeepSeek, xAI, Mistral, OpenRouter, Ollama, LM Studio, llama.cpp
   and OpenAI-compatible servers. Image generation supports OpenAI, Gemini and xAI.
   ComfyUI supports checkpoint discovery only.
2. Enter the server URL if needed. On Linux, enter a key in the masked field
   to store it in Secret Service. The editor never displays a saved key. Use
   **Replace key…** to rotate one. Connections with optional authentication
   also offer **Remove key**.
3. Choose a **Default text model** and, where available, a **Default image model**.
   You can also enter model IDs manually. A model set in a script takes precedence.
4. Choose **Save**, then **Test connection** to check catalogue access.
   This does not run inference or verify access to a specific model.

For local text servers, the connection form automatically lists models at
the default address without sending credentials.

| Provider | Default API URL | TypeScript provider |
| --- | --- | --- |
| Ollama | `http://localhost:11434/` | `AiProvider.Ollama` |
| LM Studio | `http://localhost:1234/v1` | `AiProvider.LMStudio` |
| llama.cpp | `http://127.0.0.1:9931/v1` | `AiProvider.LlamaCpp` |

On a new connection, Actiona suggests a model when exactly one has confirmed
text support. You can select an unverified model or choose **Enter a model ID
manually…**. Refreshing preserves your selection and any saved default.

Use **Advanced** to change the server URL or add an optional API key. Keep
the `/v1` suffix for LM Studio and llama.cpp, including when using another
port such as `http://127.0.0.1:8080/v1`. For custom URLs, authenticated servers
and OpenAI-compatible connections, save first and click ↻ to list models.

**Make default account** sets the account for a provider’s **Any account**
selection. Under **Automatic defaults**, choose an account separately for
**Any connection**, **Any cloud connection** and **Any local connection**.
Image generation has separate defaults for **Any connection** and **Any cloud
connection**. Changes apply immediately. Choose **Automatic** to clear a preference and
see which account Actiona resolves. If several providers match, select one
explicitly. Reopen the connection manager to see changes made outside the editor.

Check **Disable AI** in **Settings → AI** to hide AI actions and the connection
manager. The checkbox stays available so you can turn AI back on. This
setting also applies to the runner. Existing scripts keep their AI actions.
If execution reaches one while AI is disabled, that action fails before
accessing credentials or contacting a provider.

### Generate text, numbers and JSON

Choose **Generate text**, **Generate number** or **Generate JSON** under **AI**. Select a named
account, a provider default or an automatic connection. Automatic choices
use the text-generation defaults. **Any local connection** only selects a
loopback server. A local proxy may itself forward requests elsewhere. A failed
request never switches accounts.

To make a script portable, leave **Model** blank. On each computer, open
**Manage connections…**, select the account, choose a **Default text model**
and click **Save**. Setting **Model** in an action overrides the saved default.

Browse public models before setting up an account or API key. Search by provider,
name or ID. When available, each row shows the context window and the
input and output prices in USD per million tokens, in that order. Prices
can vary by tier. Missing prices and pairs of zero rates are hidden because
some services charge per request. Hover for the exact ID, description and
token limits.

The public catalogue suggests only non-deprecated models with confirmed
text-generation support and groups dated snapshots separately. Models
that list both text and audio output have unverified text-only support.
Audio input alone does not exclude a model. Saved model
IDs remain visible and editable, and you can enter any model ID manually.

With Any connection or Any cloud connection, selecting a catalogue model
also selects its provider with Any account. A named account stays selected.
Choosing the connection default, typing a model ID or using a script
expression keeps the connection unchanged.

With Ollama, LM Studio, llama.cpp, OpenAI-compatible or Any local connection,
click ↻ to list models using the saved endpoint and its optional key. Ollama lists installed models
with confirmed completion support. Compatible servers often supply only IDs,
so these entries are marked when text support is unverified. Selecting one
keeps the original connection or local scope. These lists are never uploaded
to the public catalogue and use no public pricing estimates.

The cloud picker starts with Rig’s bundled catalogue and the last successful
update. Opening the picker refreshes missing or day-old data in the background
from [models.dev](https://models.dev/api.json). The request sends no API keys,
connection details, prompts or model selections. Only the eight built-in cloud
providers are cached in `ai-catalogue.toml` in the state directory.
Reopen the list to see changes after a background refresh, or click ↻ to
force an update. A failed refresh leaves the previous catalogue available.

If the public catalogue has no active OpenAI image suggestions, click ↻ next
to the image model in Settings or Generate Image. After refreshing the public
catalogue, Actiona can list models using the saved OpenAI connection. This
sends the key only to OpenAI and runs no inference. Save a new connection
first. Account-specific suggestions stay in the picker and are never written
to the shared catalogue.

The catalogue cannot confirm access for a specific account. Generation sends
the selected ID directly to the provider, which can reject an unavailable
model. Opening or running a script does not trigger discovery or refresh the
public catalogue.

Enter the task and input in Prompt. Under Advanced, use System instructions
for response guidance, Temperature for variation and Maximum output tokens
for length. Prompts and instructions are stored in the script and sent to
the provider. Keep secrets in the keyring.

**Generate text** stores the complete visible answer in `vars.text` by default.

**Generate number** stores a JavaScript number in `vars.number` by default.
For example, ask “How tall is the Eiffel Tower in metres, including its
antenna?” and use `vars.number / 1000` in a later expression to convert
metres to kilometres. To display the answer, set the Message box Text field
to script mode and enter `vars.number`. Text fields use JavaScript string
conversion, including custom `toString()` methods. The variable itself
stays numeric and available for arithmetic.

Actiona adds a numeric format instruction after any system instructions.
It accepts one finite number with optional surrounding whitespace, including
negative values, decimals with a decimal point and scientific notation.
A reply such as `330 m`, `1,000` or `null` fails the action and leaves the
result variable unchanged. The check validates the format only. The model
can still give an incorrect answer.

**Generate JSON** stores a parsed value in `vars.json` by default. For example,
ask for a list of products with names and prices. A later expression can read
`vars.json[0].price` directly. Objects, arrays, strings, numbers, booleans and
`null` are all valid results. Markdown fences, additional text and incomplete
JSON fail the action and leave the previous result unchanged.

Under **Advanced → JSON Schema**, optionally enter a self-contained Draft
2020-12 schema as JSON text. A script expression for this field should return
text, for example `JSON.stringify(vars.schema)`. Use local references such as
`#/$defs/product`. Actiona never fetches a file or URL to resolve a reference.

By default, Actiona sends the schema in the instructions. **Native structured
output** sends an object schema through the provider's structured output API.
Model support varies, including support for arrays and scalars at the root.
If the provider rejects the request, Actiona reports the error without retrying.
Both modes check the answer locally against the original schema, even if the
provider adapter changes constraints. Keep sensitive data out of schemas.

### Generate an image

Choose **AI → Generate image**, select an OpenAI, Gemini or xAI connection
and describe the image in **Prompt**. Leave **Model** blank to use the
connection’s default image model. The picker shows image models from the
public catalogue. You can enter a model ID manually if it is missing.

**Aspect ratio** defaults to square (1:1). You can also choose 3:2, 2:3,
16:9, 9:16, 4:3, 3:4 or 21:9. Leave **Size** and **Advanced → Quality**
blank for a script that can run across providers.

| Provider | Size | Quality |
| --- | --- | --- |
| OpenAI | Pixel dimensions such as `1536x1024`, or `auto`. An explicit size overrides the aspect ratio. | `auto`, `low`, `medium`, `high`, `xhigh` or `max` |
| Gemini | `512`, `1K`, `2K` or `4K` | Leave blank |
| xAI | `1K` or `2K` | `auto`, `low` or `medium` |

Individual models may support fewer choices. Actiona checks provider options
before sending the request. If the model rejects a setting, the action fails
without retrying. Use `vars.image.width` and `vars.image.height` to check the
actual dimensions. To save the result from a Code action, use
`await vars.image.save("picture.png")`.

Actiona requests one image and stores the decoded `Image` in `vars.image` by
default. It rejects missing or invalid images and limits decoding to 8192
pixels per side with a 128 MiB decoder allocation budget. A failure leaves
the previous result unchanged. A local-only selection never uses the cloud.
An explicit default for a discovery-only provider such as ComfyUI must be
cleared or changed before use.

### Metadata and timing

Optionally set **Advanced → Metadata** to a separate variable name such as
`info`. Read `vars.info.usage.totalTokens` or `vars.info.usage.estimatedCostUsd`
in later expressions. The object contains the same metadata as the TypeScript
result, with the answer stored separately in the Result variable.
Leave Metadata blank to write only the answer.

Use Timing to set a timeout. And runs its inputs concurrently and publishes
results only after every input succeeds. Use distinct result and metadata variables
across its inputs. Or publishes only the first successful input's results
before running its branch. All started requests may incur charges, including
ones cancelled locally.

## Command-line setup

Run `actiona-run ai --help` for the available commands. They work without the
editor, a display or an active script. Use `ai providers` to see provider
identifiers and offline capability hints. A question mark means support depends
on the server. Adding a connection does not validate the key with a provider.

```sh
actiona-run ai providers
actiona-run ai add openai Personal
actiona-run ai add openai Work
actiona-run ai add anthropic Work
actiona-run ai add gemini Personal
actiona-run ai add groq Work
actiona-run ai add deepseek Work
actiona-run ai add xai Work
actiona-run ai add mistral Work
actiona-run ai add openrouter Work
actiona-run ai add ollama Local --text-model qwen2.5:1.5b
actiona-run ai add comfyui Images
actiona-run ai add lmstudio Desktop
actiona-run ai add llamacpp Desktop
actiona-run ai add openai-compatible Proxy --endpoint https://inference.example.org/v1
actiona-run ai list --provider openai
```

The Ollama example assumes that model is installed. Use `actiona-run ai models ollama Local --details`
to see your installed models. Actiona never installs or pulls a model.

### Disable AI

AI features are enabled by default. The editor and runner share the
`ai_enabled` preference in the user's `settings.toml`.

```sh
actiona-run ai disable
actiona-run ai status --json
actiona-run ai enable
```

While disabled, only `ai enable`, `ai disable`, `ai status` and help are available
under `ai`. Both cloud and local connections are unavailable. The switch leaves
connections, defaults and keys intact and works without a keyring. You can also
read or set the same preference with `actiona-run config ai_enabled [true|false]`.
Restart an open editor to pick up changes made from the CLI.

Existing scripts keep their AI actions. When execution reaches one while
AI is disabled, that action fails before accessing credentials or contacting
a provider. Earlier actions can still run, and skipped actions cause no error.

Opening or reloading a connection store,
changing connections and fetching credentials check the current preference.
In-memory metadata remains a snapshot. The client fetches credentials for
each operation and checks the preference again before each HTTP request.

### Keys and edits

A required key triggers a hidden terminal prompt. Use `--with-key` to prompt
for an optional key or replace an existing one. On Linux, the desktop Secret
Service must be available to save keys. Other platforms currently support
connections without credentials.

```sh
actiona-run ai edit openai Work --with-key
actiona-run ai edit openai Personal --name Private
actiona-run ai edit ollama Local --endpoint https://inference.example.org --with-key
actiona-run ai edit ollama Local --reset-endpoint --remove-key
```

For unattended use, pipe the output of a secret manager to `--key-stdin`.
For example, with an existing entry accessible through Linux's `secret-tool`:

```sh
secret-tool lookup service my-openai-key | actiona-run ai add openai Automation --key-stdin
secret-tool lookup service my-new-key | actiona-run ai edit openai Automation --key-stdin
```

Send one UTF-8 line and close the pipe. A final LF or CRLF is removed. Other
whitespace is preserved. Redirected input never triggers an unlock prompt.
An unattended credential change needs an unlocked keyring. There is no flag
for passing a plaintext key as a command argument.

### Default text model

List the models for a saved account, then replace `MODEL_ID` with a text
model ID from the list.

```sh
actiona-run ai models anthropic Work
actiona-run ai edit anthropic Work --text-model MODEL_ID
```

You can also pass `--text-model` to `ai add`. An explicit model in a script
overrides this setting. Use `ai edit anthropic Work --clear-text-model` to
remove the saved model. Renaming a connection or rotating its key preserves
the model. Changing the server clears it.

For OpenAI, Gemini and xAI, use `--image-model` with `ai add` or `ai edit`.
The two model preferences are independent.

```sh
actiona-run ai edit openai Work --image-model IMAGE_MODEL_ID
actiona-run ai edit openai Work --clear-image-model
```

### Defaults and removal

```sh
actiona-run ai default openai
actiona-run ai default openai Work
actiona-run ai set-default text-generation anthropic Work --scope cloud
actiona-run ai set-default text-generation ollama Local --scope local
actiona-run ai set-default image-generation openai Work
actiona-run ai defaults
actiona-run ai clear-default image-generation
actiona-run ai remove openai Work --replacement Private
```

The scope defaults to `any`. Removal asks for confirmation unless you pass
`--yes`, which is required in unattended mode. Add `--json` to `providers`,
`list`, `defaults` or `default <provider>` to read public metadata. The
`key_configured` field indicates a saved credential reference. Listings never
check whether the referenced key is still available.

## Model discovery

```sh
actiona-run ai test openai Work
actiona-run ai test anthropic --json
actiona-run ai models gemini Personal --json
actiona-run ai models lmstudio Desktop --details
actiona-run ai models llamacpp Desktop
actiona-run ai models openai-compatible Proxy
actiona-run ai models ollama Local --details
actiona-run ai models comfyui Images
```

Both commands accept a provider and an optional saved connection name. Without
a name they use that provider's default. They never try another account. Only
run them against servers you trust. Use Ctrl+C to cancel.

- `ai test` reads and validates the first catalogue page. An empty catalogue
  succeeds. Success confirms access to discovery. Model availability for a
  specific request, generation permissions and billing remain untested.
- `ai models` follows pagination and prints the server's model IDs, optional
  display names and capabilities. For built-in cloud providers it supplements
  missing facts with hints from the cached public catalogue or Rig’s bundled data. These are marked
  `[catalogue]` and can lag the service. Explicit provider flags take priority.
  Only IDs returned by the account appear. This uses no additional requests
  and never submits a generation request or workflow.
- `--details` shows descriptions, context limits and base token prices when
  available. LM Studio can make one additional request for model types.
  If that endpoint is unavailable, the original listing remains usable.
  Ollama makes up to four concurrent detail requests and warns about failed lookups.

| Provider | Requests and interpretation |
| --- | --- |
| OpenAI, xAI, Mistral | `GET /v1/models`. Mistral can report chat and vision support. |
| Groq | `GET /openai/v1/models`. |
| DeepSeek | `GET /models`. |
| OpenRouter | `GET /api/v1/models`. Keep the vendor prefix in model IDs. |
| OpenAI-compatible | Append `models` to the supplied API base, including any prefix such as `/v1`. Explicit capability names or boolean flags matching Actiona IDs are recognized. |
| Anthropic | `GET /v1/models`. An explicit image input flag establishes image understanding support. |
| Gemini | `GET /v1beta/models`. IDs omit the `models/` prefix. Embedding methods confirm embeddings. Generic content generation leaves modalities unknown. |
| Ollama | `GET /api/tags`, plus `POST /api/show` for each model with `--details`. |
| LM Studio | `GET /v1/models`. With `--details`, match IDs to keys and loaded instance IDs from `GET /api/v1/models` when the base ends in `/v1`. Only the `llm` type confirms text support. |
| llama.cpp | `GET /v1/models`. An output list without text excludes a model. The compatibility default `["text"]` alone leaves support unverified. |
| ComfyUI | `GET /models/checkpoints`. A checkpoint filename alone cannot establish that an image workflow will run. |

Configured keys go in request headers. Configurable providers use bearer
authentication when a key is set. The client refuses redirects, uses a
5-second connect timeout and a 30-second timeout per request, and stops on
repeated pagination tokens. Limits are 8 MiB per response, 100 pages and
50,000 models per listing.

### Using discovery from other programs

With `--json`, a successful test prints an object such as
`{"provider":"ollama","name":"Local","ok":true}`. A listing prints an array
with `id`, `display_name` (nullable), `kind` (`model` or `checkpoint`) and a
`capabilities` object mapping each capability ID to `supported`, `unsupported`
or `unknown`. These fields contain only provider reports. When available, a
separate `catalogue` object contains offline metadata and capability hints.
Rust callers can use `ModelInfo::support` and `ModelInfo::name` for the
combined view. Warnings and failures go to stderr. Failures exit nonzero.

Rust callers can reuse `Client::new()?` across connections. Pass the
`ConnectionStore`, resolved connection ID and a `CancellationToken` to
`test_connection`. For `list_models`, pass the `details` flag before the token.
The returned `Discovery` contains both models and per-model warnings.

For the public picker, `CloudCatalogue::models(provider)` yields references to
Rig’s `ModelSpec` records. Live discovery also reads provider-specific fields
that Rig’s normalized listings omit, including pagination cursors and explicit
capability flags.

## TypeScript generation

Use `ai.text()` for text, `ai.number()` for a finite number `ai.json()` for a
parsed JSON value and `ai.image()` for an `Image`. All return cancellable tasks that resolve to an object
with a `value` field and metadata. They share the visual actions'
connection selection and model defaults. Configure accounts in the editor or CLI.
Scripts cannot supply an API key or endpoint through this API.

```ts
const { value: summary, usage } = await ai.text("Explain photosynthesis.", {
    scope: AiScope.Cloud,
    systemInstructions: "Use one sentence.",
    maxOutputTokens: 100,
});
const { value: height } = await ai.number("How tall is the Eiffel Tower in metres?", {
    provider: AiProvider.OpenAI,
    account: "Personal",
    timeout: "30s",
});
```

Use `AiImageOptions` to choose an image model, account, aspect ratio, size,
quality, timeout or abort signal. See the [provider options](#generate-an-image)
for accepted values. Image generation omits text sampling options. Token counts
and response IDs depend on the adapter. Actiona omits image cost estimates
because text token rates cannot reliably price image requests.

```ts
const { value: image } = await ai.image("A lighthouse at sunset", {
    provider: AiProvider.OpenAI,
    size: "1536x1024",
    quality: "medium",
    timeout: "2m",
});
await image.save("sunset.png");
```

Pass a schema directly as a JavaScript object or boolean in `AiJsonOptions`.
Omit `schema` to accept any JSON value. Set `nativeSchema: true` only with an
object schema and a model that supports it. Narrow the result before using it.

```ts
const { value } = await ai.json("List three cities in France", {
    schema: { type: "array", items: { type: "string" }, minItems: 3, maxItems: 3 },
});
if (Array.isArray(value)) {
    print(value.join(", "));
}
```

`ai.text()` streams a single request. You can await it directly or iterate
over its progress first. Each update contains a text `delta`, `elapsedMs`
and, when reported, a cumulative `outputTokens` count. Updates can be combined
while the script is busy.

```ts
const task = ai.text("Explain gravity.");
for await (const { delta } of task) {
    print(delta);
}
const result = await task;
```

Treat the preview as provisional. A refusal, truncation or connection failure
can end the loop and reject the task after some text has arrived. Always await
the task for the validated answer. Leaving the loop early keeps generation
running. Use `task.cancel()` to stop it. `ai.number()`, `ai.json()`, `ai.image()` and the visual actions
still request complete responses.

The result includes `provider`, the resolved request `model`, the time spent
calling the model in `durationMs` and a `usage` object. Providers may also report a
`responseModel` (for instance a dated snapshot) and a `responseId`.

Read `usage.inputTokens`, `usage.outputTokens` and `usage.totalTokens` for the
totals. The input count already includes `cachedInputTokens`,
`cacheCreationInputTokens` and `toolUsePromptTokens`. The output count includes
`reasoningTokens`. Missing counters are omitted. An explicit zero stays zero.

`usage.estimatedCostUsd` uses standard token rates from the local model
catalogue and requires both input and output counts and prices for all
reported token categories. No extra network request is made. The estimate
can differ from the bill due to stale prices, service tiers, context length,
discounts or tool fees.

Omit the options for automatic selection (`AiScope.Any`), or restrict the endpoint
with `AiScope.Local` or `AiScope.Cloud`. Specify a provider to use its default
account, or include `account` to select one by name.

```ts
const local = await ai.text("Explain gravity.", { scope: AiScope.Local });
const total = await ai.number("How many minutes in one hour?", {
    provider: AiProvider.Ollama, account: "Local",
});
```

A provider and a scope are mutually exclusive. Use `model` to override the saved model.
For text, number and JSON requests, use `temperature` to request a nonnegative sampling temperature.

Use `task.cancel()` or pass an `AbortSignal` as `signal`. An optional `timeout`
accepts milliseconds or a duration string. Use `try/catch` around the awaited
call to handle errors such as disabled AI, missing credentials or an invalid
numeric or JSON response. A provider may charge for a request even if you cancel it.

## Generation from Rust

`ai::generate_image(target, request, token)` takes an `ImageGenerationRequest`
and returns a `Generation<Vec<u8>>` containing the encoded image. The action
and TypeScript API share the decoder in `core`.

`Client::generate_text` uses Rig’s Responses adapter for OpenAI and xAI,
Messages for Claude, GenerateContent for Gemini and native chat for Ollama.
Groq, DeepSeek, Mistral, OpenRouter, LM Studio, llama.cpp and OpenAI-compatible
servers use Chat Completions. The client sends the prompt and optional system
instructions to the selected provider and can incur charges. The CLI's
`ai test` and `ai models` commands still perform discovery only.

For incremental output, `ai::stream_text(target, request, token, progress)`
resolves the saved connection and its default model, calls the supplied
callback with each provisional `TextProgress` update and returns the validated
`Generation<String>` on success.

When calling `Client::generate_text`, supply an explicit model ID from
`ai models` for the selected connection. Gemini IDs omit the `models/` prefix. Generation
never lists models, retries a request or switches accounts.

```rust
use ai::{
    Client, ConnectionRef, ConnectionSelection, ConnectionStore, Provider,
    TextGenerationRequest, UnlockPolicy,
};
use tokio_util::sync::CancellationToken;

async fn summarize(
    client: &Client,
    model: &str,
    text: &str,
    cancel: &CancellationToken,
) -> ai::Result<ai::Generation<String>> {
    let store = ConnectionStore::open(UnlockPolicy::NonInteractive).await?;
    let connection = store.resolve(&ConnectionRef {
        provider: Provider::Anthropic,
        selection: ConnectionSelection::Any,
    })?;
    let mut request = TextGenerationRequest::new(model, text);
    request.system_instructions = Some("Summarize in one sentence.".into());
    request.max_output_tokens = Some(512);
    client.generate_text(&store, connection.id, &request, cancel).await
}
```

Leave `temperature` and `max_output_tokens` unset for provider defaults.
Anthropic requires a token limit, so Actiona supplies 4,096 when omitted.
Temperature must be finite and nonnegative. Each provider can further
restrict its range or reject it for a particular model.

A successful call returns the complete visible answer in `value` with whitespace
preserved. Read `metadata.usage` and `metadata.estimated_cost_usd()` for usage
and pricing. Refusals, truncation, unexpected tool calls and empty answers
are errors. The caller controls the overall deadline via cancellation or
`tokio::time::timeout`. Cancelling stops the local wait. The provider may
continue processing a request it has already received.

Actiona retrieves the key from the secret store and rechecks the AI setting
before calling the model. Rig handles authentication, request encoding,
delivery and response decoding. Its `rig-reqwest` transport shares the
discovery client's connection pool, five-second connection timeout and
policies against redirects and retries. The 8 MiB limit applies to discovery.
Rig buffers each successful non-streaming generation response in full.
`durationMs` includes request encoding and response decoding.

Generation runs with tracing disabled because Rig can log full messages.
Actiona checks Responses status and refusals in Rig's raw response before
returning the final answer. Provider errors map to `ai::Error` without logging
their payloads.

## Local settings and portable scripts

Use `ConnectionStore::open(UnlockPolicy::Interactive)` for a settings editor.
A runner can open the same settings with `UnlockPolicy::NonInteractive`.
The store snapshots the per-user `ai-connections.toml` file. Call `reload()`
to see external changes. Each mutation takes a file lock and re-reads the
current settings before applying its changes.

Serialize a `ConnectionTarget` into a script. Provider-specific targets wrap a
`ConnectionRef`. These examples select the local
Gemini default and a specific Claude connection, respectively.

```json
{"provider":"gemini","connection":"any"}
```

```json
{"provider":"anthropic","connection":{"named":"Work"}}
```

Connection names are trimmed and compared case-insensitively within a provider.
Changing a name can break references to the previous name. The first connection
becomes the default. Deleting the default promotes the sole remaining connection
or requires an explicit replacement if several remain. Resolution never falls
back to another account.

Resolve the reference to local metadata and use that same snapshot to obtain
the effective endpoint and credentials. Only the local settings contain the
connection ID, endpoint override and keyring reference. Use a public display
name since it also appears in the keyring label.

## Automatic connection selection

Pass a `ConnectionTarget` and the action's required `Capability` to
`ConnectionStore::resolve_for`. For image generation, use
`ConnectionStore::resolve_image` to restrict automatic choices to providers
with generation adapters. Automatic targets omit the provider.

| Script selection | Eligible endpoints |
| --- | --- |
| `{"connection":"any"}` | All, including LAN servers |
| `{"connection":"local"}` | This machine only, using localhost or a loopback address |
| `{"connection":"cloud"}` | Cloud endpoints only |

`Connection::locality()` classifies the effective URL offline. Private and
link-local IPs, single-label hosts, `.local` and `.home.arpa` names are treated
as LAN. Other non-loopback hosts are treated as cloud. A DNS alias can hide
a private address, and even a loopback proxy can forward data off the machine.
The selection constrains the endpoint, without guaranteeing where a model runs.

Each scope has its own optional default per capability. Set it with
`set_capability_default(scope, capability, Some(id))` or clear it with `None`.
Renaming a connection preserves preferences. Deleting it or changing its
effective URL clears them. A local request never falls back to LAN or cloud.

With no explicit preference, automatic selection considers supported provider
hints. A single candidate wins. If several belong to one provider, its default
wins when in scope. Otherwise the caller must choose a capability default.
Unknown support, including OpenAI-compatible servers, requires a deliberate
provider selection or explicit capability default. Unsupported capabilities
are rejected. Scripts may override the selected account’s text or image model.

## Credentials

The eight built-in cloud providers require API keys and use fixed URLs. Ollama,
LM Studio, llama.cpp and ComfyUI have local defaults. OpenAI-compatible servers
require an explicit base URL. All configurable providers allow unauthenticated use.
Authenticated endpoints require HTTPS except on loopback. Changing a server
URL requires replacing or removing its key.

Use `CredentialUpdate::Keep` when editing metadata. This leaves the stored
key and its label untouched. Replacement writes a fresh credential, publishes
the new settings and then removes the previous credential. A failed save
attempts to remove the new credential. `Error::Rollback` means the settings
were unchanged but this removal failed. `Error::Cleanup` means the settings
were committed and removal of the previous credential failed. Both errors
identify the orphaned credential. Avoid blindly retrying a committed operation.

## Verification

Run `cargo test -p ai` for store and mock HTTP tests. They need no installed
provider or real API key. To check a live server explicitly, use `ai test`
and `ai models` with a configured connection. On Linux, with the
[secrets test dependencies](../secrets/README.md) installed, run
`cargo test -p ai --test keyring -- --ignored --nocapture` to verify sharing
across two processes with an isolated home directory and GNOME Keyring.

On Linux, run `cargo test -p run --test ai -- --include-ignored` with the same
dependencies to test the compiled CLI against a disposable keyring.
