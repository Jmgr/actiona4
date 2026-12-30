#![cfg(target_os = "linux")]

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::{self, Permissions},
        io::Write as _,
        os::unix::fs::PermissionsExt as _,
        path::Path,
        process::{Command, Output, Stdio},
    };

    use actiona_common::sentry::DISABLE_CRASH_REPORTING_ENV;
    use ai::{ConnectionStore, Provider, UnlockPolicy};
    use serde_json::{Value, json};
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    };

    fn runner(home: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_actiona-run"));
        cmd.env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("LC_ALL", "en_US.UTF-8")
            .env_remove("LANGUAGE")
            .env("XDG_STATE_HOME", home.join("state"))
            .env(DISABLE_CRASH_REPORTING_ENV, "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null());
        cmd
    }

    fn output(command: &mut Command, success: bool) -> String {
        let result = command.output().expect("launch runner");
        assert_eq!(result.status.success(), success, "{result:?}");
        String::from_utf8(if success {
            result.stdout
        } else {
            result.stderr
        })
        .expect("UTF-8")
    }

    #[test]
    fn saved_language_localizes_output_without_changing_json() {
        let home = tempfile::tempdir().unwrap();
        let directory = home.path().join("config/actiona");
        fs::create_dir_all(&directory).unwrap();
        let settings = directory.join(config::CommonSettings::FILENAME);
        let run = |args: &[&str]| output(runner(home.path()).arg("ai").args(args), true);
        fs::write(&settings, "language = 'en-US'").unwrap();
        assert!(run(&["providers"]).contains("PROVIDER"));
        let json = run(&["providers", "--json"]);
        fs::write(&settings, "language = 'fr-FR'").unwrap();
        let table = run(&["providers"]);
        assert!(table.contains("FOURNISSEUR") && table.contains("CLÉ API"));
        assert!(table.contains("openai-compatible"));
        assert_eq!(json, run(&["providers", "--json"]));
        assert_eq!(run(&["add", "ollama", "Home"]).trim(), "Connexion ajoutée.");
        assert_eq!(run(&["default", "ollama"]).trim(), "Home");
    }

    #[test]
    fn image_model_is_independent_of_the_text_model() {
        let home = tempfile::tempdir().unwrap();
        let directory = home.path().join("config/actiona");
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("ai-connections.toml"),
            r#"
[[connections]]
provider = "openai"
name = "Work"
id = "1093abe8-7478-46cd-8307-89b974c84866"
secret_id = "1093abe8-7478-46cd-8307-89b974c84867"
text_model = "text"
"#,
        )
        .unwrap();
        let run =
            |args: &[&str], success| output(runner(home.path()).arg("ai").args(args), success);
        let list = || serde_json::from_str::<Value>(&run(&["list", "--json"], true)).unwrap();
        assert!(list()[0].get("image_model").is_none());
        run(
            &["edit", "openai", "Work", "--image-model", "picture"],
            true,
        );
        assert!(run(&["list"], true).contains("picture"));
        assert_eq!(list()[0]["image_model"], "picture");
        run(
            &[
                "edit",
                "openai",
                "Work",
                "--image-model",
                "other",
                "--clear-image-model",
            ],
            false,
        );
        run(&["edit", "openai", "Work", "--clear-image-model"], true);
        assert!(list()[0].get("image_model").is_none());
        assert_eq!(list()[0]["text_model"], "text");
        run(
            &["add", "ollama", "Local", "--image-model", "invalid"],
            false,
        );
    }

    #[test]
    fn headless_connection_management() {
        let directory = tempfile::tempdir().expect("home");
        let run =
            |args: &[&str], success| output(runner(directory.path()).arg("ai").args(args), success);
        let query = |args: &[&str]| -> Value {
            let mut args = args.to_vec();
            args.push("--json");
            serde_json::from_str(&run(&args, true)).expect("JSON")
        };

        let providers = query(&["providers"]);
        let providers = providers.as_array().expect("providers");
        assert_eq!(providers.len(), 13);
        for (id, endpoint) in [
            ("lmstudio", "http://localhost:1234/v1"),
            ("llamacpp", "http://127.0.0.1:9931/v1"),
        ] {
            let row = providers.iter().find(|row| row["provider"] == id).unwrap();
            assert_eq!(row["api_key_required"], false);
            assert_eq!(row["configurable_endpoint"], true);
            assert_eq!(row["default_endpoint"], endpoint);
        }
        for id in ["groq", "deepseek", "xai", "mistral", "openrouter"] {
            let row = providers.iter().find(|row| row["provider"] == id).unwrap();
            assert_eq!(row["api_key_required"], true);
            assert_eq!(row["configurable_endpoint"], false);
            assert!(
                row["supported"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("text-generation"))
            );
        }
        assert!(run(&["providers"], true).contains("openai-compatible"));
        assert_eq!(query(&["list"]), json!([]));
        run(&["add", "ollama", "Local"], true);
        run(&["add", "ollama", "Other", "--text-model", "first"], true);
        assert_eq!(query(&["list"])[1]["text_model"], "first");
        run(&["edit", "ollama", "Other", "--clear-text-model"], true);
        assert!(query(&["list"])[1].get("text_model").is_none());
        run(&["edit", "ollama", "Other", "--text-model", "second"], true);
        run(&["edit", "ollama", "Other", "--text-model", " "], false);
        run(&["add", "comfyui", "Images"], true);
        run(
            &[
                "add",
                "openai-compatible",
                "Test",
                "--endpoint",
                "http://localhost:1234/v1",
            ],
            true,
        );
        assert_eq!(run(&["default", "ollama"], true).trim(), "Local");
        run(&["default", "ollama", "other"], true);
        run(&["edit", "ollama", "Other", "--name", "GPU"], true);
        assert_eq!(query(&["default", "ollama"])["name"], "GPU");
        assert_eq!(query(&["default", "ollama"])["text_model"], "second");
        run(
            &["edit", "ollama", "GPU", "--endpoint", "http://192.168.0.2"],
            true,
        );
        let list = query(&["list", "--provider", "ollama"]);
        assert_eq!(list.as_array().expect("filtered").len(), 2);
        assert_eq!(
            list[1],
            json!({
                "name": "GPU", "provider":"ollama", "locality":"local-network",
                "endpoint":"http://192.168.0.2/", "key_configured":false, "default":true
            })
        );
        run(&["edit", "ollama", "GPU", "--reset-endpoint"], true);
        run(
            &[
                "set-default",
                "text-generation",
                "ollama",
                "GPU",
                "--scope",
                "local",
            ],
            true,
        );
        assert_eq!(
            query(&["defaults"]),
            json!([{
                "name":"GPU", "provider":"ollama", "scope":"local", "capability":"text-generation"
            }])
        );
        assert!(run(&["defaults"], true).contains("text-generation"));
        run(
            &["clear-default", "text-generation", "--scope", "local"],
            true,
        );
        assert_eq!(query(&["defaults"]), json!([]));
        run(&["add", "ollama", "Third"], true);
        assert!(run(&["remove", "ollama", "GPU"], false).contains("--yes"));
        run(&["remove", "ollama", "GPU", "--yes"], false);
        run(
            &["remove", "ollama", "GPU", "--yes", "--replacement", "Third"],
            true,
        );
        assert_eq!(run(&["default", "ollama"], true).trim(), "Third");
        assert!(run(&["list"], true).contains("Third"));
        for args in [
            &["add", "anthropic", "Work"][..],
            &["add", "ollama", "Private", "--with-key"],
            &["edit", "ollama", "Third", "--with-key"],
        ] {
            assert!(run(args, false).contains("--key-stdin"));
        }
        run(&["edit", "ollama", "Third"], false);
        run(&["add", "unknown", "Invalid"], false);
        run(
            &[
                "set-default",
                "image-generation",
                "comfyui",
                "Images",
                "--scope",
                "cloud",
            ],
            false,
        );
        for provider in ["lmstudio", "llamacpp"] {
            run(
                &["add", provider, "Desktop", "--text-model", "org/model"],
                true,
            );
            let default = query(&["default", provider]);
            assert_eq!(default["name"], "Desktop");
            assert_eq!(default["text_model"], "org/model");
            assert_eq!(default["locality"], "local");
            assert_eq!(default["key_configured"], false);
        }
        assert!(run(&["--help"], true).contains("set-default"));
        assert!(
            output(runner(directory.path()).args(["completions", "bash"]), true)
                .contains("clear-default")
        );
        output(
            runner(directory.path()).args(["config", "update_check", "false"]),
            true,
        );
        assert_eq!(
            output(
                runner(directory.path()).args(["config", "update_check"]),
                true
            )
            .trim(),
            "false"
        );
    }

    #[test]
    fn unknown_settings_and_connection_fields_warn_on_stderr() {
        let home = tempfile::tempdir().expect("home");
        let run =
            |args: &[&str], success| output(runner(home.path()).arg("ai").args(args), success);
        run(&["disable"], true);
        let directory = home.path().join("config/actiona");
        let settings = directory.join(config::CommonSettings::FILENAME);
        let contents = "ai_enabled = false\nobsolete = 'private-fixture'\n";
        fs::write(&settings, contents).expect("write settings");
        let result = runner(home.path())
            .args(["ai", "status", "--json"])
            .output()
            .expect("status");
        assert!(result.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&result.stdout).expect("JSON"),
            json!({"enabled": false})
        );
        let warning = String::from_utf8(result.stderr).expect("warning");
        assert!(warning.contains("obsolete") && warning.contains("settings.toml"));
        assert!(!warning.contains("private-fixture"));
        assert_eq!(
            fs::read_to_string(settings).expect("unchanged settings"),
            contents
        );

        run(&["enable"], true);
        run(&["add", "ollama", "Home"], true);
        let path = directory.join("ai-connections.toml");
        let connections = fs::read_to_string(&path).expect("read connections");
        let extended =
            connections.replace("[[connections]]", "[[connections]]\nfuture_option = 42");
        fs::write(path, format!("future_setting = true\n{extended}")).expect("write connections");
        let result = runner(home.path())
            .args(["ai", "list", "--json"])
            .output()
            .expect("list");
        assert!(result.status.success());
        let rows: Value = serde_json::from_slice(&result.stdout).expect("JSON");
        assert_eq!(rows[0]["name"], "Home");
        let warnings = String::from_utf8(result.stderr).expect("warnings");
        for field in ["future_setting", "future_option", "ai-connections.toml"] {
            assert!(warnings.contains(field), "{warnings}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn discovery_uses_only_the_selected_connection_and_does_not_change_settings() {
        let home = tempfile::tempdir().expect("home");
        let run =
            |args: &[&str], success| output(runner(home.path()).arg("ai").args(args), success);
        let server = MockServer::start().await;
        for (name, prefix) in [("Work", "work"), ("Home", "home"), ("Broken", "broken")] {
            let endpoint = format!("{}/{prefix}", server.uri());
            run(&["add", "ollama", name, "--endpoint", &endpoint], true);
        }
        run(&["default", "ollama", "Home"], true);
        let before = run(&["list", "--json"], true);
        assert!(
            server
                .received_requests()
                .await
                .expect("requests")
                .is_empty()
        );

        Mock::given(method("GET"))
            .and(path("/home/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"models":[]})))
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/work/api/tags"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"models":[{"name":"example:latest"}]})),
            )
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/work/api/show"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"capabilities":["vision"]})),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/broken/api/tags"))
            .respond_with(ResponseTemplate::new(401).set_body_string("private-fixture"))
            .expect(1)
            .mount(&server)
            .await;

        let status: Value =
            serde_json::from_str(&run(&["test", "ollama", "--json"], true)).expect("status");
        assert_eq!(status, json!({"provider":"ollama","name":"Home","ok":true}));
        assert_eq!(run(&["models", "ollama", "--json"], true).trim(), "[]");
        let basic = run(&["models", "ollama", "Work"], true);
        assert!(basic.contains("example:latest") && basic.contains("unknown"));
        let detailed: Value = serde_json::from_str(&run(
            &["models", "ollama", "work", "--details", "--json"],
            true,
        ))
        .expect("models");
        assert_eq!(detailed[0]["id"], "example:latest");
        assert_eq!(detailed[0]["kind"], "model");
        assert_eq!(
            detailed[0]["capabilities"]["image-understanding"],
            "supported"
        );
        assert_eq!(detailed[0]["capabilities"]["image-generation"], "unknown");
        let error = run(&["test", "ollama", "Broken", "--json"], false);
        assert!(error.contains("401") && !error.contains("private-fixture"));
        run(&["test", "ollama", "Missing"], false);
        assert_eq!(run(&["list", "--json"], true), before);
        assert!(run(&["models", "--help"], true).contains("--details"));
        assert!(
            output(runner(home.path()).args(["completions", "bash"]), true).contains("--details")
        );
    }

    #[test]
    fn switch_controls_all_ai_commands_and_preserves_settings() {
        let home = tempfile::tempdir().expect("home");
        let run = |args: &[&str], success| output(runner(home.path()).args(args), success);
        assert_eq!(run(&["ai", "status"], true).trim(), "enabled");
        run(&["config", "update_check", "false"], true);
        run(&["ai", "add", "ollama", "Home"], true);
        run(
            &["ai", "set-default", "text-generation", "ollama", "Home"],
            true,
        );
        let defaults = run(&["ai", "defaults", "--json"], true);
        let connections = run(&["ai", "list", "--json"], true);

        for _ in 0..2 {
            assert_eq!(run(&["ai", "disable"], true).trim(), "disabled");
        }
        assert_eq!(run(&["config", "ai_enabled"], true).trim(), "false");
        assert_eq!(
            run(&["ai", "status", "--json"], true).trim(),
            r#"{"enabled":false}"#
        );
        for args in [
            &["ai", "list", "--json"][..],
            &["ai", "providers"],
            &["ai", "test", "ollama"],
            &["ai", "models", "ollama", "Home", "--details"],
            &["ai", "add", "gemini", "Work", "--key-stdin"],
            &["ai", "add", "ollama", "Local"],
            &["ai", "edit", "ollama", "Home", "--with-key"],
            &["ai", "remove", "ollama", "Home", "--yes"],
            &["ai", "defaults"],
            &["ai", "default", "ollama"],
            &["ai", "set-default", "text-generation", "ollama", "Home"],
            &["ai", "clear-default", "text-generation"],
        ] {
            assert!(
                run(args, false).contains("actiona-run ai enable"),
                "{args:?}"
            );
        }
        assert_eq!(run(&["ai", "enable"], true).trim(), "enabled");
        assert_eq!(run(&["ai", "list", "--json"], true), connections);
        assert_eq!(run(&["ai", "defaults", "--json"], true), defaults);
        assert_eq!(run(&["config", "update_check"], true).trim(), "false");
        run(&["config", "ai_enabled", "false"], true);
        assert_eq!(run(&["ai", "status"], true).trim(), "disabled");
        run(&["config", "ai_enabled", "true"], true);
        assert_eq!(run(&["ai", "status"], true).trim(), "enabled");
    }

    const SESSION: &str = r#"
        printf test-password | gnome-keyring-daemon --foreground --unlock --components=secrets &
        daemon=$!
        trap 'kill "$daemon" 2>/dev/null || true; wait "$daemon" || true' EXIT
        gdbus wait --session --timeout 10 org.freedesktop.secrets
        export ACTIONA_CLI_TEST_BUS="$DBUS_SESSION_BUS_ADDRESS"
        "$1" --ignored --exact tests::private_keyring --nocapture
    "#;

    fn run_with_key(home: &Path, args: &[&str], key: &[u8]) -> Output {
        let mut child = runner(home)
            .arg("ai")
            .args(args)
            .arg("--key-stdin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("runner");
        child
            .stdin
            .take()
            .expect("pipe")
            .write_all(key)
            .expect("write key");
        let result = child.wait_with_output().expect("result");
        for stream in [&result.stdout, &result.stderr] {
            assert!(!String::from_utf8_lossy(stream).contains("private-fixture"));
        }
        result
    }

    #[tokio::test]
    #[ignore = "requires dbus-run-session, gdbus and gnome-keyring-daemon"]
    async fn private_keyring() {
        let Ok(bus) = env::var("ACTIONA_CLI_TEST_BUS") else {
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
                .args(["--", "sh", "-ec", SESSION, "test"])
                .arg(env::current_exe().expect("test binary"))
                .status()
                .expect("private bus");
            assert!(status.success());
            return;
        };
        assert_eq!(bus, env::var("DBUS_SESSION_BUS_ADDRESS").expect("bus"));
        let directory = env::var("HOME").expect("home");
        let home = Path::new(&directory);
        let mut store = ConnectionStore::open(UnlockPolicy::NonInteractive)
            .await
            .expect("store");
        assert!(store.list().is_empty());
        assert!(
            !run_with_key(home, &["add", "gemini", "Work"], b"private-fixture\nextra")
                .status
                .success()
        );
        for (command, key) in [
            ("add", "private-fixture-one"),
            ("edit", "private-fixture-two"),
        ] {
            let result = run_with_key(
                home,
                &[command, "gemini", "Work"],
                format!("{key}\r\n").as_bytes(),
            );
            assert!(result.status.success(), "{result:?}");
            store.reload().await.expect("reload");
            let id = store.default_id(Provider::Gemini).expect("default");
            let value = store.credentials(id).await.expect("read").expect("key");
            assert_eq!(value.expose(), key);
            let path = config::CommonSettings::new_store()
                .expect("path")
                .path()
                .with_file_name("ai-connections.toml");
            assert!(
                !fs::read_to_string(path)
                    .expect("settings")
                    .contains("private-fixture")
            );
            let listing = output(
                runner(home)
                    .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/missing")
                    .args(["ai", "list", "--json"]),
                true,
            );
            assert!(!listing.contains("private-fixture"));
            assert!(
                !listing.contains(
                    &store
                        .get(id)
                        .expect("connection")
                        .secret_id
                        .expect("key")
                        .to_string()
                )
            );
            assert_eq!(
                serde_json::from_str::<Value>(&listing).expect("JSON")[0]["key_configured"],
                true
            );
        }
        let id = store.default_id(Provider::Gemini).expect("default");
        for command in ["disable", "enable"] {
            output(
                runner(home)
                    .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/missing")
                    .args(["ai", command]),
                true,
            );
            if command == "disable" {
                assert!(matches!(
                    store.credentials(id).await,
                    Err(ai::Error::Disabled)
                ));
            }
        }
        let restored = store.credentials(id).await.expect("read").expect("key");
        assert_eq!(restored.expose(), "private-fixture-two");
        output(
            runner(home).args(["ai", "remove", "gemini", "Work", "--yes"]),
            true,
        );
        assert!(matches!(
            store.credentials(id).await,
            Err(ai::Error::MissingCredential)
        ));
        store.reload().await.expect("reload");
        assert!(store.list().is_empty());
    }
}
