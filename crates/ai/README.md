# AI connections

This crate manages local connection settings for Actiona applications. It makes
no network requests. Provider capabilities describe the intended integrations.
They cannot guarantee support from a particular model or server.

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
actiona-run ai add ollama Local
actiona-run ai add comfyui Images
actiona-run ai add openai-compatible "LM Studio" --endpoint http://localhost:1234/v1
actiona-run ai list --provider openai
```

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

Editor integrations should check `CommonSettings::ai_enabled` before showing
any AI controls, including settings. Opening or reloading a connection store,
changing connections and fetching credentials check the current preference.
In-memory metadata remains a snapshot. Call `credentials()` before each request
even for local servers that do not require a key.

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

### Defaults and removal

```sh
actiona-run ai default openai
actiona-run ai default openai Work
actiona-run ai set-default text-generation anthropic Work --scope cloud
actiona-run ai set-default text-generation ollama Local --scope local
actiona-run ai set-default image-generation comfyui Images
actiona-run ai defaults
actiona-run ai clear-default image-generation
actiona-run ai remove openai Work --replacement Private
```

The scope defaults to `any`. Removal asks for confirmation unless you pass
`--yes`, which is required in unattended mode. Add `--json` to `providers`,
`list`, `defaults` or `default <provider>` to read public metadata. The
`key_configured` field indicates a saved credential reference. Listings never
check whether the referenced key is still available.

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
`ConnectionStore::resolve_for`. Automatic targets omit the provider.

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
are rejected. This selects a connection only. Model selection comes later.

## Credentials

The three cloud providers require API keys and use fixed URLs. Ollama and
ComfyUI have local defaults. OpenAI-compatible servers require an explicit
base URL. These three configurable providers allow unauthenticated use.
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

Run `cargo test -p ai` for offline tests. On Linux, with the
[secrets test dependencies](../secrets/README.md) installed, run
`cargo test -p ai --test keyring -- --ignored --nocapture` to verify sharing
across two processes with an isolated home directory and GNOME Keyring.

On Linux, run `cargo test -p run --test ai -- --include-ignored` with the same
dependencies to test the compiled CLI against a disposable keyring.
