#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::Path,
        process::{Output, Stdio},
        time::Duration,
    };

    use action_definition::{
        actions::{
            ActionInstance,
            flow::{Exit, Loop, Stop},
            system::code::Code,
        },
        parameters::source_code::SourceCode,
        tree::ActionTree,
    };
    use actiona_common::sentry::DISABLE_CRASH_REPORTING_ENV;
    use execution::{
        DocumentId, Event, ExecutionId, ExecutionManager, Input, InteractiveRequest,
        InteractiveResult, InteractiveState, Outcome, PROTOCOL_VERSION, Phase, RPC_TIMEOUT, Reply,
        Request, Worker, WorkerProcess, WorkerRole,
    };
    use extension::IpcHost;
    use file_format::{Script, script::Metadata};
    use tokio::{
        io::{AsyncBufReadExt as _, BufReader, Lines},
        process::{ChildStdout, Command},
        sync::{mpsc, oneshot, watch},
        time::{sleep, timeout},
    };
    use tokio_util::task::TaskTracker;

    const WAIT: Duration = Duration::from_secs(20);

    fn command() -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_actiona-run"));
        command
            .args(["--update-check", "false"])
            .env(DISABLE_CRASH_REPORTING_ENV, "1")
            .stdin(Stdio::null())
            .kill_on_drop(true);
        command
    }

    fn code(source: &str) -> ActionInstance {
        ActionInstance::Code(Code::new(SourceCode::new(source)).into())
    }

    async fn save(path: &Path, mut script: Script) {
        let metadata = Metadata {
            program: "test".into(),
            version: "1".into(),
            environment: updater::collect_environment(),
            monitors: vec![],
        };
        script
            .save_as(path, false, metadata, mpsc::unbounded_channel().0)
            .await
            .unwrap();
    }

    async fn run(cwd: &Path, path: &Path, explicit: bool) -> Output {
        let mut cmd = command();
        if explicit {
            cmd.arg("run");
        }
        timeout(
            WAIT,
            cmd.current_dir(cwd)
                .args(["--no-tray", "--no-stop-hotkey"])
                .arg(path)
                .output(),
        )
        .await
        .unwrap()
        .unwrap()
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn appimage_opens_documents_and_only_executes_an_explicit_run() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let directory = tempfile::tempdir().unwrap();
        let dir = directory.path();
        let bin = dir.join("usr/bin");
        fs::create_dir_all(&bin).unwrap();
        symlink(env!("CARGO_BIN_EXE_actiona-run"), bin.join("actiona-run")).unwrap();
        // Stand in for the GUI so this test can also run without a window manager.
        let editor = bin.join("actiona-editor");
        fs::write(&editor, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
        fs::set_permissions(editor, fs::Permissions::from_mode(0o755)).unwrap();
        let launch = |args: &[&str]| {
            let mut command =
                Command::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/AppRun"));
            command
                .current_dir(dir)
                .env("APPDIR", dir)
                .env(DISABLE_CRASH_REPORTING_ENV, "1")
                .args(args)
                .stdin(Stdio::null())
                .kill_on_drop(true);
            async move { timeout(WAIT, command.output()).await.unwrap().unwrap() }
        };
        let source = r#"await File.writeText("executed", "yes");"#;
        let mut document = Script::new();
        let tree = document.actions_mut();
        tree.append_action_instance(code(source), tree.root())
            .unwrap();
        save(&dir.join("example.actiona"), document).await;
        fs::write(dir.join("a b.ts"), source).unwrap();
        fs::write(dir.join("-script.JS"), source).unwrap();
        for name in ["example.actiona", "a b.ts", "-script.JS"] {
            let result = launch(&[name]).await;
            assert!(result.status.success());
            assert_eq!(result.stdout, format!("--\n{name}\n").as_bytes());
        }
        assert!(!launch(&["--watch", "a b.ts"]).await.status.success());
        assert!(!dir.join("executed").exists());
        let result = launch(&["run", "--no-tray", "--no-stop-hotkey", "a b.ts"]).await;
        assert!(result.status.success(), "{result:?}");
        assert_eq!(fs::read_to_string(dir.join("executed")).unwrap(), "yes");
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn open_action_uses_the_default_or_explicit_application() {
        use std::{env, iter, os::unix::fs::PermissionsExt as _};

        use action_definition::{actions::Open, scriptable::Scriptable};

        let directory = tempfile::tempdir().unwrap();
        let dir = directory.path();
        let file = dir.join("preview image.png");
        fs::write(&file, []).unwrap();
        let mut script = Script::new();
        let tree = script.actions_mut();
        let web = "https://example.com/a%20b?x=1&y=two#section";
        let mail = "mailto:hello@example.com?subject=Hello%20world";
        let apps = ["xdg-open", "custom viewer"];
        for app in apps {
            let program = dir.join(app);
            fs::write(
                &program,
                r#"#!/bin/sh
printf '%s\n' "$1" >> "$0.result"
"#,
            )
            .unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let path = env::join_paths(
            iter::once(dir.to_owned()).chain(env::split_paths(&env::var_os("PATH").unwrap())),
        )
        .unwrap();
        for action in [
            Open {
                path: Scriptable::new_static(file.to_str().unwrap().to_owned()).into(),
                ..Default::default()
            },
            Open {
                path: Scriptable::new_static(web.to_owned()).into(),
                ..Default::default()
            },
            Open {
                path: Scriptable::new_script(serde_json::to_string(mail).unwrap()).into(),
                ..Default::default()
            },
            Open {
                path: Scriptable::new_script(serde_json::to_string(dir).unwrap()).into(),
                with_app: Scriptable::new_script("'custom viewer'").into(),
            },
        ] {
            tree.append_action_instance(ActionInstance::Open(action.into()), tree.root())
                .unwrap();
        }
        tree.append_action_instance(
            code(r#"system.open("https://example.org/", "custom viewer");"#),
            tree.root(),
        )
        .unwrap();
        let script_path = dir.join("open.actiona");
        save(&script_path, script).await;
        let output = timeout(
            WAIT,
            command()
                .env("PATH", path)
                .args(["--no-tray", "--no-stop-hotkey"])
                .arg(&script_path)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        // Opening is detached. Allow both test viewers to finish recording their arguments.
        for (app, mut expected) in apps.into_iter().zip([
            vec![file.to_str().unwrap(), web, mail],
            vec![dir.to_str().unwrap(), "https://example.org/"],
        ]) {
            let record = dir.join(format!("{app}.result"));
            let output = timeout(WAIT, async {
                loop {
                    let contents = fs::read_to_string(&record).unwrap_or_default();
                    if contents.lines().count() >= expected.len() {
                        break contents;
                    }
                    sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            let mut actual: Vec<_> = output.lines().collect();
            expected.sort_unstable();
            actual.sort_unstable();
            assert_eq!(actual, expected);
        }
    }

    #[tokio::test]
    async fn open_action_reports_missing_files() {
        use action_definition::{actions::Open, scriptable::Scriptable};
        let directory = tempfile::tempdir().unwrap();
        let mut script = Script::new();
        let tree = script.actions_mut();
        let action = Open {
            path: Scriptable::new_static("missing.png".to_owned()).into(),
            ..Default::default()
        };
        tree.append_action_instance(ActionInstance::Open(action.into()), tree.root())
            .unwrap();
        let path = directory.path().join("missing.actiona");
        save(&path, script).await;
        let output = run(directory.path(), &path, false).await;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && stderr.contains("missing.png"),
            "{stderr}"
        );
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn generation_obeys_the_ai_switch_and_requires_a_model_before_key_access() {
        use action_definition::{
            actions::{GenerateImage, GenerateJson, GenerateNumber, GenerateText},
            scriptable::Scriptable,
        };
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("actiona");
        fs::create_dir(&config).unwrap();
        fs::write(
            config.join("ai-connections.toml"),
            r#"
[[connections]]
provider = "openai"
name = "Work"
id = "1093abe8-7478-46cd-8307-89b974c84866"
secret_id = "1093abe8-7478-46cd-8307-89b974c84867"
"#,
        )
        .unwrap();
        for definition in [
            &GenerateText::DEFINITION,
            &GenerateNumber::DEFINITION,
            &GenerateJson::DEFINITION,
            &GenerateImage::DEFINITION,
        ] {
            let path = home.path().join(format!("{}.actiona", definition.id));
            let mut script = Script::new();
            let tree = script.actions_mut();
            let id = tree.append_new_action(definition, tree.root()).unwrap();
            tree.set_action_parameter(
                id,
                "prompt",
                serde_json::to_value(Scriptable::<String>::new_static(
                    "sensitive prompt sentinel",
                ))
                .unwrap(),
            )
            .unwrap();
            save(&path, script).await;
            for (enabled, expected) in [
                (false, "AI features are disabled"),
                (true, "choose a model"),
            ] {
                fs::write(
                    config.join("settings.toml"),
                    format!("ai_enabled = {enabled}"),
                )
                .unwrap();
                let output = timeout(
                    WAIT,
                    command()
                        .env("XDG_CONFIG_HOME", home.path())
                        .args(["--no-tray", "--no-stop-hotkey"])
                        .arg(&path)
                        .output(),
                )
                .await
                .unwrap()
                .unwrap();
                assert!(!output.status.success());
                let diagnostic = String::from_utf8_lossy(&output.stderr);
                assert!(diagnostic.contains(expected), "{diagnostic}");
                assert!(!diagnostic.contains("sensitive prompt sentinel"));
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn disabled_ai_fails_only_when_execution_reaches_an_ai_action() {
        use action_definition::actions::GenerateText;

        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("actiona");
        fs::create_dir(&config).unwrap();
        fs::write(config.join("settings.toml"), "ai_enabled = false").unwrap();
        for execute_ai in [true, false] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("script.actiona");
            let mut script = Script::new();
            let tree = script.actions_mut();
            tree.append_action_instance(code("await File.writeText('before', 'ok');"), tree.root())
                .unwrap();
            let id = tree
                .append_new_action(&GenerateText::DEFINITION, tree.root())
                .unwrap();
            tree.set_node_enabled(id, execute_ai).unwrap();
            tree.append_action_instance(code("await File.writeText('after', 'ok');"), tree.root())
                .unwrap();
            save(&path, script).await;

            let output = timeout(
                WAIT,
                command()
                    .env("XDG_CONFIG_HOME", home.path())
                    .current_dir(directory.path())
                    .args(["--no-tray", "--no-stop-hotkey"])
                    .arg(&path)
                    .output(),
            )
            .await
            .unwrap()
            .unwrap();
            let diagnostic = String::from_utf8_lossy(&output.stderr);
            assert!(directory.path().join("before").exists(), "{diagnostic}");
            assert_eq!(output.status.success(), !execute_ai, "{diagnostic}");
            assert_eq!(directory.path().join("after").exists(), !execute_ai);
            if execute_ai {
                assert!(
                    diagnostic.contains("AI features are disabled"),
                    "{diagnostic}"
                );
                assert!(diagnostic.contains("Settings → AI"), "{diagnostic}");
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn json_action_and_typescript_use_the_same_saved_model_and_validation() {
        use action_definition::{actions::GenerateJson, scriptable::Scriptable};
        use serde_json::{Value, json};
        use wiremock::{
            Mock, MockServer, ResponseTemplate,
            matchers::{method, path},
        };

        let server = MockServer::start().await;
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("actiona");
        fs::create_dir(&config).unwrap();
        fs::write(
            config.join("ai-connections.toml"),
            format!(
                r#"
[[connections]]
provider = "ollama"
name = "Local"
id = "1093abe8-7478-46cd-8307-89b974c84866"
endpoint = "{}"
text_model = "fixture"
"#,
                server.uri()
            ),
        )
        .unwrap();
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "model":"fixture","done":true,"done_reason":"stop",
                "message":{"role":"assistant","content":r#"{"price":42}"#},
                "prompt_eval_count":10,"eval_count":5
            })))
            .expect(3)
            .mount(&server)
            .await;
        let mut script = Script::new();
        let tree = script.actions_mut();
        let action = GenerateJson {
            prompt: Scriptable::new_static("Price").into(),
            schema: Scriptable::new_script(r#"JSON.stringify({type:"object",required:["price"]})"#)
                .into(),
            ..Default::default()
        };
        tree.append_action_instance(ActionInstance::GenerateJson(action.into()), tree.root())
            .unwrap();
        tree.append_action_instance(code(r#"
            if (vars.json.price !== 42) throw Error("missing action result");
            const result = await ai.json("Price", {
                scope: AiScope.Local, schema: {type:"object", required:["price"]}, nativeSchema:true
            });
            if (result.value.price !== 42 || result.usage.totalTokens !== 15) throw Error("invalid TS result");
            try {
                await ai.json("Price", { schema: {type:"array"}, nativeSchema:true });
                throw Error("unchecked native result");
            } catch (error) {
                if (!String(error).includes("does not match")) throw error;
            }
        "#), tree.root()).unwrap();
        let file = home.path().join("json.actiona");
        save(&file, script).await;
        let output = timeout(
            WAIT,
            command()
                .env("XDG_CONFIG_HOME", home.path())
                .args(["--no-tray", "--no-stop-hotkey"])
                .arg(file)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 3);
        let bodies = requests
            .iter()
            .map(|r| r.body_json::<Value>().unwrap())
            .collect::<Vec<_>>();
        assert!(
            bodies
                .iter()
                .all(|body| body["model"] == "fixture" && body["stream"] == false)
        );
        assert!(bodies[0].get("format").is_none());
        assert!(
            bodies[0]["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("required")
        );
        assert_eq!(bodies[1]["format"]["required"], json!(["price"]));
        assert_eq!(bodies[2]["format"]["type"], "array");
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn typescript_ai_checks_disabled_setting_before_loading_connections() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("actiona");
        fs::create_dir(&config).unwrap();
        fs::write(config.join("settings.toml"), "ai_enabled = false").unwrap();
        fs::write(config.join("ai-connections.toml"), "invalid = [").unwrap();
        let path = home.path().join("disabled.ts");
        fs::write(&path, r#"
            for (const invoke of [() => ai.text("private prompt"), () => ai.number("private prompt"), () => ai.json("private prompt"), () => ai.image("private prompt")]) {
                const task = invoke();
                try {
                    await task;
                    throw new Error("unexpected generation");
                } catch (error) {
                    if (!String(error).includes("AI features are disabled") ||
                        String(error).includes("private prompt")) throw error;
                }
            }
        "#).unwrap();
        let output = timeout(
            WAIT,
            command()
                .env("XDG_CONFIG_HOME", home.path())
                .args(["--no-tray", "--no-stop-hotkey"])
                .arg(path)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    async fn worker_script(
        directory: &Path,
        source: &str,
    ) -> (WorkerProcess, oneshot::Receiver<()>) {
        let path = directory.join("worker.actiona");
        let mut script = Script::new();
        let tree = script.actions_mut();
        tree.append_action_instance(code(source), tree.root())
            .unwrap();
        save(&path, script).await;
        WorkerProcess::spawn(
            Path::new(env!("CARGO_BIN_EXE_actiona-run")),
            &path,
            &TaskTracker::new(),
        )
        .await
        .unwrap()
    }

    async fn ready_pid(state: &mut watch::Receiver<InteractiveState>) -> u32 {
        let ready = timeout(
            WAIT,
            state.wait_for(|s| matches!(s, InteractiveState::Ready { .. })),
        )
        .await
        .unwrap()
        .unwrap();
        let InteractiveState::Ready { pid, .. } = *ready else {
            unreachable!()
        };
        pid
    }

    async fn query_position(manager: &ExecutionManager) {
        let task = manager.submit(InteractiveRequest::CursorPosition).unwrap();
        let result = timeout(WAIT, task.wait()).await.unwrap().unwrap();
        assert!(
            matches!(result, InteractiveResult::CursorPosition(_)),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn interactive_worker_reuses_one_process_alongside_script_execution() {
        let mut manager = ExecutionManager::default();
        let runner = Path::new(env!("CARGO_BIN_EXE_actiona-run"));
        let mut state = manager.start_interactive(runner.into()).unwrap();
        let pid = ready_pid(&mut state).await;
        assert!(!manager.is_active());
        let pending = manager.submit(InteractiveRequest::CursorPosition).unwrap();
        assert!(matches!(*state.borrow(), InteractiveState::Busy {id,..} if id == pending.id));
        assert!(manager.submit(InteractiveRequest::CursorPosition).is_err());
        pending.cancel();
        assert_eq!(
            timeout(WAIT, pending.wait()).await.unwrap().unwrap(),
            InteractiveResult::Cancelled
        );
        query_position(&manager).await;
        assert_eq!(ready_pid(&mut state).await, pid);

        let mut script = Script::new();
        let tree = script.actions_mut();
        tree.append_action_instance(code("while (true) {}"), tree.root())
            .unwrap();
        let snapshot = script.execution_snapshot(script.actions().clone()).unwrap();
        let mut run = manager
            .start(runner.into(), DocumentId::default(), 0, snapshot)
            .unwrap();
        timeout(WAIT, run.wait_for(|s| matches!(s.phase, Phase::Running)))
            .await
            .unwrap()
            .unwrap();
        query_position(&manager).await;
        manager.stop();
        timeout(WAIT, run.wait_for(|s| s.phase.is_terminal()))
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(
            run.borrow().phase,
            Phase::Finished(Outcome::Cancelled)
        ));
        query_position(&manager).await;
        assert_eq!(ready_pid(&mut state).await, pid);
        timeout(WAIT, manager.shutdown()).await.unwrap();
        assert_eq!(*state.borrow(), InteractiveState::Stopped);
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "requires bare Xvfb without a window manager, xdotool and a built extension-selection"]
    async fn position_picker_tracks_the_original_press_and_releases_capture() {
        use std::iter::repeat_n;

        async fn input(args: &[&str]) {
            assert!(
                Command::new("xdotool")
                    .args(args)
                    .status()
                    .await
                    .unwrap()
                    .success()
            );
        }

        async fn overlay_visible() -> bool {
            Command::new("xdotool")
                .args(["search", "--onlyvisible", "--name", "^Select$"])
                .output()
                .await
                .unwrap()
                .status
                .success()
        }

        let mut manager = ExecutionManager::default();
        let runner = Path::new(env!("CARGO_BIN_EXE_actiona-run"));
        let mut state = manager.start_interactive(runner.into()).unwrap();
        timeout(
            WAIT,
            state.wait_for(|s| matches!(s, InteractiveState::Ready { picker: true, .. })),
        )
        .await
        .unwrap()
        .unwrap();
        let pid = ready_pid(&mut state).await;
        // Already released while the editor was handing off to the worker.
        input(&["mousemove", "53", "97", "click", "1"]).await;
        let quick = manager.submit(InteractiveRequest::PickPosition).unwrap();
        assert!(
            matches!(timeout(WAIT, quick.wait()).await.unwrap().unwrap(),
            InteractiveResult::CursorPosition(p) if p.x == 53 && p.y == 97)
        );

        // Exercise repeated grabs and lens teardown in the same live worker.
        for action in ["cancel", "escape"]
            .into_iter()
            .chain(repeat_n("release", 32))
            .chain(["shutdown"])
        {
            input(&["mousedown", "1"]).await;
            let pick = manager.submit(InteractiveRequest::PickPosition).unwrap();
            timeout(WAIT, async {
                while !overlay_visible().await {
                    sleep(Duration::from_millis(30)).await;
                }
            })
            .await
            .unwrap();
            input(&["mousemove", "343", "151", "click", "3"]).await;
            assert!(overlay_visible().await);
            match action {
                "cancel" => pick.cancel(),
                "escape" => input(&["key", "Escape"]).await,
                "release" => input(&["mouseup", "1", "mousemove", "500", "500"]).await,
                _ => {
                    timeout(WAIT, manager.shutdown()).await.unwrap();
                    input(&["mouseup", "1"]).await;
                    assert!(!overlay_visible().await);
                    break;
                }
            }
            let result = timeout(WAIT, pick.wait()).await.unwrap().unwrap();
            input(&["mouseup", "1"]).await;
            if action == "release" {
                assert!(
                    matches!(result, InteractiveResult::CursorPosition(p) if p.x == 343 && p.y == 151)
                );
            } else {
                assert_eq!(result, InteractiveResult::Cancelled);
            }
            assert!(!overlay_visible().await);
            assert_eq!(ready_pid(&mut state).await, pid);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn interactive_worker_recovers_after_startup_failure_and_crash_without_replay() {
        use std::os::unix::fs::symlink;

        let mut manager = ExecutionManager::default();
        let directory = tempfile::tempdir().unwrap();
        let runner = directory.path().join("actiona-run");
        let mut state = manager.start_interactive(runner.clone()).unwrap();
        timeout(
            WAIT,
            state.wait_for(|s| matches!(s, InteractiveState::Restarting(_))),
        )
        .await
        .unwrap()
        .unwrap();
        symlink(env!("CARGO_BIN_EXE_actiona-run"), &runner).unwrap();
        let first = ready_pid(&mut state).await;
        let pending = manager.submit(InteractiveRequest::CursorPosition).unwrap();
        // SAFETY: this PID belongs to the ready worker. The current-thread test
        // has not yielded to dispatch the request or reap the process yet.
        let killed = unsafe { libc::kill(i32::try_from(first).unwrap(), libc::SIGKILL) };
        assert_eq!(killed, 0);
        assert!(timeout(WAIT, pending.wait()).await.unwrap().is_err());
        timeout(
            WAIT,
            state.wait_for(|s| matches!(s, InteractiveState::Restarting(_))),
        )
        .await
        .unwrap()
        .unwrap();
        let second = ready_pid(&mut state).await;
        assert_ne!(first, second);
        query_position(&manager).await;
        timeout(WAIT, manager.shutdown()).await.unwrap();
        // SAFETY: signal zero only checks whether the former worker still exists.
        let status = unsafe { libc::kill(i32::try_from(second).unwrap(), 0) };
        assert_eq!(status, -1);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "injects an emergency shortcut, run under a dedicated Xvfb display with xdotool"]
    async fn interactive_hotkey_stops_only_the_request_and_broadcasts_to_scripts() {
        use actiona_core::runtime::{
            ExtensionDiscovery, Runtime, RuntimeOptions, RuntimePlatformSetup,
            hotkey::DEFAULT_STOP_HOTKEY,
        };
        use tokio_util::sync::CancellationToken;

        let options = RuntimeOptions {
            show_tray_icon: false,
            discover_extensions: ExtensionDiscovery::None,
            defer_stop_hotkey: true,
            stop_hotkey: Some(DEFAULT_STOP_HOTKEY.parse().unwrap()),
            ..Default::default()
        };
        let platform = RuntimePlatformSetup::new(false).unwrap();
        Runtime::run(
            platform,
            async |runtime, _| {
                for _ in 0..2 {
                    let directory = tempfile::tempdir()?;
                    let target = CancellationToken::new();
                    runtime.set_request_hotkey(Some(target.clone())).await?;
                    let (script, started) =
                        worker_script(directory.path(), "while (true) {}").await;
                    timeout(WAIT, started).await??;
                    assert!(!target.is_cancelled());
                    assert!(
                        Command::new("xdotool")
                            .args(["key", "ctrl+alt+shift+q"])
                            .status()
                            .await?
                            .success()
                    );
                    timeout(WAIT, target.cancelled()).await?;
                    runtime.set_request_hotkey(None).await?;
                    assert!(matches!(
                        timeout(WAIT, script.wait()).await??,
                        Outcome::Cancelled
                    ));
                    assert!(!runtime.cancellation_token().is_cancelled());
                }
                Ok(())
            },
            options,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn manager_runs_unsaved_edits_and_keeps_the_slot_through_shutdown() {
        let mut manager = ExecutionManager::default();
        let runner = Path::new(env!("CARGO_BIN_EXE_actiona-run"));
        let document = DocumentId::default();
        let mut script = Script::new();
        let tree = script.actions_mut();
        tree.append_action_instance(code("while (true) {}"), tree.root())
            .unwrap();
        let snapshot = || script.execution_snapshot(script.actions().clone()).unwrap();
        let mut first = manager
            .start(runner.into(), document, 7, snapshot())
            .unwrap();
        let id = first.borrow().id;
        assert!(
            manager
                .start(runner.into(), document, 7, snapshot())
                .is_err()
        );
        let running = timeout(
            WAIT,
            first.wait_for(|state| !matches!(state.phase, Phase::Starting)),
        )
        .await
        .unwrap()
        .unwrap()
        .clone();
        assert!(matches!(running.phase, Phase::Running), "{running:?}");
        assert_eq!((running.document, running.revision), (document, 7));
        *script.actions_mut() = ActionTree::default();
        manager.stop();
        assert!(manager.is_active());
        timeout(WAIT, manager.shutdown()).await.unwrap();
        assert!(!manager.is_active());
        assert!(matches!(
            first.borrow().phase,
            Phase::Finished(Outcome::Cancelled)
        ));
        let next = script.execution_snapshot(script.actions().clone()).unwrap();
        let mut second = manager.start(runner.into(), document, 8, next).unwrap();
        assert_ne!(second.borrow().id, id);
        let done = timeout(WAIT, second.wait_for(|state| state.phase.is_terminal()))
            .await
            .unwrap()
            .unwrap();
        assert!(
            matches!(done.phase, Phase::Finished(Outcome::Succeeded)),
            "{done:?}"
        );
    }

    #[tokio::test]
    async fn manager_executes_the_captured_revision_of_a_modified_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("saved.actiona");
        save(&path, Script::new()).await;
        let script = Script::load(&path, None).await.unwrap();
        let mut tree = script.actions().clone();
        tree.append_action_instance(code("throw new Error('captured revision');"), tree.root())
            .unwrap();
        let mut manager = ExecutionManager::default();
        let mut state = manager
            .start(
                env!("CARGO_BIN_EXE_actiona-run").into(),
                DocumentId::default(),
                1,
                script.execution_snapshot(tree).unwrap(),
            )
            .unwrap();
        fs::remove_file(path).unwrap();
        let done = timeout(WAIT, state.wait_for(|state| state.phase.is_terminal()))
            .await
            .unwrap()
            .unwrap();
        assert!(
            matches!(&done.phase, Phase::Finished(Outcome::ScriptFailed(error)) if error.contains("captured revision")),
            "{done:?}"
        );
    }

    #[tokio::test]
    #[ignore = "requires a graphical desktop and a built actiona-editor"]
    async fn worker_displays_a_formatted_message_and_finishes() {
        use action_definition::{
            actions::{MessageBox, WithCommonParameters as _},
            scriptable::Scriptable,
        };
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("message.actiona");
        let mut script = Script::new();
        let tree = script.actions_mut();
        let message = "<b>heeelooo</b>rere".to_owned();
        let mut action = ActionInstance::MessageBox(
            MessageBox {
                title: Scriptable::new_static(Some(message.clone())).into(),
                text: Scriptable::new_static(message).into(),
                ..MessageBox::default()
            }
            .into(),
        );
        action.set_timeout(Some(Duration::from_secs(3).into()));
        tree.append_action_instance(action, tree.root()).unwrap();
        save(&path, script).await;
        let (worker, started) = WorkerProcess::spawn(
            Path::new(env!("CARGO_BIN_EXE_actiona-run")),
            &path,
            &TaskTracker::new(),
        )
        .await
        .unwrap();
        timeout(WAIT, started).await.unwrap().unwrap();
        let outcome = timeout(WAIT, worker.wait()).await.unwrap().unwrap();
        assert!(matches!(outcome, Outcome::Succeeded), "{outcome:?}");
    }

    #[tokio::test]
    async fn worker_reports_completion_and_failure_separately_from_start() {
        for success in [true, false] {
            let directory = tempfile::tempdir().unwrap();
            let source = if success {
                "ActionResult.nextSibling();"
            } else {
                "throw new Error('worker script error');"
            };
            let (worker, started) = worker_script(directory.path(), source).await;
            timeout(WAIT, started).await.unwrap().unwrap();
            let outcome = timeout(WAIT, worker.wait()).await.unwrap().unwrap();
            if success {
                assert!(matches!(outcome, Outcome::Succeeded), "{outcome:?}");
            } else {
                assert!(
                    matches!(&outcome,Outcome::ScriptFailed(message) if message.contains("worker script error")),
                    "{outcome:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn cancelled_operations_reject_their_tasks_without_logging_errors() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("cancel.actiona");
        let mut script = Script::new();
        let tree = script.actions_mut();
        let source = r#"
            for (const task of [sleep("30s"), mouse.waitForMovement(), mouse.waitForScroll(),
                    mouse.waitForButton(), mouse.measureSpeed({ duration: "30s" })]) {
                task.cancel();
                try {
                    await task;
                    throw new Error("expected cancellation");
                } catch (error) {
                    if (error.message !== "Cancelled") throw error;
                }
            }
        "#;
        tree.append_action_instance(code(source), tree.root())
            .unwrap();
        save(&path, script).await;
        let output = timeout(
            WAIT,
            command()
                .env("RUST_LOG", "error")
                .args(["--no-tray", "--no-stop-hotkey"])
                .arg(path)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(!stderr.contains("Cancelled"), "{stderr}");
    }

    #[tokio::test]
    async fn worker_distinguishes_task_cancellation_from_a_script_error_named_cancelled() {
        for (source, cancelled) in [
            ("const t = sleep(30000); t.cancel(); await t;", true),
            (
                "const t = mouse.waitForMovement(); t.cancel(); await t;",
                true,
            ),
            ("throw new Error('Cancelled');", false),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let (worker, started) = worker_script(directory.path(), source).await;
            timeout(WAIT, started).await.unwrap().unwrap();
            let outcome = timeout(WAIT, worker.wait()).await.unwrap().unwrap();
            if cancelled {
                assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
            } else {
                assert!(
                    matches!(&outcome, Outcome::ScriptFailed(message) if message.contains("Cancelled")),
                    "{outcome:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn cancelled_background_task_does_not_fail_the_script() {
        let directory = tempfile::tempdir().unwrap();
        let (worker, started) =
            worker_script(directory.path(), "sleep(30000).cancel(); await sleep(10);").await;
        timeout(WAIT, started).await.unwrap().unwrap();
        let outcome = timeout(WAIT, worker.wait()).await.unwrap().unwrap();
        assert!(matches!(outcome, Outcome::Succeeded), "{outcome:?}");
    }

    #[tokio::test]
    async fn worker_cancels_before_ready_without_dispatch() {
        let directory = tempfile::tempdir().unwrap();
        let (worker, started) =
            worker_script(directory.path(), "throw new Error('must not run');").await;
        worker.stop();
        let outcome = timeout(WAIT, worker.wait()).await.unwrap().unwrap();
        assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
        assert!(started.await.is_err());
    }

    #[tokio::test]
    async fn worker_interrupts_busy_javascript_without_forced_termination() {
        let directory = tempfile::tempdir().unwrap();
        let (worker, started) = worker_script(directory.path(), "while (true) {}").await;
        timeout(WAIT, started).await.unwrap().unwrap();
        sleep(Duration::from_millis(150)).await;
        worker.stop();
        let outcome = timeout(WAIT, worker.wait()).await.unwrap().unwrap();
        assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
    }

    #[tokio::test]
    async fn worker_rejects_duplicate_execution_and_stops_on_host_disconnect() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("busy.actiona");
        let mut script = Script::new();
        let tree = script.actions_mut();
        tree.append_action_instance(code("while (true) {}"), tree.root())
            .unwrap();
        save(&path, script).await;

        let (tx, mut rx) = mpsc::unbounded_channel();
        let host = IpcHost::<Worker>::with_handler(RPC_TIMEOUT, move |event| {
            tx.send(event).unwrap();
            async { None }
        })
        .await
        .unwrap();
        let mut child = command()
            .arg("editor-worker")
            .arg(host.key().to_string())
            .spawn()
            .unwrap();
        assert!(matches!(
            timeout(WAIT, rx.recv()).await.unwrap(),
            Some(Event::Ready(PROTOCOL_VERSION, WorkerRole::Execution))
        ));
        host.notify(Request::EventReceived).unwrap();
        let id = ExecutionId::default();
        let request = Request::Execute(id, Input::File(path));
        assert!(
            matches!(host.send(request.clone()).await.unwrap(),Ok(Reply::Accepted(other)) if other == id)
        );
        assert!(
            matches!(timeout(WAIT, rx.recv()).await.unwrap(),Some(Event::Started(other)) if other == id)
        );
        host.notify(Request::EventReceived).unwrap();
        assert!(host.send(request).await.unwrap().is_err());
        assert!(
            host.send(Request::Stop(ExecutionId::default()))
                .await
                .unwrap()
                .is_err()
        );
        drop(host);
        let status = timeout(WAIT, child.wait()).await.unwrap().unwrap();
        assert!(status.success(), "{status}");
    }

    #[tokio::test]
    async fn worker_reports_load_failure_without_starting() {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("missing.actiona");
        let (worker, started) = WorkerProcess::spawn(
            Path::new(env!("CARGO_BIN_EXE_actiona-run")),
            &missing,
            &TaskTracker::new(),
        )
        .await
        .unwrap();
        let outcome = timeout(WAIT, worker.wait()).await.unwrap().unwrap();
        assert!(matches!(outcome, Outcome::ScriptFailed(_)), "{outcome:?}");
        assert!(started.await.is_err());
    }

    #[tokio::test]
    async fn implicit_run_uses_the_callers_directory_and_skips_disabled_subtrees() {
        let directory = tempfile::tempdir().unwrap();
        let relative = Path::new("scripts/script.ACTIONA");
        let path = directory.path().join(relative);
        fs::create_dir(directory.path().join("scripts")).unwrap();
        let mut script = Script::new();
        let tree = script.actions_mut();
        let parent = tree
            .append_action_instance(ActionInstance::Loop(Loop::default().into()), tree.root())
            .unwrap();
        let body = tree.get_node(parent).unwrap().children()[0];
        tree.append_action_instance(code("throw new Error('disabled');"), body)
            .unwrap();
        tree.set_node_enabled(parent, false).unwrap();
        for action in [
            code("await File.writeText('result.txt','saved');"),
            ActionInstance::Stop(Stop::default().into()),
            code("throw new Error('after stop');"),
        ] {
            tree.append_action_instance(action, tree.root()).unwrap();
        }
        save(&path, script).await;
        let before = fs::read(&path).unwrap();
        let output = run(directory.path(), relative, false).await;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            fs::read_to_string(directory.path().join("result.txt")).unwrap(),
            "saved"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!path.with_file_name("result.txt").exists());
        assert!(!path.with_file_name("index.d.ts").exists());
        assert!(!directory.path().join("index.d.ts").exists());
    }

    #[tokio::test]
    async fn explicit_run_exits_without_waiting_for_background_work() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        let mut script = Script::new();
        let tree = script.actions_mut();
        for action in [
            code("app.waitAtEnd = true; ActionResult.nextSibling();"),
            ActionInstance::Exit(Exit::default().into()),
            code("throw new Error('after exit');"),
        ] {
            tree.append_action_instance(action, tree.root()).unwrap();
        }
        save(&path, script).await;
        let output = run(directory.path(), &path, true).await;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[tokio::test]
    async fn reports_action_and_document_errors() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        let mut script = Script::new();
        let tree = script.actions_mut();
        let id = tree
            .append_action_instance(code("throw new Error('test failure');"), tree.root())
            .unwrap();
        save(&path, script).await;
        let output = run(directory.path(), &path, true).await;
        assert_eq!(output.status.code(), Some(1));
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("test failure") && error.contains(&format!("{id:?}")),
            "{error}"
        );
        fs::write(&path, "not a script").unwrap();
        let output = run(directory.path(), &path, false).await;
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("loading Actiona script"));
    }

    async fn wait_for(lines: &mut Lines<BufReader<ChildStdout>>, marker: &str) {
        timeout(WAIT, async {
            while let Some(line) = lines.next_line().await.unwrap() {
                if line.contains(marker) {
                    return;
                }
            }
            panic!("runner exited before printing {marker}");
        })
        .await
        .expect("timed out waiting for runner");
    }

    #[tokio::test]
    async fn watch_reloads_a_replaced_actiona_script() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        let mut script = Script::new();
        let tree = script.actions_mut();
        tree.append_action_instance(code("println('first run'); while(true) {}"), tree.root())
            .unwrap();
        save(&path, script).await;
        let mut child = command()
            .args(["run", "--watch", "--no-tray", "--no-stop-hotkey"])
            .arg(&path)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        wait_for(&mut lines, "first run").await;
        let mut next = Script::new();
        let tree = next.actions_mut();
        tree.append_action_instance(code("println('second run');"), tree.root())
            .unwrap();
        let replacement = directory.path().join("replacement.actiona");
        save(&replacement, next).await;
        fs::rename(replacement, path).unwrap();
        wait_for(&mut lines, "second run").await;
        child.kill().await.unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn ctrl_c_interrupts_an_actiona_script() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("script.actiona");
        let mut script = Script::new();
        let tree = script.actions_mut();
        tree.append_action_instance(code("println('ready'); while(true) {}"), tree.root())
            .unwrap();
        save(&path, script).await;
        let mut child = command()
            .args(["--no-tray", "--no-stop-hotkey"])
            .arg(path)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        wait_for(&mut lines, "ready").await;
        let pid = i32::try_from(child.id().unwrap()).unwrap();
        // SAFETY: this PID belongs to the unreaped child started above.
        assert_eq!(unsafe { libc::kill(pid, libc::SIGINT) }, 0);
        let status = timeout(WAIT, child.wait()).await.unwrap().unwrap();
        assert_eq!(status.code(), Some(i32::from(run::CANCELLED_EXIT_CODE)));
    }
}
