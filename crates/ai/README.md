# AI connections

This crate manages local connection settings for Actiona applications. It makes
no network requests. Provider capabilities describe the intended integrations.
They cannot guarantee support from a particular model or server.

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
