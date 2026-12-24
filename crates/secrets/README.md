# Actiona secrets

Use the Rust API in [the crate documentation](src/lib.rs) to store UTF-8 credentials
in the current user's default Linux Secret Service collection. The service must
support encrypted sessions. Other platforms return `Error::UnsupportedPlatform`.

Keep the generated ID in local settings. Reuse it to rotate the credential or
rename its label. Labels and lookup attributes are public metadata. The
application namespace identifies Actiona items and provides no access control
against other applications running as the same user.

Use `UnlockPolicy::Interactive` when the user can respond to a system prompt.
Only interactive writes may provision a missing default collection. Unattended
callers should use `NonInteractive` and handle `Error::Locked` and
`Error::Unavailable` separately from a missing credential.

## Tests

Run `cargo test -p secrets` for the unit tests and documentation example.

On Linux, install `dbus-run-session`, `gdbus` and `gnome-keyring-daemon`
(the Debian/Ubuntu packages are `dbus-daemon`, `libglib2.0-bin` and
`gnome-keyring`). Then run

```sh
cargo test -p secrets --test integration -- --ignored --nocapture
```

The test starts a private session bus and a disposable GNOME Keyring with
a temporary home directory. It exercises cross-process reads, replacement,
deletion, malformed and duplicate entries, locked access and an unavailable bus.
It requires no desktop session or personal credentials.
