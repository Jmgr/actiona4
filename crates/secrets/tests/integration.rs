#![cfg(target_os = "linux")]

#[cfg(test)]
mod tests {
    use std::{
        env, error::Error as StdError, fs::Permissions, os::unix::fs::PermissionsExt as _,
        process::Command,
    };

    use oo7::dbus::Service;
    use secrets::{Error, Secret, SecretId, SecretStore, UnlockPolicy};

    type TestResult = Result<(), Box<dyn StdError>>;

    const START_KEYRING: &str = r#"
        printf test-password | gnome-keyring-daemon --foreground --unlock --components=secrets &
        daemon=$!
        trap 'kill "$daemon" 2>/dev/null || true; wait "$daemon" || true' EXIT
        gdbus wait --session --timeout 10 org.freedesktop.secrets
        export ACTIONA_PRIVATE_BUS="$DBUS_SESSION_BUS_ADDRESS" ACTIONA_KEYRING_TEST=writer
        "$1" --ignored --exact tests::private_keyring --nocapture
    "#;

    fn child() -> Command {
        let mut command = Command::new(env::current_exe().expect("integration test binary"));
        command.args([
            "--ignored",
            "--exact",
            "tests::private_keyring",
            "--nocapture",
        ]);
        command
    }

    // Re-execute this test under a private bus and home. Never run the lock test
    // against the desktop's default collection.
    #[tokio::test]
    #[ignore = "requires dbus-run-session, gdbus and gnome-keyring-daemon"]
    async fn private_keyring() {
        run().await.expect("private keyring integration test");
    }

    async fn run() -> TestResult {
        let store = SecretStore::new(UnlockPolicy::NonInteractive);
        match env::var("ACTIONA_KEYRING_TEST").as_deref() {
            Ok("unavailable") => {
                assert!(matches!(
                    store.get(SecretId::new()).await,
                    Err(Error::Unavailable)
                ));
            }
            Ok("reader") => {
                let id = env::var("ACTIONA_TEST_ID")?.parse()?;
                assert_eq!(
                    store.get(id).await?.expect("saved").expose(),
                    "  clé 🔑\t\n"
                );
            }
            Ok("writer") => {
                assert_eq!(
                    env::var("ACTIONA_PRIVATE_BUS")?,
                    env::var("DBUS_SESSION_BUS_ADDRESS")?
                );
                exercise_store(&store).await?;
            }
            _ => {
                let home = tempfile::Builder::new()
                    .permissions(Permissions::from_mode(0o700))
                    .tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
                let status = Command::new("dbus-run-session")
                    .env_clear()
                    .env("PATH", env::var_os("PATH").expect("PATH"))
                    .env("HOME", home.path())
                    .env("TMPDIR", home.path())
                    .env("XDG_DATA_HOME", home.path().join("data"))
                    .env("XDG_RUNTIME_DIR", home.path())
                    .args(["--", "sh", "-ec", START_KEYRING, "test"])
                    .arg(env::current_exe()?)
                    .status()?;
                assert!(status.success());
                assert!(
                    child()
                        .env("ACTIONA_KEYRING_TEST", "unavailable")
                        .env(
                            "DBUS_SESSION_BUS_ADDRESS",
                            format!("unix:path={}/missing", home.path().display())
                        )
                        .status()?
                        .success()
                );
            }
        }
        Ok(())
    }

    async fn exercise_store(store: &SecretStore) -> TestResult {
        let id = SecretId::new();
        let other = SecretId::new();
        let editor = SecretStore::new(UnlockPolicy::Interactive);
        assert!(store.get(id).await?.is_none());
        store.delete(id).await?;
        editor
            .set(id, "First", &Secret::new("  clé 🔑\t\n".to_owned()))
            .await?;
        assert!(
            child()
                .env("ACTIONA_KEYRING_TEST", "reader")
                .env("ACTIONA_TEST_ID", id.to_string())
                .status()?
                .success()
        );

        store
            .set(other, "First", &Secret::new(String::new()))
            .await?;
        store
            .set(id, "Renamed", &Secret::new("new value".to_owned()))
            .await?;
        assert_eq!(
            editor.get(id).await?.expect("replacement").expose(),
            "new value"
        );
        let service = Service::encrypted().await?;
        let collection = service
            .with_alias(Service::DEFAULT_COLLECTION)
            .await?
            .expect("test collection");
        let id_string = id.to_string();
        let attrs = [("application", "app.actiona"), ("secret-id", &id_string)];
        let items = collection.search_items(&attrs).await?;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label().await?, "Actiona — Renamed");
        // The daemon may add metadata such as xdg:schema.
        let metadata = items[0].attributes().await?;
        for (key, value) in attrs {
            assert_eq!(metadata.get(key).map(String::as_str), Some(value));
        }
        assert!(metadata.values().all(|value| !value.contains("new value")));

        store.delete(id).await?;
        assert!(editor.get(id).await?.is_none());
        store.delete(id).await?;
        assert_eq!(store.get(other).await?.expect("independent").expose(), "");

        collection
            .create_item("Invalid", &attrs, vec![0xff_u8], false, None)
            .await?;
        assert!(matches!(store.get(id).await, Err(Error::InvalidData)));
        collection
            .create_item("Duplicate", &attrs, "duplicate", false, None)
            .await?;
        assert!(matches!(store.get(id).await, Err(Error::Ambiguous)));
        assert_eq!(store.delete(id).await, Err(Error::Ambiguous));
        assert_eq!(
            editor
                .set(id, "Duplicate", &Secret::new(String::new()))
                .await,
            Err(Error::Ambiguous)
        );

        collection.lock(None).await?;
        assert!(matches!(store.get(other).await, Err(Error::Locked)));
        assert_eq!(store.delete(other).await, Err(Error::Locked));
        assert_eq!(
            store
                .set(other, "Locked", &Secret::new(String::new()))
                .await,
            Err(Error::Locked)
        );
        Ok(())
    }
}
