#![cfg(target_os = "linux")]

#[cfg(test)]
mod tests {
    use std::{env, fs::Permissions, os::unix::fs::PermissionsExt as _, process::Command};

    use ai::{
        ConnectionRef, ConnectionSelection, ConnectionStore, CreateConnection, Provider, Secret,
        UnlockPolicy,
    };

    // Both child processes use the same private bus, config directory and
    // disposable keyring. Neither receives a credential or local ID as input.
    const TEST: &str = r#"
        printf test-password | gnome-keyring-daemon --foreground --unlock --components=secrets &
        daemon=$!
        trap 'kill "$daemon" 2>/dev/null || true; wait "$daemon" || true' EXIT
        gdbus wait --session --timeout 10 org.freedesktop.secrets
        export ACTIONA_AI_PRIVATE_BUS="$DBUS_SESSION_BUS_ADDRESS"
        ACTIONA_AI_TEST=writer "$1" --ignored --exact tests::shared_connection --nocapture
        ACTIONA_AI_TEST=reader "$1" --ignored --exact tests::shared_connection --nocapture
    "#;

    #[tokio::test]
    #[ignore = "requires dbus-run-session, gdbus and gnome-keyring-daemon"]
    async fn shared_connection() {
        let role = env::var("ACTIONA_AI_TEST");
        if role.is_err() {
            let home = tempfile::Builder::new()
                .permissions(Permissions::from_mode(0o700))
                .tempdir_in(env!("CARGO_MANIFEST_DIR"))
                .expect("private home");
            let status = Command::new("dbus-run-session")
                .env_clear()
                .env("PATH", env::var_os("PATH").expect("PATH"))
                .env("HOME", home.path())
                .env("TMPDIR", home.path())
                .env("XDG_CONFIG_HOME", home.path().join("config"))
                .env("XDG_DATA_HOME", home.path().join("data"))
                .env("XDG_RUNTIME_DIR", home.path())
                .args(["--", "sh", "-ec", TEST, "test"])
                .arg(env::current_exe().expect("test binary"))
                .status()
                .expect("launch private bus");
            assert!(status.success());
            return;
        }

        assert_eq!(
            env::var("ACTIONA_AI_PRIVATE_BUS").expect("private session"),
            env::var("DBUS_SESSION_BUS_ADDRESS").expect("bus")
        );
        let provider = Provider::Anthropic;
        if role.as_deref() == Ok("writer") {
            let mut store = ConnectionStore::open(UnlockPolicy::Interactive)
                .await
                .expect("editor");
            assert!(store.list().is_empty());
            store
                .create(CreateConnection {
                    text_model: None,
                    image_model: None,
                    provider,
                    name: "Work".to_owned(),
                    endpoint: None,
                    credential: Some(Secret::new("test-only-key".to_owned())),
                })
                .await
                .expect("save connection");
        } else {
            assert_eq!(role.as_deref(), Ok("reader"));
            let store = ConnectionStore::open(UnlockPolicy::NonInteractive)
                .await
                .expect("runner");
            let reference = ConnectionRef {
                provider,
                selection: ConnectionSelection::Named("work".to_owned()),
            };
            let connection = store
                .resolve(&reference)
                .expect("resolve portable reference");
            let key = store
                .credentials(connection.id)
                .await
                .expect("read key")
                .expect("authenticated");
            assert_eq!(key.expose(), "test-only-key");
        }
    }
}
