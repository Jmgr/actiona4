use std::{env, fs, process::Command};

use ::ai::{Capability, ConnectionScope};
use gpui_kit::{
    Empty, Entity, Modifiers, TestAppContext, VisualTestContext, WindowOptions, point,
    test::TestWindowExt as _,
};

use super::*;

fn wait(manager: &Entity<Manager>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.cx.foreground_executor().block_test(
        cx.cx
            .clone()
            .condition(manager, |manager, _| !manager.busy()),
    );
    cx.update(|window, cx| {
        window.render_frame(cx);
        if let Some(Notice::Error(key)) = manager.read(cx).notice {
            panic!("{key}");
        }
    });
}

#[gpui_kit::test]
fn ai_manager_saves_and_deletes_local_connections(cx: &TestAppContext) {
    // Isolate the same on-disk settings used by the runner, without changing
    // process-wide environment variables for concurrent editor tests.
    const CHILD: &str = "ACTIONA_TEST_MANAGER_HOME";
    let Some(home) = env::var_os(CHILD) else {
        let home = tempfile::tempdir().unwrap();
        let output = Command::new(env::current_exe().unwrap())
            .env(CHILD, home.path())
            .env("XDG_CONFIG_HOME", home.path())
            .args([
                "ai_manager_saves_and_deletes_local_connections",
                "--nocapture",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{output:?}"
        );
        return;
    };
    assert_eq!(env::var_os("XDG_CONFIG_HOME"), Some(home));
    cx.background_executor.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(Translations::load(Some("en-US")).unwrap());
    });
    let (window, _) = cx.update(|cx| {
        cx.set_reduce_motion(true);
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Empty)).unwrap()
    });
    let cx = &mut VisualTestContext::from_window(window, cx);
    let manager = cx.update(show_dialog);
    wait(&manager, cx);
    cx.update(|window, cx| window.click("ai-first-add", cx));
    for id in ["ollama", "lmstudio", "llamacpp"] {
        cx.update(|window, cx| window.click(id, cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            let Page::Edit(form) = &manager.read(cx).page else {
                panic!()
            };
            assert!(form.can_discover_locally(cx));
            assert_eq!(form.text.input.read(cx).value(), "example");
            assert!(window.try_find("ai-reset-endpoint").is_none());
            assert!(window.try_find("ai-enter-key").is_none());
            window.click("ai-cancel", cx);
        });
        cx.update(|_, cx| assert!(matches!(manager.read(cx).page, Page::Choose)));
    }
    cx.update(|window, cx| window.click("ollama", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(window.try_find("ai-reset-endpoint").is_none());
        assert!(window.try_find("ai-enter-key").is_none());
        window.click("ai-advanced", cx);
    });
    cx.update(|window, cx| {
        assert!(window.try_find("ai-reset-endpoint").is_some());
        assert!(window.try_find("ai-enter-key").is_some());
        let Page::Edit(form) = &manager.read(cx).page else {
            panic!()
        };
        form.endpoint.clone().update(cx, |input, cx| {
            input.replace_all("https://example.invalid", window, cx);
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let Page::Edit(form) = &manager.read(cx).page else {
            panic!()
        };
        assert!(!form.can_discover_locally(cx));
        assert!(form.text.input.read(cx).value().is_empty());
        window.click("ai-reset-endpoint", cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.click("ai-advanced", cx);
    });
    cx.update(|window, cx| {
        let Page::Edit(form) = &manager.read(cx).page else {
            panic!()
        };
        assert!(!form.text.manual && !form.dirty(cx));
        assert_eq!(form.text.input.read(cx).value(), "example");
        form.name
            .clone()
            .update(cx, |input, cx| input.set_value("Local", window, cx));
        window.click("ai-refresh-models", cx);
    });
    cx.simulate_click(point(px(30.), px(350.)), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(matches!(manager.read(cx).pending, Some(Destination::Close)));
        window.click("ai-keep", cx);
    });
    cx.update(|window, cx| window.click("ai-save", cx));
    wait(&manager, cx);
    cx.update(|_, cx| {
        let manager = manager.read(cx);
        let store = manager.store.as_ref().unwrap();
        let c = &store.list()[0];
        assert_eq!(c.name, "Local");
        assert_eq!(c.text_model.as_deref(), Some("example"));
        assert_eq!(store.default_id(Provider::Ollama), Some(c.id));
        assert!(manager.test.is_none());
    });
    cx.update(|window, cx| {
        assert!(window.try_find("ai-cancel").is_none());
        assert!(window.try_find("ai-discard-edits").is_none());
        let Page::Edit(form) = &manager.read(cx).page else {
            panic!()
        };
        form.name
            .clone()
            .update(cx, |input, cx| input.set_value("Unsaved", window, cx));
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("ai-discard-edits", cx);
    });
    cx.update(|_, cx| {
        let Page::Edit(form) = &manager.read(cx).page else {
            panic!()
        };
        assert_eq!(form.name.read(cx).value(), "Local");
        assert!(!form.dirty(cx));
    });
    cx.update(|window, cx| window.click("ai-defaults", cx));
    cx.update(|window, cx| window.click(("ai-local", 1_usize), cx));
    wait(&manager, cx);
    cx.update(|window, cx| {
        let store = manager.read(cx).store.as_ref().unwrap();
        assert_eq!(
            store.capability_default(ConnectionScope::Local, Capability::TextGeneration),
            Some(store.list()[0].id)
        );
        window.click(("ai-account", 0_usize), cx);
    });
    cx.update(|window, cx| window.click("ai-delete", cx));
    cx.update(|window, cx| window.click("ai-delete-confirm", cx));
    wait(&manager, cx);
    cx.update(|_, cx| assert!(manager.read(cx).store.as_ref().unwrap().list().is_empty()));
    cx.update(|window, cx| window.click("ai-close", cx));
    check_defaults_on_reopen(cx);
    cx.simulate_click(point(px(30.), px(350.)), Modifiers::default());
    cx.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}

fn check_defaults_on_reopen(cx: &mut VisualTestContext) {
    // Only metadata is needed for defaults. No keyring or network access.
    let path = config::settings_store::<config::CommonSettings>("ai-connections.toml")
        .unwrap()
        .path();
    fs::write(
        path,
        r#"
        [[connections]]
        id = "204d1323-ea4f-4efb-9a7c-d90591084d14"
        name = "Work"
        provider = "openai"
        secret_id = "4643e463-c9e2-48ff-800d-58492c60bea3"
    "#,
    )
    .unwrap();
    let manager = cx.update(show_dialog);
    wait(&manager, cx);
    cx.update(|window, cx| {
        assert!(window.try_find("ai-reload").is_none());
        assert_eq!(
            manager.read(cx).store.as_ref().unwrap().list()[0].name,
            "Work"
        );
    });
    check_refresh(&manager, cx);
    cx.update(|window, cx| window.click("ai-defaults", cx));
    for (prefix, scope) in [
        ("ai-any", ConnectionScope::Any),
        ("ai-cloud", ConnectionScope::Cloud),
    ] {
        for index in [1_usize, 0] {
            cx.update(|window, cx| window.click((prefix, index), cx));
            wait(&manager, cx);
            cx.update(|_, cx| {
                let store = manager.read(cx).store.as_ref().unwrap();
                let expected = (index == 1).then_some(store.list()[0].id);
                assert_eq!(
                    store.capability_default(scope, Capability::TextGeneration),
                    expected
                );
            });
        }
    }
}

fn check_refresh(manager: &Entity<Manager>, cx: &mut VisualTestContext) {
    use crate::model_picker::{Load, Refresh};

    cx.cx.foreground_executor().block_test(
        cx.cx.clone().condition(manager, |manager, _| {
            matches!(&manager.page, Page::Edit(form) if matches!(form.refresh, Refresh::Idle))
        }),
    );
    // Keep a refresh pending so the cancel button can be exercised offline.
    let token = cx.update(|_, cx| {
        manager.update(cx, |manager, cx| {
            let Page::Edit(form) = &mut manager.page else {
                panic!()
            };
            cx.notify();
            form.refresh.start(Load::Force).unwrap()
        })
    });
    cx.update(|window, cx| window.click("ai-refresh-models", cx));
    assert!(token.is_cancelled());
    cx.update(|_, cx| {
        let Page::Edit(form) = &manager.read(cx).page else {
            panic!()
        };
        assert!(matches!(form.refresh, Refresh::Idle));
    });
}
