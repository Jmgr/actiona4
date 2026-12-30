use std::{
    io::{self, IsTerminal},
    time::Duration as StdDuration,
};

use color_eyre::{Result, eyre::OptionExt, owo_colors::OwoColorize};
use config::{CommonConfig, CommonState, VersionInfo};
use indicatif::HumanDuration;
use time::{Duration as TimeDuration, OffsetDateTime};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::{instrument, warn};
use updater::Updater;
use versions::SemVer;

use crate::{TRANSLATIONS as TR, args::Args, built_info};

#[cfg(linux)]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(linux)]
use linux as platform;
#[cfg(windows)]
use windows as platform;

const UPDATE_CHECK_FAILURE_NOTIFICATION_THRESHOLD: u32 = 10;
const UPDATE_CHECK_FAILURE_NOTIFICATION_COOLDOWN_DAYS: i64 = 7;
const UPDATE_CHECK_FAILURE_URL: &str = "https://actiona.app";

fn app_name() -> String {
    format!("actiona-{}", built_info::PKG_NAME)
}

#[instrument(skip_all)]
pub async fn check_updates(
    args: &Args,
    config: &CommonConfig,
    cancellation_token: CancellationToken,
    task_tracker: TaskTracker,
) -> Result<()> {
    // CLI and env have a higher priority than settings
    let update_check = args
        .update_check
        .unwrap_or_else(|| config.settings(|settings| settings.update_check));

    let app_version =
        SemVer::new(built_info::PKG_VERSION).ok_or_eyre("failed to parse crate version")?;
    let (_updater, ready) = Updater::new(
        config.clone(),
        update_check,
        &app_name(),
        app_version.clone(),
        built_info::PKG_NAME,
        cancellation_token,
        &task_tracker,
    );

    if !update_check {
        return Ok(());
    }

    // Wait for the updater to be ready
    _ = ready.await;

    let mut state = config.state(|state| state.clone());

    if let Some(version_info) = &state.new_version_available {
        if version_info.version <= app_version {
            // The new version is older or the same as the one we are currently running
            if let Err(err) = config
                .state_mut(|state| state.new_version_available = None)
                .await
            {
                warn!("saving state failed: {err}");
            }
            state.new_version_available = None;
        } else {
            print_update_available(version_info, &app_version);
        }
    }

    platform::maybe_notify_update_available(config, &state, &app_version, task_tracker.clone())
        .await;
    platform::maybe_notify_update_check_failure(config, &state, &app_version, task_tracker).await;

    Ok(())
}

#[instrument(skip_all)]
pub async fn check_updates_now(config: &CommonConfig) -> Result<()> {
    let app_version =
        SemVer::new(built_info::PKG_VERSION).ok_or_eyre("failed to parse crate version")?;

    let version_info = Updater::check_once(
        config,
        &app_name(),
        app_version.clone(),
        built_info::PKG_NAME,
    )
    .await?;
    let version_info = version_info.filter(|info| info.version > app_version);

    if let Err(err) = config
        .state_mut(|state| {
            state.new_version_available.clone_from(&version_info);
            state.consecutive_update_check_failures = 0;
            state.last_update_check_failure_notice = None;
        })
        .await
    {
        warn!("saving state failed: {err}");
    }

    if let Some(version_info) = version_info {
        print_update_available(&version_info, &app_version);
        return Ok(());
    }

    println!(
        "{}",
        TR.format(
            "update-current",
            [
                ("app", app_name()),
                ("version", built_info::PKG_VERSION.to_owned())
            ]
        )
    );

    Ok(())
}

fn print_update_available(version_info: &VersionInfo, app_version: &SemVer) {
    if io::stdout().is_terminal() {
        for _ in 0..80 {
            print!("v");
        }
        println!();
        println!("/!\\ {} /!\\", TR.text("update-heading").bold());

        let since = OffsetDateTime::now_utc() - version_info.release_date;
        let since = StdDuration::try_from(since).map_or_else(
            |_| TR.text("update-now").into_owned(),
            |since| {
                TR.format(
                    "update-ago",
                    [("duration", format!("{:#}", HumanDuration(since)))],
                )
            },
        );

        println!(
            "{}",
            TR.format(
                "update-details",
                [
                    ("app", app_name()),
                    ("current", built_info::PKG_VERSION.bold().to_string()),
                    ("latest", version_info.version.bold().to_string()),
                    ("when", since)
                ]
            )
        );
        println!(
            "{} > {} <",
            TR.text("update-download"),
            version_info.download_url.bright_blue().underline()
        );
        for _ in 0..80 {
            print!("^");
        }
        println!();
    } else {
        println!(
            "{}",
            TR.format(
                "update-summary",
                [
                    ("app", app_name()),
                    ("latest", version_info.version.to_string()),
                    ("current", app_version.to_string()),
                    ("url", version_info.download_url.clone())
                ]
            )
        );
    }
}

fn update_notification(info: &VersionInfo) -> (String, String) {
    (
        TR.text("update-available").into_owned(),
        TR.format(
            "update-available-body",
            [
                ("version", info.version.to_string()),
                ("url", info.download_url.clone()),
            ],
        ),
    )
}

fn failure_notification() -> (String, String) {
    (
        TR.text("update-failed").into_owned(),
        TR.format(
            "update-failed-body",
            [("url", UPDATE_CHECK_FAILURE_URL.to_owned())],
        ),
    )
}

fn update_available_for_notification<'a>(
    state: &'a CommonState,
    app_version: &SemVer,
) -> Option<&'a VersionInfo> {
    let version_info = state.new_version_available.as_ref()?;

    if version_info.version <= *app_version {
        return None;
    }

    if state.last_notified_version.as_ref() == Some(&version_info.version) {
        return None;
    }

    Some(version_info)
}

fn should_notify_update_check_failure(
    state: &CommonState,
    app_version: &SemVer,
    now: OffsetDateTime,
) -> bool {
    if state
        .new_version_available
        .as_ref()
        .is_some_and(|version_info| version_info.version > *app_version)
    {
        return false;
    }

    if state.consecutive_update_check_failures < UPDATE_CHECK_FAILURE_NOTIFICATION_THRESHOLD {
        return false;
    }

    state
        .last_update_check_failure_notice
        .is_none_or(|last_notice| {
            now - last_notice >= TimeDuration::days(UPDATE_CHECK_FAILURE_NOTIFICATION_COOLDOWN_DAYS)
        })
}

#[cfg(test)]
mod tests {
    use config::{Channel, CommonState, VersionInfo};
    use time::{Duration as TimeDuration, OffsetDateTime};
    use versions::SemVer;

    use super::{
        UPDATE_CHECK_FAILURE_NOTIFICATION_COOLDOWN_DAYS,
        UPDATE_CHECK_FAILURE_NOTIFICATION_THRESHOLD, should_notify_update_check_failure,
        update_available_for_notification,
    };

    fn version_info(version: &str) -> VersionInfo {
        VersionInfo {
            app: "actiona-run".to_owned(),
            channel: Channel::Stable,
            version: SemVer::new(version).unwrap(),
            release_date: OffsetDateTime::UNIX_EPOCH,
            download_url: "https://example.com/download".to_owned(),
            changelog_url: "https://example.com/changelog".to_owned(),
        }
    }

    #[test]
    fn update_notification_is_shown_once_per_version() {
        let state = CommonState {
            new_version_available: Some(version_info("1.2.3")),
            ..CommonState::default()
        };
        let current_version = SemVer::new("1.2.2").unwrap();

        let notified_version = update_available_for_notification(&state, &current_version)
            .map(|version_info| version_info.version.clone());

        assert_eq!(notified_version, Some(SemVer::new("1.2.3").unwrap()));

        let state = CommonState {
            last_notified_version: Some(SemVer::new("1.2.3").unwrap()),
            ..state
        };

        assert!(update_available_for_notification(&state, &current_version).is_none());
    }

    #[test]
    fn failure_notification_requires_threshold_and_cooldown() {
        let current_version = SemVer::new("1.2.2").unwrap();
        let now = OffsetDateTime::UNIX_EPOCH + TimeDuration::days(30);
        let below_threshold_state = CommonState {
            consecutive_update_check_failures: UPDATE_CHECK_FAILURE_NOTIFICATION_THRESHOLD - 1,
            ..CommonState::default()
        };

        assert!(!should_notify_update_check_failure(
            &below_threshold_state,
            &current_version,
            now
        ));

        let threshold_state = CommonState {
            consecutive_update_check_failures: UPDATE_CHECK_FAILURE_NOTIFICATION_THRESHOLD,
            ..CommonState::default()
        };

        assert!(should_notify_update_check_failure(
            &threshold_state,
            &current_version,
            now
        ));

        let recent_notice_state = CommonState {
            last_update_check_failure_notice: Some(
                now - TimeDuration::days(UPDATE_CHECK_FAILURE_NOTIFICATION_COOLDOWN_DAYS - 1),
            ),
            ..threshold_state
        };

        assert!(!should_notify_update_check_failure(
            &recent_notice_state,
            &current_version,
            now
        ));
    }

    #[test]
    fn failure_notification_is_suppressed_when_an_update_is_known() {
        let state = CommonState {
            new_version_available: Some(version_info("1.2.3")),
            consecutive_update_check_failures: UPDATE_CHECK_FAILURE_NOTIFICATION_THRESHOLD,
            ..CommonState::default()
        };
        let current_version = SemVer::new("1.2.2").unwrap();
        let now = OffsetDateTime::UNIX_EPOCH + TimeDuration::days(30);

        assert!(!should_notify_update_check_failure(
            &state,
            &current_version,
            now
        ));
    }
}
