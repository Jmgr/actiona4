#![cfg(unix)]

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use actiona_common::sentry::DISABLE_CRASH_REPORTING_ENV;
    use color_eyre::{
        Result,
        eyre::{bail, ensure},
    };
    use extension::{
        IpcHost,
        protocols::selection::{
            SelectionExtensionResponse, SelectionHostRequest, SelectionProtocol,
        },
    };
    use tokio::{process::Command, time::timeout};
    use uuid::Uuid;

    #[tokio::test]
    async fn cancelled_picks_and_shutdown_do_not_start_the_window_system() -> Result<()> {
        let wait = Duration::from_secs(10);
        let host = IpcHost::<SelectionProtocol>::new(wait).await?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_extension-selection"))
            .arg(host.key().to_string())
            .env(DISABLE_CRASH_REPORTING_ENV, "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .kill_on_drop(true)
            .spawn()?;
        tokio::select! {
            result = timeout(wait, host.wait_for_client_to_connect()) => result??,
            status = child.wait() => bail!("extension exited before connecting: {status:?}"),
        }
        for _ in 0..3 {
            let id = Uuid::new_v4();
            ensure!(matches!(
                host.send(SelectionHostRequest::CancelPick { id }).await?,
                Ok(SelectionExtensionResponse::CancelPick)
            ));
            ensure!(matches!(
                host.send(SelectionHostRequest::PickPosition { id }).await?,
                Ok(SelectionExtensionResponse::PickPosition(None))
            ));
        }
        drop(host);
        ensure!(timeout(wait, child.wait()).await??.success());
        Ok(())
    }
}
