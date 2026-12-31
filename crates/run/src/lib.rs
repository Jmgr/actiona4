use std::{
    convert::identity,
    env, error,
    ffi::OsString,
    fmt,
    io::{IsTerminal, stderr, stdin, stdout},
    path::Path,
    sync::Arc,
};

use ::config::{CommonConfig, DEFAULT_TELEMETRY, DEFAULT_UPDATE_CHECK};
use actiona_common::sentry::setup_crash_reporting;
#[cfg(unix)]
use actiona_core::runtime::ensure_x11_session_available as core_ensure_x11_session_available;
use actiona_core::{
    format_js_value_for_console,
    runtime::{
        ExtensionDiscovery, ExtensionProcessGroup, Runtime, RuntimeOptions, RuntimePlatformSetup,
        WaitAtEnd,
        hotkey::{DEFAULT_STOP_HOTKEY, Hotkey},
    },
    scripting::{self},
};
use clap::{
    CommandFactory, Parser,
    error::{ErrorKind, Result as ClapResult},
};
use color_eyre::{
    Result,
    config::HookBuilder,
    eyre::{Context, OptionExt, eyre},
};
use dialoguer::Confirm;
use installer_tools::path::{PathScope, add_directory_to_path, remove_directory_from_path};
#[cfg(not(windows))]
use rfd::{MessageButtons, MessageLevel};
use tokio::{fs, runtime::Builder};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::{
    EnvFilter,
    fmt::{self as tracing_fmt, format::FmtSpan},
    layer::SubscriberExt,
    util::SubscriberInitExt,
};
#[cfg(windows)]
use windows::{
    Wdk::System::SystemServices::RtlGetVersion, Win32::System::SystemInformation::OSVERSIONINFOW,
};

use crate::{
    args::{Args, Commands, CrashType, MacrosCommands},
    repl::repl,
    updates::{check_updates, check_updates_now},
};

#[allow(clippy::needless_raw_strings)]
mod built_info {
    include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

mod actiona_script;
mod ai;
mod args;
mod config;
mod init;
mod macros;
mod repl;
mod translations;
mod updates;
mod watch;
mod worker;

#[cfg(windows)]
fn is_windows10_1607_or_newer() -> Option<bool> {
    const WINDOWS_1607_BUILD: u32 = 14393;

    let mut info = OSVERSIONINFOW::default();
    // SAFETY: `info` is valid writable storage for the version structure.
    unsafe { RtlGetVersion(&raw mut info).ok().ok()? };

    Some(info.dwBuildNumber >= WINDOWS_1607_BUILD)
}

/// Returned when a script fails. The diagnostic has already been printed;
/// callers must not print this error again.
#[derive(Debug)]
pub struct ScriptFailed;

impl fmt::Display for ScriptFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("script failed")
    }
}

impl error::Error for ScriptFailed {}

pub use actiona_core::runtime::ScriptCancelled;

/// Exit code of a script stopped by the user, following the 128 + SIGINT shell convention.
pub const CANCELLED_EXIT_CODE: u8 = 130;

use translations::PromptTheme;
pub use translations::TRANSLATIONS;

const fn run_mode(command: &Commands) -> &'static str {
    if command.is_editor_worker() {
        "editor-worker"
    } else {
        "standalone"
    }
}

pub fn run_cli() -> Result<()> {
    let crash_reporting = setup_crash_reporting(built_info::PKG_NAME)?;

    init_tracing();

    // When the OS re-launches this binary as a deep-link handler (e.g. Snipping
    // Tool redirecting to `actiona-run://…`), forward the URL to the running
    // first instance and exit before arg parsing attempts to interpret the URI.
    #[cfg(windows)]
    if Runtime::relay_deep_link_if_needed() {
        return Ok(());
    }

    // When launched without arguments outside a terminal, show a dialog explaining this is a CLI tool.
    // On Windows this is handled by actiona-runw.exe before actiona-run.exe runs.
    #[cfg(not(windows))]
    if env::args_os().len() == 1 && !stdin().is_terminal() {
        rfd::MessageDialog::new()
            .set_title("Actiona Run")
            .set_description(TRANSLATIONS.text("run-no-args").as_ref())
            .set_level(MessageLevel::Info)
            .set_buttons(MessageButtons::Ok)
            .show();
        return Ok(());
    }

    let args = parse_cli_args(env::args_os().collect()).unwrap_or_else(|error| error.exit());
    crash_reporting.set_tag("run_mode", run_mode(&args.command));

    // Handle crash-test before run_cli_with_args to avoid the X11 check and
    // runtime setup — we only need the crash handler to be in place.
    if let args::Commands::CrashTest { crash_type } = args.command {
        trigger_crash(crash_type);
    }

    run_cli_with_args(args)
}

#[cfg(unix)]
fn effective_x11_display<'a>(
    cli_display_name: Option<&'a str>,
    env_display_name: Option<&'a str>,
) -> Option<&'a str> {
    cli_display_name
        .filter(|display_name| !display_name.trim().is_empty())
        .or_else(|| env_display_name.filter(|display_name| !display_name.trim().is_empty()))
}

#[cfg(unix)]
fn ensure_x11_session_available(
    cli_display_name: Option<&str>,
    env_display_name: Option<&str>,
) -> Result<()> {
    let display_name =
        effective_x11_display(cli_display_name, env_display_name).ok_or_else(|| {
            color_eyre::eyre::eyre!(
                "No X11 session is available. Set the DISPLAY environment variable or pass --display to an active X11 server."
            )
        })?;

    core_ensure_x11_session_available(Some(display_name)).with_context(|| {
        format!(
            "No X11 session is available on display `{display_name}`. Start an X11 session, or pass --display to a reachable X11 server."
        )
    })?;

    Ok(())
}

async fn setup(config: &CommonConfig, current_path: &Path) -> Result<()> {
    let tr = &*TRANSLATIONS;
    let theme = PromptTheme::default();
    println!("*** {} ***", tr.text("run-setup"));

    let path_added = if Confirm::with_theme(&theme)
        .with_prompt(tr.text("run-add-path"))
        .default(true)
        .show_default(true)
        .interact()?
    {
        add_directory_to_path(PathScope::User, &current_path.to_string_lossy())?
    } else {
        remove_directory_from_path(PathScope::User, &current_path.to_string_lossy())?;
        false
    };

    let mut update_check = config.settings(|settings| settings.update_check);
    update_check = Confirm::with_theme(&theme)
        .with_prompt(tr.text("run-check-updates"))
        .default(update_check)
        .show_default(true)
        .interact()?;
    config
        .settings_mut(|settings| settings.update_check = update_check)
        .await?;

    let mut telemetry = config.settings(|settings| settings.telemetry.is_some());
    telemetry = Confirm::with_theme(&theme)
        .with_prompt(tr.text("run-telemetry"))
        .default(telemetry)
        .show_default(true)
        .interact()?;
    config
        .settings_mut(|settings| settings.set_telemetry(telemetry))
        .await?;

    if path_added {
        #[cfg(unix)]
        println!(
            "{}\n  export PATH=\"${{PATH}}:{}\"",
            tr.text("run-export-path"),
            current_path.display()
        );
        #[cfg(windows)]
        println!("{}", tr.text("run-restart-terminal"));
    }

    println!("{}", tr.text("run-setup-finished"));

    Ok(())
}

fn run_cli_with_args(args: Args) -> Result<()> {
    let args = Arc::new(args);

    if args.debug {
        color_eyre::install()?;
    } else {
        let (panic_hook, eyre_hook) = HookBuilder::default()
            .capture_span_trace_by_default(false)
            .display_location_section(false)
            .display_env_section(false)
            .into_hooks();

        eyre_hook.install()?;
        panic_hook.install();
    }

    #[cfg(windows)]
    match is_windows10_1607_or_newer() {
        Some(true) => {}
        Some(false) => {
            eprintln!(
                "Warning: You are running an unsupported version of Windows (older than 10 1607). Some features may not work properly."
            );
        }
        None => {
            eprintln!(
                "Warning: Unable to determine your version of Windows. Actiona Run is only supported on Windows 10 1607 or newer."
            );
        }
    }

    // AI configuration also works on a headless machine, without first-run
    // prompts, a tray, a display or the scripting runtime.
    if let Commands::Ai { command } = &args.command {
        return Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(ai::run(command));
    }

    let show_tray_icon = show_tray_icon(&args.command);
    let platform = RuntimePlatformSetup::new(show_tray_icon)?;

    let tokio_runtime = Builder::new_multi_thread().enable_all().build()?;

    tokio_runtime.block_on(async move {
        let watch_control = match &args.command {
            Commands::Run {
                watch_control: Some(name),
                ..
            } => Some(watch::connect_control(name).await?),
            _ => None,
        };
        let config = CommonConfig::new().await?;

        // Perform first-time setup if needed
        if !args.command.is_editor_worker()
            && stdin().is_terminal()
            && watch_control.is_none()
            && !args.command.is_completions()
            && !args.command.is_setup()
            && !config.state(|state| state.first_time_init)
        {
            let current_path =
                env::current_exe().context("finding current executable directory")?;
            let current_path = current_path
                .parent()
                .ok_or_eyre(eyre!("failed to get the current directory"))?;

            setup(&config, current_path).await?;
        }

        // Handle commands that don't need the runtime
        match &args.command {
            Commands::Init { path } => return init::run(path),
            Commands::Config { key, value } => {
                return config::run(&config, *key, value.as_deref()).await;
            }
            Commands::Update => {
                return check_updates_now(&config).await;
            }
            Commands::Completions { shell } => {
                let mut cmd = <Args as CommandFactory>::command();
                let bin_name = env::args_os()
                    .next()
                    .and_then(|arg0| {
                        Path::new(&arg0)
                            .file_stem()
                            .map(|stem| stem.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| "actiona-run".to_owned());

                clap_complete::generate(*shell, &mut cmd, &bin_name, &mut stdout());
                return Ok(());
            }
            Commands::Setup => {
                let current_path =
                    env::current_exe().context("finding current executable directory")?;
                let current_path = current_path
                    .parent()
                    .ok_or_eyre(eyre!("failed to get the current directory"))?;

                if !stdin().is_terminal() {
                    // We are not in an interactive terminal, so just set the defaults.
                    add_directory_to_path(PathScope::User, &current_path.to_string_lossy())?;
                    config
                        .settings_mut(|settings| {
                            settings.update_check = DEFAULT_UPDATE_CHECK;
                            settings.set_telemetry(DEFAULT_TELEMETRY);
                        })
                        .await?;

                    return Ok(());
                }

                setup(&config, current_path).await?;

                return Ok(());
            }
            _ => {}
        }

        #[cfg(unix)]
        ensure_x11_session_available(args.display.as_deref(), env::var("DISPLAY").ok().as_deref())?;

        let stop_hotkey = stop_hotkey(&args.command, &config)?;
        if let Commands::Run {
            filepath,
            watch: true,
            ..
        } = &args.command
        {
            return watch::run(filepath).await;
        }

        let runtime_options = RuntimeOptions {
            #[cfg(unix)]
            display_name: args.display.clone(),
            install_ctrl_c_handler: !args.command.is_repl(),
            show_tray_icon,
            discover_extensions: ExtensionDiscovery::All,
            defer_stop_hotkey: false,
            // Unix workers and their extensions are supervised as one process group.
            // Windows workers use a job object instead.
            extension_process_group: if cfg!(unix) && args.command.is_editor_worker() {
                ExtensionProcessGroup::Inherit
            } else {
                ExtensionProcessGroup::Independent
            },
            seed: seed_from_command(&args.command),
            stop_hotkey,
        };

        if let Commands::EditorWorker { key, interactive } = &args.command {
            let role = if *interactive {
                execution::WorkerRole::Interactive
            } else {
                execution::WorkerRole::Execution
            };
            return worker::run(key, role, platform, runtime_options).await;
        }
        let is_actiona_script = matches!(&args.command, Commands::Run { filepath, .. }
            if filepath.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("actiona")));
        let supervisor_stop = CancellationToken::new();
        let local_supervisor_stop = supervisor_stop.clone();
        let result = Runtime::run(
            platform,
            move |runtime, script_engine| async move {
                let is_watch_child = watch_control.is_some();
                let cancellation_token = runtime.cancellation_token();
                if let Some(control) = watch_control {
                    watch::listen_for_stop(
                        control,
                        runtime.cancellation_token(),
                        local_supervisor_stop,
                        &runtime.task_tracker(),
                    );
                }
                check_updates(
                    &args,
                    &config,
                    runtime.cancellation_token(),
                    runtime.task_tracker(),
                )
                .await?;

                match &args.command {
                    Commands::Run { filepath, .. } => {
                        if is_actiona_script {
                            let script = actiona_script::load(filepath).await?;
                            actiona_script::execute(&script, runtime, script_engine).await?;
                        } else {
                            init::ensure_index_dts(filepath)?;

                            let script: String = fs::read_to_string(&filepath)
                                .await
                                .context("reading input file")?;

                            let filename = filepath.to_string_lossy();
                            if let Err(err) = script_engine
                                .eval_async_with_filename::<()>(&script, Some(&filename))
                                .await
                            {
                                if err.is_cancelled() {
                                    return Err(ScriptCancelled.into());
                                }
                                if !scripting::try_emit_script_diagnostic(&err, &script) {
                                    eprintln!("Error: {err}");
                                }
                                return Err(ScriptFailed.into());
                            }
                        }
                    }
                    Commands::Eval { code, .. } => {
                        let code = code.join("\n");
                        let value = script_engine.eval_async_fn_result(
                            &code,
                            |value| {
                                Ok(if value.is_undefined() {
                                    None
                                } else if value.is_promise() {
                                    let rendered = format_js_value_for_console(value.clone());
                                    Some(format!("{rendered} (hint: wrap with `await (...)`)"))
                                } else {
                                    Some(format_js_value_for_console(value))
                                })
                            },
                            identity,
                        );

                        match value.await {
                            Ok(Some(value)) => println!("{value}"),
                            Ok(None) => {}
                            Err(err) => {
                                if err.is_cancelled() {
                                    return Err(ScriptCancelled.into());
                                }
                                if !scripting::try_emit_script_diagnostic(&err, &code) {
                                    eprintln!("Error: {err}");
                                }
                                return Err(ScriptFailed.into());
                            }
                        }
                    }
                    Commands::Repl { .. } => {
                        runtime.set_wait_at_end(WaitAtEnd::No);

                        repl(script_engine, runtime.cancellation_token()).await?;
                    }
                    Commands::Macros { command } => match command {
                        MacrosCommands::Record {
                            file,
                            stop_keys,
                            timeout,
                            mouse_position_interval,
                            filter,
                        } => {
                            macros::run_record(
                                runtime,
                                file,
                                stop_keys,
                                timeout.as_deref(),
                                mouse_position_interval,
                                !filter.no_mouse_buttons,
                                !filter.no_mouse_position,
                                !filter.no_mouse_scroll,
                                !filter.no_keyboard_keys,
                            )
                            .await?;
                        }
                        MacrosCommands::Play {
                            file,
                            speed,
                            relative_mouse_position,
                            filter,
                        } => {
                            macros::run_play(
                                runtime,
                                file,
                                *speed,
                                !filter.no_mouse_buttons,
                                !filter.no_mouse_position,
                                *relative_mouse_position,
                                !filter.no_mouse_scroll,
                                !filter.no_keyboard_keys,
                            )
                            .await?;
                        }
                    },
                    Commands::EditorWorker { .. }
                    | Commands::Init { .. }
                    | Commands::Update
                    | Commands::Completions { .. }
                    | Commands::Ai { .. }
                    | Commands::Config { .. }
                    | Commands::CrashTest { .. }
                    | Commands::Setup => {
                        unreachable!("handled before runtime startup")
                    }
                }

                if is_watch_child && cancellation_token.is_cancelled() {
                    return Err(ScriptCancelled.into());
                }

                Ok(())
            },
            runtime_options,
        )
        .await;

        if is_actiona_script
            && let Ok(errors) = &result
            && let Some((message, _)) = errors.first()
        {
            eprintln!("Error: {message}");
            return Err(ScriptFailed.into());
        }
        if let Err(error) = result {
            // A supervisor-requested restart is distinct from the user's stop hotkey or tray Quit.
            if !supervisor_stop.is_cancelled() || !error.is::<ScriptCancelled>() {
                return Err(error);
            }
        }

        Ok(())
    })
}

fn parse_cli_args(mut args: Vec<OsString>) -> ClapResult<Args> {
    // AppRun handles document opening. Never infer execution for its remaining arguments.
    if args.get(1).is_some_and(|arg| arg == "--explicit-command") {
        use clap::FromArgMatches as _;
        args.remove(1);
        let mut matches = Args::command()
            .bin_name("Actiona.AppImage")
            .about("Open Actiona documents for editing. Use run to execute a script.")
            .long_about("Open .actiona files in Actiona and .ts or .js files in your text editor.\nUse Actiona.AppImage run <FILE> to execute a script.")
            .override_usage("Actiona.AppImage [FILE]\n       Actiona.AppImage [OPTIONS] <COMMAND>")
            .mut_subcommand("run", |cmd| cmd.about("Run a script"))
            .try_get_matches_from(args)?;
        return Args::from_arg_matches_mut(&mut matches);
    }
    let args = maybe_insert_default_run(args);

    match Args::try_parse_from(&args) {
        Err(error) if should_render_help_for_missing_subcommand(&args, &error) => {
            let mut command = Args::command();
            let help = command.render_help().to_string();

            Err(command.error(ErrorKind::DisplayHelp, help))
        }
        result => result,
    }
}

fn should_render_help_for_missing_subcommand(args: &[OsString], error: &clap::Error) -> bool {
    args.len() == 1 && error.kind() == ErrorKind::MissingSubcommand
}

fn maybe_insert_default_run(mut args: Vec<OsString>) -> Vec<OsString> {
    let cmd = Args::command();

    let Some(index) = first_positional_index(&args, &cmd) else {
        return args;
    };

    if let Some(name) = args[index].to_str()
        && !cmd
            .get_subcommands()
            .map(|s| s.get_name())
            .any(|subcommand| subcommand == name)
    {
        args.insert(index, OsString::from("run"));
    }

    args
}

const fn seed_from_command(command: &Commands) -> Option<u64> {
    use Commands::*;
    match command {
        Run { run_args, .. } | Eval { run_args, .. } | Repl { run_args } => run_args.seed,
        Init { .. }
        | Update
        | Completions { .. }
        | Ai { .. }
        | Config { .. }
        | Macros { .. }
        | Setup
        | EditorWorker { .. }
        | CrashTest { .. } => None,
    }
}

const fn show_tray_icon(command: &Commands) -> bool {
    use Commands::*;
    match command {
        Run { watch: true, .. }
        | Repl { .. }
        | Init { .. }
        | Update
        | Completions { .. }
        | Ai { .. }
        | Config { .. }
        | Macros { .. }
        | Setup
        | EditorWorker { .. }
        | CrashTest { .. } => false,
        Run { script_args, .. } | Eval { script_args, .. } => !script_args.no_tray,
    }
}

/// The stop hotkey only applies to scripts running unattended: the REPL has Ctrl+C and macro
/// recording has its own stop keys.
fn stop_hotkey(command: &Commands, config: &CommonConfig) -> Result<Option<Hotkey>> {
    use Commands::*;
    let script_args = match command {
        Run { script_args, .. } | Eval { script_args, .. } => script_args,
        EditorWorker { .. } => return configured_hotkey(config),
        Repl { .. }
        | Init { .. }
        | Update
        | Completions { .. }
        | Ai { .. }
        | Config { .. }
        | Macros { .. }
        | Setup
        | CrashTest { .. } => return Ok(None),
    };

    if script_args.no_stop_hotkey {
        return Ok(None);
    }

    if let Some(hotkey) = &script_args.stop_hotkey {
        return Hotkey::parse_optional(hotkey).context("invalid --stop-hotkey");
    }

    configured_hotkey(config)
}

fn configured_hotkey(config: &CommonConfig) -> Result<Option<Hotkey>> {
    let setting = config.settings(|settings| settings.stop_hotkey.clone());
    Hotkey::parse_optional(setting.as_deref().unwrap_or(DEFAULT_STOP_HOTKEY))
        .context("invalid stop_hotkey setting (change it with `actiona-run config stop_hotkey`)")
}

fn first_positional_index(args: &[OsString], cmd: &clap::Command) -> Option<usize> {
    // Top-level flags and which of them consume a following value.
    let top_level_flags: Vec<(Option<char>, Option<&str>, bool)> = cmd
        .get_arguments()
        .map(|a| (a.get_short(), a.get_long(), a.get_action().takes_values()))
        .collect();

    // Flags defined on the default `run` subcommand. If one of those appears
    // before a subcommand, we inject `run` before that flag.
    let run_flags: Vec<(Option<char>, Option<&str>)> = cmd
        .get_subcommands()
        .find(|subcommand| subcommand.get_name() == "run")
        .map_or_else(Vec::new, |run| {
            run.get_arguments()
                .map(|a| (a.get_short(), a.get_long()))
                .collect()
        });

    let flag_matches = |flag: &str, short: Option<char>, long: Option<&str>| {
        // Keep matching logic aligned with the existing parser behavior:
        // exact `-x` / `--long` matches only.
        long.is_some_and(|l| flag.strip_prefix("--") == Some(l))
            || short.is_some_and(|s| flag.len() == 2 && flag.starts_with('-') && flag.ends_with(s))
    };

    let top_takes_value = |flag: &str| -> bool {
        top_level_flags
            .iter()
            .any(|(short, long, takes_value)| *takes_value && flag_matches(flag, *short, *long))
    };

    let is_top_level_flag = |flag: &str| -> bool {
        top_level_flags
            .iter()
            .any(|(short, long, _)| flag_matches(flag, *short, *long))
    };

    let is_run_flag = |flag: &str| -> bool {
        run_flags
            .iter()
            .any(|(short, long)| flag_matches(flag, *short, *long))
    };

    let mut index = 1;
    while index < args.len() {
        let arg = args[index].to_string_lossy();

        if arg == "--" {
            return (index + 1 < args.len()).then_some(index + 1);
        }

        if arg.starts_with('-') {
            if top_takes_value(&arg) {
                index += 2;
                continue;
            }

            if is_top_level_flag(&arg) {
                index += 1;
                continue;
            }

            if is_run_flag(&arg) {
                return Some(index);
            }

            index += 1;
            continue;
        }

        return Some(index);
    }

    None
}

#[allow(unsafe_code)]
fn trigger_crash(crash_type: CrashType) -> ! {
    let flavor = match crash_type {
        CrashType::Abort => sadness_generator::SadnessFlavor::Abort,
        CrashType::Segfault => sadness_generator::SadnessFlavor::Segfault,
        #[cfg(unix)]
        CrashType::Bus => sadness_generator::SadnessFlavor::Bus,
        CrashType::DivideByZero => sadness_generator::SadnessFlavor::DivideByZero,
        CrashType::Illegal => sadness_generator::SadnessFlavor::Illegal,
        CrashType::Trap => sadness_generator::SadnessFlavor::Trap,
        CrashType::StackOverflow => sadness_generator::SadnessFlavor::StackOverflow {
            non_rust_thread: false,
            long_jumps: false,
        },
        CrashType::Panic => panic!("*test* panic, don't panic ;)"),
    };
    // SAFETY: intentionally crashes the process for testing purposes.
    unsafe { flavor.make_sad() }
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("warn,enigo::platform::x11=off,minidump_writer=error"));

    let stdout_layer = tracing_fmt::layer()
        // Keep command output deterministic on stdout (e.g. scripts/tests) by
        // sending tracing logs to stderr.
        .with_writer(stderr)
        .with_ansi(true)
        .with_target(true)
        .with_line_number(true)
        .with_span_events(FmtSpan::CLOSE);

    tracing_subscriber::registry()
        .with(filter)
        .with(stdout_layer)
        .init();
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsString,
        path::{Path, PathBuf},
    };

    use clap::{Parser, error::ErrorKind};

    #[cfg(unix)]
    use super::{effective_x11_display, ensure_x11_session_available};
    use super::{maybe_insert_default_run, run_mode, show_tray_icon};
    use crate::args::{Args, Commands};

    #[cfg(unix)]
    #[test]
    fn x11_preflight_fails_with_clear_message_when_no_display_is_available() {
        let error = ensure_x11_session_available(None, None).unwrap_err();

        assert_eq!(
            error.to_string(),
            "No X11 session is available. Set the DISPLAY environment variable or pass --display to an active X11 server."
        );
    }

    #[cfg(unix)]
    #[test]
    fn cli_display_takes_priority_over_display_environment_variable() {
        assert_eq!(effective_x11_display(Some(":42"), Some(":0")), Some(":42"));
    }

    #[test]
    fn appimage_requires_an_explicit_command() {
        let parse = |arguments: &[&str]| {
            super::parse_cli_args(
                ["actiona-run", "--explicit-command"]
                    .into_iter()
                    .chain(arguments.iter().copied())
                    .map(OsString::from)
                    .collect(),
            )
        };
        for args in [
            &["script.ts"][..],
            &["script.actiona"],
            &["--watch", "script.js"],
            &["--debug", "script.ts"],
            &["--", "script.ts"],
            &["typo", "script.ts"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
        assert!(
            matches!(parse(&["run", "--watch", "a b.ts"]).unwrap().command,
            Commands::Run { watch: true, filepath, .. } if filepath == Path::new("a b.ts"))
        );
        assert!(matches!(
            parse(&["repl"]).unwrap().command,
            Commands::Repl { .. }
        ));
        assert_eq!(
            parse(&["--help"]).unwrap_err().kind(),
            ErrorKind::DisplayHelp
        );
    }

    #[test]
    fn defaults_to_run_for_script_path() {
        let args = vec![OsString::from("actiona-run"), OsString::from("script.ts")];

        let args = maybe_insert_default_run(args);
        assert_eq!(args, vec!["actiona-run", "run", "script.ts"]);
    }

    #[test]
    fn keeps_explicit_subcommand() {
        let args = vec![
            OsString::from("actiona-run"),
            OsString::from("run"),
            OsString::from("script.ts"),
        ];

        let args = maybe_insert_default_run(args);
        assert_eq!(args, vec!["actiona-run", "run", "script.ts"]);
    }

    #[test]
    fn keeps_update_subcommand() {
        let args = vec![OsString::from("actiona-run"), OsString::from("update")];

        let args = maybe_insert_default_run(args);
        assert_eq!(args, vec!["actiona-run", "update"]);
    }

    #[test]
    fn respects_top_level_options_before_default_subcommand() {
        let args = vec![
            OsString::from("actiona-run"),
            OsString::from("--update-check"),
            OsString::from("false"),
            OsString::from("script.ts"),
        ];

        let args = maybe_insert_default_run(args);
        assert_eq!(
            args,
            vec!["actiona-run", "--update-check", "false", "run", "script.ts"]
        );
    }

    #[test]
    fn inserts_run_before_run_seed_option() {
        let args = vec![
            OsString::from("actiona-run"),
            OsString::from("--seed"),
            OsString::from("42"),
            OsString::from("script.ts"),
        ];

        let args = maybe_insert_default_run(args);
        assert_eq!(
            args,
            vec!["actiona-run", "run", "--seed", "42", "script.ts"]
        );
    }

    #[test]
    fn inserts_run_after_top_level_options_and_before_run_seed_option() {
        let args = vec![
            OsString::from("actiona-run"),
            OsString::from("--update-check"),
            OsString::from("false"),
            OsString::from("--seed"),
            OsString::from("42"),
            OsString::from("script.ts"),
        ];

        let args = maybe_insert_default_run(args);
        assert_eq!(
            args,
            vec![
                "actiona-run",
                "--update-check",
                "false",
                "run",
                "--seed",
                "42",
                "script.ts"
            ]
        );
    }

    #[test]
    fn keeps_version_flag_without_default_subcommand() {
        let args = vec![OsString::from("actiona-run"), OsString::from("--version")];

        let args = maybe_insert_default_run(args);
        assert_eq!(args, vec!["actiona-run", "--version"]);
    }

    #[test]
    fn crash_reports_distinguish_editor_workers_from_standalone_runs() {
        let worker = Args::try_parse_from(["actiona-run", "editor-worker", "key"]).unwrap();
        let standalone = Args::try_parse_from(["actiona-run", "run", "script.actiona"]).unwrap();

        assert_eq!(run_mode(&worker.command), "editor-worker");
        assert_eq!(run_mode(&standalone.command), "standalone");
    }

    #[test]
    fn parses_version_flag() {
        let args = vec![OsString::from("actiona-run"), OsString::from("--version")];
        let args = maybe_insert_default_run(args);

        let err = Args::try_parse_from(args).expect_err("`--version` should trigger Clap exit");
        assert_eq!(err.kind(), ErrorKind::DisplayVersion);
    }

    #[test]
    fn parses_default_run_with_seed() {
        let args = vec![
            OsString::from("actiona-run"),
            OsString::from("--seed"),
            OsString::from("42"),
            OsString::from("script.ts"),
        ];
        let args = maybe_insert_default_run(args);

        let parsed = Args::try_parse_from(args).expect("parse args");

        match parsed.command {
            Commands::Run {
                filepath, run_args, ..
            } => {
                assert_eq!(filepath, PathBuf::from("script.ts"));
                assert_eq!(run_args.seed, Some(42));
            }
            other => panic!("expected run command, got {other:?}"),
        }
    }

    #[test]
    fn parses_eval_with_seed() {
        let parsed =
            Args::try_parse_from(["actiona-run", "eval", "--seed", "123", "console.log('hi')"])
                .expect("parse args");

        match parsed.command {
            Commands::Eval { code, run_args, .. } => {
                assert_eq!(run_args.seed, Some(123));
                assert_eq!(code, vec!["console.log('hi')"]);
            }
            other => panic!("expected eval command, got {other:?}"),
        }
    }

    #[test]
    fn parses_repl_with_seed() {
        let parsed =
            Args::try_parse_from(["actiona-run", "repl", "--seed", "99"]).expect("parse args");

        match parsed.command {
            Commands::Repl { run_args } => {
                assert_eq!(run_args.seed, Some(99));
            }
            other => panic!("expected repl command, got {other:?}"),
        }
    }

    #[test]
    fn parses_default_run_with_no_tray() {
        let args = vec![
            OsString::from("actiona-run"),
            OsString::from("--no-tray"),
            OsString::from("script.ts"),
        ];
        let args = maybe_insert_default_run(args);

        let parsed = Args::try_parse_from(args).expect("parse args");

        assert!(!show_tray_icon(&parsed.command));
        match parsed.command {
            Commands::Run {
                filepath,
                script_args,
                ..
            } => {
                assert_eq!(filepath, PathBuf::from("script.ts"));
                assert!(script_args.no_tray);
            }
            other => panic!("expected run command, got {other:?}"),
        }
    }

    #[test]
    fn shows_tray_icon_only_for_run_and_eval_by_default() {
        let run = Args::try_parse_from(["actiona-run", "run", "script.ts"]).expect("parse args");
        let eval = Args::try_parse_from(["actiona-run", "eval", "1"]).expect("parse args");
        let eval_no_tray =
            Args::try_parse_from(["actiona-run", "eval", "--no-tray", "1"]).expect("parse args");
        let repl = Args::try_parse_from(["actiona-run", "repl"]).expect("parse args");

        assert!(show_tray_icon(&run.command));
        assert!(show_tray_icon(&eval.command));
        assert!(!show_tray_icon(&eval_no_tray.command));
        assert!(!show_tray_icon(&repl.command));
    }
}
