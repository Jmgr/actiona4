use std::{collections::HashSet, path::Path, str::FromStr, sync::Arc, time::Duration};

use actiona_core::{
    api::{
        keyboard::js::{JsKey, JsStandardKey},
        macros::{MacroData, PlayConfig, PlayProgress, RecordConfig, play_impl, record_impl},
    },
    runtime::{Runtime, WaitAtEnd},
    types::DurationUnit,
};
use color_eyre::{
    Result,
    eyre::{bail, eyre},
};
use jiff::fmt::friendly::SpanParser;
use tokio::sync::mpsc;

use crate::TRANSLATIONS as TR;

fn parse_stop_key(s: &str) -> Result<enigo::Key> {
    let js_standard = JsStandardKey::from_str(s).map_err(|_| {
        eyre!(
            "unknown key name: {s:?}. Use standard key names like: Escape, Control, Alt, Shift, Space, Return, Tab, etc."
        )
    })?;
    enigo::Key::try_from(JsKey::Standard(js_standard))
        .map_err(|_| eyre!("key {s:?} is not supported on this platform"))
}

pub async fn run_record(
    runtime: Arc<Runtime>,
    file: &Path,
    stop_keys: &[String],
    timeout: Option<&str>,
    mouse_position_interval: &str,
    mouse_buttons: bool,
    mouse_position: bool,
    mouse_scroll: bool,
    keyboard_keys: bool,
) -> Result<()> {
    runtime.require_not_wayland()?;

    let enigo_stop_keys: HashSet<enigo::Key> = stop_keys
        .iter()
        .map(|s| parse_stop_key(s))
        .collect::<Result<_>>()?;

    let parser = SpanParser::new();
    let timeout = timeout
        .map(|value| parser.parse_unsigned_duration(value.trim()))
        .transpose()?;
    let mouse_position_interval = parser.parse_unsigned_duration(mouse_position_interval.trim())?;

    let stop_display = stop_keys.join(" + ");
    println!("{}", TR.format("macro-recording", [("keys", stop_display)]));
    if let Some(dur) = timeout {
        println!(
            "{}",
            TR.format(
                "macro-timeout",
                [("duration", DurationUnit::from(dur).to_string())]
            )
        );
    }

    let config = RecordConfig {
        stop_keys: enigo_stop_keys,
        timeout,
        mouse_position_interval,
        mouse_buttons,
        mouse_position,
        mouse_scroll,
        keyboard_keys,
    };

    let mouse = runtime.mouse()?;
    let token = runtime.cancellation_token();

    let data = record_impl(runtime.clone(), mouse, config, runtime.displays(), token).await?;

    let duration = Duration::from_millis(data.metadata.duration_ms);
    println!(
        "{}",
        TR.format(
            "macro-recorded",
            [
                ("count", data.events.len().to_string()),
                ("duration", DurationUnit::from(duration).to_string())
            ]
        )
    );

    data.save(file, runtime.task_tracker()).await?;
    println!(
        "{}",
        TR.format("macro-saved", [("path", file.display().to_string())])
    );

    runtime.set_wait_at_end(WaitAtEnd::No);
    Ok(())
}

pub async fn run_play(
    runtime: Arc<Runtime>,
    file: &Path,
    speed: f64,
    mouse_buttons: bool,
    mouse_position: bool,
    relative_mouse_position: bool,
    mouse_scroll: bool,
    keyboard_keys: bool,
) -> Result<()> {
    runtime.require_not_wayland()?;

    if speed <= 0.0 {
        bail!("speed must be greater than zero");
    }

    let data = MacroData::load(file, runtime.task_tracker()).await?;

    let duration = Duration::from_millis(data.metadata.duration_ms);
    println!(
        "{}",
        TR.format(
            "macro-loaded",
            [
                ("count", data.events.len().to_string()),
                ("duration", DurationUnit::from(duration).to_string())
            ]
        )
    );
    println!(
        "{}",
        TR.format("macro-replay", [("speed", speed.to_string())])
    );

    let keyboard = runtime.keyboard()?;
    let mouse = runtime.mouse()?;
    let token = runtime.cancellation_token();

    let config = PlayConfig {
        speed,
        mouse_buttons,
        mouse_position,
        relative_mouse_position,
        mouse_scroll,
        keyboard_keys,
    };

    let total = u64::try_from(data.events.len()).unwrap_or(u64::MAX);
    let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<PlayProgress>();

    let progress_handle = runtime.task_tracker().spawn(async move {
        while let Some(p) = progress_rx.recv().await {
            let pct = if total == 0 {
                0
            } else {
                u64::try_from((u128::from(p.events_done) * 100) / u128::from(total)).unwrap_or(100)
            };
            eprint!(
                "\r{}   ",
                TR.format(
                    "macro-playing",
                    [
                        ("done", p.events_done.to_string()),
                        ("total", total.to_string()),
                        ("percent", pct.to_string())
                    ]
                )
            );
        }
        println!();
    });

    play_impl(
        keyboard,
        mouse,
        &data,
        &config,
        runtime.displays(),
        progress_tx,
        token,
    )
    .await?;

    let _ = progress_handle.await;
    println!("{}", TR.text("macro-done"));

    runtime.set_wait_at_end(WaitAtEnd::No);
    Ok(())
}
