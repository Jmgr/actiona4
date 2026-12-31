use std::{
    collections::BTreeMap,
    env,
    path::PathBuf,
    process::{Command, Stdio},
};

use parking_lot::Mutex;
use serde_json::Value;

const ACTIONA_RUN_OVERRIDE_ENV: &str = "ACTIONA4_E2E_RUNNER";

fn build_binary(package: &str, binary: &str) -> PathBuf {
    // Let Cargo check freshness once per test process, even for parallel tests.
    static BUILT: Mutex<BTreeMap<String, PathBuf>> = Mutex::new(BTreeMap::new());
    let mut built = BUILT.lock();
    if let Some(path) = built.get(binary) {
        return path.clone();
    }

    // Test executables can live in Cargo's private build directory. Ask Cargo
    // for the final executable path instead of inferring it from current_exe().
    let output = Command::new("cargo")
        .args([
            "build",
            "-p",
            package,
            "--bin",
            binary,
            "--message-format=json-render-diagnostics",
        ])
        .stderr(Stdio::inherit())
        .output()
        .unwrap_or_else(|error| panic!("failed to spawn cargo build for {binary}: {error}"));
    assert!(
        output.status.success(),
        "cargo build for {binary} failed with {}",
        output.status
    );

    let path = output
        .stdout
        .split(|byte| *byte == b'\n')
        .find_map(|line| {
            let message = serde_json::from_slice::<Value>(line).ok()?;
            if message["reason"] == "compiler-artifact" && message["target"]["name"] == binary {
                message["executable"].as_str().map(PathBuf::from)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("Cargo did not report an executable for {binary}"));
    built.insert(binary.to_owned(), path.clone());
    path
}

/// Use the packaged runner specified by `ACTIONA4_E2E_RUNNER` or build the local runner.
#[must_use]
pub fn actiona_run_bin() -> PathBuf {
    env::var_os(ACTIONA_RUN_OVERRIDE_ENV)
        .map_or_else(|| build_binary("run", "actiona-run"), PathBuf::from)
}

/// Packaged runners such as the AppImage provide their own extensions.
#[must_use]
pub fn actiona_run_is_overridden() -> bool {
    env::var_os(ACTIONA_RUN_OVERRIDE_ENV).is_some()
}

/// Build the editor that hosts script windows.
#[must_use]
pub fn editor_bin() -> PathBuf {
    build_binary("editor", "actiona-editor")
}

/// Build an extension alongside the local runner and return its executable path.
#[must_use]
pub fn extension_bin(name: &str) -> PathBuf {
    let package = format!("extension-{name}");
    build_binary(&package, &package)
}
